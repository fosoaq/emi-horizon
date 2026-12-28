//! Bill of Materials (Recipe Tree) cost calculator, interactive tree builder, and missing-slot checker.
//!
//! Ported from EMI's `MaterialTree.java`, `MaterialNode.java`, and `TreeCost.java`
//! (https://github.com/emilyploszaj/emi, MIT):
//! - Builds an interactive node-by-node crafting tree where any node can be resolved to an
//!   alternative recipe (crafting, smelting, blasting, stonecutting, smithing, brewing), folded,
//!   or marked as a raw/base material.
//! - Aggregates identical inputs at each node before calculating batches.
//! - Tracks leftovers/remainders across branches so excess crafted outputs (e.g. 4 planks from
//!   1 log when 3 are needed) are reused by sibling branches (e.g. sticks).

use std::collections::{HashMap, HashSet};

use crate::model::{ItemEntry, RecipeEntry, StackKey};
use crate::recipes::RecipeIndex;

/// Persistent global default recipes (`BoM.defaultRecipes` saved to `defaults.txt`).
/// Maps output item identity -> default recipe id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DefaultRecipes {
    pub by_output: HashMap<StackKey, String>,
}

impl DefaultRecipes {
    pub fn is_default(&self, recipe: &RecipeEntry) -> bool {
        recipe
            .primary_output()
            .is_some_and(|out| self.by_output.get(&out.identity()).is_some_and(|id| id == &recipe.id))
    }

    pub fn has_default_for(&self, key: &StackKey) -> bool {
        self.by_output.contains_key(key)
    }

    /// Toggle `recipe` as the default for its primary output (returns `true` if now default).
    pub fn toggle(&mut self, recipe: &RecipeEntry) -> bool {
        let Some(out) = recipe.primary_output() else {
            return false;
        };
        let key = out.identity();
        if self.by_output.get(&key).is_some_and(|id| id == &recipe.id) {
            self.by_output.remove(&key);
            false
        } else {
            self.by_output.insert(key, recipe.id.clone());
            true
        }
    }

    pub fn to_lines(&self) -> String {
        let mut entries: Vec<(&StackKey, &String)> = self.by_output.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        entries.into_iter().map(|(k, v)| format!("{}={v}", k.to_line())).collect::<Vec<_>>().join("\n")
    }

    pub fn from_lines(text: &str) -> Self {
        let mut by_output = HashMap::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((lhs, rhs)) = trimmed.rsplit_once('=') {
                if let Some(key) = StackKey::from_line(lhs) {
                    let rec_id = rhs.trim();
                    if !rec_id.is_empty() {
                        by_output.insert(key, rec_id.to_owned());
                    }
                }
            }
        }
        Self { by_output }
    }
}

/// Craftability / progress status for synthetic favorites in Craft-from-Tree mode (`EmiFavorite.Synthetic`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CraftState {
    /// Raw material still missing from inventory (red border).
    RawMissing,
    /// Intermediate/root craft step with missing ingredients (orange border).
    Uncraftable,
    /// Craft step where some batches can be crafted now (magenta border).
    Partial,
    /// Craft step fully ready to craft right now (blue/cyan border).
    Craftable,
}

/// One live step pushed into the Favorites sidebar during Craft-from-Tree mode (`BoM.craftingMode`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntheticFavorite {
    pub item: ItemEntry,
    pub needed: u32,
    pub recipe_id: Option<String>,
    pub state: CraftState,
}

/// Explicit user override for a node inside the interactive Recipe Tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeResolution {
    /// Expand this item using a specific recipe id (e.g. blasting instead of smelting, or birch planks).
    Recipe(String),
    /// Stop expanding this item and treat it as a raw/base material.
    Raw,
}

/// Interactive resolution settings carried by a Recipe Tree (`MaterialTree.resolutions`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeResolutions {
    /// Per-item recipe overrides (`StackKey` -> chosen recipe id or `Raw`).
    pub recipes: HashMap<StackKey, NodeResolution>,
    /// Per-ingredient-group substitutions (when a tag slot like `#minecraft:planks` defaults to
    /// `oak_planks`, choosing a `birch_planks` recipe records `oak_planks -> birch_planks`).
    pub substitutions: HashMap<StackKey, StackKey>,
    /// Nodes folded/collapsed by the user (children hidden in the tree view, still counted in costs).
    pub collapsed: HashSet<StackKey>,
}

