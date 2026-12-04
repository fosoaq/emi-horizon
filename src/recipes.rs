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
        _ => None,
    }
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
        if let (false, Some(icon)) = (views.is_empty(), stack(host, station(kind))) {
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
