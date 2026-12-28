//! Comprehensive parity test harness verifying `emi-core` against original EMI
//! (https://github.com/emilyploszaj/emi, branch 1.21, MIT).

use std::collections::{BTreeMap, HashMap};

use emi_core::bom::{can_craft_recipe, compute_bom, missing_slots};
use emi_core::history::History;
use emi_core::layout::{
    HitTarget, MIN_WIDTH, RecipeScreenState, TAB_PAGE_SIZE, TAB_SELECTED_LIFT, compute_layout,
    compute_layout_with_station, hit_test,
};
use emi_core::model::{
    ItemEntry, RecipeCategory, RecipeEntry, RecipeKind, StackKey, format_give_command, format_mod_name,
};
use emi_core::recipes::{
    RecipeIndex, extract_tag_names, is_vanilla_type, normalize_shaped_grid, normalize_shapeless_grid,
};
use emi_core::search::{SearchItem, SearchQuery};

fn planks_slot() -> Vec<ItemEntry> {
    vec![
        ItemEntry::plain("minecraft:oak_planks"),
        ItemEntry::plain("minecraft:spruce_planks"),
        ItemEntry::plain("minecraft:birch_planks"),
    ]
}

fn build_vanilla_fixture() -> RecipeIndex {
    let mut recipes = Vec::new();

    // 1. Oak Log -> 4 Oak Planks (shapeless)
    recipes.push(RecipeEntry {
        id: "minecraft:oak_planks".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: normalize_shapeless_grid(vec![vec![ItemEntry::plain("minecraft:oak_log")]]),
            output: ItemEntry::with_count("minecraft:oak_planks", 4),
            shapeless: true,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    });

    // 2. 2 Planks -> 4 Sticks (1x2 shaped)
    recipes.push(RecipeEntry {
        id: "minecraft:stick".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: normalize_shaped_grid(1, 2, vec![planks_slot(), planks_slot()]),
            output: ItemEntry::with_count("minecraft:stick", 4),
            shapeless: false,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    });

    // 3. 4 Planks -> Crafting Table (2x2 shaped)
    recipes.push(RecipeEntry {
        id: "minecraft:crafting_table".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: normalize_shaped_grid(2, 2, vec![planks_slot(), planks_slot(), planks_slot(), planks_slot()]),
            output: ItemEntry::plain("minecraft:crafting_table"),
            shapeless: false,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    });

    // 4. 8 Planks -> Chest (3x3 shaped with empty center)
    recipes.push(RecipeEntry {
        id: "minecraft:chest".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: normalize_shaped_grid(
                3,
                3,
                vec![
                    planks_slot(),
                    planks_slot(),
                    planks_slot(),
                    planks_slot(),
                    vec![],
                    planks_slot(),
                    planks_slot(),
                    planks_slot(),
                    planks_slot(),
                ],
            ),
            output: ItemEntry::plain("minecraft:chest"),
            shapeless: false,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    });

    // 5. 3 Planks + 2 Sticks -> Wooden Pickaxe (3x3 shaped)
    recipes.push(RecipeEntry {
        id: "minecraft:wooden_pickaxe".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: normalize_shaped_grid(
                3,
                3,
                vec![
                    planks_slot(),
                    planks_slot(),
                    planks_slot(),
                    vec![],
                    vec![ItemEntry::plain("minecraft:stick")],
                    vec![],
                    vec![],
                    vec![ItemEntry::plain("minecraft:stick")],
                    vec![],
                ],
            ),
            output: ItemEntry::plain("minecraft:wooden_pickaxe"),
            shapeless: false,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    });

    // 6. Oak Door (direct oak_planks, NOT tag — tests smallest_presence sorting in Uses)
    recipes.push(RecipeEntry {
        id: "minecraft:oak_door".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: normalize_shaped_grid(
                2,
                3,
                vec![
                    vec![ItemEntry::plain("minecraft:oak_planks")],
                    vec![ItemEntry::plain("minecraft:oak_planks")],
                    vec![ItemEntry::plain("minecraft:oak_planks")],
                    vec![ItemEntry::plain("minecraft:oak_planks")],
                    vec![ItemEntry::plain("minecraft:oak_planks")],
                    vec![ItemEntry::plain("minecraft:oak_planks")],
                ],
            ),
            output: ItemEntry::with_count("minecraft:oak_door", 3),
            shapeless: false,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    });

    // 7. Iron Ingot recipes across MULTIPLE categories (added out-of-order deliberately!)
    recipes.push(RecipeEntry {
        id: "minecraft:iron_ingot_from_blasting_raw_iron".into(),
        category: RecipeCategory::Blasting,
        kind: RecipeKind::Cooking {
            input: vec![ItemEntry::plain("minecraft:raw_iron")],
            output: ItemEntry::plain("minecraft:iron_ingot"),
            ticks: Some(100),
            experience: Some(0.7),
            infini_burn: false,
        },
        transferable: false,
        supports_tree: false,
    });
    recipes.push(RecipeEntry {
        id: "minecraft:iron_ingot_from_smelting_raw_iron".into(),
        category: RecipeCategory::Smelting,
        kind: RecipeKind::Cooking {
            input: vec![ItemEntry::plain("minecraft:raw_iron")],
            output: ItemEntry::plain("minecraft:iron_ingot"),
            ticks: Some(200),
            experience: Some(0.7),
            infini_burn: false,
        },
        transferable: false,
        supports_tree: false,
    });
    recipes.push(RecipeEntry {
        id: "minecraft:iron_ingot_from_iron_block".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: normalize_shapeless_grid(vec![vec![ItemEntry::plain("minecraft:iron_block")]]),
            output: ItemEntry::with_count("minecraft:iron_ingot", 9),
            shapeless: true,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    });
    recipes.push(RecipeEntry {
        id: "minecraft:iron_block".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: normalize_shaped_grid(3, 3, vec![vec![ItemEntry::plain("minecraft:iron_ingot")]; 9]),
            output: ItemEntry::plain("minecraft:iron_block"),
            shapeless: false,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    });

    // 8. Cooked Beef across Campfire, Smoking, Smelting (added out of order!)
    recipes.push(RecipeEntry {
        id: "minecraft:cooked_beef_from_campfire_cooking".into(),
        category: RecipeCategory::CampfireCooking,
        kind: RecipeKind::Cooking {
            input: vec![ItemEntry::plain("minecraft:beef")],
            output: ItemEntry::plain("minecraft:cooked_beef"),
            ticks: Some(600),
            experience: Some(0.35),
            infini_burn: true,
        },
        transferable: false,
        supports_tree: false,
    });
    recipes.push(RecipeEntry {
        id: "minecraft:cooked_beef_from_smoking".into(),
        category: RecipeCategory::Smoking,
        kind: RecipeKind::Cooking {
            input: vec![ItemEntry::plain("minecraft:beef")],
            output: ItemEntry::plain("minecraft:cooked_beef"),
            ticks: Some(100),
            experience: Some(0.35),
            infini_burn: false,
        },
        transferable: false,
        supports_tree: false,
    });
    recipes.push(RecipeEntry {
        id: "minecraft:cooked_beef".into(),
        category: RecipeCategory::Smelting,
        kind: RecipeKind::Cooking {
            input: vec![ItemEntry::plain("minecraft:beef")],
            output: ItemEntry::plain("minecraft:cooked_beef"),
            ticks: Some(200),
            experience: Some(0.35),
            infini_burn: false,
        },
        transferable: false,
        supports_tree: false,
    });

    // 9. Brewing recipes with distinct potion components
    let water =
        ItemEntry::with_components("minecraft:potion", 1, "[minecraft:potion_contents={potion:\"minecraft:water\"}]");
    let awkward =
        ItemEntry::with_components("minecraft:potion", 1, "[minecraft:potion_contents={potion:\"minecraft:awkward\"}]");
    let swiftness = ItemEntry::with_components(
        "minecraft:potion",
        1,
        "[minecraft:potion_contents={potion:\"minecraft:swiftness\"}]",
    );
    let healing =
        ItemEntry::with_components("minecraft:potion", 1, "[minecraft:potion_contents={potion:\"minecraft:healing\"}]");
    recipes.push(RecipeEntry {
        id: "minecraft:brewing/awkward".into(),
        category: RecipeCategory::Brewing,
        kind: RecipeKind::Brewing {
            bottle: vec![water.clone()],
            reagent: vec![ItemEntry::plain("minecraft:nether_wart")],
            output: awkward.clone(),
        },
        transferable: false,
        supports_tree: false,
    });
    recipes.push(RecipeEntry {
        id: "minecraft:brewing/swiftness".into(),
        category: RecipeCategory::Brewing,
        kind: RecipeKind::Brewing {
            bottle: vec![awkward.clone()],
            reagent: vec![ItemEntry::plain("minecraft:sugar")],
            output: swiftness,
        },
        transferable: false,
        supports_tree: false,
    });
    recipes.push(RecipeEntry {
        id: "minecraft:brewing/healing".into(),
        category: RecipeCategory::Brewing,
        kind: RecipeKind::Brewing {
            bottle: vec![awkward],
            reagent: vec![ItemEntry::plain("minecraft:glistering_melon_slice")],
            output: healing,
        },
        transferable: false,
        supports_tree: false,
    });

    let mut tags = BTreeMap::new();
    tags.insert(
        "minecraft:planks".into(),
        vec!["minecraft:oak_planks".into(), "minecraft:spruce_planks".into(), "minecraft:birch_planks".into()],
    );
    tags.insert("minecraft:logs".into(), vec!["minecraft:oak_log".into(), "minecraft:spruce_log".into()]);

    RecipeIndex::new(recipes, tags)
}

// =========================================================================
// PARITY CLAIM 1: Actual recipes shown first (NEVER raw materials at tab 0)
// Ref: dev.emi.emi.api.EmiApi.displayRecipes + VanillaPlugin category order
// =========================================================================

#[test]
fn bug1_recipes_for_pickaxe_shows_crafting_recipe_not_raw_materials() {
    let index = build_vanilla_fixture();
    let tabs = index.recipes_for(&ItemEntry::plain("minecraft:wooden_pickaxe"));

    assert_eq!(tabs.len(), 1, "wooden_pickaxe should have exactly 1 recipe tab (Crafting), no raw-materials tab");
    assert_eq!(tabs[0].category, RecipeCategory::Crafting);
    assert_eq!(tabs[0].recipes.len(), 1);

    let RecipeKind::Crafting { slots, output, shapeless, .. } = &tabs[0].recipes[0].kind else {
        panic!("expected Crafting recipe");
    };
    assert!(!shapeless);
    assert_eq!(output.id, "minecraft:wooden_pickaxe");
    // Top row: 3 planks; center + bottom-center: 2 sticks — NOT oak_log!
    assert_eq!(slots[0][0].id, "minecraft:oak_planks");
    assert_eq!(slots[1][0].id, "minecraft:oak_planks");
    assert_eq!(slots[2][0].id, "minecraft:oak_planks");
    assert!(slots[3].is_empty());
    assert_eq!(slots[4][0].id, "minecraft:stick");
    assert!(slots[5].is_empty());
    assert!(slots[6].is_empty());
    assert_eq!(slots[7][0].id, "minecraft:stick");
    assert!(slots[8].is_empty());
}

#[test]
fn category_order_matches_emi_vanilla_plugin_not_alphabetical() {
    let index = build_vanilla_fixture();

    // Iron Ingot: Crafting -> Smelting -> Blasting (NOT alphabetical Blasting first!)
    let iron_tabs = index.recipes_for(&ItemEntry::plain("minecraft:iron_ingot"));
    let iron_cats: Vec<_> = iron_tabs.iter().map(|t| t.category.clone()).collect();
    assert_eq!(iron_cats, vec![RecipeCategory::Crafting, RecipeCategory::Smelting, RecipeCategory::Blasting]);

    // Cooked Beef: Smelting -> Smoking -> CampfireCooking (NOT Campfire first!)
    let beef_tabs = index.recipes_for(&ItemEntry::plain("minecraft:cooked_beef"));
    let beef_cats: Vec<_> = beef_tabs.iter().map(|t| t.category.clone()).collect();
    assert_eq!(beef_cats, vec![RecipeCategory::Smelting, RecipeCategory::Smoking, RecipeCategory::CampfireCooking]);
}

#[test]
fn potion_lookup_matches_components_strictly() {
    let index = build_vanilla_fixture();
    let swiftness = ItemEntry::with_components(
        "minecraft:potion",
        1,
        "[minecraft:potion_contents={potion:\"minecraft:swiftness\"}]",
    );
    let tabs = index.recipes_for(&swiftness);
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0].category, RecipeCategory::Brewing);
    assert_eq!(tabs[0].recipes.len(), 1);
    assert_eq!(tabs[0].recipes[0].id, "minecraft:brewing/swiftness");
}