impl TreeResolutions {
    /// Set the chosen recipe for `target_key` (and if `chosen_output` differs from `target_key`
    /// because the player picked an alternative member of a tag slot, record the substitution too).
    pub fn set_recipe(&mut self, target_key: StackKey, chosen_output: StackKey, recipe_id: String) {
        if chosen_output != target_key {
            self.substitutions.insert(target_key.clone(), chosen_output.clone());
        } else {
            self.substitutions.remove(&target_key);
        }
        self.recipes.insert(chosen_output.clone(), NodeResolution::Recipe(recipe_id));
        self.collapsed.remove(&chosen_output);
        self.collapsed.remove(&target_key);
    }

    /// Mark `key` as a raw/base material (stop expanding), or clear `Raw` if already raw.
    pub fn toggle_raw(&mut self, key: StackKey) {
        if matches!(self.recipes.get(&key), Some(NodeResolution::Raw)) {
            self.recipes.remove(&key);
        } else {
            self.recipes.insert(key, NodeResolution::Raw);
        }
    }

    /// Toggle whether `key`'s subtree is visually folded (`FoldState::COLLAPSED`).
    pub fn toggle_collapsed(&mut self, key: StackKey) {
        if !self.collapsed.remove(&key) {
            self.collapsed.insert(key);
        }
    }
}

/// One node in the interactive Recipe Tree graph (`MaterialNode`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeNode {
    /// Item displayed in this node (count equals `needed`).
    pub item: ItemEntry,
    /// Count-independent identity key (`item.identity()`).
    pub key: StackKey,
    /// Original default key before any tag substitution (used to update `substitutions` cleanly).
    pub slot_key: StackKey,
    /// Total quantity of this item required for the current tree batch count.
    pub needed: u32,
    /// Active recipe expanding this node (`None` if raw/leaf).
    pub recipe_id: Option<String>,
    /// Category icon item id for the active recipe (e.g. `minecraft:furnace`), if expanded.
    pub recipe_icon: Option<String>,
    /// Whether this node has a custom user override in `TreeResolutions`.
    pub custom_resolved: bool,
    /// Total number of tree-eligible producing recipes across `slot_alternatives`.
    pub alternative_count: usize,
    /// Candidate items accepted by the parent's ingredient slot (length 1 for non-tag slots).
    pub slot_alternatives: Vec<ItemEntry>,
    /// Whether this node is folded (`children` are hidden in the graph, though still expanded in totals).
    pub collapsed: bool,
    /// Whether the player's inventory already covers `needed` of this item.
    pub satisfied: bool,
    /// Child ingredient nodes (`empty` if leaf or collapsed).
    pub children: Vec<TreeNode>,
}

/// Result of expanding a recipe into an interactive tree, raw materials, and missing costs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BomReport {
    pub root: ItemEntry,
    pub recipe_id: String,
    pub batches: u32,
    pub output_count: u32,
    /// Smallest batch count (`1..=64`) producing zero leftovers, or `batches` if none.
    pub ideal_batch: u32,
    /// Full interactive tree rooted at `target_recipe`.
    pub tree: TreeNode,
    /// Full raw base materials required (sorted descending by count, then by id).
    pub raw_costs: Vec<(ItemEntry, u32)>,
    /// Raw materials still missing after counting the player's inventory.
    pub missing_costs: Vec<(ItemEntry, u32)>,
    /// Leftover intermediate items produced as excess (excluding items originally in inventory).
    pub leftovers: Vec<(ItemEntry, u32)>,
}

/// Base items where default automatic BoM expansion stops so storage-block <-> ingot <-> nugget
/// loops or log <-> plank conversions don't break down base materials unless the user explicitly
/// picks a recipe for them in the interactive Recipe Tree.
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

struct AggregatedInput {
    chosen_key: StackKey,
    default_key: StackKey,
    per_batch: u32,
    alternatives: Vec<ItemEntry>,
}

