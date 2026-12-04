//! Recipes for a stack: the ones that make it and the ones that use it, grouped into tabs by station.

use std::collections::HashMap;

use mod_api::prelude::*;
use mod_api::{ClientHost, Identifier, Ingredient, ItemKey, Recipe, RecipeLayout, RecipeResult, RecipeView, Stack};

use crate::ID;

/// The recipe page the panel shows: a title, one tab per station and the views of every tab.
pub struct Page {
    title: String,
    tabs: Vec<(Stack, Vec<RecipeView>)>,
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
        _ => "minecraft:barrier",
    }
}

fn view(host: &dyn ClientHost, recipe: &Recipe) -> Option<RecipeView> {
    let result = RecipeResult::new(recipe.results.iter().filter_map(|r| Some(Stack { item: r.item(), count: r.count(), components: String::new() })).collect());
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
                Some(view)
            } else {
                let slots: Vec<Vec<Stack>> = recipe.ingredients.iter().map(|i| stacks(host, i)).collect();
                let side = if slots.len() > 4 { 3 } else { 2 };
                let mut view = RecipeView::new(RecipeLayout::Grid, slots, vec![result]);
                (view.width, view.height) = (side, side);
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
        _ => None,
    }
}

fn makes(recipe: &Recipe, item: ItemKey) -> bool {
    recipe.results.iter().any(|r| r.item() == item)
}

fn uses(host: &dyn ClientHost, recipe: &Recipe, id: &str) -> bool {
    recipe.ingredients.iter().any(|i| i.items.contains(id) || i.order.iter().any(|o| o == id))
        || recipe.json.to_string().contains(&format!("\"{id}\"")) && {
            let _ = host;
            true
        }
}

pub fn open(page: &mut Option<Page>, ids: &HashMap<ItemKey, String>, host: &mut dyn ClientHost, picked: &Stack, uses_it: bool) {
    let Some(id) = ids.get(&picked.item).cloned() else { return };
    let mut tabs: Vec<(Stack, Vec<RecipeView>)> = Vec::new();
    for kind in host.recipe_types().iter() {
        let recipes = host.recipes_of_type(kind);
        let views: Vec<RecipeView> = recipes
            .iter()
            .filter(|recipe| if uses_it { uses(host, recipe, &id) } else { makes(recipe, picked.item) })
            .filter_map(|recipe| view(host, recipe))
            .collect();
        if let (false, Some(icon)) = (views.is_empty(), stack(host, station(kind))) {
            tabs.push((icon, views));
        }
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

fn show(host: &mut dyn ClientHost, title: &str, tabs: &[(Stack, Vec<RecipeView>)], tab: u32) {
    let icons = tabs.iter().map(|(icon, _)| icon.clone()).collect();
    let views = tabs.get(tab as usize).map(|(_, views)| views.clone()).unwrap_or_default();
    host.panel_recipes(ID, title, icons, tab, views);
}

pub fn tab(page: &mut Option<Page>, host: &mut dyn ClientHost, tab: u32) {
    if let Some(page) = page {
        page.tab = tab;
        show(host, &page.title, &page.tabs, tab);
    }
}