// =========================================================================
// PARITY CLAIM 2: Shaped & Shapeless Grid Normalization
// Ref: EmiShapedRecipe.padIngredients + EmiCraftingRecipe.addWidgets
// =========================================================================

#[test]
fn shaped_1x2_recipe_is_horizontally_centered_in_3x3_grid() {
    // Stick: 1x2 -> centered into column 1 (indices 1 and 4), matching EmiCraftingRecipe.addWidgets
    let grid = normalize_shaped_grid(1, 2, vec![planks_slot(), planks_slot()]);
    assert!(grid[0].is_empty());
    assert!(!grid[1].is_empty(), "row 0 col 1 should hold top plank");
    assert!(grid[2].is_empty());
    assert!(grid[3].is_empty());
    assert!(!grid[4].is_empty(), "row 1 col 1 should hold bottom plank");
    assert!(grid[5].is_empty());
    assert!(grid[6].is_empty() && grid[7].is_empty() && grid[8].is_empty());
}

#[test]
fn shaped_3x1_recipe_is_vertically_centered_in_3x3_grid() {
    // Slab / Bread: 3x1 -> centered into row 1 (indices 3, 4, 5)
    let wheat = vec![ItemEntry::plain("minecraft:wheat")];
    let grid = normalize_shaped_grid(3, 1, vec![wheat.clone(), wheat.clone(), wheat]);
    assert!(grid[0].is_empty() && grid[1].is_empty() && grid[2].is_empty());
    assert_eq!(grid[3][0].id, "minecraft:wheat");
    assert_eq!(grid[4][0].id, "minecraft:wheat");
    assert_eq!(grid[5][0].id, "minecraft:wheat");
    assert!(grid[6].is_empty() && grid[7].is_empty() && grid[8].is_empty());
}

#[test]
fn shaped_1x1_recipe_is_centered_at_slot_4() {
    let grid = normalize_shaped_grid(1, 1, vec![vec![ItemEntry::plain("minecraft:oak_log")]]);
    for i in 0..9 {
        if i == 4 {
            assert_eq!(grid[i][0].id, "minecraft:oak_log");
        } else {
            assert!(grid[i].is_empty());
        }
    }
}

#[test]
fn bare_and_namespaced_json_types_both_match() {
    assert!(is_vanilla_type("minecraft:crafting_shaped", "crafting_shaped"));
    assert!(is_vanilla_type("crafting_shaped", "crafting_shaped"));
    assert!(!is_vanilla_type("minecraft:crafting_shapeless", "crafting_shaped"));
    assert!(is_vanilla_type("brewing", "brewing"));
    assert!(is_vanilla_type("minecraft:brewing", "brewing"));
}

// =========================================================================
// PARITY CLAIM 3: Centered Near-Top Recipe Screen Layout (NOT right panel!)
// Ref: dev.emi.emi.screen.RecipeScreen + RecipeTab
// =========================================================================

#[test]
fn bug2_recipe_screen_opens_centered_near_top_never_in_right_panel() {
    let index = build_vanilla_fixture();
    let tabs = index.recipes_for(&ItemEntry::plain("minecraft:iron_ingot"));
    let state = RecipeScreenState::recipes(tabs).unwrap();

    // Test across multiple realistic Minecraft GUI resolutions (scale 4, scale 3, scale 2)
    for &(sw, sh, rp_left) in &[
        (480.0_f32, 270.0_f32, 340.0_f32),
        (640.0_f32, 360.0_f32, 460.0_f32),
        (854.0_f32, 480.0_f32, 620.0_f32),
        (960.0_f32, 540.0_f32, 700.0_f32),
    ] {
        let layout = compute_layout(&state, sw, sh, Some(rp_left), None);
        let [x, y, w, h] = layout.panel;

        assert!(w >= MIN_WIDTH, "panel width {w} must be >= {MIN_WIDTH}");
        assert!(h >= 120.0 && h <= 256.0, "panel height {h} out of EMI bounds");

        // MUST be horizontally centered (within 1px of screen center) when room allows!
        let center_x = x + w / 2.0;
        assert!(
            (center_x - sw / 2.0).abs() <= 1.0,
            "at {sw}x{sh}: panel center {center_x} not centered at {}",
            sw / 2.0
        );

        // MUST NEVER overlap the right-side item panel!
        assert!(x + w <= rp_left - 4.0, "at {sw}x{sh}: panel right edge {} overlaps right sidebar at {rp_left}", x + w);

        // MUST be vertically centered (`RecipeScreen.java:98`: `(height - backgroundHeight) / 2 + 1`)
        // with top tabs completely visible on screen!
        assert!(y >= 28.0, "y={y} must leave headroom for top tabs");
        let expected_y = (((sh - h) / 2.0).floor() + 1.0).max(28.0);
        assert!(
            (y - expected_y).abs() <= 1.0,
            "y={y} must match RecipeScreen vertical center {expected_y} on {sw}x{sh}"
        );
        assert_eq!(layout.tabs.len(), 3);

        let selected = &layout.tabs[0];
        let unselected = &layout.tabs[1];
        assert!(selected.selected);
        assert!(!unselected.selected);
        assert!(selected.rect[1] >= 2.0, "selected tab clipped off top: {:?}", selected.rect);
        assert!(
            (unselected.rect[1] - selected.rect[1] - TAB_SELECTED_LIFT).abs() < 0.01,
            "selected tab must be lifted by {TAB_SELECTED_LIFT}px like RecipeScreen.java"
        );

        // Bottom workstation strip present (Crafting Table for Crafting tab)
        assert_eq!(layout.workstations.len(), 1);
        assert_eq!(layout.workstations[0].item_id, "minecraft:crafting_table");
    }
}

#[test]
fn tab_pagination_and_hit_testing_match_emi() {
    let index = build_vanilla_fixture();
    // Build 8 tabs (> TAB_PAGE_SIZE = 6) to verify tab arrows appear and wrap
    let mut tabs = index.recipes_for(&ItemEntry::plain("minecraft:iron_ingot"));
    for i in 0..5 {
        tabs.push(emi_core::model::CategoryTab {
            category: RecipeCategory::Modded {
                kind: format!("mod{i}:machine"),
                icon: "minecraft:stone".into(),
                name: format!("Machine {i}"),
            },
            recipes: tabs[0].recipes.clone(),
        });
    }
    let mut state = RecipeScreenState::recipes(tabs).unwrap();
    let layout = compute_layout_with_station(
        &state,
        640.0,
        360.0,
        Some(460.0),
        None,
        Some(emi_core::transfer::StationMenu::CraftingTable),
    );
    assert_eq!(layout.tabs.len(), TAB_PAGE_SIZE);
    assert!(layout.tab_prev.is_some());
    assert!(layout.tab_next.is_some());

    // Hit-test tab prev/next, tab 2, category header, fill button, tree button, workstation, outside
    let tp = layout.tab_prev.unwrap();
    assert_eq!(hit_test(&layout, tp[0] + 2.0, tp[1] + 2.0), HitTarget::TabPrev);

    let tab2 = &layout.tabs[2];
    assert_eq!(hit_test(&layout, tab2.rect[0] + 4.0, tab2.rect[1] + 4.0), HitTarget::Tab(2));

    assert_eq!(
        hit_test(&layout, layout.category_bar[0] + 10.0, layout.category_bar[1] + 4.0),
        HitTarget::CategoryHeader
    );

    let fill = layout.recipes[0].fill_button.unwrap();
    assert!(matches!(hit_test(&layout, fill[0] + 2.0, fill[1] + 2.0), HitTarget::FillButton { recipe_index: 0, .. }));

    let tree = layout.recipes[0].tree_button.unwrap();
    assert_eq!(hit_test(&layout, tree[0] + 2.0, tree[1] + 2.0), HitTarget::TreeButton { recipe_index: 0 });

    let ws = &layout.workstations[0];
    assert_eq!(
        hit_test(&layout, ws.rect[0] + 4.0, ws.rect[1] + 4.0),
        HitTarget::Workstation("minecraft:crafting_table".into())
    );

    assert_eq!(hit_test(&layout, 5.0, 5.0), HitTarget::Outside);

    // Tab wrapping (RecipeScreen.wrap)
    state.set_tab(-1);
    assert_eq!(state.active_tab().unwrap().category.id(), "mod4:machine");
}

// =========================================================================
// PARITY CLAIM 4: BoM / Recipe Tree Leftover-Aware Cost Calculation
// Ref: dev.emi.emi.bom.TreeCost
// =========================================================================

#[test]
fn bom_aggregates_inputs_and_reuses_leftovers_accurately() {
    let index = build_vanilla_fixture();
    let empty_inv = HashMap::new();

    // Crafting Table (4 planks): MUST cost 1 Oak Log (NOT 4 Oak Logs!)
    let ct = index.get_by_id("minecraft:crafting_table").unwrap();
    let ct_bom = compute_bom(&index, ct, 1, &empty_inv).unwrap();
    assert_eq!(ct_bom.raw_costs, vec![(ItemEntry::with_count("minecraft:oak_log", 1), 1)]);
    assert!(ct_bom.leftovers.is_empty());

    // Chest (8 planks): MUST cost 2 Oak Logs (NOT 8 Oak Logs!)
    let chest = index.get_by_id("minecraft:chest").unwrap();
    let chest_bom = compute_bom(&index, chest, 1, &empty_inv).unwrap();
    assert_eq!(chest_bom.raw_costs, vec![(ItemEntry::with_count("minecraft:oak_log", 2), 2)]);
    assert!(chest_bom.leftovers.is_empty());

    // Wooden Pickaxe (3 planks + 2 sticks):
    // 1 log -> 4 planks (uses 3, 1 leftover)
    // 2 sticks -> needs 2 planks -> reuses 1 leftover + 1 more log -> 4 planks (uses 1, 3 leftover) + 2 leftover sticks!
    // Total: 2 Oak Logs (NOT 7 Oak Logs!)
    let pick = index.get_by_id("minecraft:wooden_pickaxe").unwrap();
    let pick_bom = compute_bom(&index, pick, 1, &empty_inv).unwrap();
    assert_eq!(pick_bom.raw_costs, vec![(ItemEntry::with_count("minecraft:oak_log", 2), 2)]);
    let leftover_map: HashMap<String, u32> = pick_bom.leftovers.iter().map(|(e, c)| (e.id.clone(), *c)).collect();
    assert_eq!(leftover_map.get("minecraft:oak_planks"), Some(&3));
    assert_eq!(leftover_map.get("minecraft:stick"), Some(&2));

    // 2x Wooden Pickaxes: 6 planks + 4 sticks (= 2 planks) = 8 planks = EXACTLY 2 Oak Logs, 0 leftovers!
    let pick2_bom = compute_bom(&index, pick, 2, &empty_inv).unwrap();
    assert_eq!(pick2_bom.raw_costs, vec![(ItemEntry::with_count("minecraft:oak_log", 2), 2)]);
    assert!(pick2_bom.leftovers.is_empty());
}

#[test]
fn bom_counts_inventory_and_handles_storage_cycles() {
    let index = build_vanilla_fixture();
    let pick = index.get_by_id("minecraft:wooden_pickaxe").unwrap();

    // Carrying 3 oak planks + 2 sticks -> 0 missing!
    let mut inv = HashMap::new();
    inv.insert(StackKey::plain("minecraft:oak_planks"), 3);
    inv.insert(StackKey::plain("minecraft:stick"), 2);
    let bom = compute_bom(&index, pick, 1, &inv).unwrap();
    assert!(bom.missing_costs.is_empty(), "player has everything");

    // Carrying only 2 oak planks + 2 sticks -> missing 1 plank -> 1 oak log
    inv.insert(StackKey::plain("minecraft:oak_planks"), 2);
    let bom2 = compute_bom(&index, pick, 1, &inv).unwrap();
    assert_eq!(bom2.missing_costs, vec![(ItemEntry::with_count("minecraft:oak_log", 1), 1)]);

    // Storage cycle (iron_block <-> iron_ingot) stops cleanly at iron_ingot
    let block = index.get_by_id("minecraft:iron_block").unwrap();
    let block_bom = compute_bom(&index, block, 1, &HashMap::new()).unwrap();
    assert_eq!(block_bom.raw_costs, vec![(ItemEntry::with_count("minecraft:iron_ingot", 9), 9)]);
}