struct TreeCalculator<'a> {
    index: &'a RecipeIndex,
    resolutions: &'a TreeResolutions,
    defaults: &'a DefaultRecipes,
    inventory_ref: &'a HashMap<StackKey, u32>,
    remainders: HashMap<StackKey, u32>,
    costs: HashMap<StackKey, u32>,
    budget: u32,
}

impl<'a> TreeCalculator<'a> {
    fn new(
        index: &'a RecipeIndex,
        resolutions: &'a TreeResolutions,
        defaults: &'a DefaultRecipes,
        initial_inventory: Option<&HashMap<StackKey, u32>>,
        inventory_ref: &'a HashMap<StackKey, u32>,
    ) -> Self {
        Self {
            index,
            resolutions,
            defaults,
            inventory_ref,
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
            *self.costs.entry(key).or_insert(0) = self.costs.get(&key).copied().unwrap_or(0).saturating_add(amount);
        }
    }

    /// Pick which candidate from an ingredient slot (e.g. `#minecraft:planks`) to expand:
    /// 1. Explicit user tag substitution in `resolutions.substitutions`, if valid for this slot.
    /// 2. Any candidate already present in `remainders` (inventory or leftovers).
    /// 3. Canonical `minecraft:oak_*` if present (deterministic wood).
    /// 4. First candidate in slot order.
    fn pick_candidate(&self, slot: &[ItemEntry]) -> Option<(ItemEntry, StackKey)> {
        if slot.is_empty() {
            return None;
        }
        let default_entry = slot.iter().find(|s| s.id.starts_with("minecraft:oak_")).unwrap_or(&slot[0]);
        let default_key = default_entry.identity();

        // Check explicit user substitution for this slot's canonical key.
        if let Some(sub_key) = self.resolutions.substitutions.get(&default_key) {
            if let Some(found) = slot.iter().find(|s| s.identity() == *sub_key) {
                return Some((found.clone(), default_key));
            }
        }
        if let Some(carried) = slot.iter().find(|s| self.remainders.get(&s.identity()).is_some_and(|n| *n > 0)) {
            return Some((carried.clone(), default_key));
        }
        Some((default_entry.clone(), default_key))
    }

    /// Aggregate a recipe's input slots by chosen `StackKey` (preserving first-seen order).
    fn aggregate_inputs(&self, recipe: &RecipeEntry) -> Vec<AggregatedInput> {
        let mut order: Vec<StackKey> = Vec::new();
        let mut map: HashMap<StackKey, AggregatedInput> = HashMap::new();
        for slot in recipe.input_slots() {
            if let Some((chosen, default_key)) = self.pick_candidate(slot) {
                let key = chosen.identity();
                let count = chosen.count.max(1);
                if let Some(existing) = map.get_mut(&key) {
                    existing.per_batch = existing.per_batch.saturating_add(count);
                } else {
                    order.push(key.clone());
                    map.insert(
                        key.clone(),
                        AggregatedInput { chosen_key: key, default_key, per_batch: count, alternatives: slot.to_vec() },
                    );
                }
            }
        }
        order.into_iter().filter_map(|k| map.remove(&k)).collect()
    }

    fn count_alternatives(&self, alternatives: &[ItemEntry]) -> usize {
        if alternatives.len() <= 1 {
            let Some(first) = alternatives.first() else {
                return 0;
            };
            return self.index.tree_recipes_producing(first).len();
        }
        let mut seen = HashSet::new();
        for cand in alternatives {
            for r in self.index.tree_recipes_producing(cand) {
                seen.insert(r.id.as_str());
            }
        }
        seen.len()
    }

    /// Expand a specific root recipe `batches` times (never skipped by inventory).
    fn expand_root(&mut self, recipe: &RecipeEntry, batches: u32) -> Option<TreeNode> {
        let root_out = recipe.primary_output()?.clone();
        let root_key = root_out.identity();
        let output_count = root_out.count.max(1).saturating_mul(batches);

        let inputs = self.aggregate_inputs(recipe);
        let mut path = vec![root_key.clone()];
        let mut children = Vec::new();
        for inp in inputs {
            let total_needed = inp.per_batch.saturating_mul(batches);
            let child = self.expand_item(inp.chosen_key, inp.default_key, total_needed, inp.alternatives, &mut path);
            children.push(child);
        }
        path.pop();

        let alt_count = self.index.tree_recipes_producing(&root_out).len();
        let satisfied = self.inventory_ref.get(&root_key).copied().unwrap_or(0) >= output_count;
        Some(TreeNode {
            item: ItemEntry::with_components(&root_out.id, output_count, &root_out.components),
            key: root_key.clone(),
            slot_key: root_key,
            needed: output_count,
            recipe_id: Some(recipe.id.clone()),
            recipe_icon: Some(recipe.category.icon_id().to_owned()),
            custom_resolved: false,
            alternative_count: alt_count,
            slot_alternatives: vec![ItemEntry::with_components(&root_out.id, 1, &root_out.components)],
            collapsed: false,
            satisfied,
            children,
        })
    }

