//! Universal `+` recipe transfer planner for Crafting grids and vanilla workstation menus.
//!
//! Ported from EMI's `StandardRecipeHandler`, `CookingRecipeHandler`, `StonecuttingRecipeHandler`,
//! `SmithingRecipeHandler`, and `BrewingRecipeHandler` (https://github.com/emilyploszaj/emi, MIT):
//! - Supports 2x2 Player Inventory, 3x3 Crafting Table, Furnace, Blast Furnace, Smoker,
//!   Stonecutter, Smithing Table, and Brewing Stand menus via vanilla `MenuClick` + `ClickButton`.
//! - Clears mismatched or extraneous grid/input slots first, then moves ingredients from player
//!   inventory slots into the station inputs (1 craft per normal click; balanced max sets on
//!   Shift+click) while always leaving the cursor empty.

use crate::model::{ItemEntry, RecipeCategory, RecipeEntry, RecipeKind};

/// Supported open container menus for EMI's `+` transfer button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StationMenu {
    Inventory,
    CraftingTable,
    Furnace,
    BlastFurnace,
    Smoker,
    Stonecutter,
    Smithing,
    BrewingStand,
}

impl StationMenu {
    /// Identify the open station menu from Horizon's `ScreenIdentity::menu` (`None` = player inventory).
    pub fn from_menu_id(menu: Option<&str>) -> Option<Self> {
        match menu {
            None | Some("inventory") => Some(Self::Inventory),
            Some("minecraft:crafting") => Some(Self::CraftingTable),
            Some("minecraft:furnace") => Some(Self::Furnace),
            Some("minecraft:blast_furnace") => Some(Self::BlastFurnace),
            Some("minecraft:smoker") => Some(Self::Smoker),
            Some("minecraft:stonecutter") => Some(Self::Stonecutter),
            Some("minecraft:smithing") => Some(Self::Smithing),
            Some("minecraft:brewing_stand") => Some(Self::BrewingStand),
            _ => None,
        }
    }

    /// Whether this open menu supports transferring recipes of `category`.
    pub fn supports_category(&self, category: &RecipeCategory) -> bool {
        match (self, category) {
            (Self::Inventory | Self::CraftingTable, RecipeCategory::Crafting) => true,
            (Self::Furnace, RecipeCategory::Smelting) => true,
            (Self::BlastFurnace, RecipeCategory::Blasting) => true,
            (Self::Smoker, RecipeCategory::Smoking) => true,
            (Self::Stonecutter, RecipeCategory::Stonecutting) => true,
            (Self::Smithing, RecipeCategory::Smithing) => true,
            (Self::BrewingStand, RecipeCategory::Brewing) => true,
            _ => false,
        }
    }

    /// Whether this station has a crafting grid (`Inventory` 2x2 or `CraftingTable` 3x3).
    pub fn is_crafting_grid(&self) -> bool {
        matches!(self, Self::Inventory | Self::CraftingTable)
    }

    /// Output menu slot index for direct craft-to-inventory quick-move, if applicable.
    pub fn output_slot(&self) -> Option<usize> {
        match self {
            Self::Inventory | Self::CraftingTable => Some(0),
            Self::Stonecutter => Some(1),
            Self::Furnace | Self::BlastFurnace | Self::Smoker => Some(2),
            Self::Smithing => Some(3),
            Self::BrewingStand => None,
        }
    }

    /// Range of menu slot indices holding the player's 36 inventory slots (27 main + 9 hotbar).
    pub fn player_slot_range(&self) -> std::ops::Range<usize> {
        match self {
            Self::Inventory => 9..45,
            Self::CraftingTable => 10..46,
            Self::Furnace | Self::BlastFurnace | Self::Smoker => 3..39,
            Self::Stonecutter => 2..38,
            Self::Smithing => 4..40,
            Self::BrewingStand => 5..41,
        }
    }
}

/// Snapshot of a single menu slot's contents before planning clicks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotSnapshot {
    pub item: Option<ItemEntry>,
}