#[test]
fn missing_slots_tracks_per_slot_inventory_consumption() {
    let index = build_vanilla_fixture();
    let pick = index.get_by_id("minecraft:wooden_pickaxe").unwrap();

    let mut inv = HashMap::new();
    inv.insert(StackKey::plain("minecraft:oak_planks"), 2);
    inv.insert(StackKey::plain("minecraft:stick"), 2);

    // 5 non-empty input slots: [plank, plank, plank, stick, stick]
    // With 2 planks + 2 sticks: slot 0 ok, slot 1 ok, slot 2 MISSING, slot 3 ok, slot 4 ok
    assert_eq!(missing_slots(pick, &inv), vec![false, false, true, false, false]);
    assert!(!can_craft_recipe(pick, &inv));

    inv.insert(StackKey::plain("minecraft:oak_planks"), 3);
    assert_eq!(missing_slots(pick, &inv), vec![false, false, false, false, false]);
    assert!(can_craft_recipe(pick, &inv));
}

// =========================================================================
// PARITY CLAIM 5: Uses Lookup, Smallest Presence Sorting, & Workstation Uses
// Ref: dev.emi.emi.api.EmiApi.displayUses + pruneUses
// =========================================================================

#[test]
fn uses_sorts_direct_recipes_before_tag_recipes_and_includes_workstations() {
    let index = build_vanilla_fixture();

    // Uses of oak_planks: oak_door (presence=1) MUST come BEFORE tag recipes (presence=3)!
    let uses = index.uses_for(&ItemEntry::plain("minecraft:oak_planks"));
    assert_eq!(uses[0].category, RecipeCategory::Crafting);
    assert_eq!(
        uses[0].recipes[0].id, "minecraft:oak_door",
        "direct oak_planks recipe must sort before #minecraft:planks tag recipes"
    );
    // Tags tab appears LAST
    assert_eq!(uses.last().unwrap().category, RecipeCategory::Tag);

    // Uses of Furnace workstation includes Smelting recipes (EmiApi.displayUses line 168)
    let furnace_uses = index.uses_for(&ItemEntry::plain("minecraft:furnace"));
    assert!(
        furnace_uses.iter().any(|t| t.category == RecipeCategory::Smelting && t.recipes.len() == 2),
        "right-clicking furnace must show smelting recipes"
    );
}

// =========================================================================
// PARITY CLAIM 6: Navigation History (Back / Forward / Close)
// Ref: dev.emi.emi.runtime.EmiHistory
// =========================================================================

#[test]
fn history_back_forward_and_close_match_emi_history() {
    let mut h: History<&str> = History::default();
    assert!(!h.is_open());

    h.open("pickaxe");
    h.open("stick");
    h.open("planks");
    assert_eq!(h.current(), Some(&"planks"));
    assert_eq!(h.back_len(), 2);

    assert!(h.back());
    assert_eq!(h.current(), Some(&"stick"));
    assert!(h.can_go_forward());

    assert!(h.forward());
    assert_eq!(h.current(), Some(&"planks"));

    assert!(h.back()); // -> stick
    h.open("log"); // clears forward stack
    assert!(!h.can_go_forward());
    assert_eq!(h.current(), Some(&"log"));

    assert!(h.back()); // -> stick
    assert!(h.back()); // -> pickaxe
    assert!(!h.back()); // closes screen
    assert!(!h.is_open());

    // Escape closes immediately from deep history
    h.open("a");
    h.open("b");
    h.close();
    assert!(!h.is_open());
    assert!(!h.can_go_back());
}

// =========================================================================
// PARITY CLAIM 7: Search Engine (@mod, #tag, -negation, | OR, "quoted", *)
// Ref: dev.emi.emi.search.EmiSearch
// =========================================================================

#[test]
fn search_supports_mod_tag_negation_or_quotes_and_favorites() {
    let oak_planks =
        SearchItem::new(StackKey::plain("minecraft:oak_planks"), "Oak Planks", &["minecraft:planks".into()]);
    let wooden_pick =
        SearchItem::new(StackKey::plain("minecraft:wooden_pickaxe"), "Wooden Pickaxe", &["minecraft:pickaxes".into()]);
    let diamond_pick = SearchItem::new(
        StackKey::plain("minecraft:diamond_pickaxe"),
        "Diamond Pickaxe",
        &["minecraft:pickaxes".into()],
    );
    let modded_gear = SearchItem::new(StackKey::plain("create_deco:brass_cog"), "Brass Cog", &["create:cogs".into()]);

    // Negation
    let q = SearchQuery::parse("pickaxe -wooden");
    assert!(!q.matches(&wooden_pick, false));
    assert!(q.matches(&diamond_pick, false));

    // Tag filter
    let q = SearchQuery::parse("#planks");
    assert!(q.matches(&oak_planks, false));
    assert!(!q.matches(&diamond_pick, false));

    // Mod filter (namespace and formatted name)
    let q = SearchQuery::parse("@create_deco");
    assert!(q.matches(&modded_gear, false));
    assert!(!q.matches(&oak_planks, false));

    let q_mod_name = SearchQuery::parse("@\"create deco\"");
    assert!(q_mod_name.matches(&modded_gear, false));

    // OR query
    let q = SearchQuery::parse("oak | brass");
    assert!(q.matches(&oak_planks, false));
    assert!(q.matches(&modded_gear, false));
    assert!(!q.matches(&diamond_pick, false));

    // Favorites filter
    let q = SearchQuery::parse("*pickaxe");
    assert!(q.matches(&diamond_pick, true));
    assert!(!q.matches(&diamond_pick, false));
}

// =========================================================================
// PARITY CLAIM 8: Component-Aware Favorites, Mod Names, Tags, and /give
// =========================================================================