    /// Expand `requested` units of `key`, consuming remainders/inventory first, then recursively
    /// expanding either the user's explicit resolution or a deterministic cycle-free recipe.
    fn expand_item(
        &mut self,
        key: StackKey,
        slot_key: StackKey,
        requested: u32,
        slot_alternatives: Vec<ItemEntry>,
        path: &mut Vec<StackKey>,
    ) -> TreeNode {
        let item_entry = ItemEntry::with_components(&key.id, requested.max(1), &key.components);
        let alt_count = self.count_alternatives(&slot_alternatives);
        let satisfied = self.inventory_ref.get(&key).copied().unwrap_or(0) >= requested;
        let is_collapsed = self.resolutions.collapsed.contains(&key);

        if requested == 0 {
            return TreeNode {
                item: item_entry,
                key,
                slot_key,
                needed: 0,
                recipe_id: None,
                recipe_icon: None,
                custom_resolved: false,
                alternative_count: alt_count,
                slot_alternatives,
                collapsed: false,
                satisfied: true,
                children: Vec::new(),
            };
        }

        // Consume any existing inventory or leftover from earlier branches (`TreeCost.java:189`).
        let reused = self.take_remainder(&key, requested);
        let need = requested - reused;

        let explicit = self.resolutions.recipes.get(&key);
        let custom_resolved =
            explicit.is_some() || self.resolutions.substitutions.get(&slot_key).is_some_and(|s| *s == key);

        if need == 0 {
            // Fully covered by leftover/inventory: still check if a recipe is assigned for metadata,
            // but no further sub-costs are incurred.
            return TreeNode {
                item: item_entry,
                key,
                slot_key,
                needed: requested,
                recipe_id: None,
                recipe_icon: None,
                custom_resolved,
                alternative_count: alt_count,
                slot_alternatives,
                collapsed: false,
                satisfied: true,
                children: Vec::new(),
            };
        }

        self.budget = self.budget.saturating_sub(1);
        let recipe = if path.len() < 8 && self.budget > 0 {
            match explicit {
                Some(NodeResolution::Raw) => None,
                Some(NodeResolution::Recipe(rec_id)) => {
                    self.index.get_by_id(rec_id).filter(|r| !self.causes_cycle(r, &key.id, path))
                }
                None => {
                    if let Some(def_id) = self.defaults.by_output.get(&key) {
                        self.index.get_by_id(def_id).filter(|r| !self.causes_cycle(r, &key.id, path))
                    } else if key.components.is_empty() && !is_natural_base(&key.id) {
                        self.choose_sub_recipe(&key.id, path)
                    } else {
                        None
                    }
                }
            }
        } else {
            None
        };

        let Some(sub) = recipe else {
            self.add_cost(key.clone(), need);
            return TreeNode {
                item: item_entry,
                key,
                slot_key,
                needed: requested,
                recipe_id: None,
                recipe_icon: None,
                custom_resolved,
                alternative_count: alt_count,
                slot_alternatives,
                collapsed: false,
                satisfied,
                children: Vec::new(),
            };
        };

        let out_count = sub.primary_output().map_or(1, |o| o.count.max(1));
        let batches = need.div_ceil(out_count);
        let produced = batches.saturating_mul(out_count);

        let inputs = self.aggregate_inputs(sub);
        path.push(key.clone());
        let mut children = Vec::new();
        for inp in inputs {
            let child = self.expand_item(
                inp.chosen_key,
                inp.default_key,
                inp.per_batch.saturating_mul(batches),
                inp.alternatives,
                path,
            );
            children.push(child);
        }
        path.pop();

        // Store excess output as remainder so sibling branches reuse it (`TreeCost.java:215`).
        if produced > need {
            self.add_remainder(key.clone(), produced - need);
        }

        TreeNode {
            item: item_entry,
            key,
            slot_key,
            needed: requested,
            recipe_id: Some(sub.id.clone()),
            recipe_icon: Some(sub.category.icon_id().to_owned()),
            custom_resolved,
            alternative_count: alt_count,
            slot_alternatives,
            collapsed: is_collapsed,
            satisfied,
            children: if is_collapsed { Vec::new() } else { children },
        }
    }

