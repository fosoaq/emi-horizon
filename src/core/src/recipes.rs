//! Recipe indexing, shaped-grid normalization, lookup, and EMI-parity sorting.

use std::collections::{BTreeMap, HashMap};

use crate::data::{CategoryProperties, CategorySort, EmiPackData, category_canonical_id};
use crate::model::{CategoryTab, ItemEntry, RecipeCategory, RecipeEntry, RecipeKind};

/// Normalize a shaped crafting recipe (`width x height`) into EMI's 3x3 grid (`[Vec<ItemEntry>; 9]`).
///
/// Matches `EmiShapedRecipe.padIngredients` + `EmiCraftingRecipe.addWidgets`:
/// - Pads to 3x3 (`row * 3 + col`).
/// - If the recipe is 1 column wide (`width == 1`), centers it horizontally into column 1.
/// - If the recipe is 1 row tall (`height == 1`), centers it vertically into row 1.
pub fn normalize_shaped_grid(width: usize, height: usize, raw_slots: Vec<Vec<ItemEntry>>) -> [Vec<ItemEntry>; 9] {
    let mut padded: [Vec<ItemEntry>; 9] = std::array::from_fn(|_| Vec::new());
    let w = width.min(3);
    let h = height.min(3);
    for r in 0..h {
        for c in 0..w {
            let src_idx = r * width + c;
            if let Some(slot) = raw_slots.get(src_idx) {
                padded[r * 3 + c] = slot.clone();
            }
        }
    }

    // Center 1-wide recipes horizontally and 1-tall recipes vertically, exactly as
    // `EmiCraftingRecipe.addWidgets` (`canFit(1, 3)` / `canFit(3, 1)`).
    let fits_1x3 = (0..9).all(|i| padded[i].is_empty() || (i % 3) < 1);
    let fits_3x1 = (0..9).all(|i| padded[i].is_empty() || (i / 3) < 1);
    let col_shift = if fits_1x3 { 1 } else { 0 };
    let row_shift = if fits_3x1 { 1 } else { 0 };

    if col_shift == 0 && row_shift == 0 {
        return padded;
    }

    let mut centered: [Vec<ItemEntry>; 9] = std::array::from_fn(|_| Vec::new());
    for r in 0..3 {
        for c in 0..3 {
            let nr = r + row_shift;
            let nc = c + col_shift;
            if nr < 3 && nc < 3 {
                centered[nr * 3 + nc] = std::mem::take(&mut padded[r * 3 + c]);
            }
        }
    }
    centered
}

/// Normalize a shapeless recipe's ingredient list into a 3x3 grid (filling slots 0..N).
pub fn normalize_shapeless_grid(raw_slots: Vec<Vec<ItemEntry>>) -> [Vec<ItemEntry>; 9] {
    let mut grid: [Vec<ItemEntry>; 9] = std::array::from_fn(|_| Vec::new());
    for (i, slot) in raw_slots.into_iter().take(9).enumerate() {
        grid[i] = slot;
    }
    grid
}

/// Extract `#namespace:tag` names referenced inside a recipe's JSON string.
pub fn extract_tag_names(json_text: &str, out: &mut Vec<String>) {
    for part in json_text.split("\"#").skip(1) {
        if let Some(name) = part.split('"').next().filter(|name| name.contains(':')) {
            if !out.iter().any(|existing| existing == name) {
                out.push(name.to_owned());
            }
        }
    }
}

/// Whether a JSON `"type"` string matches a vanilla serializer name, with or without `"minecraft:"`.
pub fn is_vanilla_type(json_type: &str, bare_name: &str) -> bool {
    json_type == bare_name || json_type.strip_prefix("minecraft:") == Some(bare_name)
}

/// Complete client-side recipe & tag index built once per world / datapack reload.
#[derive(Clone, Debug, Default)]
pub struct RecipeIndex {
    pub recipes: Vec<RecipeEntry>,
    /// Item tag memberships (`"minecraft:planks"` -> `["minecraft:oak_planks", ...]`).
    pub tags: BTreeMap<String, Vec<String>>,
    /// Reverse map: item id -> tag names it belongs to (sorted).
    pub item_tags: HashMap<String, Vec<String>>,
    /// Optional category ordering/sorting overrides from `emi/category/properties/*.json`.
    pub category_properties: HashMap<String, CategoryProperties>,
}