#[test]
fn favorites_and_give_preserve_components() {
    let swift = StackKey::new("minecraft:potion", "[minecraft:potion_contents={potion:\"minecraft:swiftness\"}]");
    let heal = StackKey::new("minecraft:potion", "[minecraft:potion_contents={potion:\"minecraft:healing\"}]");
    assert_ne!(swift, heal);

    let line = swift.to_line();
    assert_eq!(StackKey::from_line(&line), Some(swift.clone()));
    assert_eq!(StackKey::from_line("minecraft:diamond"), Some(StackKey::plain("minecraft:diamond")));

    let give = format_give_command(&ItemEntry::with_components("minecraft:potion", 1, &swift.components), 1);
    assert_eq!(give, "/give @s minecraft:potion[minecraft:potion_contents={potion:\"minecraft:swiftness\"}] 1");

    assert_eq!(format_mod_name("minecraft"), "Minecraft");
    assert_eq!(format_mod_name("create_deco"), "Create Deco");

    let mut tags = Vec::new();
    extract_tag_names(r##"{"key":{"#":"#minecraft:planks","S":"#minecraft:sticks"}}"##, &mut tags);
    assert_eq!(tags, vec!["minecraft:planks", "minecraft:sticks"]);
}

#[test]
fn bom_layout_anti_overlap_and_hit_testing() {
    let index = build_vanilla_fixture();
    let pick = index.get_by_id("minecraft:wooden_pickaxe").unwrap().clone();
    let mut state = RecipeScreenState::bom(pick.clone());
    let report = compute_bom(&index, &pick, 1, &HashMap::new()).unwrap();

    // `BoMScreen.java` is a full-screen interactive canvas (`[0, 0, 640, 360]`) with 42x22 boxed recipe nodes,
    // `x1` batch badge beside root, `Total Cost` + mode toggle icon, and bottom-right `?` help button.
    let layout = compute_layout(&state, 640.0, 360.0, Some(416.0), Some(&report));
    assert_eq!(layout.panel, [0.0, 0.0, 640.0, 360.0]);

    let bom = layout.bom.as_ref().unwrap();
    assert!(!bom.is_empty);
    assert!(bom.tree_nodes[0].has_box);
    assert_eq!(hit_test(&layout, bom.help_button[0] + 4.0, bom.help_button[1] + 4.0), HitTarget::BomHelp);
    assert_eq!(
        hit_test(&layout, bom.crafting_mode_button[0] + 4.0, bom.crafting_mode_button[1] + 4.0),
        HitTarget::BomCraftingMode
    );
    assert_eq!(
        hit_test(&layout, bom.batch_label_rect[0] + 4.0, bom.batch_label_rect[1] + 4.0),
        HitTarget::BomIdealBatch
    );
    assert_eq!(
        hit_test(&layout, bom.raw_slots[0].0[0] + 4.0, bom.raw_slots[0].0[1] + 4.0),
        HitTarget::BomItem(ItemEntry::with_count("minecraft:oak_log", 2))
    );

    state.step_bom_batches(1);
    assert!(matches!(state, RecipeScreenState::Bom { batches: 2, .. }));
    state.step_bom_batches(-10);
    assert!(matches!(state, RecipeScreenState::Bom { batches: 1, .. }));
}

#[test]
fn page_baking_and_wrapping_matches_recipe_tab() {
    let index = build_vanilla_fixture();
    let uses = index.uses_for(&ItemEntry::plain("minecraft:oak_planks"));
    let mut state = RecipeScreenState::recipes(uses).unwrap();

    // Small viewport height forces multiple pages in Crafting Uses
    let layout_p0 = compute_layout(&state, 480.0, 220.0, Some(340.0), None);
    assert!(layout_p0.page_count >= 2);
    assert_eq!(layout_p0.page_index, 0);
    assert!(layout_p0.page_prev.is_some());
    assert!(layout_p0.page_next.is_some());

    // Wrapping backward from page 0 lands on last page (`RecipeScreen.wrap`)
    state.step_page(-1, layout_p0.page_count);
    let layout_last = compute_layout(&state, 480.0, 220.0, Some(340.0), None);
    assert_eq!(layout_last.page_index, layout_p0.page_count - 1);

    // Wrapping forward from last page lands back on page 0
    state.step_page(1, layout_p0.page_count);
    let layout_back = compute_layout(&state, 480.0, 220.0, Some(340.0), None);
    assert_eq!(layout_back.page_index, 0);
}

// =========================================================================
// PARITY CLAIM 9: Interactive Recipe Tree & Alternative Recipe Resolution
// Ref: dev.emi.emi.bom.MaterialTree + BoMScreen + RecipeScreen.resolve
// =========================================================================

#[test]
fn interactive_recipe_tree_alternative_recipe_substitution_and_raw_toggle() {
    use emi_core::bom::{NodeResolution, TreeResolutions, compute_bom_with_resolutions};

    let mut index = build_vanilla_fixture();
    // Add birch planks recipe & bamboo sticks alternative to test tag & recipe choices!
    index.recipes.push(RecipeEntry {
        id: "minecraft:birch_planks".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: normalize_shapeless_grid(vec![vec![ItemEntry::plain("minecraft:birch_log")]]),
            output: ItemEntry::with_count("minecraft:birch_planks", 4),
            shapeless: true,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    });
    // Allow blasting/smelting iron ingot to be chosen inside the tree!
    for r in &mut index.recipes {
        if matches!(r.category, RecipeCategory::Smelting | RecipeCategory::Blasting) {
            r.supports_tree = true;
        }
    }

    let empty = HashMap::new();
    let pick = index.get_by_id("minecraft:wooden_pickaxe").unwrap();

    // 1. Default Wooden Pickaxe tree expands to Oak Logs and identifies ideal_batch = 2 (zero leftovers).
    let default_bom = compute_bom(&index, pick, 1, &empty).unwrap();
    assert_eq!(default_bom.ideal_batch, 2);
    assert_eq!(default_bom.tree.key, StackKey::plain("minecraft:wooden_pickaxe"));
    assert_eq!(default_bom.tree.children.len(), 2); // oak_planks + stick
    assert_eq!(default_bom.raw_costs, vec![(ItemEntry::with_count("minecraft:oak_log", 2), 2)]);

    // 2. User clicks Oak Planks in the tree and picks `minecraft:birch_planks` instead!
    //    Since `#minecraft:planks` contains birch_planks, substituting oak_planks -> birch_planks
    //    recalculates the ENTIRE tree (including sticks!) to cost 2 Birch Logs!
    let mut res = TreeResolutions::default();
    res.set_recipe(
        StackKey::plain("minecraft:oak_planks"),
        StackKey::plain("minecraft:birch_planks"),
        "minecraft:birch_planks".into(),
    );
    let birch_bom = compute_bom_with_resolutions(&index, pick, 1, &empty, &res).unwrap();
    assert_eq!(birch_bom.raw_costs, vec![(ItemEntry::with_count("minecraft:birch_log", 2), 2)]);
    assert!(
        birch_bom.tree.children.iter().any(|c| c.key == StackKey::plain("minecraft:birch_planks") && c.custom_resolved)
    );

    // 3. User marks `minecraft:stick` as Raw/Base material (Shift+Right-click):
    //    Now raw costs are 2 Sticks + 1 Birch Log (4 planks - 3 used = 1 leftover birch plank)!
    res.toggle_raw(StackKey::plain("minecraft:stick"));
    assert_eq!(res.recipes.get(&StackKey::plain("minecraft:stick")), Some(&NodeResolution::Raw));
    let raw_stick_bom = compute_bom_with_resolutions(&index, pick, 1, &empty, &res).unwrap();
    let cost_map: HashMap<String, u32> = raw_stick_bom.raw_costs.iter().map(|(e, c)| (e.id.clone(), *c)).collect();
    assert_eq!(cost_map.get("minecraft:stick"), Some(&2));
    assert_eq!(cost_map.get("minecraft:birch_log"), Some(&1));

    // 4. User folds `minecraft:birch_planks` (Right-click): its children hide in the graph,
    //    while raw costs STILL include Birch Logs!
    res.toggle_collapsed(StackKey::plain("minecraft:birch_planks"));
    let folded_bom = compute_bom_with_resolutions(&index, pick, 1, &empty, &res).unwrap();
    let planks_node =
        folded_bom.tree.children.iter().find(|c| c.key == StackKey::plain("minecraft:birch_planks")).unwrap();
    assert!(planks_node.collapsed);
    assert!(planks_node.children.is_empty());
    assert!(folded_bom.raw_costs.iter().any(|(e, _)| e.id == "minecraft:birch_log"));

    // 5. User can explicitly expand a natural base item (`iron_ingot` in Iron Pickaxe -> Blasting Raw Iron)!
    let iron_pick = RecipeEntry {
        id: "minecraft:iron_pickaxe".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: normalize_shaped_grid(
                3,
                3,
                vec![
                    vec![ItemEntry::plain("minecraft:iron_ingot")],
                    vec![ItemEntry::plain("minecraft:iron_ingot")],
                    vec![ItemEntry::plain("minecraft:iron_ingot")],
                    vec![],
                    vec![ItemEntry::plain("minecraft:stick")],
                    vec![],
                    vec![],
                    vec![ItemEntry::plain("minecraft:stick")],
                    vec![],
                ],
            ),
            output: ItemEntry::plain("minecraft:iron_pickaxe"),
            shapeless: false,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    };
    let mut iron_res = TreeResolutions::default();
    iron_res.set_recipe(
        StackKey::plain("minecraft:iron_ingot"),
        StackKey::plain("minecraft:iron_ingot"),
        "minecraft:iron_ingot_from_blasting_raw_iron".into(),
    );
    let iron_bom = compute_bom_with_resolutions(&index, &iron_pick, 1, &empty, &iron_res).unwrap();
    let iron_costs: HashMap<String, u32> = iron_bom.raw_costs.iter().map(|(e, c)| (e.id.clone(), *c)).collect();
    assert_eq!(iron_costs.get("minecraft:raw_iron"), Some(&3));
    assert_eq!(iron_costs.get("minecraft:iron_ingot"), None);
}

#[test]
fn resolution_picker_and_bom_tree_hit_testing() {
    use emi_core::layout::ResolveTarget;

    let index = build_vanilla_fixture();
    let pick = index.get_by_id("minecraft:wooden_pickaxe").unwrap().clone();
    let state = RecipeScreenState::bom(pick.clone());
    let report = compute_bom(&index, &pick, 1, &HashMap::new()).unwrap();
    let layout = compute_layout(&state, 640.0, 360.0, Some(460.0), Some(&report));
    let bom = layout.bom.as_ref().unwrap();

    // Tree graph has nodes (root + intermediates + leaves) and orthogonal connector edges
    assert!(bom.tree_nodes.len() >= 4, "expected full tree graph, got {}", bom.tree_nodes.len());
    assert!(!bom.tree_edges.is_empty(), "expected orthogonal tree edges");

    // Clicking the root tree node and a child tree node hit-test as BomTreeNode(idx)
    let n0 = &bom.tree_nodes[0];
    assert!(n0.is_root);
    assert_eq!(hit_test(&layout, n0.rect[0] + 4.0, n0.rect[1] + 4.0), HitTarget::BomTreeNode(0));

    let n1 = &bom.tree_nodes[1];
    assert!(!n1.is_root);
    assert_eq!(hit_test(&layout, n1.rect[0] + 4.0, n1.rect[1] + 4.0), HitTarget::BomTreeNode(1));

    // Clicking batch label hits BomIdealBatch
    assert_eq!(
        hit_test(&layout, bom.batch_label_rect[0] + 4.0, bom.batch_label_rect[1] + 4.0),
        HitTarget::BomIdealBatch
    );

    // Resolution picker mode shows ResolveButton (✓) and ResolveRawButton (Raw)
    let tabs = index.recipes_for(&ItemEntry::plain("minecraft:oak_planks"));
    let resolve_state = RecipeScreenState::resolve(
        tabs,
        ResolveTarget {
            key: StackKey::plain("minecraft:oak_planks"),
            slot_key: StackKey::plain("minecraft:oak_planks"),
            is_root: false,
        },
    )
    .unwrap();
    let rlayout = compute_layout(&resolve_state, 640.0, 360.0, Some(460.0), None);
    assert!(rlayout.resolving);
    let rbtn = rlayout.recipes[0].resolve_button.expect("resolve checkmark button");
    assert!(rlayout.recipes[0].fill_button.is_none());
    assert!(rlayout.recipes[0].tree_button.is_none());
    assert_eq!(hit_test(&rlayout, rbtn[0] + 2.0, rbtn[1] + 2.0), HitTarget::ResolveButton { recipe_index: 0 });
    let raw_btn = rlayout.resolve_raw_button.expect("raw button for non-root resolve");
    assert_eq!(hit_test(&rlayout, raw_btn[0] + 4.0, raw_btn[1] + 4.0), HitTarget::ResolveRawButton);
}

// =========================================================================
// PARITY CLAIM 10: Dedicated Left-Hand Favourites Sidebar
// Ref: dev.emi.emi.screen.EmiScreenManager (SidebarType.FAVORITES)
// =========================================================================

#[test]
fn left_favorites_sidebar_layout_pagination_and_exclusion_avoidance() {
    use emi_core::favorites::{FavoritesHit, compute_favorites_layout, hit_test_favorites};

    let container = [232.0, 97.0, 176.0, 166.0];

    // Empty favourites -> hidden cleanly
    assert!(compute_favorites_layout(0, 0, 640.0, 360.0, container, &[]).is_none());

    // 4 favourites on 640x360 with no exclusions -> sits cleanly left of container
    let fl = compute_favorites_layout(4, 0, 640.0, 360.0, container, &[]).unwrap();
    assert!(fl.panel[0] >= 4.0);
    assert!(fl.panel[0] + fl.panel[2] <= container[0] - 8.0);
    assert_eq!(fl.slots.len(), 4);
    assert_eq!(fl.page_count, 1);
    assert!(fl.prev_btn.is_none());
    let s2 = &fl.slots[2];
    assert_eq!(hit_test_favorites(&fl, s2.rect[0] + 4.0, s2.rect[1] + 4.0), FavoritesHit::Slot(2));
    assert_eq!(hit_test_favorites(&fl, 500.0, 100.0), FavoritesHit::Outside);

    // Vanilla Recipe Book exclusion on the left (`[80, 97, 149, 166]`) shrinks sidebar to stay clear!
    let recipe_book = [80.0, 97.0, 149.0, 166.0];
    let fl_narrow = compute_favorites_layout(6, 0, 640.0, 360.0, container, &[recipe_book]).unwrap();
    assert!(
        fl_narrow.panel[0] + fl_narrow.panel[2] <= recipe_book[0] - 4.0,
        "sidebar right {} must stay clear of recipe book at {}",
        fl_narrow.panel[0] + fl_narrow.panel[2],
        recipe_book[0]
    );

    // Many favourites paginate cleanly with `<` and `>` buttons
    let fl_paged = compute_favorites_layout(200, 1, 640.0, 200.0, container, &[]).unwrap();
    assert!(fl_paged.page_count >= 2);
    assert_eq!(fl_paged.page, 1);
    let prev = fl_paged.prev_btn.unwrap();
    let next = fl_paged.next_btn.unwrap();
    assert_eq!(hit_test_favorites(&fl_paged, prev[0] + 2.0, prev[1] + 2.0), FavoritesHit::PrevPage);
    assert_eq!(hit_test_favorites(&fl_paged, next[0] + 2.0, next[1] + 2.0), FavoritesHit::NextPage);
}

// =========================================================================
// PARITY CLAIM 11: Non-Crafting Station `+` Fill Transfer Planner
// Ref: dev.emi.emi.handler.CookingRecipeHandler + StonecuttingRecipeHandler
// =========================================================================

#[test]
fn station_transfer_planner_furnace_stonecutter_smithing_and_brewing() {
    use emi_core::layout::compute_layout_with_station;
    use emi_core::transfer::{SlotSnapshot, StationMenu, TransferStep, plan_station_transfer};

    let index = build_vanilla_fixture();

    // 1. Furnace: clears mismatched item in slot 0, then moves 1 raw iron (normal) or full stack (shift)
    let smelt = index.get_by_id("minecraft:iron_ingot_from_smelting_raw_iron").unwrap();
    let mut furnace_slots = vec![SlotSnapshot { item: None }; 39];
    furnace_slots[0] = SlotSnapshot { item: Some(ItemEntry::with_count("minecraft:cobblestone", 5)) };
    furnace_slots[3] = SlotSnapshot { item: Some(ItemEntry::with_count("minecraft:raw_iron", 12)) };

    let steps_one = plan_station_transfer(StationMenu::Furnace, smelt, &furnace_slots, true, false, None).unwrap();
    assert_eq!(
        steps_one,
        vec![
            TransferStep::QuickMove(0),
            TransferStep::PickupLeft(3),
            TransferStep::PickupRight(0),
            TransferStep::PickupLeft(3),
        ]
    );

    let steps_max = plan_station_transfer(StationMenu::Furnace, smelt, &furnace_slots, true, true, None).unwrap();
    assert_eq!(steps_max, vec![TransferStep::QuickMove(0), TransferStep::PickupLeft(3), TransferStep::PickupLeft(0),]);

    // 2. Stonecutter: moves stone into slot 0 AND clicks exact button index!
    let sc_recipe = RecipeEntry {
        id: "minecraft:stone_slab_from_stone_stonecutting".into(),
        category: RecipeCategory::Stonecutting,
        kind: RecipeKind::Stonecutting {
            input: vec![ItemEntry::plain("minecraft:stone")],
            output: ItemEntry::with_count("minecraft:stone_slab", 2),
        },
        transferable: false,
        supports_tree: true,
    };
    let mut sc_slots = vec![SlotSnapshot { item: None }; 38];
    sc_slots[5] = SlotSnapshot { item: Some(ItemEntry::with_count("minecraft:stone", 1)) };
    let sc_steps =
        plan_station_transfer(StationMenu::Stonecutter, &sc_recipe, &sc_slots, true, false, Some(2)).unwrap();
    assert_eq!(sc_steps, vec![TransferStep::PickupLeft(5), TransferStep::PickupLeft(0), TransferStep::ClickButton(2),]);

    // 3. Smithing Table: fills template (0), base (1), addition (2)
    let smith = RecipeEntry {
        id: "minecraft:netherite_pickaxe_smithing".into(),
        category: RecipeCategory::Smithing,
        kind: RecipeKind::Smithing {
            template: vec![ItemEntry::plain("minecraft:netherite_upgrade_smithing_template")],
            base: vec![ItemEntry::plain("minecraft:diamond_pickaxe")],
            addition: vec![ItemEntry::plain("minecraft:netherite_ingot")],
            output: ItemEntry::plain("minecraft:netherite_pickaxe"),
            note: String::new(),
        },
        transferable: false,
        supports_tree: true,
    };
    let mut smith_slots = vec![SlotSnapshot { item: None }; 40];
    smith_slots[4] =
        SlotSnapshot { item: Some(ItemEntry::with_count("minecraft:netherite_upgrade_smithing_template", 1)) };
    smith_slots[5] = SlotSnapshot { item: Some(ItemEntry::with_count("minecraft:diamond_pickaxe", 1)) };
    smith_slots[6] = SlotSnapshot { item: Some(ItemEntry::with_count("minecraft:netherite_ingot", 3)) };
    let smith_steps = plan_station_transfer(StationMenu::Smithing, &smith, &smith_slots, true, false, None).unwrap();
    assert_eq!(
        smith_steps,
        vec![
            TransferStep::PickupLeft(4),
            TransferStep::PickupLeft(0),
            TransferStep::PickupLeft(5),
            TransferStep::PickupLeft(1),
            TransferStep::PickupLeft(6),
            TransferStep::PickupRight(2),
            TransferStep::PickupLeft(6),
        ]
    );

    // 4. Layout enables `+` fill button on Smelting ONLY when Furnace is open!
    let tabs = index.recipes_for(&ItemEntry::plain("minecraft:iron_ingot"));
    let mut state = RecipeScreenState::recipes(tabs).unwrap();
    state.set_tab(1); // Smelting tab
    let closed_layout =
        compute_layout_with_station(&state, 640.0, 360.0, Some(460.0), None, Some(StationMenu::Inventory));
    assert!(closed_layout.recipes[0].fill_button.is_none());
    let furnace_layout =
        compute_layout_with_station(&state, 640.0, 360.0, Some(460.0), None, Some(StationMenu::Furnace));
    assert!(furnace_layout.recipes[0].fill_button.is_some());
}

// =========================================================================
// PARITY CLAIM 12: Fluids, Fluid Containers & Modded Fluid Machine Recipes
// Ref: dev.emi.emi.api.stack.FluidEmiStack + EmiWorldInteractionRecipe
// =========================================================================

#[test]
fn fluid_slots_containers_and_modded_fluid_machine_lookups() {
    use emi_core::model::FluidEntry;

    assert_eq!(FluidEntry::new("minecraft:water", 1000).format_amount(), "1B");
    assert_eq!(FluidEntry::new("minecraft:water", 500).format_amount(), "500mB");
    assert_eq!(FluidEntry::new("minecraft:water", 1500).format_amount(), "1.5B");
    assert_eq!(FluidEntry::new("minecraft:lava", 0).format_amount(), "");

    let recipes = vec![
        RecipeEntry {
            id: "emi:fluid_fill/minecraft:water".into(),
            category: RecipeCategory::WorldInteraction,
            kind: RecipeKind::WorldInteraction {
                left_items: vec![ItemEntry::plain("minecraft:bucket")],
                left_fluid: None,
                right_items: Vec::new(),
                right_fluid: Some(FluidEntry::new("minecraft:water", 1000)),
                output_item: Some(ItemEntry::plain("minecraft:water_bucket")),
                output_fluid: None,
                note: String::new(),
            },
            transferable: false,
            supports_tree: false,
        },
        RecipeEntry {
            id: "emi:fluid_empty/minecraft:water".into(),
            category: RecipeCategory::WorldInteraction,
            kind: RecipeKind::WorldInteraction {
                left_items: vec![ItemEntry::plain("minecraft:water_bucket")],
                left_fluid: None,
                right_items: Vec::new(),
                right_fluid: None,
                output_item: Some(ItemEntry::plain("minecraft:bucket")),
                output_fluid: Some(FluidEntry::new("minecraft:water", 1000)),
                note: String::new(),
            },
            transferable: false,
            supports_tree: false,
        },
        RecipeEntry {
            id: "mod:wash_cobble".into(),
            category: RecipeCategory::Modded {
                kind: "mod:washer".into(),
                icon: "minecraft:cauldron".into(),
                name: "Mod Washer".into(),
            },
            kind: RecipeKind::Generic {
                width: 1,
                height: 1,
                inputs: vec![vec![ItemEntry::plain("minecraft:cobblestone")]],
                fluid_inputs: vec![FluidEntry::new("minecraft:water", 250)],
                outputs: vec![ItemEntry::plain("minecraft:gravel")],
                fluid_outputs: vec![FluidEntry::new("minecraft:lava", 100)],
                note: String::new(),
            },
            transferable: false,
            supports_tree: false,
        },
    ];
    let index = RecipeIndex::new(recipes, BTreeMap::new());

    // Fluid lookups: recipes producing water vs recipes consuming water
    let water_prod = index.recipes_for_fluid("minecraft:water");
    assert_eq!(water_prod.len(), 1);
    assert_eq!(water_prod[0].recipes[0].id, "emi:fluid_empty/minecraft:water");

    let water_uses = index.uses_for_fluid("minecraft:water");
    assert_eq!(water_uses.len(), 2); // WorldInteraction + Modded Washer
    assert_eq!(water_uses[0].category, RecipeCategory::WorldInteraction);
    assert!(matches!(water_uses[1].category, RecipeCategory::Modded { .. }));

    // Clicking a fluid slot in layout hit-tests as HitTarget::FluidSlot
    let state = RecipeScreenState::recipes(water_uses).unwrap();
    let layout = compute_layout_with_station(
        &state,
        640.0,
        360.0,
        Some(460.0),
        None,
        Some(emi_core::transfer::StationMenu::CraftingTable),
    );
    let fl_slot = layout.recipes[0].slots.iter().find(|s| s.fluid.is_some()).expect("fluid slot");
    assert_eq!(
        hit_test(&layout, fl_slot.rect[0] + 4.0, fl_slot.rect[1] + 4.0),
        HitTarget::FluidSlot(FluidEntry::new("minecraft:water", 1000))
    );
}

// =========================================================================
// PARITY CLAIM 13: Fuel, Composting & Loot Tables (Block/Mob/Chest)
// Ref: dev.emi.emi.recipe.EmiFuelRecipe + EmiCompostingRecipe + Loot
// =========================================================================

#[test]
fn fuel_and_composting_sorting_and_layout_match_emi() {
    let recipes = vec![
        RecipeEntry {
            id: "emi:fuel/stick".into(),
            category: RecipeCategory::Fuel,
            kind: RecipeKind::Fuel { item: ItemEntry::plain("minecraft:stick"), burn_ticks: 100 },
            transferable: false,
            supports_tree: false,
        },
        RecipeEntry {
            id: "emi:fuel/coal".into(),
            category: RecipeCategory::Fuel,
            kind: RecipeKind::Fuel { item: ItemEntry::plain("minecraft:coal"), burn_ticks: 1600 },
            transferable: false,
            supports_tree: false,
        },
        RecipeEntry {
            id: "emi:composting/seeds".into(),
            category: RecipeCategory::Composting,
            kind: RecipeKind::Composting { input: ItemEntry::plain("minecraft:wheat_seeds"), chance: 0.3 },
            transferable: false,
            supports_tree: false,
        },
        RecipeEntry {
            id: "emi:composting/cake".into(),
            category: RecipeCategory::Composting,
            kind: RecipeKind::Composting { input: ItemEntry::plain("minecraft:cake"), chance: 1.0 },
            transferable: false,
            supports_tree: false,
        },
    ];
    let index = RecipeIndex::new(recipes, BTreeMap::new());

    // Fuels sorted descending by burn time (Coal 1600 before Stick 100)
    let furnace_ws = index.recipes_for_workstation("minecraft:furnace");
    let fuel_tab = furnace_ws.iter().find(|t| t.category == RecipeCategory::Fuel).unwrap();
    assert_eq!(fuel_tab.recipes[0].id, "emi:fuel/coal");
    assert_eq!(fuel_tab.recipes[1].id, "emi:fuel/stick");

    // Bone Meal recipes include Composting sorted descending by chance (Cake 100% before Seeds 30%)
    let bm = index.recipes_for(&ItemEntry::plain("minecraft:bone_meal"));
    let comp_tab = bm.iter().find(|t| t.category == RecipeCategory::Composting).unwrap();
    assert_eq!(comp_tab.recipes[0].id, "emi:composting/cake");
    assert_eq!(comp_tab.recipes[1].id, "emi:composting/seeds");
}

#[test]
fn loot_table_json_parser_extracts_blocks_mobs_and_chests() {
    use emi_core::loot::parse_loot_table_json;

    let block_json = r#"{
        "type": "minecraft:block",
        "pools": [{"rolls": 1, "entries": [
            {"type": "minecraft:alternatives", "children": [
                {"type": "minecraft:item", "name": "minecraft:diamond_ore"},
                {"type": "minecraft:item", "name": "minecraft:diamond"}
            ]}
        ]}]
    }"#;
    let parsed_block = parse_loot_table_json("minecraft:blocks/diamond_ore", block_json).unwrap();
    assert_eq!(parsed_block.category, RecipeCategory::BlockDrops);
    assert_eq!(parsed_block.source_icon.id, "minecraft:diamond_ore");
    assert_eq!(parsed_block.drops.len(), 2);
    assert_eq!(parsed_block.drops[1].item.id, "minecraft:diamond");

    let mob_json = r#"{
        "type": "minecraft:entity",
        "pools": [{"rolls": 1, "entries": [
            {"type": "minecraft:item", "name": "minecraft:rotten_flesh"},
            {"type": "minecraft:item", "name": "minecraft:iron_ingot", "conditions": [{"condition": "minecraft:random_chance", "chance": 0.025}]}
        ]}]
    }"#;
    let parsed_mob = parse_loot_table_json("minecraft:entities/zombie", mob_json).unwrap();
    assert_eq!(parsed_mob.category, RecipeCategory::MobDrops);
    assert_eq!(parsed_mob.source_icon.id, "minecraft:zombie_spawn_egg");
    assert_eq!(parsed_mob.drops[1].chance, Some(0.025));

    let chest_json = r#"{
        "type": "minecraft:chest",
        "pools": [{"rolls": 3, "entries": [{"type": "minecraft:item", "name": "minecraft:saddle"}]}]
    }"#;
    let parsed_chest = parse_loot_table_json("minecraft:chests/simple_dungeon", chest_json).unwrap();
    assert_eq!(parsed_chest.category, RecipeCategory::ChestLoot);
    assert_eq!(parsed_chest.source_label, "Simple Dungeon");
    assert_eq!(parsed_chest.drops[0].item.id, "minecraft:saddle");
}

