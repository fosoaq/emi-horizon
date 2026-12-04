//! Recipes for a stack: the ones that make it and the ones that use it, grouped into tabs by station.

use std::collections::HashMap;

use mod_api::prelude::*;
use mod_api::{ClientHost, Identifier, Ingredient, ItemKey, ItemStack, Recipe, RecipeLayout, RecipeResult, RecipeRule, RecipeView, Stack};

use crate::ID;

/// One tab: the station's icon, the views and the recipe id of each view.
pub struct Tab {
    icon: Stack,
    views: Vec<RecipeView>,
    ids: Vec<String>,
}

/// The recipe page the panel shows: a title, one tab per station and the views of every tab.
pub struct Page {
    title: String,
    tabs: Vec<Tab>,
    tab: u32,
}

fn stack(host: &dyn ClientHost, id: &str) -> Option<Stack> {
    let key = host.item_key(&Identifier::try_from(id.to_owned()).ok()?)?;
    Some(Stack { item: key, count: 1, components: String::new() })
}

fn stacks(host: &dyn ClientHost, ingredient: &Ingredient) -> Vec<Stack> {
    let mut ids: Vec<&String> = if ingredient.order.is_empty() { ingredient.items.iter().collect() } else { ingredient.order.iter().collect() };
    ids.truncate(64);
    ids.into_iter().filter_map(|id| stack(host, id)).collect()
}

/// The station a recipe type is made at, as the tab's icon.
fn station(kind: &str) -> &'static str {
    match kind.strip_prefix("minecraft:").unwrap_or(kind) {
        "crafting" => "minecraft:crafting_table",
        "smelting" => "minecraft:furnace",
        "blasting" => "minecraft:blast_furnace",
        "smoking" => "minecraft:smoker",
        "campfire_cooking" => "minecraft:campfire",
        "stonecutting" => "minecraft:stonecutter",
        "smithing" => "minecraft:smithing_table",
        _ => "minecraft:barrier",
    }
}

fn plain(stack: &ItemStack) -> Stack {
    Stack { item: stack.item(), count: stack.count(), components: String::new() }
}

/// The view of a stonecutting or smithing recipe, which keep their parts in `rule`, not in the lists.
fn rule_view(host: &dyn ClientHost, rule: &RecipeRule) -> Option<RecipeView> {
    match rule {
        RecipeRule::Stonecutting { input, result } => {
            Some(RecipeView::new(RecipeLayout::Single, vec![stacks(host, input)], vec![RecipeResult::new(vec![plain(result)])]))
        }
        RecipeRule::SmithingTransform { template, base, addition, result } => {
            let optional = |slot: &Option<Ingredient>| slot.as_ref().map(|i| stacks(host, i)).unwrap_or_default();
            let made = match &result.item {
                Some(id) => stack(host, id).into_iter().map(|mut s| { s.count = result.count.max(1); s }).collect(),
                None => stacks(host, base),
            };
            Some(RecipeView::new(
                RecipeLayout::Smithing,
                vec![optional(template), stacks(host, base), optional(addition)],
                vec![RecipeResult::new(made)],
            ))
        }
        RecipeRule::SmithingTrim { template, base, addition, .. } => {
            let base = stacks(host, base);
            let mut view = RecipeView::new(
                RecipeLayout::Smithing,
                vec![stacks(host, template), base.clone(), stacks(host, addition)],
                vec![RecipeResult::new(base)],
            );
            view.note = "trim".into();
            Some(view)
        }
        _ => None,
    }
}

fn view(host: &dyn ClientHost, recipe: &Recipe) -> Option<RecipeView> {
    if let Some(rule) = &recipe.rule {
        return rule_view(host, rule);
    }
    let result = RecipeResult::new(recipe.results.iter().map(plain).collect());
    if result.stacks.is_empty() {
        return None;
    }
    match recipe.kind.as_str() {
        "minecraft:crafting" => {
            let kind = recipe.json.get("type").and_then(|t| t.as_str()).unwrap_or_default();
            if kind == "minecraft:crafting_shaped" {
                let pattern: Vec<&str> = recipe.json.get("pattern")?.as_array()?.iter().filter_map(|row| row.as_str()).collect();
                let key = recipe.json.get("key")?.as_object()?;
                let width = pattern.iter().map(|row| row.chars().count()).max()? as u32;
                let mut slots = Vec::new();
                for row in &pattern {
                    for column in 0..width as usize {
                        let cell = row.chars().nth(column).filter(|c| *c != ' ');
                        let ingredient = cell
                            .and_then(|c| key.get(&c.to_string()))
                            .and_then(|json| host.recipe_ingredient(&json.to_string()).ok().flatten());
                        slots.push(ingredient.map(|i| stacks(host, &i)).unwrap_or_default());
                    }
                }
                let mut view = RecipeView::new(RecipeLayout::Grid, slots, vec![result]);
                (view.width, view.height) = (width, pattern.len() as u32);
                view.action = Some(true);
                Some(view)
            } else {
                let slots: Vec<Vec<Stack>> = recipe.ingredients.iter().map(|i| stacks(host, i)).collect();
                let side = if slots.len() > 4 { 3 } else { 2 };
                let mut view = RecipeView::new(RecipeLayout::Grid, slots, vec![result]);
                (view.width, view.height) = (side, side);
                view.action = Some(true);
                Some(view)
            }
        }
        "minecraft:smelting" | "minecraft:blasting" | "minecraft:smoking" | "minecraft:campfire_cooking" => {
            let slots = vec![recipe.ingredients.first().map(|i| stacks(host, i)).unwrap_or_default()];
            let mut view = RecipeView::new(RecipeLayout::Cooking, slots, vec![result]);
            if let Some(ticks) = recipe.cooking_time {
                view.note = format!("{} s", ticks as f32 / 20.0);
            }
            Some(view)
        }
        _ => generic_view(host, recipe),
    }
}