impl RecipeIndex {
    pub fn new(recipes: Vec<RecipeEntry>, tags: BTreeMap<String, Vec<String>>) -> Self {
        let mut item_tags: HashMap<String, Vec<String>> = HashMap::new();
        for (tag_name, members) in &tags {
            for item_id in members {
                item_tags.entry(item_id.clone()).or_default().push(tag_name.clone());
            }
        }
        for list in item_tags.values_mut() {
            list.sort();
            list.dedup();
        }
        Self { recipes, tags, item_tags, category_properties: HashMap::new() }
    }

    /// Apply parsed EMI resource/data-pack overrides (`recipe/filters`, `recipe/additions`,
    /// `tag/exclusions`, and `category/properties`).
    pub fn apply_pack_data(&mut self, pack: &EmiPackData) {
        if !pack.recipe_filters.is_empty() {
            self.recipes.retain(|r| !pack.recipe_filters.iter().any(|f| f.matches(r)));
        }
        for add in &pack.recipe_additions {
            if !self.recipes.iter().any(|r| r.id == add.id) {
                self.recipes.push(add.clone());
            }
        }
        if !pack.tag_exclusions.global.is_empty() || !pack.tag_exclusions.by_type.is_empty() {
            self.tags.retain(|tag_id, _| !pack.tag_exclusions.is_excluded(tag_id));
            for list in self.item_tags.values_mut() {
                list.retain(|tag_id| !pack.tag_exclusions.is_excluded(tag_id));
            }
            self.item_tags.retain(|_, list| !list.is_empty());
        }
        if !pack.category_properties.is_empty() {
            self.category_properties = pack.category_properties.clone();
        }
    }

    /// Recipes that PRODUCE `picked`, grouped into EMI-ordered category tabs.
    ///
    /// Matches `EmiApi.displayRecipes`:
    /// - Returns ONLY actual recipes that output `picked` (NEVER a raw-materials tab!).
    /// - Categories are ordered identically to `VanillaPlugin` (Crafting -> Smelting -> Blasting ->
    ///   Smoking -> Campfire -> Stonecutting -> Smithing -> Brewing -> Modded).
    /// - Recipes inside each tab are sorted deterministically like `EmiRecipeSorting`.
    pub fn recipes_for(&self, picked: &ItemEntry) -> Vec<CategoryTab> {
        let mut by_cat: BTreeMap<RecipeCategory, Vec<RecipeEntry>> = BTreeMap::new();
        for recipe in &self.recipes {
            if matches!(recipe.category, RecipeCategory::Tag) {
                continue;
            }
            if recipe.matches_output(picked) {
                by_cat.entry(recipe.category.clone()).or_default().push(recipe.clone());
            }
        }
        finalize_tabs(by_cat, None, &self.category_properties)
    }

    /// Recipes that USE `picked` (as an input ingredient OR as a workstation), grouped into
    /// EMI-ordered category tabs, plus any tags containing `picked` in a final Tags tab.
    ///
    /// Matches `EmiApi.displayUses`:
    /// - Includes recipes taking `picked` as an input.
    /// - Includes workstation recipes if `picked` is a workstation (e.g. Furnace, Crafting Table).
    /// - Sorts input-matched recipes by `smallest_presence` first so exact-item uses appear before
    ///   generic tag uses!
    pub fn uses_for(&self, picked: &ItemEntry) -> Vec<CategoryTab> {
        let mut by_cat: BTreeMap<RecipeCategory, Vec<RecipeEntry>> = BTreeMap::new();
        for recipe in &self.recipes {
            if matches!(recipe.category, RecipeCategory::Tag) {
                continue;
            }
            let as_input = recipe.matches_input(picked);
            let as_workstation =
                picked.components.is_empty() && recipe.category.workstations().iter().any(|ws| ws == &picked.id);
            if as_input || as_workstation {
                by_cat.entry(recipe.category.clone()).or_default().push(recipe.clone());
            }
        }
        let mut tabs = finalize_tabs(by_cat, Some(picked), &self.category_properties);

        // Append Tags tab at the end of Uses if this item belongs to known tags.
        if let Some(tag_names) = self.item_tags.get(&picked.id) {
            let tag_views: Vec<RecipeEntry> = tag_names
                .iter()
                .filter_map(|tag| {
                    let members = self.tags.get(tag)?;
                    if members.is_empty() {
                        return None;
                    }
                    Some(RecipeEntry {
                        id: format!("emi:tag/{tag}"),
                        category: RecipeCategory::Tag,
                        kind: RecipeKind::Tag {
                            tag_name: tag.clone(),
                            members: members.iter().map(ItemEntry::plain).collect(),
                        },
                        transferable: false,
                        supports_tree: false,
                    })
                })
                .collect();
            if !tag_views.is_empty() {
                tabs.push(CategoryTab { category: RecipeCategory::Tag, recipes: tag_views });
            }
        }
        tabs
    }