// =========================================================================
// PARITY CLAIM 14: Creative Mode Right-Hand Searchable Item Panel
// =========================================================================

#[test]
fn creative_right_panel_layout_pagination_and_hit_testing() {
    use emi_core::creative_panel::{CreativePanelHit, compute_creative_panel_layout, hit_test_creative_panel};

    let creative_rect = [221.0, 90.0, 198.0, 180.0];
    let cl = compute_creative_panel_layout(500, 0, 640.0, 360.0, creative_rect).unwrap();
    assert!(cl.panel[0] >= creative_rect[0] + creative_rect[2] + 8.0);
    assert!(cl.panel[0] + cl.panel[2] <= 640.0 - 4.0);
    assert!(cl.columns >= 8);
    assert!(cl.page_count >= 2);
    assert_eq!(hit_test_creative_panel(&cl, cl.prev_btn[0] + 2.0, cl.prev_btn[1] + 2.0), CreativePanelHit::PrevPage);
    assert_eq!(hit_test_creative_panel(&cl, cl.next_btn[0] + 2.0, cl.next_btn[1] + 2.0), CreativePanelHit::NextPage);
    assert_eq!(
        hit_test_creative_panel(&cl, cl.search_box[0] + 8.0, cl.search_box[1] + 4.0),
        CreativePanelHit::SearchBox
    );
    let s0 = &cl.slots[0];
    assert_eq!(hit_test_creative_panel(&cl, s0.rect[0] + 4.0, s0.rect[1] + 4.0), CreativePanelHit::Slot(0));
    assert_eq!(hit_test_creative_panel(&cl, 100.0, 100.0), CreativePanelHit::Outside);
}

// =========================================================================
// PARITY CLAIM 15: Multi-Language Translation Coverage (12 Languages)
// =========================================================================

#[test]
fn all_translation_files_are_valid_and_match_english_keys() {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    let lang_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/emi/lang");
    let parse_keys = |text: &str| -> BTreeSet<String> {
        let mut keys = BTreeSet::new();
        for line in text.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix('"') {
                if let Some(end) = rest.find("\":") {
                    let key = &rest[..end];
                    let val = rest[end + 2..].trim().trim_end_matches(',');
                    assert!(
                        val.starts_with('"') && val.ends_with('"') && val.len() > 2,
                        "empty or malformed value for key {key}: {val}"
                    );
                    keys.insert(key.to_owned());
                }
            }
        }
        keys
    };

    let en_text = std::fs::read_to_string(lang_dir.join("en_us.json")).expect("en_us.json");
    let en_keys = parse_keys(&en_text);
    assert!(en_keys.len() >= 55, "expected at least 55 lang keys, found {}", en_keys.len());

    let expected_langs = [
        "en_us.json",
        "ru_ru.json",
        "de_de.json",
        "fr_fr.json",
        "es_es.json",
        "pt_br.json",
        "zh_cn.json",
        "ja_jp.json",
        "ko_kr.json",
        "uk_ua.json",
        "pl_pl.json",
        "it_it.json",
    ];
    for file in expected_langs {
        let text = std::fs::read_to_string(lang_dir.join(file)).unwrap_or_else(|e| panic!("missing {file}: {e}"));
        let keys = parse_keys(&text);
        let missing: Vec<_> = en_keys.difference(&keys).collect();
        let extra: Vec<_> = keys.difference(&en_keys).collect();
        assert!(missing.is_empty() && extra.is_empty(), "{file} mismatch: missing={missing:?}, extra={extra:?}");
    }
}

// =========================================================================
// PARITY CLAIM 16: EmiConfig Persistence, Presets & KeyBinds
// =========================================================================

