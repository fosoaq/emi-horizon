//! Bill of Materials (Recipe Tree) cost calculator and per-slot missing-ingredient checker.
//!
//! Ported from EMI's `TreeCost.java` (https://github.com/emilyploszaj/emi, MIT):
//! - Aggregates identical inputs at each node before calculating batches.
//! - Tracks leftovers/remainders across branches so excess crafted outputs (e.g. 4 planks from
//!   1 log when 3 are needed) are reused by sibling branches (e.g. sticks).

use std::collections::HashMap;

use crate::model::{ItemEntry, RecipeEntry, StackKey};
use crate::recipes::RecipeIndex;

/// Result of expanding a recipe into raw materials and inventory-aware missing costs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BomReport {
    pub root: ItemEntry,
    pub recipe_id: String,
    pub batches: u32,
    pub output_count: u32,
    /// Full raw base materials required (sorted descending by count, then by id).
    pub raw_costs: Vec<(ItemEntry, u32)>,
    /// Raw materials still missing after counting the player's inventory.
    pub missing_costs: Vec<(ItemEntry, u32)>,
    /// Leftover intermediate items produced as excess (excluding items originally in inventory).
    pub leftovers: Vec<(ItemEntry, u32)>,
}

/// Base items where recursive BoM expansion stops so storage-block <-> ingot <-> nugget loops
/// or log <-> plank conversions don't break down base materials.
pub fn is_natural_base(id: &str) -> bool {
    id.ends_with("_ingot")
        || id.ends_with("_nugget")
        || id.ends_with("_log")
        || id.ends_with("_stem")
        || id.ends_with("_dye")
        || id.starts_with("minecraft:raw_")
        || matches!(
            id,
            "minecraft:diamond"
                | "minecraft:emerald"
                | "minecraft:lapis_lazuli"
                | "minecraft:redstone"
                | "minecraft:coal"
                | "minecraft:charcoal"
                | "minecraft:amethyst_shard"
                | "minecraft:quartz"
                | "minecraft:glowstone_dust"
                | "minecraft:slime_ball"
                | "minecraft:wheat"
                | "minecraft:string"
                | "minecraft:honey_bottle"
                | "minecraft:resin_clump"
                | "minecraft:cobblestone"
                | "minecraft:cobbled_deepslate"
                | "minecraft:stone"
                | "minecraft:sand"
                | "minecraft:gravel"
                | "minecraft:clay_ball"
                | "minecraft:flint"
                | "minecraft:leather"
                | "minecraft:feather"
                | "minecraft:bone"
                | "minecraft:gunpowder"
                | "minecraft:ender_pearl"
                | "minecraft:blaze_rod"
                | "minecraft:obsidian"
                | "minecraft:bamboo"
                | "minecraft:sugar_cane"
                | "minecraft:paper"
                | "minecraft:glass"
        )
}

struct TreeCalculator<'a> {
    index: &'a RecipeIndex,
    remainders: HashMap<StackKey, u32>,
    costs: HashMap<StackKey, u32>,
    budget: u32,
}

impl<'a> TreeCalculator<'a> {
    fn new(index: &'a RecipeIndex, initial_inventory: Option<&HashMap<StackKey, u32>>) -> Self {
        Self {
            index,
            remainders: initial_inventory.cloned().unwrap_or_default(),
            costs: HashMap::new(),
            budget: 2048,
        }
    }

    fn take_remainder(&mut self, key: &StackKey, desired: u32) -> u32 {
        let Some(avail) = self.remainders.get_mut(key) else {
            return 0;
        };
        let used = (*avail).min(desired);
        *avail -= used;
        if *avail == 0 {
            self.remainders.remove(key);
        }
        used
    }

    fn add_remainder(&mut self, key: StackKey, amount: u32) {
        if amount > 0 {
            *self.remainders.entry(key).or_insert(0) =
                self.remainders.get(&key).copied().unwrap_or(0).saturating_add(amount);
        }
    }

    fn add_cost(&mut self, key: StackKey, amount: u32) {
        if amount > 0 {
            *self.costs.entry(key).or_insert(0) =
                self.costs.get(&key).copied().unwrap_or(0).saturating_add(amount);
        }
    }

