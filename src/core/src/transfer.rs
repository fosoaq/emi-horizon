//! Non-crafting `+` recipe transfer planner for vanilla workstation menus.
//!
//! Ported from EMI's `CookingRecipeHandler`, `StonecuttingRecipeHandler`, and `StandardRecipeHandler`
//! (https://github.com/emilyploszaj/emi, MIT):
//! - Supports Furnace, Blast Furnace, Smoker, Stonecutter, Smithing Table, and Brewing Stand menus.
//! - Generates exact, cursor-safe `TransferStep` sequences (`MenuClick` + `ClickButton`) that
//!   clear mismatched input slots first, then move ingredients from player inventory slots into
//!   the workstation inputs (1 craft per normal click; full stack on Shift+click).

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

    /// Whether this station uses Horizon's built-in `transfer_recipe_id` (crafting grids) rather
    /// than client `MenuClick` transfer planning.
    pub fn is_crafting_grid(&self) -> bool {
        matches!(self, Self::Inventory | Self::CraftingTable)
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

/// Build the target `(menu_slot_index, ingredient_candidates)` list for a non-crafting station recipe.
fn station_targets<'a>(
    station: StationMenu,
    recipe: &'a RecipeEntry,
    max: bool,
) -> Option<Vec<(usize, &'a [ItemEntry])>> {
    match (station, &recipe.kind) {
        (
            StationMenu::Furnace | StationMenu::BlastFurnace | StationMenu::Smoker,
            RecipeKind::Cooking { input, .. },
        ) if station.supports_category(&recipe.category) && !input.is_empty() => {
            Some(vec![(0, input.as_slice())])
        }
        (StationMenu::Stonecutter, RecipeKind::Stonecutting { input, .. })
            if !input.is_empty() =>
        {
            Some(vec![(0, input.as_slice())])
        }
        (
            StationMenu::Smithing,
            RecipeKind::Smithing { template, base, addition, .. },
        ) => {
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

/// Plan the exact cursor-safe `TransferStep` sequence to load `recipe` into `station`.
///
/// - `slots` is the complete live menu slot list (`0..menu.slot_count()`).
/// - `cursor_empty` must be `true` (we refuse to overwrite an item the player is holding).
/// - `max`: `false` moves 1 item per input slot; `true` (`Shift+click`) moves a full matching stack
///   (and up to 3 bottles into a Brewing Stand).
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

    // Step 1: Clear any target input slot that holds a mismatched item via QuickMove.
    for &(target_slot, candidates) in &targets {
        if sim[target_slot].is_some() && !slot_matches_any(&sim[target_slot], candidates) {
            steps.push(TransferStep::QuickMove(target_slot));
            // Simulate moving it into the first empty player slot (best-effort for subsequent lookup).
            let moved = sim[target_slot].take();
            if let Some(m) = moved {
                if let Some(empty_dst) = player_range.clone().find(|&p| sim[p].is_none()) {
                    sim[empty_dst] = Some(m);
                }
            }
        }
    }

    let mut moved_any = false;
    let is_brewing_bottle = |slot: usize| station == StationMenu::BrewingStand && slot < 3;

    // Step 2: Fill each target input slot from matching player inventory slots.
    for &(target_slot, candidates) in &targets {
        let already_matches = slot_matches_any(&sim[target_slot], candidates);
        // Brewing bottle slots hold at most 1 item; skip if already filled with a matching bottle.
        if is_brewing_bottle(target_slot) && already_matches {
            moved_any = true;
            continue;
        }
        // In non-max mode, if the target already has a matching item and we're only loading 1 set,
        // still allow adding 1 more (matching EMI's repeated `+` clicks), or skip if full (64).
        if already_matches && sim[target_slot].as_ref().is_some_and(|s| s.count >= 64) {
            moved_any = true;
            continue;
        }

        // Prefer a player slot matching what's already in `target_slot` so they stack cleanly.
        let src_slot = player_range
            .clone()
            .find(|&p| {
                slot_matches_any(&sim[p], candidates)
                    && sim[target_slot]
                        .as_ref()
                        .is_none_or(|t| sim[p].as_ref().is_some_and(|s| can_stack_together(t, s)))
            });

        let Some(src) = src_slot else {
            // For Shift-click on Brewing Stand, bottles 2 & 3 are optional if at least 1 bottle exists.
            if is_brewing_bottle(target_slot) && target_slot > 0 {
                continue;
            }
            if already_matches {
                moved_any = true;
                continue;
            }
            return Err(TransferError::MissingIngredient);
        };

        let src_item = sim[src].clone().unwrap();
        let src_count = src_item.count;
        let move_whole = max && !is_brewing_bottle(target_slot);

        if move_whole {
            let target_count = sim[target_slot].as_ref().map_or(0, |s| s.count);
            let space = 64u32.saturating_sub(target_count);
            if space == 0 {
                moved_any = true;
                continue;
            }
            steps.push(TransferStep::PickupLeft(src));
            steps.push(TransferStep::PickupLeft(target_slot));
            if src_count > space {
                // Excess remains on cursor; return it back to `src`.
                steps.push(TransferStep::PickupLeft(src));
                let mut rem = src_item.clone();
                rem.count = src_count - space;
                sim[src] = Some(rem);
                let mut dst = src_item;
                dst.count = 64;
                sim[target_slot] = Some(dst);
            } else {
                sim[src] = None;
                let mut dst = src_item;
                dst.count = target_count + src_count;
                sim[target_slot] = Some(dst);
            }
            moved_any = true;
        } else if src_count <= 1 {
            // Single item in `src`: left-click pickup + left-click place leaves cursor empty!
            steps.push(TransferStep::PickupLeft(src));
            steps.push(TransferStep::PickupLeft(target_slot));
            sim[src] = None;
            let mut dst = src_item;
            dst.count = sim[target_slot].as_ref().map_or(1, |s| s.count + 1);
            sim[target_slot] = Some(dst);
            moved_any = true;
        } else {
            // Stack > 1: left-click pickup, right-click drops 1 into target, left-click returns rest.
            steps.push(TransferStep::PickupLeft(src));
            steps.push(TransferStep::PickupRight(target_slot));
            steps.push(TransferStep::PickupLeft(src));
            let mut rem = src_item.clone();
            rem.count = src_count - 1;
            sim[src] = Some(rem);
            let mut dst = src_item;
            dst.count = sim[target_slot].as_ref().map_or(1, |s| s.count + 1);
            sim[target_slot] = Some(dst);
            moved_any = true;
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