#[test]
fn emi_config_roundtrip_and_presets_preserve_all_settings() {
    use emi_core::config::{
        CheatMode, ConfigPreset, EmiConfig, FluidUnit, HeaderType, HorizontalAlign, IndexSource, ItemOrder, KeyBind,
        SidebarSide, SidebarSubpanel, SidebarTheme, SidebarType, VerticalAlign,
    };

    let mut cfg = EmiConfig::default();
    cfg.enabled = false;
    cfg.cheat_mode = CheatMode::True;
    cfg.index_source = IndexSource::CreativePlusRegistered;
    cfg.item_order = ItemOrder::Name;
    cfg.fluid_unit = FluidUnit::Liters;
    cfg.center_search_bar = false;
    cfg.workstation_location = SidebarSide::Left;
    cfg.left_sidebar.pages = vec![SidebarType::Favorites, SidebarType::Craftables];
    cfg.left_sidebar.subpanels = vec![SidebarSubpanel { kind: SidebarType::LookupHistory, rows: 3 }];
    cfg.left_sidebar.columns = 6;
    cfg.left_sidebar.margins = [4, 4, 4, 4];
    cfg.left_sidebar.align_h = HorizontalAlign::Center;
    cfg.left_sidebar.align_v = VerticalAlign::Bottom;
    cfg.left_sidebar.header = HeaderType::Invisible;
    cfg.left_sidebar.theme = SidebarTheme::Modern;
    cfg.binds.toggle_visibility = KeyBind::ctrl_shift("key.keyboard.e");
    cfg.edit_mode = true;

    let text = cfg.to_text();
    let parsed = EmiConfig::from_text(&text);
    assert_eq!(parsed, cfg);

    // Fluid units formatting
    assert_eq!(FluidUnit::Millibuckets.format_amount(1000), "1B");
    assert_eq!(FluidUnit::Liters.format_amount(1000), "1L");
    assert_eq!(FluidUnit::Liters.format_amount(250), "250mL");
    assert_eq!(FluidUnit::Droplets.format_amount(1000), "81k");

    // KeyBind matching (Ctrl and macOS Super bit 8 both match Ctrl)
    let kb = KeyBind::ctrl("key.keyboard.o");
    assert!(kb.matches("key.keyboard.o", 2));
    assert!(kb.matches("key.keyboard.o", 8));
    assert!(!kb.matches("key.keyboard.o", 0));

    // Presets
    let mut p = EmiConfig::default();
    p.apply_preset(ConfigPreset::Productive);
    assert_eq!(p.left_sidebar.theme, SidebarTheme::Modern);
    assert_eq!(p.left_sidebar.subpanels.len(), 1);
    p.apply_preset(ConfigPreset::LowDistraction);
    assert_eq!(p.right_sidebar.pages[0], SidebarType::Empty);
    assert_eq!(p.empty_search_sidebar_focus, SidebarType::Empty);
    p.apply_preset(ConfigPreset::Defaults);
    assert_eq!(p, EmiConfig::default());
}

// =========================================================================
// PARITY CLAIM 17: In-Game EMI Config Screen Layout, Search & Mutations
// =========================================================================

#[test]
fn config_screen_filters_mutates_resets_and_hit_tests() {
    use emi_core::config::{EmiConfig, SidebarTheme};
    use emi_core::config_screen::{
        ConfigField, ConfigHit, ConfigScreenState, ConfigTab, compute_config_screen_layout, hit_test_config_screen,
    };

    let mut cfg = EmiConfig::default();
    let mut cs = ConfigScreenState::open(&cfg);
    let layout = compute_config_screen_layout(&cfg, &cs, 640.0, 360.0);
    assert!(layout.rows.len() > 30, "config screen must expose all EMI options");
    assert_eq!(hit_test_config_screen(&layout, layout.done_btn[0] + 5.0, layout.done_btn[1] + 5.0), ConfigHit::Done);

    // Search filters rows live
    cs.search = "fluid".into();
    let filtered = compute_config_screen_layout(&cfg, &cs, 640.0, 360.0);
    assert!(filtered.rows.iter().any(|r| r.field == ConfigField::FluidUnit));
    assert!(filtered.rows.len() < 5);

    // Enum choice via ConfigEnumScreen + change_count tracking + revert
    cs.search.clear();
    cs.active_tab = ConfigTab::Sidebars;
    let sb_layout = compute_config_screen_layout(&cfg, &cs, 640.0, 360.0);
    let theme_row = sb_layout
        .rows
        .iter()
        .find(|r| r.field == ConfigField::SidebarTheme(emi_core::config::SidebarSide::Left))
        .expect("left sidebar theme row");
    assert_eq!(
        hit_test_config_screen(&sb_layout, theme_row.primary_btn[0] + 5.0, theme_row.primary_btn[1] + 5.0),
        ConfigHit::OpenEnum(emi_core::config_screen::EnumTarget::SidebarTheme(emi_core::config::SidebarSide::Left))
    );
    let reload = emi_core::config_screen::apply_enum_choice(
        &mut cfg,
        emi_core::config_screen::EnumTarget::SidebarTheme(emi_core::config::SidebarSide::Left),
        "vanilla",
    );
    assert!(!reload);
    assert_eq!(cfg.left_sidebar.theme, SidebarTheme::Vanilla);
    assert!(cs.change_count(&cfg) >= 1, "modified setting must bump change_count");

    cfg = cs.backup.clone();
    assert_eq!(cfg.left_sidebar.theme, SidebarTheme::Transparent);
    assert_eq!(cs.change_count(&cfg), 0);
}

// =========================================================================
// PARITY CLAIM 18: Extended Search ($tooltip, /regex/, SearchOptions, History)
// =========================================================================

#[test]
fn search_supports_tooltip_regex_options_and_history() {
    use emi_core::search::{SearchHistory, SearchItem, SearchOptions, SearchQuery};

    let sword = SearchItem::with_tooltip(
        StackKey::plain("minecraft:diamond_sword"),
        "Diamond Sword",
        "Sharpness V +7 Attack Damage",
        &["minecraft:swords".into()],
    );
    let apple = SearchItem::with_tooltip(
        StackKey::plain("minecraft:apple"),
        "Apple",
        "Restores 4 hunger",
        &["minecraft:foods".into()],
    );

    // $tooltip search
    let q_tip = SearchQuery::parse("$sharpness");
    assert!(q_tip.matches(&sword, false));
    assert!(!q_tip.matches(&apple, false));

    // /regex/ search (anchored, wildcard, alternation)
    let q_re = SearchQuery::parse("/^diamond_.*$/");
    assert!(q_re.matches(&sword, false));
    assert!(!q_re.matches(&apple, false));

    let q_alt = SearchQuery::parse("/sword|apple/");
    assert!(q_alt.matches(&sword, false));
    assert!(q_alt.matches(&apple, false));

    // SearchOptions toggles tooltip inclusion in default search
    let q_plain = SearchQuery::parse("sharpness");
    assert!(q_plain.matches_with_options(
        &sword,
        false,
        SearchOptions { search_tooltip_by_default: true, ..Default::default() }
    ));
    assert!(!q_plain.matches_with_options(
        &sword,
        false,
        SearchOptions { search_tooltip_by_default: false, ..Default::default() }
    ));

    // SearchHistory Up/Down navigation
    let mut hist = SearchHistory::default();
    hist.push("diamond");
    hist.push("@minecraft");
    assert_eq!(hist.up("cur").as_deref(), Some("@minecraft"));
    assert_eq!(hist.up("cur").as_deref(), Some("diamond"));
    assert_eq!(hist.down().as_deref(), Some("@minecraft"));
    assert_eq!(hist.down().as_deref(), Some("cur"));
}

// =========================================================================
// PARITY CLAIM 19: Unified 4-Side SidebarManager, Subpanels & Corner Buttons
// =========================================================================

#[test]
fn unified_sidebar_manager_lays_out_sidebars_subpanels_search_and_buttons() {
    use emi_core::config::{ConfigPreset, EmiConfig, SidebarSide, SidebarType};
    use emi_core::sidebar::{
        SidebarCounts, SidebarHit, SidebarManagerState, compute_sidebar_manager_layout, hit_test_sidebar_manager,
    };

    let mut cfg = EmiConfig::default();
    cfg.apply_preset(ConfigPreset::Productive);
    let runtime = SidebarManagerState::default();
    let counts = SidebarCounts { index: 500, craftables: 14, favorites: 6, lookup_history: 5, craft_history: 2 };

    let layout =
        compute_sidebar_manager_layout(&cfg, &runtime, counts, true, 640.0, 360.0, [232.0, 97.0, 176.0, 166.0], &[]);
    assert!(layout.config_btn.is_some());
    assert!(layout.tree_btn.is_some());
    assert!(layout.search_box.is_some());

    let left = layout.panel(SidebarSide::Left).expect("left sidebar");
    assert_eq!(left.kind, SidebarType::Favorites);
    assert_eq!(left.subpanels.len(), 1, "Productive preset adds Craftables subpanel");
    assert_eq!(left.subpanels[0].kind, SidebarType::Craftables);

    let right = layout.panel(SidebarSide::Right).expect("right sidebar");
    assert_eq!(right.kind, SidebarType::Index);
    assert!(right.cycle_btn.is_some(), "right sidebar with 2 pages has cycle header");
    assert!(right.panel[0] >= 232.0 + 176.0, "right sidebar must stay right of container");

    let cfg_btn = layout.config_btn.unwrap();
    assert_eq!(hit_test_sidebar_manager(&layout, cfg_btn[0] + 5.0, cfg_btn[1] + 5.0), SidebarHit::ConfigButton);
    let sb = layout.search_box.unwrap();
    assert_eq!(hit_test_sidebar_manager(&layout, sb[0] + 5.0, sb[1] + 5.0), SidebarHit::SearchBox);

    // Disabled EMI hides everything cleanly
    cfg.enabled = false;
    let hidden_layout =
        compute_sidebar_manager_layout(&cfg, &runtime, counts, true, 640.0, 360.0, [232.0, 97.0, 176.0, 166.0], &[]);
    assert!(hidden_layout.panels.is_empty());
    assert!(hidden_layout.search_box.is_none());
}

// =========================================================================
// PARITY CLAIM 20: Anvil, Grinding, Info Categories, Defaults & Craft-from-Tree
// =========================================================================

#[test]
fn anvil_grinding_defaults_cost_per_batch_and_crafting_mode_work() {
    use emi_core::bom::{
        CraftState, DefaultRecipes, TreeResolutions, compute_bom_with_defaults, compute_cost_per_batch,
        compute_synthetic_favorites,
    };
    use emi_core::config::SidebarSide;
    use emi_core::layout::{RecipeScreenOpts, compute_layout_full};

    let mut index = build_vanilla_fixture();
    index.recipes.push(RecipeEntry {
        id: "emi:anvil/repair_mat/wooden_pickaxe".into(),
        category: RecipeCategory::AnvilRepairing,
        kind: RecipeKind::Anvil {
            left: vec![ItemEntry::plain("minecraft:wooden_pickaxe")],
            right: vec![ItemEntry::plain("minecraft:oak_planks")],
            output: ItemEntry::plain("minecraft:wooden_pickaxe"),
            note: "restores durability".into(),
        },
        transferable: false,
        supports_tree: false,
    });
    index.recipes.push(RecipeEntry {
        id: "emi:grinding/disenchant/wooden_pickaxe".into(),
        category: RecipeCategory::Grinding,
        kind: RecipeKind::Grinding {
            top: vec![ItemEntry::plain("minecraft:wooden_pickaxe")],
            bottom: Vec::new(),
            output: ItemEntry::plain("minecraft:wooden_pickaxe"),
            xp_range: Some((2, 10)),
            note: "removes enchantments".into(),
        },
        transferable: false,
        supports_tree: false,
    });

    // Category ordering: Crafting < AnvilRepairing < Grinding < Brewing
    let tabs = index.recipes_for(&ItemEntry::plain("minecraft:wooden_pickaxe"));
    let cats: Vec<&RecipeCategory> = tabs.iter().map(|t| &t.category).collect();
    assert_eq!(cats, vec![&RecipeCategory::Crafting, &RecipeCategory::AnvilRepairing, &RecipeCategory::Grinding]);

    // DefaultRecipes persistence & cost per batch
    let pick_rec = tabs[0].recipes[0].clone();
    let mut defaults = DefaultRecipes::default();
    assert!(defaults.toggle(&pick_rec));
    assert!(defaults.is_default(&pick_rec));
    let roundtrip = DefaultRecipes::from_lines(&defaults.to_lines());
    assert_eq!(roundtrip, defaults);

    let cost = compute_cost_per_batch(&index, &pick_rec, &defaults);
    assert!(cost.iter().any(|(it, c)| it.id == "minecraft:oak_log" && *c >= 1));

    // Craft-from-Tree synthetic favorites
    let mut inv = HashMap::new();
    inv.insert(StackKey::plain("minecraft:oak_log"), 2);
    let report =
        compute_bom_with_defaults(&index, &pick_rec, 1, &inv, &TreeResolutions::default(), &defaults).expect("bom");
    let syn = compute_synthetic_favorites(&index, &report, &inv);
    assert!(syn.iter().any(|s| s.item.id == "minecraft:oak_planks" && s.state == CraftState::Craftable));

    // Workstation location LEFT places workstation strip to the left of the panel
    let mut opts = RecipeScreenOpts::default();
    opts.workstation_location = SidebarSide::Left;
    let state = RecipeScreenState::recipes(tabs).unwrap();
    let layout = compute_layout_full(&state, 640.0, 360.0, None, None, None, &defaults, opts);
    let ws = layout.workstation_strip.expect("left workstation strip");
    assert!(ws[0] < layout.panel[0]);
    assert!(layout.recipes[0].default_button.is_some());
    assert!(layout.recipes[0].is_default);
}