/// The ingredient or result JSON of a recipe type this mod does not know, found under the usual names. A macro,
/// not a function: the JSON type belongs to the SDK's own `serde_json`, which this crate cannot name.
macro_rules! json_list {
    ($json:expr, $names:expr) => {{
        let mut found: Vec<String> = Vec::new();
        for name in $names {
            if let Some(value) = $json.get(*name) {
                match value.as_array() {
                    Some(list) => found.extend(list.iter().map(|v| v.to_string())),
                    None => found.push(value.to_string()),
                }
            }
        }
        found
    }};
}

/// A modded type's recipe laid out from its JSON: ingredients in a grid, results after the arrow.
fn generic_view(host: &dyn ClientHost, recipe: &Recipe) -> Option<RecipeView> {
    let slots: Vec<Vec<Stack>> = json_list!(recipe.json, ["ingredients", "ingredient", "inputs", "input", "item_input"].iter())
        .iter()
        .filter_map(|json| host.recipe_ingredient(json).ok().flatten())
        .map(|ingredient| stacks(host, &ingredient))
        .filter(|slot| !slot.is_empty())
        .take(9)
        .collect();
    let results: Vec<RecipeResult> = json_list!(recipe.json, ["result", "results", "output", "outputs"].iter())
        .iter()
        .filter_map(|json| host.recipe_result(json).ok().flatten())
        .take(4)
        .map(|stack| RecipeResult::new(vec![plain(&stack)]))
        .collect();
    if slots.is_empty() || results.is_empty() {
        return None;
    }
    let mut view = RecipeView::new(RecipeLayout::Grid, slots.clone(), results);
    (view.width, view.height) = (3.min(slots.len() as u32), (slots.len() as u32).div_ceil(3));
    Some(view)
}

/// Whether the view makes (`uses_it` false) or takes (true) `item`.
fn involves(view: &RecipeView, item: ItemKey, uses_it: bool) -> bool {
    if uses_it {
        view.slots.iter().flatten().any(|s| s.item == item)
    } else {
        view.results.iter().flat_map(|r| &r.stacks).any(|s| s.item == item)
    }
}

pub fn open(page: &mut Option<Page>, ids: &HashMap<ItemKey, String>, host: &mut dyn ClientHost, picked: &Stack, uses_it: bool) {
    let Some(id) = ids.get(&picked.item).cloned() else { return };
    let mut tabs: Vec<Tab> = Vec::new();
    for kind in host.recipe_types().iter() {
        let recipes = host.recipes_of_type(kind);
        let (mut views, mut found) = (Vec::new(), Vec::new());
        for recipe in recipes.iter() {
            if let Some(view) = view(host, recipe).filter(|view| involves(view, picked.item, uses_it)) {
                views.push(view);
                found.push(recipe.id.clone());
            }
        }
        let icon = match station(kind) {
            "minecraft:barrier" => host
                .recipe_book_category(kind)
                .and_then(|category| stack(host, &category.icon))
                .or_else(|| views.first().and_then(|view| view.results.first()).and_then(|r| r.stacks.first().cloned())),
            known => stack(host, known),
        };
        if let (false, Some(icon)) = (views.is_empty(), icon) {
            // Smithing's two recipe types share one table: join them into one tab.
            match tabs.iter_mut().find(|tab| tab.icon == icon) {
                Some(tab) => {
                    tab.views.extend(views);
                    tab.ids.extend(found);
                }
                None => tabs.push(Tab { icon, views, ids: found }),
            }
        }
    }
    if !uses_it && let (Some(view), Some(icon)) = (materials(host, ids, picked), stack(host, "minecraft:book")) {
        tabs.insert(0, Tab { icon, views: vec![view], ids: vec![String::new()] });
    }
    let name = crate::name_of(host, &id);
    let title = format!("{}: {}", if uses_it { "Uses" } else { "Recipes" }, if name.is_empty() { id } else { name });
    if tabs.is_empty() {
        *page = None;
        host.panel_recipes(ID, &title, Vec::new(), 0, Vec::new());
        return;
    }
    show(host, &title, &tabs, 0);
    *page = Some(Page { title, tabs, tab: 0 });
}