    /// Pick which candidate from an ingredient slot (e.g. `#minecraft:planks`) to expand:
    /// prefer an item already present in `remainders` (inventory or leftovers), else prefer
    /// `minecraft:oak_*` if present (deterministic canonical wood), else the first candidate.
    fn pick_candidate(&self, slot: &[ItemEntry]) -> Option<ItemEntry> {
        if slot.is_empty() {
            return None;
        }
        if let Some(carried) = slot.iter().find(|s| self.remainders.get(&s.identity()).is_some_and(|n| *n > 0)) {
            return Some(carried.clone());
        }
        if let Some(oak) = slot.iter().find(|s| s.id.starts_with("minecraft:oak_")) {
            return Some(oak.clone());
        }
        Some(slot[0].clone())
    }

    /// Aggregate a recipe's input slots by chosen `StackKey` (preserving first-seen order).
    fn aggregate_inputs(&self, recipe: &RecipeEntry) -> Vec<(StackKey, u32)> {
        let mut order: Vec<StackKey> = Vec::new();
        let mut counts: HashMap<StackKey, u32> = HashMap::new();
        for slot in recipe.input_slots() {
            if let Some(chosen) = self.pick_candidate(slot) {
                let key = chosen.identity();
                if !counts.contains_key(&key) {
                    order.push(key.clone());
                }
                *counts.entry(key).or_insert(0) += chosen.count.max(1);
            }
        }
        order.into_iter().map(|k| (k.clone(), counts[&k])).collect()
    }

    /// Expand a specific recipe `batches` times (root entry point: never skipped by inventory).
    fn expand_recipe(&mut self, recipe: &RecipeEntry, batches: u32, path: &mut Vec<StackKey>) {
        let Some(root_out) = recipe.primary_output() else {
            return;
        };
        let root_key = root_out.identity();
        let inputs = self.aggregate_inputs(recipe);
        path.push(root_key);
        for (input_key, per_batch) in inputs {
            let total_needed = per_batch.saturating_mul(batches);
            self.expand_item(input_key, total_needed, path);
        }
        path.pop();
    }

    /// Expand `need` units of `key`, consuming remainders/inventory first, then recursively
    /// expanding a cycle-free crafting recipe if `key` is not a natural base item.
    fn expand_item(&mut self, key: StackKey, mut need: u32, path: &mut Vec<StackKey>) {
        if need == 0 {
            return;
        }
        // Consume any existing inventory or leftover from earlier branches (EMI `TreeCost.java:189`).
        let reused = self.take_remainder(&key, need);
        need -= reused;
        if need == 0 {
            return;
        }

        self.budget = self.budget.saturating_sub(1);
        let recipe = if path.len() < 8
            && self.budget > 0
            && key.components.is_empty()
            && !is_natural_base(&key.id)
        {
            self.choose_sub_recipe(&key.id, path)
        } else {
            None
        };

        let Some(sub) = recipe else {
            self.add_cost(key, need);
            return;
        };

        let out_count = sub.primary_output().map_or(1, |o| o.count.max(1));
        let batches = need.div_ceil(out_count);
        let produced = batches.saturating_mul(out_count);

        let inputs = self.aggregate_inputs(sub);
        path.push(key.clone());
        for (input_key, per_batch) in inputs {
            self.expand_item(input_key, per_batch.saturating_mul(batches), path);
        }
        path.pop();

        // Store excess output as remainder so sibling branches reuse it (`TreeCost.java:215`).
        if produced > need {
            self.add_remainder(key, produced - need);
        }
    }

