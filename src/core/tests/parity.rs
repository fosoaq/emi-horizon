//! Comprehensive parity test harness verifying `emi-core` against original EMI
//! (https://github.com/emilyploszaj/emi, branch 1.21, MIT).

use std::collections::{BTreeMap, HashMap};

use emi_core::bom::{can_craft_recipe, compute_bom, missing_slots};
use emi_core::history::History;
use emi_core::layout::{
    compute_layout, hit_test, HitTarget, RecipeScreenState, MIN_WIDTH, TAB_PAGE_SIZE,
    TAB_SELECTED_LIFT,
};
use emi_core::model::{
    format_give_command, format_mod_name, ItemEntry, RecipeCategory, RecipeEntry, RecipeKind,
    StackKey,
};
use emi_core::recipes::{
    extract_tag_names, is_vanilla_type, normalize_shaped_grid, normalize_shapeless_grid,
    RecipeIndex,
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
            slots: normalize_shaped_grid(
                2,
                2,
                vec![planks_slot(), planks_slot(), planks_slot(), planks_slot()],
            ),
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
    let water = ItemEntry::with_components(
        "minecraft:potion",
        1,
        "[minecraft:potion_contents={potion:\"minecraft:water\"}]",
    );
    let awkward = ItemEntry::with_components(
        "minecraft:potion",
        1,
        "[minecraft:potion_contents={potion:\"minecraft:awkward\"}]",
    );
    let swiftness = ItemEntry::with_components(
        "minecraft:potion",
        1,
        "[minecraft:potion_contents={potion:\"minecraft:swiftness\"}]",
    );
    let healing = ItemEntry::with_components(
        "minecraft:potion",
        1,
        "[minecraft:potion_contents={potion:\"minecraft:healing\"}]",
    );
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
        vec![
            "minecraft:oak_planks".into(),
            "minecraft:spruce_planks".into(),
            "minecraft:birch_planks".into(),
        ],
    );
    tags.insert(
        "minecraft:logs".into(),
        vec!["minecraft:oak_log".into(), "minecraft:spruce_log".into()],
    );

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
    assert_eq!(
        iron_cats,
        vec![RecipeCategory::Crafting, RecipeCategory::Smelting, RecipeCategory::Blasting]
    );

    // Cooked Beef: Smelting -> Smoking -> CampfireCooking (NOT Campfire first!)
    let beef_tabs = index.recipes_for(&ItemEntry::plain("minecraft:cooked_beef"));
    let beef_cats: Vec<_> = beef_tabs.iter().map(|t| t.category.clone()).collect();
    assert_eq!(
        beef_cats,
        vec![RecipeCategory::Smelting, RecipeCategory::Smoking, RecipeCategory::CampfireCooking]
    );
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
        assert!(
            x + w <= rp_left - 4.0,
            "at {sw}x{sh}: panel right edge {} overlaps right sidebar at {rp_left}",
            x + w
        );

        // MUST be positioned near the top with top tabs completely visible on screen!
        assert!(y >= 28.0, "y={y} must leave headroom for top tabs");
        assert!(y <= (sh * 0.16).max(28.0) + 1.0, "y={y} drifted too far down on {sw}x{sh}");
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
    let layout = compute_layout(&state, 640.0, 360.0, Some(460.0), None);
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
    assert!(matches!(
        hit_test(&layout, fill[0] + 2.0, fill[1] + 2.0),
        HitTarget::FillButton { recipe_index: 0, .. }
    ));

    let tree = layout.recipes[0].tree_button.unwrap();
    assert_eq!(
        hit_test(&layout, tree[0] + 2.0, tree[1] + 2.0),
        HitTarget::TreeButton { recipe_index: 0 }
    );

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
    let leftover_map: HashMap<String, u32> =
        pick_bom.leftovers.iter().map(|(e, c)| (e.id.clone(), *c)).collect();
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
    let oak_planks = SearchItem::new(
        StackKey::plain("minecraft:oak_planks"),
        "Oak Planks",
        &["minecraft:planks".into()],
    );
    let wooden_pick = SearchItem::new(
        StackKey::plain("minecraft:wooden_pickaxe"),
        "Wooden Pickaxe",
        &["minecraft:pickaxes".into()],
    );
    let diamond_pick = SearchItem::new(
        StackKey::plain("minecraft:diamond_pickaxe"),
        "Diamond Pickaxe",
        &["minecraft:pickaxes".into()],
    );
    let modded_gear = SearchItem::new(
        StackKey::plain("create_deco:brass_cog"),
        "Brass Cog",
        &["create:cogs".into()],
    );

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
    let swift = StackKey::new(
        "minecraft:potion",
        "[minecraft:potion_contents={potion:\"minecraft:swiftness\"}]",
    );
    let heal = StackKey::new(
        "minecraft:potion",
        "[minecraft:potion_contents={potion:\"minecraft:healing\"}]",
    );
    assert_ne!(swift, heal);

    let line = swift.to_line();
    assert_eq!(StackKey::from_line(&line), Some(swift.clone()));
    assert_eq!(StackKey::from_line("minecraft:diamond"), Some(StackKey::plain("minecraft:diamond")));

    let give = format_give_command(
        &ItemEntry::with_components("minecraft:potion", 1, &swift.components),
        1,
    );
    assert_eq!(
        give,
        "/give @s minecraft:potion[minecraft:potion_contents={potion:\"minecraft:swiftness\"}] 1"
    );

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

    // At 640x360 with right panel starting at 416, BoM panel (w=196) must not overlap right panel!
    let layout = compute_layout(&state, 640.0, 360.0, Some(416.0), Some(&report));
    assert!(
        layout.panel[0] + layout.panel[2] <= 412.0,
        "BoM panel right edge {} must stay clear of right sidebar at 416",
        layout.panel[0] + layout.panel[2]
    );

    let bom = layout.bom.as_ref().unwrap();
    assert_eq!(hit_test(&layout, bom.back_button[0] + 2.0, bom.back_button[1] + 2.0), HitTarget::BomBack);
    assert_eq!(hit_test(&layout, bom.batch_minus[0] + 2.0, bom.batch_minus[1] + 2.0), HitTarget::BomBatchDelta(-1));
    assert_eq!(hit_test(&layout, bom.batch_plus[0] + 2.0, bom.batch_plus[1] + 2.0), HitTarget::BomBatchDelta(1));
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