    /// All recipes performed at `workstation_id` (exact port of `EmiApi.displayRecipesForWorkstation`).
    pub fn recipes_for_workstation(&self, workstation_id: &str) -> Vec<CategoryTab> {
        let mut by_cat: BTreeMap<RecipeCategory, Vec<RecipeEntry>> = BTreeMap::new();
        for recipe in &self.recipes {
            if recipe.category.workstations().iter().any(|ws| ws == workstation_id) {
                by_cat.entry(recipe.category.clone()).or_default().push(recipe.clone());
            }
        }
        finalize_tabs(by_cat, None, &self.category_properties)
    }

    /// All recipes across all categories (exact port of `EmiApi.displayAllRecipes`).
    pub fn all_recipes(&self) -> Vec<CategoryTab> {
        let mut by_cat: BTreeMap<RecipeCategory, Vec<RecipeEntry>> = BTreeMap::new();
        for recipe in &self.recipes {
            if !matches!(recipe.category, RecipeCategory::Tag) {
                by_cat.entry(recipe.category.clone()).or_default().push(recipe.clone());
            }
        }
        finalize_tabs(by_cat, None, &self.category_properties)
    }

    /// Recipes that PRODUCE `fluid_id` (fluid containers, modded fluid machines, world interactions).
    pub fn recipes_for_fluid(&self, fluid_id: &str) -> Vec<CategoryTab> {
        let mut by_cat: BTreeMap<RecipeCategory, Vec<RecipeEntry>> = BTreeMap::new();
        for recipe in &self.recipes {
            if matches!(recipe.category, RecipeCategory::Tag) {
                continue;
            }
            if recipe.matches_fluid_output(fluid_id) {
                by_cat.entry(recipe.category.clone()).or_default().push(recipe.clone());
            }
        }
        finalize_tabs(by_cat, None, &self.category_properties)
    }

    /// Recipes that USE `fluid_id` as a fluid input.
    pub fn uses_for_fluid(&self, fluid_id: &str) -> Vec<CategoryTab> {
        let mut by_cat: BTreeMap<RecipeCategory, Vec<RecipeEntry>> = BTreeMap::new();
        for recipe in &self.recipes {
            if matches!(recipe.category, RecipeCategory::Tag) {
                continue;
            }
            if recipe.matches_fluid_input(fluid_id) {
                by_cat.entry(recipe.category.clone()).or_default().push(recipe.clone());
            }
        }
        finalize_tabs(by_cat, None, &self.category_properties)
    }

    /// Look up all members of a specific tag (`EmiTagRecipe`).
    pub fn tag_recipes(&self, tag_name: &str) -> Vec<CategoryTab> {
        let Some(members) = self.tags.get(tag_name).filter(|m| !m.is_empty()) else {
            return Vec::new();
        };
        vec![CategoryTab {
            category: RecipeCategory::Tag,
            recipes: vec![RecipeEntry {
                id: format!("emi:tag/{tag_name}"),
                category: RecipeCategory::Tag,
                kind: RecipeKind::Tag {
                    tag_name: tag_name.to_owned(),
                    members: members.iter().map(ItemEntry::plain).collect(),
                },
                transferable: false,
                supports_tree: false,
            }],
        }]
    }

    /// Look up a single recipe by its id.
    pub fn get_by_id(&self, id: &str) -> Option<&RecipeEntry> {
        self.recipes.iter().find(|r| r.id == id)
    }