    fn causes_cycle(&self, recipe: &RecipeEntry, item_id: &str, path: &[StackKey]) -> bool {
        let inputs = recipe.input_slots();
        inputs.is_empty()
            || inputs.iter().any(|slot| slot.iter().all(|s| s.id == item_id || path.iter().any(|p| p.id == s.id)))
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
                !self.causes_cycle(r, item_id, path)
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
            let has_carried = r
                .input_slots()
                .iter()
                .any(|slot| slot.iter().any(|s| self.remainders.get(&s.identity()).is_some_and(|n| *n > 0)));
            let uses_base = r.input_slots().iter().all(|slot| slot.iter().any(|s| is_natural_base(&s.id)));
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

/// Find the smallest batch multiplier in `1..=64` that produces zero leftovers (`TreeCost.getIdealBatch`).
fn find_ideal_batch(
    index: &RecipeIndex,
    target_recipe: &RecipeEntry,
    resolutions: &TreeResolutions,
    defaults: &DefaultRecipes,
    empty_inv: &HashMap<StackKey, u32>,
) -> u32 {
    for b in 1..=64 {
        let mut calc = TreeCalculator::new(index, resolutions, defaults, None, empty_inv);
        calc.expand_root(target_recipe, b);
        if calc.remainders.values().all(|&v| v == 0) {
            return b;
        }
    }
    1
}

/// Compute a full Bill of Materials (interactive tree, raw materials, leftovers, ideal batch, and
/// inventory-aware missing items) using default automatic resolutions.
pub fn compute_bom(
    index: &RecipeIndex,
    target_recipe: &RecipeEntry,
    batches: u32,
    inventory: &HashMap<StackKey, u32>,
) -> Option<BomReport> {
    compute_bom_with_defaults(
        index,
        target_recipe,
        batches,
        inventory,
        &TreeResolutions::default(),
        &DefaultRecipes::default(),
    )
}

/// Compute a full Bill of Materials honoring explicit `resolutions` (alternative recipes, raw
/// overrides, tag substitutions, and folded nodes).
pub fn compute_bom_with_resolutions(
    index: &RecipeIndex,
    target_recipe: &RecipeEntry,
    batches: u32,
    inventory: &HashMap<StackKey, u32>,
    resolutions: &TreeResolutions,
) -> Option<BomReport> {
    compute_bom_with_defaults(index, target_recipe, batches, inventory, resolutions, &DefaultRecipes::default())
}

/// Compute a full Bill of Materials honoring both tree-local `resolutions` and persistent global `defaults`.
pub fn compute_bom_with_defaults(
    index: &RecipeIndex,
    target_recipe: &RecipeEntry,
    batches: u32,
    inventory: &HashMap<StackKey, u32>,
    resolutions: &TreeResolutions,
    defaults: &DefaultRecipes,
) -> Option<BomReport> {
    let batches = batches.clamp(1, 64);
    let root = target_recipe.primary_output()?.clone();
    let output_count = root.count.max(1).saturating_mul(batches);

    // 1. Full raw cost + interactive tree graph (no initial inventory consumed in the tree structure,
    //    so all steps remain visible; inventory satisfaction is highlighted on each node).
    let mut full = TreeCalculator::new(index, resolutions, defaults, None, inventory);
    let tree = full.expand_root(target_recipe, batches)?;
    let raw_costs = sorted_entries(full.costs);
    let leftovers = sorted_entries(full.remainders);

    // 2. Inventory-aware missing cost.
    let missing_costs = if inventory.is_empty() {
        raw_costs.clone()
    } else {
        let mut counted = TreeCalculator::new(index, resolutions, defaults, Some(inventory), inventory);
        counted.expand_root(target_recipe, batches);
        sorted_entries(counted.costs)
    };

    let ideal_batch = if leftovers.is_empty() {
        batches
    } else {
        find_ideal_batch(index, target_recipe, resolutions, defaults, inventory)
    };

    Some(BomReport {
        root: ItemEntry::with_components(root.id, output_count, root.components),
        recipe_id: target_recipe.id.clone(),
        batches,
        output_count,
        ideal_batch,
        tree,
        raw_costs,
        missing_costs,
        leftovers,
    })
}

/// Compute raw material costs for one craft of `recipe` (`RecipeCostTooltipComponent` / `showCostPerBatch`).
pub fn compute_cost_per_batch(
    index: &RecipeIndex,
    recipe: &RecipeEntry,
    defaults: &DefaultRecipes,
) -> Vec<(ItemEntry, u32)> {
    let empty = HashMap::new();
    let Some(report) = compute_bom_with_defaults(index, recipe, 1, &empty, &TreeResolutions::default(), defaults)
    else {
        return Vec::new();
    };
    report.raw_costs
}

/// Auto-resolve a Recipe Tree node (`Shift+Left-click` in `BoMScreen`): picks a producing recipe
/// whose inputs are already present in `inventory`, else the first tree-eligible recipe.
pub fn auto_resolve_node(
    index: &RecipeIndex,
    candidates: &[ItemEntry],
    inventory: &HashMap<StackKey, u32>,
) -> Option<(StackKey, String)> {
    let mut options: Vec<(&RecipeEntry, StackKey, bool)> = Vec::new();
    for cand in candidates {
        for rec in index.tree_recipes_producing(cand) {
            if let Some(out) = rec.primary_output() {
                let can = can_craft_recipe(rec, inventory);
                options.push((rec, out.identity(), can));
            }
        }
    }
    options
        .sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.category.cmp(&b.0.category)).then_with(|| a.0.id.cmp(&b.0.id)));
    options.into_iter().next().map(|(rec, key, _)| (key, rec.id.clone()))
}