/// One atomic menu action produced by `plan_station_transfer`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferStep {
    /// Left-click a slot (`MenuClick::Pickup { slot: Some(i), button: Left }`).
    PickupLeft(usize),
    /// Right-click a slot (`MenuClick::Pickup { slot: Some(i), button: Right }`).
    PickupRight(usize),
    /// Shift-click a slot (`MenuClick::QuickMove { slot: i }`).
    QuickMove(usize),
    /// Click a menu button (`MenuRef::click_button`, e.g. stonecutter recipe selection).
    ClickButton(i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferError {
    UnsupportedStation,
    MissingIngredient,
    CursorOccupied,
}

fn slot_matches_any(slot: &Option<ItemEntry>, candidates: &[ItemEntry]) -> bool {
    let Some(held) = slot else {
        return false;
    };
    candidates.iter().any(|c| held.matches(c))
}

fn can_stack_together(a: &ItemEntry, b: &ItemEntry) -> bool {
    a.id == b.id && a.components == b.components
}

/// Return whether `recipe` can be placed into `station` (checking 2x2 grid bounds for Inventory).
pub fn recipe_fits_station(recipe: &RecipeEntry, station: StationMenu) -> bool {
    station_targets(station, recipe, false).is_some()
}

/// Build the target `(menu_slot_index, ingredient_candidates)` list for any supported station.
fn station_targets<'a>(
    station: StationMenu,
    recipe: &'a RecipeEntry,
    max: bool,
) -> Option<Vec<(usize, &'a [ItemEntry])>> {
    match (station, &recipe.kind) {
        (StationMenu::Inventory | StationMenu::CraftingTable, RecipeKind::Crafting { slots, shapeless, .. })
            if recipe.transferable =>
        {
            let (grid_w, grid_h) = if station == StationMenu::CraftingTable { (3, 3) } else { (2, 2) };
            let mut non_empty: Vec<(usize, usize, &'a [ItemEntry])> = Vec::new();
            for (idx, s) in slots.iter().enumerate() {
                if !s.is_empty() {
                    non_empty.push((idx / 3, idx % 3, s.as_slice()));
                }
            }
            if non_empty.is_empty() {
                return None;
            }
            if *shapeless {
                if non_empty.len() > grid_w * grid_h {
                    return None;
                }
                Some(non_empty.into_iter().enumerate().map(|(k, (_, _, c))| (1 + k, c)).collect())
            } else {
                let min_r = non_empty.iter().map(|&(r, _, _)| r).min().unwrap_or(0);
                let max_r = non_empty.iter().map(|&(r, _, _)| r).max().unwrap_or(0);
                let min_c = non_empty.iter().map(|&(_, c, _)| c).min().unwrap_or(0);
                let max_c = non_empty.iter().map(|&(_, c, _)| c).max().unwrap_or(0);
                let h = max_r - min_r + 1;
                let w = max_c - min_c + 1;
                if w > grid_w || h > grid_h {
                    return None;
                }
                let mut targets = Vec::with_capacity(non_empty.len());
                for (r, c, cand) in non_empty {
                    let dst = 1 + (r - min_r) * grid_w + (c - min_c);
                    targets.push((dst, cand));
                }
                Some(targets)
            }
        }
        (StationMenu::Furnace | StationMenu::BlastFurnace | StationMenu::Smoker, RecipeKind::Cooking { input, .. })
            if station.supports_category(&recipe.category) && !input.is_empty() =>
        {
            Some(vec![(0, input.as_slice())])
        }
        (StationMenu::Stonecutter, RecipeKind::Stonecutting { input, .. }) if !input.is_empty() => {
            Some(vec![(0, input.as_slice())])
        }
        (StationMenu::Smithing, RecipeKind::Smithing { template, base, addition, .. }) => {
            let mut targets = Vec::new();
            if !template.is_empty() {
                targets.push((0, template.as_slice()));
            }
            if !base.is_empty() {
                targets.push((1, base.as_slice()));
            }
            if !addition.is_empty() {
                targets.push((2, addition.as_slice()));
            }
            if targets.is_empty() { None } else { Some(targets) }
        }
        (StationMenu::BrewingStand, RecipeKind::Brewing { bottle, reagent, .. })
            if !bottle.is_empty() && !reagent.is_empty() =>
        {
            let mut targets = vec![(3, reagent.as_slice()), (0, bottle.as_slice())];
            if max {
                targets.push((1, bottle.as_slice()));
                targets.push((2, bottle.as_slice()));
            }
            Some(targets)
        }
        _ => None,
    }
}

/// Move `want` matching items from `player_range` into `target_slot`, appending cursor-safe steps.
fn move_items_into_slot(
    sim: &mut [Option<ItemEntry>],
    player_range: std::ops::Range<usize>,
    target_slot: usize,
    candidates: &[ItemEntry],
    mut want: u32,
    steps: &mut Vec<TransferStep>,
) -> u32 {
    let mut moved = 0u32;
    while want > 0 {
        let target_count = sim[target_slot].as_ref().map_or(0, |s| s.count);
        let space = 64u32.saturating_sub(target_count);
        if space == 0 {
            break;
        }
        let need = want.min(space);
        let src_slot = player_range.clone().find(|&p| {
            slot_matches_any(&sim[p], candidates)
                && sim[target_slot].as_ref().is_none_or(|t| sim[p].as_ref().is_some_and(|s| can_stack_together(t, s)))
        });
        let Some(src) = src_slot else {
            break;
        };
        let src_item = sim[src].clone().unwrap();
        let src_count = src_item.count;
        if need >= src_count {
            steps.push(TransferStep::PickupLeft(src));
            steps.push(TransferStep::PickupLeft(target_slot));
            sim[src] = None;
            let mut dst = src_item;
            dst.count = target_count + src_count;
            sim[target_slot] = Some(dst);
            moved += src_count;
            want -= src_count;
        } else {
            steps.push(TransferStep::PickupLeft(src));
            for _ in 0..need {
                steps.push(TransferStep::PickupRight(target_slot));
            }
            steps.push(TransferStep::PickupLeft(src));
            let mut rem = src_item.clone();
            rem.count = src_count - need;
            sim[src] = Some(rem);
            let mut dst = src_item;
            dst.count = target_count + need;
            sim[target_slot] = Some(dst);
            moved += need;
            want = 0;
        }
    }
    moved
}

/// Compute how many complete crafting batches (`0..=64`) can be added from `player_range` into `targets`.
fn count_max_crafting_batches(
    sim: &[Option<ItemEntry>],
    player_range: std::ops::Range<usize>,
    targets: &[(usize, &[ItemEntry])],
) -> u32 {
    let mut trial: Vec<Option<ItemEntry>> = sim.to_vec();
    let mut batches = 0u32;
    while batches < 64 {
        let mut ok = true;
        for &(target_slot, candidates) in targets {
            let cur_count = trial[target_slot].as_ref().map_or(0, |s| s.count);
            if cur_count >= 64 {
                ok = false;
                break;
            }
            let found = player_range.clone().find(|&p| {
                slot_matches_any(&trial[p], candidates)
                    && trial[target_slot]
                        .as_ref()
                        .is_none_or(|t| trial[p].as_ref().is_some_and(|s| can_stack_together(t, s)))
            });
            let Some(src) = found else {
                ok = false;
                break;
            };
            let src_item = trial[src].clone().unwrap();
            if src_item.count <= 1 {
                trial[src] = None;
            } else if let Some(s) = trial[src].as_mut() {
                s.count -= 1;
            }
            let mut dst = src_item;
            dst.count = cur_count + 1;
            trial[target_slot] = Some(dst);
        }
        if !ok {
            break;
        }
        batches += 1;
    }
    batches
}

/// Plan the exact cursor-safe `TransferStep` sequence to load `recipe` into `station`.
///
/// - `slots` is the complete live menu slot list (`0..menu.slot_count()`).
/// - `cursor_empty` must be `true` (we refuse to overwrite an item the player is holding).
/// - `max`: `false` moves 1 set per click; `true` (`Shift+click`) moves balanced max sets into
///   crafting grids, or full matching stacks into Furnace/Stonecutter/Smithing (and up to 3
///   bottles into a Brewing Stand).
/// - `stonecutter_button`: optional recipe button index to select after filling slot 0.
pub fn plan_station_transfer(
    station: StationMenu,
    recipe: &RecipeEntry,
    slots: &[SlotSnapshot],
    cursor_empty: bool,
    max: bool,
    stonecutter_button: Option<i32>,
) -> Result<Vec<TransferStep>, TransferError> {
    if !cursor_empty {
        return Err(TransferError::CursorOccupied);
    }
    let targets = station_targets(station, recipe, max).ok_or(TransferError::UnsupportedStation)?;
    let player_range = station.player_slot_range();
    if slots.len() < player_range.end {
        return Err(TransferError::UnsupportedStation);
    }

    let mut sim: Vec<Option<ItemEntry>> = slots.iter().map(|s| s.item.clone()).collect();
    let mut steps = Vec::new();

    // Step 1: Clear mismatched (or extraneous crafting-grid) input slots via QuickMove.
    let clear_slot = |slot_idx: usize, sim: &mut [Option<ItemEntry>], steps: &mut Vec<TransferStep>| {
        steps.push(TransferStep::QuickMove(slot_idx));
        if let Some(m) = sim[slot_idx].take() {
            if let Some(empty_dst) = player_range.clone().find(|&p| sim[p].is_none()) {
                sim[empty_dst] = Some(m);
            }
        }
    };

    if station.is_crafting_grid() {
        let grid_end = if station == StationMenu::CraftingTable { 9 } else { 4 };
        for g in 1..=grid_end {
            if sim[g].is_none() {
                continue;
            }
            let matches_target =
                targets.iter().find(|&&(dst, _)| dst == g).is_some_and(|&(_, cand)| slot_matches_any(&sim[g], cand));
            if !matches_target {
                clear_slot(g, &mut sim, &mut steps);
            }
        }
    } else {
        for &(target_slot, candidates) in &targets {
            if sim[target_slot].is_some() && !slot_matches_any(&sim[target_slot], candidates) {
                clear_slot(target_slot, &mut sim, &mut steps);
            }
        }
    }

    // Step 2a: Crafting grids (`Inventory` 2x2 & `CraftingTable` 3x3) — balanced multi-slot fill!
    if station.is_crafting_grid() {
        let batches_to_add = if max {
            count_max_crafting_batches(&sim, player_range.clone(), &targets)
        } else {
            count_max_crafting_batches(&sim, player_range.clone(), &targets).min(1)
        };
        if batches_to_add == 0 {
            // Check if every target slot already has a valid matching item in place!
            let already_ready = targets.iter().all(|&(dst, cand)| slot_matches_any(&sim[dst], cand));
            if already_ready {
                return Ok(steps);
            }
            return Err(TransferError::MissingIngredient);
        }
        for &(target_slot, candidates) in &targets {
            let moved = move_items_into_slot(
                &mut sim,
                player_range.clone(),
                target_slot,
                candidates,
                batches_to_add,
                &mut steps,
            );
            if moved == 0 && !slot_matches_any(&sim[target_slot], candidates) {
                return Err(TransferError::MissingIngredient);
            }
        }
        return Ok(steps);
    }

    // Step 2b: Non-crafting workstations (Furnace, Stonecutter, Smithing, Brewing Stand).
    let mut moved_any = false;
    let is_brewing_bottle = |slot: usize| station == StationMenu::BrewingStand && slot < 3;

    for &(target_slot, candidates) in &targets {
        let already_matches = slot_matches_any(&sim[target_slot], candidates);
        if is_brewing_bottle(target_slot) && already_matches {
            moved_any = true;
            continue;
        }
        if already_matches && sim[target_slot].as_ref().is_some_and(|s| s.count >= 64) {
            moved_any = true;
            continue;
        }
        let want = if max && !is_brewing_bottle(target_slot) {
            64u32.saturating_sub(sim[target_slot].as_ref().map_or(0, |s| s.count))
        } else {
            1
        };
        let moved = move_items_into_slot(&mut sim, player_range.clone(), target_slot, candidates, want, &mut steps);
        if moved > 0 {
            moved_any = true;
        } else if is_brewing_bottle(target_slot) && target_slot > 0 {
            continue;
        } else if already_matches {
            moved_any = true;
        } else {
            return Err(TransferError::MissingIngredient);
        }
    }

    if !moved_any {
        return Err(TransferError::MissingIngredient);
    }

    // Step 3: For Stonecutter, also click the exact recipe button to pre-select the output!
    if station == StationMenu::Stonecutter {
        if let Some(btn) = stonecutter_button {
            steps.push(TransferStep::ClickButton(btn));
        }
    }

    Ok(steps)
}
