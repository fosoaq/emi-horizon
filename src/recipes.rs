//! Recipes for a stack: the ones that make it and the ones that use it, grouped into tabs by station, with a
//! raw materials tab (counting what the player carries) and a tab of the tags the item belongs to.

use std::collections::HashMap;

use mod_api::{ClientHost, Identifier, Ingredient, ItemKey, ItemStack, Recipe, RecipeLayout, RecipeResult, RecipeRule, RecipeTemplate, RecipeView, Stack};

use crate::{ID, tr};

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
        "brewing" => "minecraft:brewing_stand",
        _ => "minecraft:barrier",
    }
}

fn plain(stack: &ItemStack) -> Stack {
    Stack { item: stack.item(), count: stack.count(), components: String::new() }
}

/// A component map from recipe JSON (`{"minecraft:potion_contents": {...}}`) as the panel reads a stack's
/// components: `/give`'s `[id=value,...]`, with the values as SNBT (JSON objects read as SNBT).
fn components_of(map: &[(String, String)]) -> String {
    if map.is_empty() {
        return String::new();
    }
    let entries: Vec<String> = map.iter().map(|(key, value)| format!("{key}={value}")).collect();
    format!("[{}]", entries.join(","))
}

/// A potion item (`minecraft:potion`, `splash_potion`, ...) holding `potion`.
fn potion(host: &dyn ClientHost, item: &str, potion: &str) -> Option<Stack> {
    let mut stack = stack(host, item)?;
    stack.components = components_of(&[("minecraft:potion_contents".into(), format!("{{potion:\"{potion}\"}}"))]);
    Some(stack)
}

/// The stack a special recipe's template makes: its own item, else the input's items.
fn template(host: &dyn ClientHost, result: &RecipeTemplate, input: &Ingredient) -> Vec<Stack> {
    let count = result.count.max(1);
    let made: Vec<Stack> = match &result.item {
        Some(id) => stack(host, id).into_iter().collect(),
        None => stacks(host, input),
    };
    made.into_iter().map(|mut s| { s.count = count; s }).collect()
}

/// A shapeless crafting view of these slots (a 2x2 or 3x3 grid) and result.
fn shapeless(slots: Vec<Vec<Stack>>, made: Vec<Stack>, note: String) -> Option<RecipeView> {
    if made.is_empty() || slots.iter().all(Vec::is_empty) {
        return None;
    }
    let side = if slots.len() > 4 { 3 } else { 2 };
    let mut view = RecipeView::new(RecipeLayout::Grid, slots, vec![RecipeResult::new(made)]);
    (view.width, view.height) = (side, side);
    view.note = note;
    Some(view)
}

/// The view of a recipe that keeps its parts in `rule`, not in the lists: stonecutting, smithing and the
/// special crafting rules (dyeing, banners, fireworks, tipped arrows...), shown with one example each.
fn rule_view(host: &dyn ClientHost, rule: &RecipeRule) -> Option<RecipeView> {
    let special = |key: &str, english: &str| tr(host, &format!("special.{key}"), english);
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
            view.note = special("trim", "trim");
            Some(view)
        }
        RecipeRule::Dye { target, dye, result } => {
            shapeless(vec![stacks(host, target), stacks(host, dye)], template(host, result, target), special("dye", "dyeing"))
        }
        RecipeRule::Transmute { input, material, result, .. } => {
            shapeless(vec![stacks(host, input), stacks(host, material)], template(host, result, input), String::new())
        }
        RecipeRule::BannerDuplicate { banner, result } => {
            shapeless(vec![stacks(host, banner), stacks(host, banner)], template(host, result, banner), special("banner_copy", "copies the pattern"))
        }
        RecipeRule::ShieldDecoration { banner, target, result } => {
            shapeless(vec![stacks(host, banner), stacks(host, target)], template(host, result, target), special("shield", "banner pattern"))
        }
        RecipeRule::BookCloning { source, material, result, .. } => {
            shapeless(vec![stacks(host, source), stacks(host, material)], template(host, result, source), special("book_copy", "copies the book"))
        }
        RecipeRule::Imbue { source, material, result } => {
            // Tipped arrows: eight arrows around a lingering potion.
            let mut slots = vec![stacks(host, material); 9];
            slots[4] = stacks(host, source);
            let mut view = shapeless(slots, template(host, result, material), String::new())?;
            (view.width, view.height) = (3, 3);
            Some(view)
        }
        RecipeRule::FireworkRocket { shell, fuel, result, .. } => {
            shapeless(vec![stacks(host, shell), stacks(host, fuel)], template(host, result, shell), special("rocket", "up to 3 gunpowder, any stars"))
        }
        RecipeRule::FireworkStar { dye, fuel, result, .. } => {
            shapeless(vec![stacks(host, fuel), stacks(host, dye)], template(host, result, fuel), special("star", "dyes, shape and effect items"))
        }
        RecipeRule::FireworkStarFade { dye, target, result } => {
            shapeless(vec![stacks(host, target), stacks(host, dye)], template(host, result, target), special("fade", "fade colours"))
        }
        RecipeRule::MapExtending { map, material, result } => {
            let mut slots = vec![stacks(host, material); 9];
            slots[4] = stacks(host, map);
            let mut view = shapeless(slots, template(host, result, map), special("map", "zooms out"))?;
            (view.width, view.height) = (3, 3);
            Some(view)
        }
        RecipeRule::DecoratedPot { back, left, right, front, result } => {
            let slots = vec![Vec::new(), stacks(host, back), Vec::new(), stacks(host, left), Vec::new(), stacks(host, right), Vec::new(), stacks(host, front), Vec::new()];
            let mut view = shapeless(slots, template(host, result, front), String::new())?;
            (view.width, view.height) = (3, 3);
            Some(view)
        }
        _ => None,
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