    /// Return crafting recipes that produce `item_id` (used by default BoM auto-expansion).
    pub fn crafting_recipes_producing(&self, item_id: &str) -> Vec<&RecipeEntry> {
        self.recipes
            .iter()
            .filter(|r| {
                r.supports_tree
                    && matches!(r.category, RecipeCategory::Crafting)
                    && r.primary_output().is_some_and(|out| out.id == item_id && out.components.is_empty())
            })
            .collect()
    }

    /// Return all tree-eligible recipes (crafting, smelting, blasting, smoking, campfire,
    /// stonecutting, smithing, brewing) that produce `picked`, ordered by EMI category priority.
    pub fn tree_recipes_producing(&self, picked: &ItemEntry) -> Vec<&RecipeEntry> {
        let mut list: Vec<&RecipeEntry> = self
            .recipes
            .iter()
            .filter(|r| r.supports_tree && !matches!(r.category, RecipeCategory::Tag) && r.matches_output(picked))
            .collect();
        list.sort_by(|a, b| a.category.cmp(&b.category).then_with(|| a.id.cmp(&b.id)));
        list
    }

    /// Recipes producing any item in `candidates` (used by the Recipe Tree resolution picker when
    /// resolving a tag ingredient like `#minecraft:planks`). Deduplicated by recipe id.
    pub fn recipes_for_candidates(&self, candidates: &[ItemEntry]) -> Vec<CategoryTab> {
        if candidates.len() == 1 {
            return self.recipes_for(&candidates[0]);
        }
        let mut by_cat: BTreeMap<RecipeCategory, Vec<RecipeEntry>> = BTreeMap::new();
        let mut seen = std::collections::HashSet::new();
        for recipe in &self.recipes {
            if matches!(recipe.category, RecipeCategory::Tag) {
                continue;
            }
            if candidates.iter().any(|cand| recipe.matches_output(cand)) && seen.insert(recipe.id.clone()) {
                by_cat.entry(recipe.category.clone()).or_default().push(recipe.clone());
            }
        }
        finalize_tabs(by_cat, None, &self.category_properties)
    }

    /// Find the vanilla/Horizon stonecutter button index (`0..N`) for `recipe_id` when `input_id`
    /// is placed in slot 0 of a stonecutter menu (`StonecutterMenu` iterates stonecutting recipes
    /// in load order).
    pub fn stonecutter_button_index(&self, input_id: &str, recipe_id: &str) -> Option<i32> {
        let probe = ItemEntry::plain(input_id);
        let mut idx = 0i32;
        for recipe in &self.recipes {
            if !matches!(recipe.category, RecipeCategory::Stonecutting) {
                continue;
            }
            if recipe.matches_input(&probe) {
                if recipe.id == recipe_id {
                    return Some(idx);
                }
                idx += 1;
            }
        }
        None
    }

    /// Recipes craftable right now from `inventory` (used by `SidebarType::Craftables`).
    /// When `open_station` is `Some`, filters to recipes supported by that station (plus player 2x2/3x3
    /// crafting on inventory/crafting table), deduplicated by output identity.
    pub fn craftable_recipes(
        &self,
        inventory: &HashMap<crate::model::StackKey, u32>,
        open_station: Option<crate::transfer::StationMenu>,
    ) -> Vec<(ItemEntry, String)> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for recipe in &self.recipes {
            if !recipe.supports_tree {
                continue;
            }
            let station_ok = match open_station {
                Some(station) => station.supports_category(&recipe.category),
                None => matches!(recipe.category, RecipeCategory::Crafting),
            };
            if !station_ok {
                continue;
            }
            if !crate::bom::can_craft_recipe(recipe, inventory) {
                continue;
            }
            if let Some(primary) = recipe.primary_output() {
                let key = primary.identity();
                if seen.insert(key) {
                    out.push((primary.clone(), recipe.id.clone()));
                }
            }
        }
        out.sort_by(|a, b| a.0.id.cmp(&b.0.id).then_with(|| a.1.cmp(&b.1)));
        out
    }

    /// All tree-capable recipes in the index (for `Ctrl+R` random recipe tree).
    pub fn tree_recipes_all(&self) -> Vec<&RecipeEntry> {
        self.recipes.iter().filter(|r| r.supports_tree && r.primary_output().is_some()).collect()
    }
}

fn first_input_id(recipe: &RecipeEntry) -> &str {
    recipe.input_slots().into_iter().find_map(|slot| slot.first().map(|s| s.id.as_str())).unwrap_or("")
}