// =========================================================================
// PARITY CLAIM 21: EmiChess Sidebar Minigame
// =========================================================================

#[test]
fn chess_minigame_validates_moves_and_plays_ai_reply() {
    use emi_core::chess::{ChessBoard, Side};

    let mut board = ChessBoard::default();
    assert_eq!(board.turn, Side::White);
    // e2 pawn (row 6, col 4 -> idx 52) can advance 1 or 2 squares
    let moves = board.legal_moves_from(52);
    assert!(moves.contains(&44));
    assert!(moves.contains(&36));

    assert!(board.click_square(52)); // select e2
    assert!(board.click_square(36)); // move to e4 -> AI immediately replies for Black
    assert_eq!(board.turn, Side::White);
    assert!(board.squares[36].is_some());
    assert!(board.last_move.is_some());
}

#[test]
fn bom_and_recipe_screen_fit_between_left_and_right_sidebars_on_narrow_screen() {
    use emi_core::bom::DefaultRecipes;
    use emi_core::config::{ConfigPreset, EmiConfig, SidebarSide};
    use emi_core::layout::{RecipeScreenOpts, compute_layout_full};
    use emi_core::sidebar::{SidebarCounts, SidebarManagerState, compute_sidebar_manager_layout};

    let index = build_vanilla_fixture();
    let mut cfg = EmiConfig::default();
    cfg.apply_preset(ConfigPreset::Productive);

    let counts = SidebarCounts { index: 500, craftables: 4, favorites: 4, lookup_history: 0, craft_history: 0 };
    let sb = compute_sidebar_manager_layout(
        &cfg,
        &SidebarManagerState::default(),
        counts,
        true,
        426.0,
        240.0,
        [125.0, 37.0, 176.0, 166.0],
        &[],
    );
    let left_right = sb.panel(SidebarSide::Left).map(|p| p.panel[0] + p.panel[2]);
    let right_left = sb.right_panel_left;
    assert!(left_right.is_some() && right_left.is_some());

    let tabs = index.recipes_for(&ItemEntry::plain("minecraft:wooden_pickaxe"));
    let opts = RecipeScreenOpts::from_config(&cfg, true, [0.0, 0.0], 0).with_left_panel_right(left_right);
    let rec_layout = compute_layout_full(
        &RecipeScreenState::recipes(tabs).unwrap(),
        426.0,
        240.0,
        right_left,
        None,
        None,
        &DefaultRecipes::default(),
        opts,
    );

    let lp = left_right.unwrap();
    let rp = right_left.unwrap();
    assert!(
        rec_layout.panel[0] >= lp,
        "RecipeScreen left edge {} must not overlap left sidebar right edge {}",
        rec_layout.panel[0],
        lp
    );
    assert!(
        rec_layout.panel[0] + rec_layout.panel[2] <= rp,
        "RecipeScreen right edge {} must not overlap right sidebar left edge {}",
        rec_layout.panel[0] + rec_layout.panel[2],
        rp
    );
}

#[test]
fn crafting_table_and_inventory_2x2_transfer_plans_correctly() {
    use emi_core::transfer::{SlotSnapshot, StationMenu, TransferStep, plan_station_transfer, recipe_fits_station};

    // Chest 3x3 recipe (8 oak_planks around empty center)
    let mut chest_grid: [Vec<ItemEntry>; 9] = Default::default();
    for i in [0, 1, 2, 3, 5, 6, 7, 8] {
        chest_grid[i] = vec![ItemEntry::plain("minecraft:oak_planks")];
    }
    let chest = RecipeEntry {
        id: "minecraft:chest".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: chest_grid,
            output: ItemEntry::plain("minecraft:chest"),
            shapeless: false,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    };
    assert!(recipe_fits_station(&chest, StationMenu::CraftingTable));
    assert!(!recipe_fits_station(&chest, StationMenu::Inventory));

    // CraftingTable has 46 slots: 0=output, 1..=9=grid, 10..46=player inventory
    let mut slots: Vec<SlotSnapshot> = vec![SlotSnapshot { item: None }; 46];
    slots[10] = SlotSnapshot { item: Some(ItemEntry::with_count("minecraft:oak_planks", 16)) };
    let plan = plan_station_transfer(StationMenu::CraftingTable, &chest, &slots, true, false, None)
        .expect("chest transfer plan");
    assert!(!plan.is_empty(), "single chest transfer must emit clicks");
    let placed_slots: Vec<usize> = plan
        .iter()
        .filter_map(|c| match c {
            TransferStep::PickupRight(slot) if (1..=9).contains(slot) => Some(*slot),
            _ => None,
        })
        .collect();
    assert_eq!(placed_slots, vec![1, 2, 3, 4, 6, 7, 8, 9]);

    // Shift-click max transfer with 16 planks places 2 per slot (2 chests) across all 8 ring slots
    let max_plan =
        plan_station_transfer(StationMenu::CraftingTable, &chest, &slots, true, true, None).expect("max chest plan");
    let mut touched_slots = std::collections::BTreeSet::<usize>::new();
    for c in &max_plan {
        match c {
            TransferStep::PickupRight(slot) | TransferStep::PickupLeft(slot) if (1..=9).contains(slot) => {
                touched_slots.insert(*slot);
            }
            _ => {}
        }
    }
    assert_eq!(touched_slots.into_iter().collect::<Vec<_>>(), vec![1, 2, 3, 4, 6, 7, 8, 9]);

    // 1x1 recipe (oak_log -> 4 oak_planks, centered at grid slot 4 in display) MUST compact into 2x2 inventory slot 1!
    let mut planks_grid: [Vec<ItemEntry>; 9] = Default::default();
    planks_grid[4] = vec![ItemEntry::plain("minecraft:oak_log")];
    let planks = RecipeEntry {
        id: "minecraft:oak_planks".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            slots: planks_grid,
            output: ItemEntry::with_count("minecraft:oak_planks", 4),
            shapeless: true,
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    };
    assert!(recipe_fits_station(&planks, StationMenu::Inventory));
    let mut inv_slots: Vec<SlotSnapshot> = vec![SlotSnapshot { item: None }; 46];
    inv_slots[9] = SlotSnapshot { item: Some(ItemEntry::with_count("minecraft:oak_log", 4)) };
    let inv_plan =
        plan_station_transfer(StationMenu::Inventory, &planks, &inv_slots, true, false, None).expect("2x2 transfer");
    assert!(
        inv_plan.iter().any(|c| matches!(c, TransferStep::PickupRight(1))),
        "2x2 inventory transfer must place ingredient into slot 1: {inv_plan:?}"
    );
}

#[test]
fn config_enum_screen_and_scrollbar_drag_work() {
    use emi_core::config::{CheatMode, EmiButtonAnchor, EmiConfig, InventoryHighlightStyle, RecipeBookAction};
    use emi_core::config_screen::{
        ConfigField, ConfigHit, ConfigScreenState, EnumTarget, apply_enum_choice, build_enum_picker,
        compute_config_screen_layout, hit_test_config_screen,
    };

    let mut cfg = EmiConfig::default();
    let mut cs = ConfigScreenState::open(&cfg);
    let layout = compute_config_screen_layout(&cfg, &cs, 640.0, 360.0);
    assert!(layout.max_scroll > 200.0, "full upstream config must be scrollable");
    let track = layout.scrollbar_track.expect("scrollbar track");
    let thumb = layout.scrollbar_thumb.expect("scrollbar thumb");
    assert_eq!(track[0], 634.0, "scrollbar must sit flush right at width - 6");

    // Drag scrollbar halfway down
    assert_eq!(hit_test_config_screen(&layout, thumb[0] + 2.0, thumb[1] + 4.0), ConfigHit::ScrollbarThumb);
    cs.scrollbar_dragging = true;
    cs.scrollbar_drag_offset = 4.0;
    cs.update_scrollbar_drag(&layout, track[1] + track[3] * 0.5);
    assert!(cs.scroll > 50.0, "scrollbar drag must scroll list, got {}", cs.scroll);

    // Clicking CheatMode opens ConfigEnumScreen with True / Creative / False
    cs.scroll = 0.0;
    let top_layout = compute_config_screen_layout(&cfg, &cs, 640.0, 360.0);
    let cheat_row = top_layout.rows.iter().find(|r| r.field == ConfigField::CheatMode).expect("cheat mode row");
    assert_eq!(
        hit_test_config_screen(&top_layout, cheat_row.primary_btn[0] + 10.0, cheat_row.primary_btn[1] + 5.0),
        ConfigHit::OpenEnum(EnumTarget::CheatMode)
    );
    let picker = build_enum_picker(&cfg, EnumTarget::CheatMode);
    let first_key = picker.choices[0].value_key;
    cs.enum_picker = Some(picker);
    let ep_layout = compute_config_screen_layout(&cfg, &cs, 640.0, 360.0);
    let ep = ep_layout.enum_picker.as_ref().expect("enum picker layout");
    assert_eq!(ep.choices.len(), 3);
    assert_eq!(
        hit_test_config_screen(&ep_layout, ep.choices[0].rect[0] + 10.0, ep.choices[0].rect[1] + 5.0),
        ConfigHit::EnumChoice(0)
    );
    apply_enum_choice(&mut cfg, EnumTarget::CheatMode, first_key);
    assert_eq!(cfg.cheat_mode, CheatMode::True);

    // New upstream fields roundtrip cleanly through TOML
    cfg.recipe_book_action = RecipeBookAction::ToggleVisibility;
    cfg.emi_buttons_anchor = EmiButtonAnchor::SearchRight;
    cfg.emi_buttons_offset = [12, -8];
    cfg.inventory_search_highlight = InventoryHighlightStyle::Outline;
    cfg.recipe_screenshot_button = true;
    cfg.recipe_screenshot_scale = 3;
    let parsed = EmiConfig::from_text(&cfg.to_text());
    assert_eq!(parsed.recipe_book_action, RecipeBookAction::ToggleVisibility);
    assert_eq!(parsed.emi_buttons_anchor, EmiButtonAnchor::SearchRight);
    assert_eq!(parsed.emi_buttons_offset, [12, -8]);
    assert_eq!(parsed.inventory_search_highlight, InventoryHighlightStyle::Outline);
    assert!(parsed.recipe_screenshot_button);
    assert_eq!(parsed.recipe_screenshot_scale, 3);
}

#[test]
fn recipe_screenshot_crops_scales_and_sanitizes_filenames() {
    use emi_core::screenshot::{crop_and_scale_rgba, recipe_screenshot_filename};

    // Build a 16x16 framebuffer representing an 8x8 GUI (2x scale).
    // Fill GUI rect [2, 2, 4, 3] (fb pixels [4..12, 4..10]) with bright red (255, 0, 0, 255).
    let mut fb = vec![0u8; 16 * 16 * 4];
    for y in 4..10 {
        for x in 4..12 {
            let i = (y * 16 + x) * 4;
            fb[i..i + 4].copy_from_slice(&[255, 0, 0, 255]);
        }
    }

    // scale = 0 -> native framebuffer crop (8x6), all red
    let (w0, h0, px0) = crop_and_scale_rgba(16, 16, &fb, [2.0, 2.0, 4.0, 3.0], [8.0, 8.0], 0).unwrap();
    assert_eq!((w0, h0), (8, 6));
    assert!(px0.chunks_exact(4).all(|c| c == [255, 0, 0, 255]));

    // scale = 3 -> nearest-neighbor scaled to 12x9 (4*3 x 3*3), all red
    let (w3, h3, px3) = crop_and_scale_rgba(16, 16, &fb, [2.0, 2.0, 4.0, 3.0], [8.0, 8.0], 3).unwrap();
    assert_eq!((w3, h3), (12, 9));
    assert!(px3.chunks_exact(4).all(|c| c == [255, 0, 0, 255]));

    // Filename sanitization matches EmiScreenshotRecorder
    assert_eq!(
        recipe_screenshot_filename("minecraft:brewing/potion_water_nether_wart", 0),
        "emi/minecraft_brewing_potion_water_nether_wart.png"
    );
    assert_eq!(recipe_screenshot_filename("minecraft:oak_planks", 2), "emi/minecraft_oak_planks_2.png");
}