/// The strings of a JSON value that is one string or a list of them (a macro for the reason `json_list` is).
macro_rules! json_strings {
    ($value:expr) => {{
        let mut found: Vec<String> = Vec::new();
        if let Some(value) = $value {
            match value.as_array() {
                Some(list) => found.extend(list.iter().filter_map(|v| v.as_str()).map(str::to_owned)),
                None => found.extend(value.as_str().map(str::to_owned)),
            }
        }
        found
    }};
}

/// A brewing stand recipe (`minecraft:brewing`): a bottle of a potion and a reagent make another bottle.
fn brewing_view(host: &dyn ClientHost, recipe: &Recipe) -> Option<RecipeView> {
    let json = &recipe.json;
    let input = json.get("input")?;
    let items = json_strings!(input.get("item"));
    let potions = json_strings!(input.get("potion_contents").and_then(|c| c.get("potions")));
    let mut bottles = Vec::new();
    for item in &items {
        if potions.is_empty() {
            bottles.extend(stack(host, item));
        }
        for name in &potions {
            bottles.extend(potion(host, item, name));
        }
    }
    let reagent = json.get("reagent")?;
    let mut reagents: Vec<Stack> = json_strings!(reagent.get("item")).iter().filter_map(|id| stack(host, id)).collect();
    if reagents.is_empty() {
        // A reagent written as a plain ingredient (`"minecraft:sugar"`, `"#tag"`).
        reagents = host.recipe_ingredient(&reagent.to_string()).ok().flatten().map(|i| stacks(host, &i)).unwrap_or_default();
    }
    let output = json.get("output")?;
    let made_id = output.get("id")?.as_str()?;
    let components = output.get("components");
    let only_potion = components.and_then(|c| c.as_object()).is_some_and(|map| map.len() == 1)
        .then(|| components?.get("minecraft:potion_contents")?.get("potion")?.as_str())
        .flatten();
    let mut made = stack(host, made_id)?;
    if let Some(name) = only_potion {
        // The same spelling as the bottles' above, so a potion is one entry in the list and matches itself.
        made = potion(host, made_id, name)?;
    } else if let Some(map) = components.and_then(|c| c.as_object()) {
        let entries: Vec<(String, String)> = map.iter().map(|(key, value)| (key.clone(), value.to_string())).collect();
        made.components = components_of(&entries);
    }
    if bottles.is_empty() || reagents.is_empty() {
        return None;
    }
    Some(RecipeView::new(RecipeLayout::Brewing, vec![bottles, reagents], vec![RecipeResult::new(vec![made])]))
}