fn first_output_id(recipe: &RecipeEntry) -> &str {
    recipe.primary_output().map_or("", |s| s.id.as_str())
}

fn finalize_tabs(
    by_cat: BTreeMap<RecipeCategory, Vec<RecipeEntry>>,
    uses_context: Option<&ItemEntry>,
    props: &HashMap<String, CategoryProperties>,
) -> Vec<CategoryTab> {
    let mut tabs: Vec<(i32, usize, CategoryTab)> = by_cat
        .into_iter()
        .filter(|(_, list)| !list.is_empty())
        .enumerate()
        .map(|(orig_idx, (category, mut recipes))| {
            let cat_id = category_canonical_id(&category);
            let cat_prop = props.get(&cat_id);
            let order = cat_prop.and_then(|p| p.order).unwrap_or(0);
            if let Some(picked) = uses_context {
                // `EmiApi.pruneUses`: sort by smallest presence first, then canonical category order.
                recipes.sort_by(|a, b| {
                    a.smallest_presence(picked)
                        .cmp(&b.smallest_presence(picked))
                        .then_with(|| first_output_id(a).cmp(first_output_id(b)))
                        .then_with(|| a.id.cmp(&b.id))
                });
            } else if let Some(sort_override) = cat_prop.and_then(|p| p.sort) {
                match sort_override {
                    CategorySort::None => {}
                    CategorySort::InputThenOutput => {
                        recipes.sort_by(|a, b| {
                            first_input_id(a)
                                .cmp(first_input_id(b))
                                .then_with(|| first_output_id(a).cmp(first_output_id(b)))
                                .then_with(|| a.id.cmp(&b.id))
                        });
                    }
                    CategorySort::OutputThenInput => {
                        recipes.sort_by(|a, b| {
                            first_output_id(a)
                                .cmp(first_output_id(b))
                                .then_with(|| first_input_id(a).cmp(first_input_id(b)))
                                .then_with(|| a.id.cmp(&b.id))
                        });
                    }
                    CategorySort::Identifier => {
                        recipes.sort_by(|a, b| a.id.cmp(&b.id));
                    }
                }
            } else {
                match category {
                    RecipeCategory::Stonecutting | RecipeCategory::Smithing => {
                        // `EmiRecipeSorting.compareInputThenOutput()`
                        recipes.sort_by(|a, b| {
                            first_input_id(a)
                                .cmp(first_input_id(b))
                                .then_with(|| first_output_id(a).cmp(first_output_id(b)))
                                .then_with(|| a.id.cmp(&b.id))
                        });
                    }
                    RecipeCategory::Fuel => {
                        // Sort fuels descending by burn time (matching `EmiFuelRecipe`)
                        recipes.sort_by(|a, b| {
                            let ba = match &a.kind {
                                RecipeKind::Fuel { burn_ticks, .. } => *burn_ticks,
                                _ => 0,
                            };
                            let bb = match &b.kind {
                                RecipeKind::Fuel { burn_ticks, .. } => *burn_ticks,
                                _ => 0,
                            };
                            bb.cmp(&ba).then_with(|| a.id.cmp(&b.id))
                        });
                    }
                    RecipeCategory::Composting => {
                        // Sort compostables descending by compost chance
                        recipes.sort_by(|a, b| {
                            let ca = match &a.kind {
                                RecipeKind::Composting { chance, .. } => (*chance * 1000.0) as u32,
                                _ => 0,
                            };
                            let cb = match &b.kind {
                                RecipeKind::Composting { chance, .. } => (*chance * 1000.0) as u32,
                                _ => 0,
                            };
                            cb.cmp(&ca).then_with(|| a.id.cmp(&b.id))
                        });
                    }
                    _ => {
                        // `EmiRecipeSorting.compareOutputThenInput()`
                        recipes.sort_by(|a, b| {
                            first_output_id(a)
                                .cmp(first_output_id(b))
                                .then_with(|| first_input_id(a).cmp(first_input_id(b)))
                                .then_with(|| a.id.cmp(&b.id))
                        });
                    }
                }
            }
            (order, orig_idx, CategoryTab { category, recipes })
        })
        .collect();
    tabs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    tabs.into_iter().map(|(_, _, tab)| tab).collect()
}