#[test]
fn emi_pack_data_loaders_apply_aliases_stacks_defaults_exclusions_filters_and_additions() {
    use emi_core::bom::DefaultRecipes;
    use emi_core::data::EmiPackData;
    use emi_core::search::{SearchItem, SearchQuery};

    let mut pack = EmiPackData::default();
    pack.parse_aliases_json(
        r#"{"aliases":[{"stacks":["item:minecraft:crafting_table"],"text":["workbench","crafter bench"]}]}"#,
    );
    pack.parse_index_stacks_json(
        r#"{"added":[{"stack":"item:minecraft:barrier","after":"item:minecraft:crafting_table"}],"removed":["item:minecraft:dirt"],"filters":["/^minecraft:command_/"]}"#,
    );
    pack.parse_recipe_defaults_json(r#"{"added":["minecraft:oak_planks"]}"#);
    pack.parse_tag_exclusions_json(r#"{"exclusions":["minecraft:hidden_tag"]}"#);
    pack.parse_category_properties_json(r#"{"minecraft:smelting":{"order":-10,"sort":"identifier"}}"#);
    pack.parse_recipe_filters_json(r#"{"filters":[{"id":"minecraft:drop_me"}]}"#);
    pack.parse_recipe_addition_json(
        "emi:oak_info",
        r#"{"type":"emi:info","stacks":["item:minecraft:oak_planks"],"text":["Used for building."]}"#,
    );
    pack.parse_recipe_addition_json(
        "emi:mud_wi",
        r#"{"type":"emi:world_interaction","left":"item:minecraft:dirt","right":"fluid:minecraft:water","output":"item:minecraft:mud"}"#,
    );

    // Apply to RecipeIndex
    let mk_craft = |id: &str, inp: &str, out: &str, count: u32| {
        let mut slots: [Vec<ItemEntry>; 9] = Default::default();
        slots[0] = vec![ItemEntry::plain(inp)];
        RecipeEntry {
            id: id.into(),
            category: RecipeCategory::Crafting,
            kind: RecipeKind::Crafting {
                slots,
                output: ItemEntry::with_count(out, count),
                shapeless: true,
                note: String::new(),
            },
            transferable: true,
            supports_tree: true,
        }
    };
    let mut tags = BTreeMap::new();
    tags.insert("minecraft:hidden_tag".into(), vec!["minecraft:oak_planks".into()]);
    tags.insert("minecraft:planks".into(), vec!["minecraft:oak_planks".into()]);
    let mut index = RecipeIndex::new(
        vec![
            mk_craft("minecraft:oak_planks", "minecraft:oak_log", "minecraft:oak_planks", 4),
            mk_craft("minecraft:drop_me", "minecraft:stone", "minecraft:oak_planks", 1),
            RecipeEntry {
                id: "minecraft:smelt_oak".into(),
                category: RecipeCategory::Smelting,
                kind: RecipeKind::Cooking {
                    input: vec![ItemEntry::plain("minecraft:oak_log")],
                    output: ItemEntry::plain("minecraft:oak_planks"),
                    experience: Some(0.1),
                    ticks: Some(200),
                    infini_burn: false,
                },
                transferable: true,
                supports_tree: true,
            },
        ],
        tags.clone(),
    );
    index.apply_pack_data(&pack);

    // Recipe filter removed `minecraft:drop_me`; additions added Info + WorldInteraction
    assert!(index.get_by_id("minecraft:drop_me").is_none());
    assert!(index.get_by_id("emi:/generated/oak_info").is_some());
    assert!(index.get_by_id("emi:/generated/mud_wi").is_some());
    // Excluded tag removed
    assert!(!index.tags.contains_key("minecraft:hidden_tag"));
    assert!(index.tags.contains_key("minecraft:planks"));
    // Category property order=-10 moved Smelting ahead of Crafting!
    let tabs = index.recipes_for(&ItemEntry::plain("minecraft:oak_planks"));
    assert_eq!(tabs[0].category, RecipeCategory::Smelting);

    // Defaults applied
    let mut defaults = DefaultRecipes::default();
    pack.apply_to_defaults(&mut defaults, &index.recipes);
    assert_eq!(
        defaults.by_output.get(&StackKey::plain("minecraft:oak_planks")).map(String::as_str),
        Some("minecraft:oak_planks")
    );

    // Index stacks + aliases applied
    let mut items = vec![
        (
            ItemEntry::plain("minecraft:crafting_table"),
            SearchItem::new(StackKey::plain("minecraft:crafting_table"), "Crafting Table", &[]),
        ),
        (ItemEntry::plain("minecraft:dirt"), SearchItem::new(StackKey::plain("minecraft:dirt"), "Dirt", &[])),
        (
            ItemEntry::plain("minecraft:command_block"),
            SearchItem::new(StackKey::plain("minecraft:command_block"), "Command Block", &[]),
        ),
    ];
    pack.apply_to_items(&mut items, &index.tags, &|k| k.to_owned());
    let ids: Vec<&str> = items.iter().map(|(e, _)| e.id.as_str()).collect();
    assert_eq!(ids, vec!["minecraft:crafting_table", "minecraft:barrier"]);
    let q = SearchQuery::parse("workbench");
    assert!(q.matches(&items[0].1, false));
}

#[test]
fn multiplayer_emi_packets_roundtrip_and_reject_malformed_bytes() {
    use emi_core::net::{ChessAction, ChessPacket, CommandPacket, CreateItemPacket, EmiCommandKind, PingPacket};

    let ping = PingPacket { cheat_allowed: true };
    assert_eq!(PingPacket::decode(&ping.encode()), Some(ping));

    let create = CreateItemPacket {
        mode: 0,
        item_id: "minecraft:potion".into(),
        count: 1,
        components_json: r#"{"minecraft:potion_contents":{"potion":"minecraft:water"}}"#.into(),
    };
    assert_eq!(CreateItemPacket::decode(&create.encode()), Some(create));
    assert!(CreateItemPacket::decode(&[0, 0, 0, 0, 0]).is_none()); // count == 0 rejected

    let cmd = CommandPacket { kind: EmiCommandKind::TreeGoal, arg: "minecraft:piston".into() };
    assert_eq!(CommandPacket::decode(&cmd.encode()), Some(cmd));

    let chess = ChessPacket { peer_name: "Steve".into(), action: ChessAction::Move { from: 12, to: 28, promo: 0 } };
    assert_eq!(ChessPacket::decode(&chess.encode()), Some(chess));
}

#[test]
fn recipe_book_button_rect_matches_horizon_vanilla_screens() {
    use emi_core::sidebar::recipe_book_button_rect;

    assert_eq!(recipe_book_button_rect("inventory", None, 232.0, 360.0), Some([336.0, 158.0, 20.0, 18.0]));
    assert_eq!(
        recipe_book_button_rect("inventory", Some("minecraft:crafting"), 232.0, 360.0),
        Some([237.0, 131.0, 20.0, 18.0])
    );
    assert_eq!(
        recipe_book_button_rect("inventory", Some("minecraft:furnace"), 232.0, 360.0),
        Some([252.0, 131.0, 20.0, 18.0])
    );
    assert_eq!(recipe_book_button_rect("creative", None, 222.0, 360.0), None);
}

#[test]
fn effect_location_variants_and_bom_zoom_scale_node_icons() {
    use std::collections::HashMap;

    use emi_core::bom::DefaultRecipes;
    use emi_core::config::{EffectLocation, EmiConfig};
    use emi_core::layout::{RecipeScreenOpts, compute_layout_full};

    assert_eq!(EmiConfig::default().effect_location, EffectLocation::Top);
    for raw in ["top", "left_compressed", "right_compressed", "left", "right", "hidden"] {
        let parsed = EffectLocation::parse(raw).expect(raw);
        assert_eq!(parsed.as_str(), raw);
    }

    let planks = RecipeEntry {
        id: "minecraft:oak_planks".into(),
        category: RecipeCategory::Crafting,
        kind: RecipeKind::Crafting {
            shapeless: true,
            slots: std::array::from_fn(
                |i| if i == 0 { vec![ItemEntry::plain("minecraft:oak_log")] } else { Vec::new() },
            ),
            output: ItemEntry::with_count("minecraft:oak_planks", 4),
            note: String::new(),
        },
        transferable: true,
        supports_tree: true,
    };
    let index = RecipeIndex::new(vec![planks.clone()], BTreeMap::new());
    let state = RecipeScreenState::bom(planks.clone());
    let bom = compute_bom(&index, &planks, 1, &HashMap::new()).unwrap();

    let zoom_out = compute_layout_full(
        &state,
        640.0,
        360.0,
        None,
        Some(&bom),
        None,
        &DefaultRecipes::default(),
        RecipeScreenOpts { bom_zoom: -2, ..RecipeScreenOpts::default() },
    );
    let zoom_norm = compute_layout_full(
        &state,
        640.0,
        360.0,
        None,
        Some(&bom),
        None,
        &DefaultRecipes::default(),
        RecipeScreenOpts { bom_zoom: 0, ..RecipeScreenOpts::default() },
    );
    let zoom_in = compute_layout_full(
        &state,
        640.0,
        360.0,
        None,
        Some(&bom),
        None,
        &DefaultRecipes::default(),
        RecipeScreenOpts { bom_zoom: 2, ..RecipeScreenOpts::default() },
    );
    let bom_out = zoom_out.bom.unwrap();
    let bom_norm = zoom_norm.bom.unwrap();
    let bom_in = zoom_in.bom.unwrap();
    let s_out = bom_out.tree_nodes[0].icon_size;
    let s_norm = bom_norm.tree_nodes[0].icon_size;
    let s_in = bom_in.tree_nodes[0].icon_size;
    assert!(s_out < s_norm && s_norm < s_in, "expected scaled BoM icons: {s_out} < {s_norm} < {s_in}");
    assert_eq!(s_norm, 16.0);
    assert!(bom_out.zoom_scale < bom_norm.zoom_scale && bom_norm.zoom_scale < bom_in.zoom_scale);
    assert_eq!(bom_norm.zoom_scale, 1.0);
    assert!(bom_out.raw_slots[0].0[2] < bom_norm.raw_slots[0].0[2]);
    assert!(bom_norm.raw_slots[0].0[2] < bom_in.raw_slots[0].0[2]);
    assert!(bom_out.crafting_mode_button[2] < bom_norm.crafting_mode_button[2]);
    assert!(bom_norm.crafting_mode_button[2] < bom_in.crafting_mode_button[2]);
}

#[test]
fn micro_text_formatting_and_glyph_layout_match_upstream() {
    use emi_core::config::FluidUnit;
    use emi_core::micro_text::{format_quantity, format_volume, layout_micro_text, measure, micro_char};

    assert_eq!(measure("0"), 5);
    assert_eq!(measure("64"), 9);
    assert_eq!(measure(".5B"), 11);
    assert_eq!(measure("1.2k"), 15);
    assert_eq!(measure("12.4k"), 19);

    assert_eq!(format_quantity(64, 18), "64");
    assert_eq!(format_quantity(999, 18), "999");
    assert_eq!(format_quantity(1250, 18), "1.2k");
    assert_eq!(format_quantity(1250, 20), "1.25k");
    assert_eq!(format_quantity(12_400, 18), "12k");
    assert_eq!(format_quantity(12_400, 20), "12.4k");
    assert_eq!(format_quantity(1_500_000, 18), "1.5M");
    assert_eq!(format_quantity(999_999, 4), "+");

    assert_eq!(format_volume(50, FluidUnit::Millibuckets, 18), "50mB");
    assert_eq!(format_volume(500, FluidUnit::Millibuckets, 18), ".5B");
    assert_eq!(format_volume(1000, FluidUnit::Millibuckets, 18), "1B");
    assert_eq!(format_volume(1250, FluidUnit::Millibuckets, 18), "1.2B");
    assert_eq!(format_volume(1000, FluidUnit::Liters, 18), "1L");
    assert_eq!(format_volume(250, FluidUnit::Liters, 18), ".25L");
    assert_eq!(format_volume(1000, FluidUnit::Droplets, 18), "81kd");

    let (w, glyphs) = layout_micro_text("1.2k");
    assert_eq!(w, 15);
    assert_eq!(glyphs.len(), 4);
    assert_eq!(glyphs[0].x_offset, 0);
    assert_eq!(glyphs[1].x_offset, 4);
    assert_eq!(glyphs[2].x_offset, 6);
    assert_eq!(glyphs[3].x_offset, 10);
    assert_eq!(micro_char('k').unwrap().u, 3);
    assert_eq!(micro_char('k').unwrap().v, 14);
}