    /// Choose the cleanest non-cyclic crafting recipe for `item_id`:
    /// - Skips recipes that loop back through `path` or take `item_id` itself.
    /// - Prefers recipes whose inputs are base items or fewer distinct items (avoids unpacking
    ///   storage blocks when logs/ingots exist).
    fn choose_sub_recipe(&self, item_id: &str, path: &[StackKey]) -> Option<&'a RecipeEntry> {
        let mut candidates: Vec<&'a RecipeEntry> = self
            .index
            .crafting_recipes_producing(item_id)
            .into_iter()
            .filter(|r| {
                let inputs = r.input_slots();
                !inputs.is_empty()
                    && !inputs.iter().any(|slot| {
                        slot.iter().all(|s| {
                            s.id == item_id || path.iter().any(|p| p.id == s.id)
                        })
                    })
                    // Avoid unpacking storage blocks (1 block -> 9 items) when expanding planks/etc.
                    && !(inputs.len() == 1
                        && r.primary_output().is_some_and(|o| o.count == 9)
                        && inputs[0].first().is_some_and(|s| s.id.ends_with("_block")))
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }
        // Prefer recipes using an item we already have, else prefer natural base inputs (like logs),
        // else deterministic by id.
        candidates.sort_by_key(|r| {
            let has_carried = r.input_slots().iter().any(|slot| {
                slot.iter().any(|s| self.remainders.get(&s.identity()).is_some_and(|n| *n > 0))
            });
            let uses_base = r.input_slots().iter().all(|slot| {
                slot.iter().any(|s| is_natural_base(&s.id))
            });
            (!has_carried, !uses_base, r.id.clone())
        });
        candidates.into_iter().next()
    }
}

fn sorted_entries(map: HashMap<StackKey, u32>) -> Vec<(ItemEntry, u32)> {
    let mut out: Vec<(ItemEntry, u32)> = map
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(key, count)| (ItemEntry::with_components(key.id, count, key.components), count))
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.id.cmp(&b.0.id)));
    out
}

/// Compute a full Bill of Materials (raw materials, leftovers, and inventory-aware missing items)
/// for `batches` crafts of `target_recipe`.
pub fn compute_bom(
    index: &RecipeIndex,
    target_recipe: &RecipeEntry,
    batches: u32,
    inventory: &HashMap<StackKey, u32>,
) -> Option<BomReport> {
    let batches = batches.clamp(1, 64);
    let root = target_recipe.primary_output()?.clone();
    let output_count = root.count.max(1).saturating_mul(batches);

    // 1. Full raw cost (no initial inventory).
    let mut full = TreeCalculator::new(index, None);
    full.expand_recipe(target_recipe, batches, &mut Vec::new());
    let raw_costs = sorted_entries(full.costs);
    let leftovers = sorted_entries(full.remainders);

    // 2. Inventory-aware missing cost.
    let missing_costs = if inventory.is_empty() {
        raw_costs.clone()
    } else {
        let mut counted = TreeCalculator::new(index, Some(inventory));
        counted.expand_recipe(target_recipe, batches, &mut Vec::new());
        sorted_entries(counted.costs)
    };

    Some(BomReport {
        root: ItemEntry::with_components(root.id, output_count, root.components),
        recipe_id: target_recipe.id.clone(),
        batches,
        output_count,
        raw_costs,
        missing_costs,
        leftovers,
    })
}

/// For each input slot of `recipe` (in `input_slots()` order), returns `true` if the player's
/// `inventory` does NOT have enough matching items to fill that slot (tracking consumption across
/// repeated slots like 3 planks in a pickaxe!).
///
/// Matches EMI's `StandardRecipeHandler.renderMissing` so hovering `+` highlights the exact slots
/// the player is missing.
pub fn missing_slots(recipe: &RecipeEntry, inventory: &HashMap<StackKey, u32>) -> Vec<bool> {
    let mut remaining = inventory.clone();
    recipe
        .input_slots()
        .into_iter()
        .map(|slot| {
            let found = slot.iter().find_map(|candidate| {
                let need = candidate.count.max(1);
                let key = candidate.identity();
                if remaining.get(&key).is_some_and(|avail| *avail >= need) {
                    return Some((key, need));
                }
                // Component-less ingredient matches any stack with the same item id.
                if candidate.components.is_empty() {
                    remaining
                        .iter()
                        .find(|(k, avail)| k.id == candidate.id && **avail >= need)
                        .map(|(k, _)| (k.clone(), need))
                } else {
                    None
                }
            });
            if let Some((key, need)) = found {
                if let Some(avail) = remaining.get_mut(&key) {
                    *avail -= need;
                }
                false
            } else {
                true
            }
        })
        .collect()
}

/// Returns `true` if the player's inventory contains enough ingredients for at least one craft.
pub fn can_craft_recipe(recipe: &RecipeEntry, inventory: &HashMap<StackKey, u32>) -> bool {
    let slots = recipe.input_slots();
    !slots.is_empty() && !missing_slots(recipe, inventory).into_iter().any(|missing| missing)
}