/// Build the ordered list of synthetic favorites for Craft-from-Tree mode (`EmiFavorites.updateSynthetic`).
/// Lists missing raw materials first (`CraftState::RawMissing`), followed by remaining craft steps
/// in bottom-up order (leaves first, root last) tagged by live craftability!
pub fn compute_synthetic_favorites(
    index: &RecipeIndex,
    report: &BomReport,
    inventory: &HashMap<StackKey, u32>,
) -> Vec<SyntheticFavorite> {
    let mut out = Vec::new();
    for (item, count) in &report.missing_costs {
        out.push(SyntheticFavorite {
            item: ItemEntry::with_components(&item.id, *count, &item.components),
            needed: *count,
            recipe_id: None,
            state: CraftState::RawMissing,
        });
    }

    let mut seen_steps = HashSet::new();
    fn collect_steps(
        node: &TreeNode,
        index: &RecipeIndex,
        inventory: &HashMap<StackKey, u32>,
        seen: &mut HashSet<StackKey>,
        out: &mut Vec<SyntheticFavorite>,
    ) {
        for child in &node.children {
            collect_steps(child, index, inventory, seen, out);
        }
        let Some(rec_id) = &node.recipe_id else {
            return;
        };
        let have = inventory.get(&node.key).copied().unwrap_or(0);
        if have >= node.needed {
            return;
        }
        if !seen.insert(node.key.clone()) {
            return;
        }
        let remaining = node.needed.saturating_sub(have);
        let state = match index.get_by_id(rec_id) {
            Some(rec) if can_craft_recipe(rec, inventory) => {
                let out_per = rec.primary_output().map_or(1, |o| o.count.max(1));
                if remaining <= out_per { CraftState::Craftable } else { CraftState::Partial }
            }
            _ => CraftState::Uncraftable,
        };
        out.push(SyntheticFavorite {
            item: ItemEntry::with_components(&node.key.id, remaining, &node.key.components),
            needed: remaining,
            recipe_id: Some(rec_id.clone()),
            state,
        });
    }
    collect_steps(&report.tree, index, inventory, &mut seen_steps, &mut out);
    out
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