/// Crafting recipes by what they make, for the materials tab.
fn crafting_index(host: &dyn ClientHost) -> HashMap<ItemKey, Vec<RecipeView>> {
    let mut index: HashMap<ItemKey, Vec<RecipeView>> = HashMap::new();
    for recipe in host.recipes_of_type("minecraft:crafting").iter() {
        let Some(view) = view(host, recipe) else { continue };
        if let Some(made) = view.results.first().and_then(|r| r.stacks.first()) {
            index.entry(made.item).or_default().push(view);
        }
    }
    index
}

/// Items the materials page stops at: crafting runs both ways between a block, its ingots and its nuggets, so
/// without a stop the page would break ingots into nuggets. Heuristic by name, as vanilla's storage chains go.
fn is_base(id: &str) -> bool {
    id.ends_with("_ingot")
        || id.ends_with("_nugget")
        || matches!(
            id,
            "minecraft:diamond" | "minecraft:emerald" | "minecraft:lapis_lazuli" | "minecraft:redstone" | "minecraft:coal"
                | "minecraft:amethyst_shard" | "minecraft:quartz" | "minecraft:glowstone_dust" | "minecraft:slime_ball"
                | "minecraft:wheat" | "minecraft:string" | "minecraft:honey_bottle" | "minecraft:resin_clump"
        )
}

/// Adds the raw materials of `need` of `item` to `raw`: the first crafting recipe that does not loop back
/// through `path`, recursively; an item with no such recipe is raw.
fn expand(
    index: &HashMap<ItemKey, Vec<RecipeView>>,
    ids: &HashMap<ItemKey, String>,
    item: ItemKey,
    need: u32,
    path: &mut Vec<ItemKey>,
    raw: &mut Vec<(ItemKey, u32)>,
    budget: &mut u32,
) {
    // A work limit: a recipe web with wide recipes at every level would otherwise branch without end.
    *budget = budget.saturating_sub(1);
    let recipe = if path.len() < 8 && *budget > 0 && !is_base(ids.get(&item).map_or("", String::as_str)) {
        index.get(&item).and_then(|list| {
            list.iter().find(|view| !view.slots.iter().flatten().any(|s| path.contains(&s.item) || s.item == item))
        })
    } else {
        None
    };
    let Some(view) = recipe else {
        match raw.iter_mut().find(|(key, _)| *key == item) {
            Some((_, count)) => *count = count.saturating_add(need),
            None => raw.push((item, need)),
        }
        return;
    };
    let made = view.results.first().and_then(|r| r.stacks.first()).map_or(1, |s| s.count.max(1));
    let crafts = need.div_ceil(made);
    path.push(item);
    for slot in view.slots.iter().filter(|slot| !slot.is_empty()).take(9) {
        expand(index, ids, slot[0].item, crafts, path, raw, budget);
    }
    path.pop();
}

/// The "materials" page of `picked`: its raw materials as one recipe of slots with counts, if it is craftable.
fn materials(host: &dyn ClientHost, ids: &HashMap<ItemKey, String>, picked: &Stack) -> Option<RecipeView> {
    let index = crafting_index(host);
    index.get(&picked.item)?;
    let mut raw = Vec::new();
    expand(&index, ids, picked.item, 1, &mut Vec::new(), &mut raw, &mut 2000);
    raw.sort_by(|a, b| b.1.cmp(&a.1));
    raw.truncate(27);
    if raw.is_empty() {
        return None;
    }
    let slots: Vec<Vec<Stack>> = raw.iter().map(|(item, count)| vec![Stack { item: *item, count: *count, components: String::new() }]).collect();
    let mut view = RecipeView::new(RecipeLayout::Grid, slots, vec![RecipeResult::new(vec![Stack { item: picked.item, count: 1, components: String::new() }])]);
    (view.width, view.height) = (3, (raw.len() as u32).div_ceil(3));
    view.note = "raw materials".into();
    Some(view)
}

fn show(host: &mut dyn ClientHost, title: &str, tabs: &[Tab], tab: u32) {
    let icons = tabs.iter().map(|tab| tab.icon.clone()).collect();
    let views = tabs.get(tab as usize).map(|tab| tab.views.clone()).unwrap_or_default();
    host.panel_recipes(ID, title, icons, tab, views);
}

pub fn tab(page: &mut Option<Page>, host: &mut dyn ClientHost, tab: u32) {
    if let Some(page) = page {
        page.tab = tab;
        show(host, &page.title, &page.tabs, tab);
    }
}

/// The "+" of the recipe at `index` on the open tab: fill the open crafting grid with its ingredients.
pub fn transfer(page: &Option<Page>, host: &mut dyn ClientHost, index: u32) {
    let id = page.as_ref().and_then(|page| page.tabs.get(page.tab as usize)).and_then(|tab| tab.ids.get(index as usize));
    if let Some(id) = id {
        host.transfer_recipe_id(id, false);
    }
}