fn view(host: &dyn ClientHost, recipe: &Recipe) -> Option<RecipeView> {
    if let Some(rule) = &recipe.rule {
        return rule_view(host, rule);
    }
    if recipe.json.get("type").and_then(|t| t.as_str()) == Some("minecraft:brewing") {
        return brewing_view(host, recipe);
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

/// Whether `shown` stands for `picked`: the same item, and the same components when `picked` has some (a
/// potion of swiftness is not every potion).
fn same(shown: &Stack, picked: &Stack) -> bool {
    shown.item == picked.item && (picked.components.is_empty() || shown.components == picked.components)
}

/// Whether the view makes (`uses_it` false) or takes (true) `picked`.
fn involves(view: &RecipeView, picked: &Stack, uses_it: bool) -> bool {
    if uses_it {
        view.slots.iter().flatten().any(|s| same(s, picked))
    } else {
        view.results.iter().flat_map(|r| &r.stacks).any(|s| same(s, picked))
    }
}

/// The name a stack shows: a potion's own (`Potion of Swiftness`, not the bottle's `Uncraftable Potion`), else
/// the item's.
pub fn display_name(host: &dyn ClientHost, id: &str, stack: &Stack) -> String {
    let effect = stack.components.split("potion:\"").nth(1).and_then(|rest| rest.split('"').next());
    if let Some(effect) = effect {
        let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
        let effect = effect.split_once(':').map_or(effect, |(_, path)| path);
        if let Some(name) = host.translate(&format!("item.{namespace}.{path}.effect.{effect}")) {
            return name;
        }
    }
    let name = host.hover_name(&ItemStack::of(stack.item));
    if name.is_empty() { crate::name_of(host, id) } else { name }
}

/// The potion variants brewing makes (each bottle and potion once, in recipe order), for the item list.
pub fn potions(host: &dyn ClientHost) -> Vec<Stack> {
    let mut found: Vec<Stack> = Vec::new();
    for recipe in host.recipes_of_type("minecraft:brewing").iter() {
        let Some(view) = brewing_view(host, recipe) else { continue };
        for stack in view.slots.iter().take(1).flatten().chain(view.results.iter().flat_map(|r| &r.stacks)) {
            if !stack.components.is_empty() && !found.contains(stack) {
                found.push(stack.clone());
            }
        }
    }
    found
}

/// The item tags named in recipe files (`"#minecraft:planks"`): the API lists no tags, so these are the ones a
/// player meets as ingredients.
fn tag_names(recipe: &Recipe, names: &mut Vec<String>) {
    let text = recipe.json.to_string();
    for part in text.split("\"#").skip(1) {
        if let Some(name) = part.split('"').next().filter(|name| name.contains(':')) {
            if !names.iter().any(|n| n == name) {
                names.push(name.to_owned());
            }
        }
    }
}

/// The tags tab of `picked`: one view per tag holding it, with the tag's items and its name under them.
fn tags_tab(host: &dyn ClientHost, picked: &Stack, names: &[String]) -> Option<Tab> {
    let tags = host.tags();
    let mut views = Vec::new();
    for name in names {
        let Ok(id) = Identifier::try_from(name.clone()) else { continue };
        let Some(key) = tags.key(&id) else { continue };
        if tags.is_in_tag(picked.item, key) != Some(true) {
            continue;
        }
        let items = tags.items(key).unwrap_or_default();
        let members: Vec<Stack> = items.iter().take(27).map(|item| Stack { item: *item, count: 1, components: String::new() }).collect();
        let mut view = RecipeView::new(RecipeLayout::Grid, members.iter().map(|s| vec![s.clone()]).collect(), vec![RecipeResult::new(members.clone())]);
        (view.width, view.height) = (3, (members.len() as u32).div_ceil(3).max(1));
        view.note = format!("#{name}");
        views.push(view);
    }
    if views.is_empty() {
        return None;
    }
    let ids = vec![String::new(); views.len()];
    Some(Tab { icon: stack(host, "minecraft:name_tag")?, views, ids })
}

pub fn open(page: &mut Option<Page>, ids: &HashMap<ItemKey, String>, host: &mut dyn ClientHost, picked: &Stack, uses_it: bool) {
    let Some(id) = ids.get(&picked.item).cloned() else { return };
    let mut tabs: Vec<Tab> = Vec::new();
    let mut tag_list = Vec::new();
    // Brewing's data-driven recipes answer `recipes_of_type`, though the type list may leave the type out.
    let mut kinds: Vec<String> = host.recipe_types().to_vec();
    if !kinds.iter().any(|kind| kind == "minecraft:brewing") {
        kinds.push("minecraft:brewing".into());
    }
    for kind in kinds.iter() {
        let recipes = host.recipes_of_type(kind);
        let (mut views, mut found) = (Vec::new(), Vec::new());
        for recipe in recipes.iter() {
            tag_names(recipe, &mut tag_list);
            if let Some(view) = view(host, recipe).filter(|view| involves(view, picked, uses_it)) {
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
    if !uses_it && let (Some(views), Some(icon)) = (materials(host, ids, picked), stack(host, "minecraft:book")) {
        let ids = vec![String::new(); views.len()];
        tabs.insert(0, Tab { icon, views, ids });
    }
    if let Some(tab) = tags_tab(host, picked, &tag_list) {
        tabs.push(tab);
    }
    tabs.truncate(16);
    let name = display_name(host, &id, picked);
    let title = format!(
        "{}: {}",
        if uses_it { tr(host, "uses", "Uses") } else { tr(host, "recipes", "Recipes") },
        if name.is_empty() { id } else { name }
    );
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
        if recipe.rule.is_some() {
            continue;
        }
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

/// What the materials expansion works with: the recipes, the ids, the items the player carries (taken as they
/// are used up; `None` for the full cost) and a work limit.
struct Expansion<'a> {
    index: &'a HashMap<ItemKey, Vec<RecipeView>>,
    ids: &'a HashMap<ItemKey, String>,
    have: Option<HashMap<ItemKey, u32>>,
    budget: u32,
}

impl Expansion<'_> {
    /// Adds the raw materials of `need` of `item` to `raw`: what the player carries first, then the first
    /// crafting recipe that does not loop back through `path`, recursively; an item with no such recipe is raw.
    fn expand(&mut self, item: ItemKey, mut need: u32, path: &mut Vec<ItemKey>, raw: &mut Vec<(ItemKey, u32)>) {
        // The item asked for is made, never taken from the inventory.
        if !path.is_empty() && let Some(have) = self.have.as_mut().and_then(|have| have.get_mut(&item)) {
            let used = (*have).min(need);
            *have -= used;
            need -= used;
            if need == 0 {
                return;
            }
        }
        // A work limit: a recipe web with wide recipes at every level would otherwise branch without end.
        self.budget = self.budget.saturating_sub(1);
        let recipe = if path.len() < 8 && self.budget > 0 && !is_base(self.ids.get(&item).map_or("", String::as_str)) {
            self.index.get(&item).and_then(|list| {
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
        let inputs: Vec<ItemKey> = view.slots.iter().filter(|slot| !slot.is_empty()).take(9).map(|slot| self.pick(slot)).collect();
        path.push(item);
        for input in inputs {
            self.expand(input, crafts, path, raw);
        }
        path.pop();
    }

    /// The option of a slot (a tag's items) to count: one the player carries, else the first.
    fn pick(&self, slot: &[Stack]) -> ItemKey {
        let carried = self.have.as_ref().and_then(|have| slot.iter().find(|s| have.get(&s.item).is_some_and(|n| *n > 0)));
        carried.unwrap_or(&slot[0]).item
    }
}

/// The local player's main inventory, counted by item.
fn inventory(host: &dyn ClientHost) -> HashMap<ItemKey, u32> {
    let mut have = HashMap::new();
    let stacks = host.local_player().and_then(|player| player.inventory(host)).unwrap_or_default();
    for stack in stacks {
        *have.entry(stack.item()).or_insert(0) += stack.count();
    }
    have
}

/// One materials view: the raw items and counts in a grid of up to 27, making `picked`.
fn raw_view(picked: &Stack, mut raw: Vec<(ItemKey, u32)>, note: String) -> RecipeView {
    raw.sort_by(|a, b| b.1.cmp(&a.1));
    raw.truncate(27);
    let slots: Vec<Vec<Stack>> = raw.iter().map(|(item, count)| vec![Stack { item: *item, count: *count, components: String::new() }]).collect();
    let mut view = RecipeView::new(RecipeLayout::Grid, slots, vec![RecipeResult::new(vec![Stack { item: picked.item, count: 1, components: String::new() }])]);
    (view.width, view.height) = (3, (raw.len() as u32).div_ceil(3).max(1));
    view.note = note;
    view
}

/// The "materials" tab of `picked`, if it is craftable: its full raw cost, then what is still missing once the
/// player's inventory is counted (EMI's recipe tree with its "have" column).
fn materials(host: &dyn ClientHost, ids: &HashMap<ItemKey, String>, picked: &Stack) -> Option<Vec<RecipeView>> {
    let index = crafting_index(host);
    index.get(&picked.item)?;
    let mut full = Expansion { index: &index, ids, have: None, budget: 2000 };
    let mut raw = Vec::new();
    full.expand(picked.item, 1, &mut Vec::new(), &mut raw);
    if raw.is_empty() {
        return None;
    }
    let mut views = vec![raw_view(picked, raw, tr(host, "materials", "raw materials"))];
    let have = inventory(host);
    if !have.is_empty() {
        let mut counted = Expansion { index: &index, ids, have: Some(have), budget: 2000 };
        let mut missing = Vec::new();
        counted.expand(picked.item, 1, &mut Vec::new(), &mut missing);
        let note = if missing.is_empty() { tr(host, "materials.complete", "you have everything") } else { tr(host, "materials.missing", "missing (inventory counted)") };
        views.push(raw_view(picked, missing, note));
    }
    Some(views)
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
    if let Some(id) = id.filter(|id| !id.is_empty()) {
        host.transfer_recipe_id(id, false);
    }
}
