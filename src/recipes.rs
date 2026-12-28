//! Horizon-to-`emi-core` recipe extraction, creative catalog loading, full VanillaPlugin synthetic
//! recipes (Anvil, Grinding, World Interaction, Fuel, Composting, Loot, Modded), and station transfer.

use std::collections::{BTreeMap, HashMap, HashSet};

use emi_core::config::{IndexSource, ItemOrder};
use emi_core::loot::ParsedLootTable;
use emi_core::model::{FluidEntry, ItemEntry, RecipeCategory, RecipeEntry, RecipeKind, StackKey, format_mod_name};
use emi_core::recipes::{
    RecipeIndex, extract_tag_names, is_vanilla_type, normalize_shaped_grid, normalize_shapeless_grid,
};
use emi_core::search::SearchItem;
use emi_core::transfer::{SlotSnapshot, StationMenu, TransferStep, plan_station_transfer};
use mod_api::{
    ClientHost, Identifier, Ingredient, ItemKey, ItemStack, MenuClick, MouseButton, Recipe, RecipeRule, RecipeTemplate,
};

use crate::tr;

/// Extract list of JSON string values for one of `names` from a recipe JSON object.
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

/// Extract string(s) from a JSON value that may be a single string or an array of strings.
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

/// Format a list of `(component_id, snbt_value)` pairs as `/give` component syntax `[k=v,...]`.
fn components_of(map: &[(String, String)]) -> String {
    if map.is_empty() {
        return String::new();
    }
    let entries: Vec<String> = map.iter().map(|(key, value)| format!("{key}={value}")).collect();
    format!("[{}]", entries.join(","))
}

fn potion_entry(item_id: &str, potion_id: &str) -> ItemEntry {
    let comps = components_of(&[("minecraft:potion_contents".into(), format!("{{potion:\"{potion_id}\"}}"))]);
    ItemEntry::with_components(item_id, 1, comps)
}

fn canonical_id(id: &str) -> String {
    if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") }
}

/// Convert a live Horizon `ItemStack` into a canonical `ItemEntry`, preserving components via
/// `host.item_to_json` whenever the stack has non-default components (potions, enchanted books, etc.).
pub fn stack_to_item_entry(
    host: &dyn ClientHost,
    ids: &HashMap<ItemKey, String>,
    stack: &ItemStack,
) -> Option<ItemEntry> {
    let id = ids.get(&stack.item())?.clone();
    let count = stack.count().max(1);
    let components = extract_components_key(host, stack);
    Some(ItemEntry::with_components(id, count, components))
}

/// Extract a stable component signature for `stack` using `host.item_to_json`.
/// Plain stacks with no custom components return an empty string.
pub fn extract_components_key(host: &dyn ClientHost, stack: &ItemStack) -> String {
    let Ok(json) = host.item_to_json(Some(stack)) else {
        return String::new();
    };
    let Some(start) = json.find("\"components\":") else {
        return String::new();
    };
    let rest = &json[start + "\"components\":".len()..];
    // Extract the balanced `{...}` object for `components`.
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    let mut end_idx = None;
    for (i, ch) in rest.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end_idx = Some(i + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(end) = end_idx else {
        return String::new();
    };
    let obj = rest[..end].trim();
    if obj == "{}" {
        return String::new();
    }
    // Keep legacy potion format `[minecraft:potion_contents={potion:"..."}]` when it's a single potion component,
    // so existing favorites, creative stacks, and brewing recipe lookups match identically!
    if obj.contains("\"minecraft:potion_contents\"") && !obj.contains("stored_enchantments") {
        let compact: String = obj.chars().filter(|c| !c.is_whitespace()).collect();
        let potion_id = compact
            .strip_prefix("{\"minecraft:potion_contents\":{\"potion\":\"")
            .and_then(|s| s.strip_suffix("\"}}"))
            .filter(|s| !s.contains('"'))
            .or_else(|| {
                compact
                    .strip_prefix("{\"minecraft:potion_contents\":\"")
                    .and_then(|s| s.strip_suffix("\"}"))
                    .filter(|s| !s.contains('"'))
            });
        if let Some(p) = potion_id {
            let full = canonical_id(p);
            return components_of(&[("minecraft:potion_contents".into(), format!("{{potion:\"{full}\"}}"))]);
        }
    }
    format!("json:{obj}")
}

/// Build the full ordered index of `(ItemEntry, ItemStack, SearchItem)` according to `IndexSource` & `ItemOrder`.
pub fn build_item_index(
    host: &dyn ClientHost,
    ids: &HashMap<ItemKey, String>,
    id_to_key: &HashMap<String, ItemKey>,
    index: &RecipeIndex,
    source: IndexSource,
    order: ItemOrder,
) -> (Vec<(ItemEntry, SearchItem)>, HashMap<StackKey, ItemStack>) {
    let mut stack_cache: HashMap<StackKey, ItemStack> = HashMap::new();
    let mut seen: HashSet<StackKey> = HashSet::new();
    let mut ordered_entries: Vec<(ItemEntry, String, String)> = Vec::new();

    fn push_stack(
        host: &dyn ClientHost,
        ids: &HashMap<ItemKey, String>,
        seen: &mut HashSet<StackKey>,
        stack_cache: &mut HashMap<StackKey, ItemStack>,
        ordered_entries: &mut Vec<(ItemEntry, String, String)>,
        stack: ItemStack,
    ) {
        let Some(entry) = stack_to_item_entry(host, ids, &stack) else { return };
        if entry.id == "minecraft:air" {
            return;
        }
        let key = entry.identity();
        if !seen.insert(key.clone()) {
            return;
        }
        let name = host.hover_name(&stack);
        let disp = if name.is_empty() { crate::name_of(host, &entry.id) } else { name };
        let tooltip = build_search_tooltip(&entry, &disp);
        stack_cache.insert(key, stack);
        ordered_entries.push((ItemEntry::with_components(entry.id, 1, entry.components), disp, tooltip));
    }

    // 1. Creative catalog order via Horizon's `built_creative_tabs()` / `creative_tabs()` / `creative_search_items()`.
    let use_creative =
        matches!(source, IndexSource::Creative | IndexSource::CreativePlusRegistered) || order == ItemOrder::Creative;
    if use_creative {
        let mut got_creative = false;
        if let Ok(catalog) = host.built_creative_tabs().or_else(|_| host.creative_tabs()) {
            for tab in catalog.tabs {
                let tab_id = tab.id.to_string();
                if tab_id == "minecraft:search" || tab_id == "minecraft:hotbar" || tab_id == "minecraft:inventory" {
                    continue;
                }
                for stack in tab.display_items {
                    got_creative = true;
                    push_stack(host, ids, &mut seen, &mut stack_cache, &mut ordered_entries, stack);
                }
            }
        }
        if !got_creative {
            for stack in host.creative_search_items() {
                got_creative = true;
                push_stack(host, ids, &mut seen, &mut stack_cache, &mut ordered_entries, stack);
            }
        }
        if !got_creative {
            for (entry, stack) in brewing_potions(host, id_to_key) {
                let key = entry.identity();
                if seen.insert(key.clone()) {
                    let disp = display_name(host, id_to_key, &entry.id, &entry.components);
                    let tooltip = build_search_tooltip(&entry, &disp);
                    stack_cache.insert(key, stack);
                    ordered_entries.push((entry, disp, tooltip));
                }
            }
        }
    }

    // 2. Registered items (always used for `Registered`, `CreativePlusRegistered`, or when creative catalog was empty).
    if ordered_entries.is_empty() || matches!(source, IndexSource::Registered | IndexSource::CreativePlusRegistered) {
        let reg_keys = host.item_keys();
        if !reg_keys.is_empty() {
            for k in reg_keys {
                if let Some(id) = ids.get(&k) {
                    if id != "minecraft:air" {
                        push_stack(host, ids, &mut seen, &mut stack_cache, &mut ordered_entries, ItemStack::of(k));
                    }
                }
            }
        } else {
            let mut sorted_ids: Vec<(&String, ItemKey)> = id_to_key.iter().map(|(s, k)| (s, *k)).collect();
            sorted_ids.sort_by(|a, b| a.0.cmp(b.0));
            for (id, k) in sorted_ids {
                if id != "minecraft:air" {
                    push_stack(host, ids, &mut seen, &mut stack_cache, &mut ordered_entries, ItemStack::of(k));
                }
            }
        }
        // Add brewing potion variants when running in Registered mode.
        for (entry, stack) in brewing_potions(host, id_to_key) {
            let key = entry.identity();
            if seen.insert(key.clone()) {
                let disp = display_name(host, id_to_key, &entry.id, &entry.components);
                let tooltip = build_search_tooltip(&entry, &disp);
                stack_cache.insert(key, stack);
                ordered_entries.push((entry, disp, tooltip));
            }
        }
    }

    // Apply requested ordering.
    match order {
        ItemOrder::Creative => {
            // Already in creative tab display order!
        }
        ItemOrder::Id => {
            ordered_entries.sort_by(|a, b| a.0.id.cmp(&b.0.id).then_with(|| a.0.components.cmp(&b.0.components)));
        }
        ItemOrder::Name => {
            ordered_entries
                .sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then_with(|| a.0.id.cmp(&b.0.id)));
        }
        ItemOrder::Registry => {
            let reg_rank: HashMap<String, usize> = host
                .item_keys()
                .into_iter()
                .filter_map(|k| ids.get(&k).cloned())
                .enumerate()
                .map(|(i, id)| (id, i))
                .collect();
            ordered_entries.sort_by_key(|(e, _, _)| (reg_rank.get(&e.id).copied().unwrap_or(usize::MAX), e.id.clone()));
        }
    }

    let items = ordered_entries
        .into_iter()
        .map(|(entry, disp, tooltip)| {
            let tags = index.item_tags.get(&entry.id).map(Vec::as_slice).unwrap_or(&[]);
            let search = SearchItem::with_tooltip(entry.identity(), &disp, &tooltip, tags);
            (entry, search)
        })
        .collect();

    (items, stack_cache)
}

fn build_search_tooltip(entry: &ItemEntry, display_name: &str) -> String {
    let mut parts = Vec::new();
    if !display_name.is_empty() {
        parts.push(display_name.to_owned());
    }
    if !entry.components.is_empty() {
        parts.push(entry.components.clone());
    }
    parts.join(" ")
}

fn ingredient_entries(ingredient: &Ingredient) -> Vec<ItemEntry> {
    let mut ids: Vec<&String> =
        if ingredient.order.is_empty() { ingredient.items.iter().collect() } else { ingredient.order.iter().collect() };
    if ingredient.order.is_empty() {
        ids.sort();
    }
    ids.truncate(64);
    ids.into_iter().map(|id| ItemEntry::plain(canonical_id(id))).collect()
}

fn item_stack_entry(ids: &HashMap<ItemKey, String>, stack: &ItemStack, components: String) -> Option<ItemEntry> {
    let id = ids.get(&stack.item())?.clone();
    Some(ItemEntry::with_components(id, stack.count().max(1), components))
}

fn template_entry(result: &RecipeTemplate, fallback: &Ingredient) -> Option<ItemEntry> {
    let count = result.count.max(1);
    match &result.item {
        Some(id) => Some(ItemEntry::with_count(canonical_id(id), count)),
        None => ingredient_entries(fallback).into_iter().next().map(|mut e| {
            e.count = count;
            e
        }),
    }
}

fn json_result_components(recipe: &Recipe) -> String {
    let Some(map) = recipe.json.get("result").and_then(|r| r.get("components")).and_then(|c| c.as_object()) else {
        return String::new();
    };
    if map.len() == 1
        && let Some(name) = map.get("minecraft:potion_contents").and_then(|p| p.get("potion")).and_then(|v| v.as_str())
    {
        return components_of(&[("minecraft:potion_contents".into(), format!("{{potion:\"{name}\"}}"))]);
    }
    let entries: Vec<(String, String)> = map.iter().map(|(k, v)| (k.clone(), v.to_string())).collect();
    components_of(&entries)
}

fn rule_entry(
    host: &dyn ClientHost,
    ids: &HashMap<ItemKey, String>,
    recipe: &Recipe,
    rule: &RecipeRule,
) -> Option<RecipeEntry> {
    let special = |key: &str, english: &str| tr(host, &format!("special.{key}"), english);
    let make_shapeless = |slots: Vec<Vec<ItemEntry>>, output: Option<ItemEntry>, note: String| -> Option<RecipeEntry> {
        let output = output?;
        if slots.iter().all(Vec::is_empty) {
            return None;
        }
        Some(RecipeEntry {
            id: recipe.id.clone(),
            category: RecipeCategory::Crafting,
            kind: RecipeKind::Crafting { slots: normalize_shapeless_grid(slots), output, shapeless: true, note },
            transferable: false,
            supports_tree: false,
        })
    };

    match rule {
        RecipeRule::Stonecutting { input, result } => {
            let in_entries = ingredient_entries(input);
            let out = item_stack_entry(ids, result, String::new())?;
            if in_entries.is_empty() {
                return None;
            }
            Some(RecipeEntry {
                id: recipe.id.clone(),
                category: RecipeCategory::Stonecutting,
                kind: RecipeKind::Stonecutting { input: in_entries, output: out },
                transferable: false,
                supports_tree: true,
            })
        }
        RecipeRule::SmithingTransform { template, base, addition, result } => {
            let tpl = template.as_ref().map(ingredient_entries).unwrap_or_default();
            let base_entries = ingredient_entries(base);
            let add = addition.as_ref().map(ingredient_entries).unwrap_or_default();
            let out = template_entry(result, base)?;
            if base_entries.is_empty() {
                return None;
            }
            Some(RecipeEntry {
                id: recipe.id.clone(),
                category: RecipeCategory::Smithing,
                kind: RecipeKind::Smithing {
                    template: tpl,
                    base: base_entries,
                    addition: add,
                    output: out,
                    note: String::new(),
                },
                transferable: false,
                supports_tree: true,
            })
        }
        RecipeRule::SmithingTrim { template, base, addition, .. } => {
            let base_entries = ingredient_entries(base);
            let out = base_entries.first()?.clone();
            Some(RecipeEntry {
                id: recipe.id.clone(),
                category: RecipeCategory::Smithing,
                kind: RecipeKind::Smithing {
                    template: ingredient_entries(template),
                    base: base_entries,
                    addition: ingredient_entries(addition),
                    output: out,
                    note: special("trim", "trim"),
                },
                transferable: false,
                supports_tree: false,
            })
        }
        RecipeRule::Dye { target, dye, result } => make_shapeless(
            vec![ingredient_entries(target), ingredient_entries(dye)],
            template_entry(result, target),
            special("dye", "dyeing"),
        ),
        RecipeRule::Transmute { input, material, result, .. } => make_shapeless(
            vec![ingredient_entries(input), ingredient_entries(material)],
            template_entry(result, input),
            String::new(),
        ),
        RecipeRule::BannerDuplicate { banner, result } => make_shapeless(
            vec![ingredient_entries(banner), ingredient_entries(banner)],
            template_entry(result, banner),
            special("banner_copy", "copies the pattern"),
        ),
        RecipeRule::ShieldDecoration { banner, target, result } => make_shapeless(
            vec![ingredient_entries(banner), ingredient_entries(target)],
            template_entry(result, target),
            special("shield", "banner pattern"),
        ),
        RecipeRule::BookCloning { source, material, result, .. } => make_shapeless(
            vec![ingredient_entries(source), ingredient_entries(material)],
            template_entry(result, source),
            special("book_copy", "copies the book"),
        ),
        RecipeRule::Imbue { source, material, result } => {
            let mut raw = vec![ingredient_entries(material); 9];
            raw[4] = ingredient_entries(source);
            let output = template_entry(result, material)?;
            Some(RecipeEntry {
                id: recipe.id.clone(),
                category: RecipeCategory::Crafting,
                kind: RecipeKind::Crafting {
                    slots: normalize_shaped_grid(3, 3, raw),
                    output,
                    shapeless: false,
                    note: String::new(),
                },
                transferable: false,
                supports_tree: false,
            })
        }
        RecipeRule::FireworkRocket { shell, fuel, result, .. } => make_shapeless(
            vec![ingredient_entries(shell), ingredient_entries(fuel)],
            template_entry(result, shell),
            special("rocket", "up to 3 gunpowder, any stars"),
        ),
        RecipeRule::FireworkStar { dye, fuel, result, .. } => make_shapeless(
            vec![ingredient_entries(fuel), ingredient_entries(dye)],
            template_entry(result, fuel),
            special("star", "dyes, shape and effect items"),
        ),
        RecipeRule::FireworkStarFade { dye, target, result } => make_shapeless(
            vec![ingredient_entries(target), ingredient_entries(dye)],
            template_entry(result, target),
            special("fade", "fade colours"),
        ),
        RecipeRule::MapExtending { map, material, result } => {
            let mut raw = vec![ingredient_entries(material); 9];
            raw[4] = ingredient_entries(map);
            let output = template_entry(result, map)?;
            Some(RecipeEntry {
                id: recipe.id.clone(),
                category: RecipeCategory::Crafting,
                kind: RecipeKind::Crafting {
                    slots: normalize_shaped_grid(3, 3, raw),
                    output,
                    shapeless: false,
                    note: special("map", "zooms out"),
                },
                transferable: false,
                supports_tree: false,
            })
        }
        RecipeRule::DecoratedPot { back, left, right, front, result } => {
            let raw = vec![
                Vec::new(),
                ingredient_entries(back),
                Vec::new(),
                ingredient_entries(left),
                Vec::new(),
                ingredient_entries(right),
                Vec::new(),
                ingredient_entries(front),
                Vec::new(),
            ];
            let output = template_entry(result, front)?;
            Some(RecipeEntry {
                id: recipe.id.clone(),
                category: RecipeCategory::Crafting,
                kind: RecipeKind::Crafting {
                    slots: normalize_shaped_grid(3, 3, raw),
                    output,
                    shapeless: false,
                    note: String::new(),
                },
                transferable: false,
                supports_tree: false,
            })
        }
        _ => None,
    }
}

fn brewing_entry(host: &dyn ClientHost, recipe: &Recipe) -> Option<RecipeEntry> {
    let json = &recipe.json;
    let input = json.get("input")?;
    let items = json_strings!(input.get("item"));
    let potions = json_strings!(input.get("potion_contents").and_then(|c| c.get("potions")));
    let mut bottles = Vec::new();
    for item in &items {
        let item_id = canonical_id(item);
        if potions.is_empty() {
            bottles.push(ItemEntry::plain(&item_id));
        } else {
            for name in &potions {
                bottles.push(potion_entry(&item_id, &canonical_id(name)));
            }
        }
    }

    let reagent = json.get("reagent")?;
    let mut reagents: Vec<ItemEntry> =
        json_strings!(reagent.get("item")).into_iter().map(|id| ItemEntry::plain(canonical_id(&id))).collect();
    if reagents.is_empty() {
        reagents = host
            .recipe_ingredient(&reagent.to_string())
            .ok()
            .flatten()
            .map(|i| ingredient_entries(&i))
            .unwrap_or_default();
    }

    let output = json.get("output")?;
    let made_id = canonical_id(output.get("id")?.as_str()?);
    let components = output.get("components");
    let only_potion = components
        .and_then(|c| c.as_object())
        .is_some_and(|map| map.len() == 1)
        .then(|| components?.get("minecraft:potion_contents")?.get("potion")?.as_str())
        .flatten();
    let made = if let Some(name) = only_potion {
        potion_entry(&made_id, &canonical_id(name))
    } else if let Some(map) = components.and_then(|c| c.as_object()) {
        let entries: Vec<(String, String)> = map.iter().map(|(k, v)| (k.clone(), v.to_string())).collect();
        ItemEntry::with_components(&made_id, 1, components_of(&entries))
    } else {
        ItemEntry::plain(&made_id)
    };

    if bottles.is_empty() || reagents.is_empty() {
        return None;
    }

    Some(RecipeEntry {
        id: recipe.id.clone(),
        category: RecipeCategory::Brewing,
        kind: RecipeKind::Brewing { bottle: bottles, reagent: reagents, output: made },
        transferable: true,
        supports_tree: true,
    })
}

macro_rules! json_fluids {
    ($json:expr, $keys:expr) => {{
        let mut out: Vec<FluidEntry> = Vec::new();
        for key in $keys {
            if let Some(val) = $json.get(*key) {
                let items: Vec<_> = match val.as_array() {
                    Some(list) => list.iter().collect(),
                    None => vec![val],
                };
                for item in items {
                    if let Some(s) = item.as_str() {
                        let id = canonical_id(s);
                        if id != "minecraft:empty" {
                            out.push(FluidEntry::new(id, 1000));
                        }
                    } else if let Some(obj) = item.as_object() {
                        if let Some(raw_id) = obj.get("id").or_else(|| obj.get("fluid")).and_then(|v| v.as_str()) {
                            let id = canonical_id(raw_id);
                            if id != "minecraft:empty" {
                                let amount = obj
                                    .get("amount")
                                    .or_else(|| obj.get("mb"))
                                    .and_then(|v| v.as_u64())
                                    .map(|n| n.clamp(1, 100_000) as u32)
                                    .unwrap_or(1000);
                                out.push(FluidEntry::new(id, amount));
                            }
                        }
                    }
                }
            }
        }
        out
    }};
}

fn generic_entry(host: &mut dyn ClientHost, ids: &HashMap<ItemKey, String>, recipe: &Recipe) -> Option<RecipeEntry> {
    let inputs: Vec<Vec<ItemEntry>> =
        json_list!(recipe.json, ["ingredients", "ingredient", "inputs", "input", "item_input"].iter())
            .iter()
            .filter_map(|json| host.recipe_ingredient(json).ok().flatten())
            .map(|ingredient| ingredient_entries(&ingredient))
            .filter(|slot| !slot.is_empty())
            .take(9)
            .collect();

    let fluid_inputs =
        json_fluids!(recipe.json, ["fluid_inputs", "fluid_input", "fluid_ingredient", "fluid_ingredients"].iter());

    let mut outputs: Vec<ItemEntry> = json_list!(recipe.json, ["result", "results", "output", "outputs"].iter())
        .iter()
        .filter_map(|json| host.recipe_result(json).ok().flatten())
        .take(4)
        .filter_map(|stack| item_stack_entry(ids, &stack, String::new()))
        .collect();

    if outputs.is_empty() {
        outputs = recipe.results.iter().filter_map(|s| item_stack_entry(ids, s, String::new())).collect();
    }

    let fluid_outputs =
        json_fluids!(recipe.json, ["fluid_outputs", "fluid_output", "fluid_result", "fluid_results"].iter());

    if (inputs.is_empty() && fluid_inputs.is_empty()) || (outputs.is_empty() && fluid_outputs.is_empty()) {
        return None;
    }

    let width = 3.min(inputs.len()).max(1);
    let height = inputs.len().div_ceil(3).clamp(1, 3);
    let icon = host
        .recipe_book_category(&recipe.kind)
        .map(|cat| canonical_id(&cat.icon))
        .or_else(|| outputs.first().map(|o| o.id.clone()))
        .unwrap_or_else(|| "minecraft:crafting_table".into());
    let ns = recipe.kind.split(':').next().unwrap_or("minecraft");
    let path = recipe.kind.split_once(':').map_or(recipe.kind.as_str(), |(_, p)| p);
    let name = format!("{} {}", format_mod_name(ns), format_mod_name(path));

    Some(RecipeEntry {
        id: recipe.id.clone(),
        category: RecipeCategory::Modded { kind: recipe.kind.clone(), icon, name },
        kind: RecipeKind::Generic { width, height, inputs, fluid_inputs, outputs, fluid_outputs, note: String::new() },
        transferable: false,
        supports_tree: false,
    })
}

fn convert_recipe(host: &mut dyn ClientHost, ids: &HashMap<ItemKey, String>, recipe: &Recipe) -> Option<RecipeEntry> {
    if let Some(rule) = &recipe.rule {
        return rule_entry(host, ids, recipe, rule);
    }
    let json_type = recipe.json.get("type").and_then(|t| t.as_str()).unwrap_or_default();
    if is_vanilla_type(&recipe.kind, "brewing") || is_vanilla_type(json_type, "brewing") {
        return brewing_entry(host, recipe);
    }

    match RecipeCategory::from_vanilla_kind(&recipe.kind) {
        Some(RecipeCategory::Crafting) => {
            let comps = json_result_components(recipe);
            let output = recipe.results.first().and_then(|s| item_stack_entry(ids, s, comps))?;

            if is_vanilla_type(json_type, "crafting_shaped") {
                let pattern: Vec<&str> =
                    recipe.json.get("pattern")?.as_array()?.iter().filter_map(|row| row.as_str()).collect();
                let key = recipe.json.get("key")?.as_object()?;
                let width = pattern.iter().map(|row| row.chars().count()).max()?.clamp(1, 3);
                let height = pattern.len().clamp(1, 3);
                let mut raw_slots = Vec::with_capacity(width * height);
                for row in pattern.iter().take(height) {
                    for col in 0..width {
                        let cell = row.chars().nth(col).filter(|c| *c != ' ');
                        let entries = cell
                            .and_then(|c| key.get(&c.to_string()))
                            .and_then(|json| host.recipe_ingredient(&json.to_string()).ok().flatten())
                            .map(|ing| ingredient_entries(&ing))
                            .unwrap_or_default();
                        raw_slots.push(entries);
                    }
                }
                Some(RecipeEntry {
                    id: recipe.id.clone(),
                    category: RecipeCategory::Crafting,
                    kind: RecipeKind::Crafting {
                        slots: normalize_shaped_grid(width, height, raw_slots),
                        output,
                        shapeless: false,
                        note: String::new(),
                    },
                    transferable: !recipe.id.is_empty(),
                    supports_tree: true,
                })
            } else {
                let raw_slots: Vec<Vec<ItemEntry>> = recipe.ingredients.iter().map(ingredient_entries).collect();
                if raw_slots.iter().all(Vec::is_empty) {
                    return None;
                }
                Some(RecipeEntry {
                    id: recipe.id.clone(),
                    category: RecipeCategory::Crafting,
                    kind: RecipeKind::Crafting {
                        slots: normalize_shapeless_grid(raw_slots),
                        output,
                        shapeless: true,
                        note: String::new(),
                    },
                    transferable: !recipe.id.is_empty(),
                    supports_tree: true,
                })
            }
        }
        Some(
            cat @ (RecipeCategory::Smelting
            | RecipeCategory::Blasting
            | RecipeCategory::Smoking
            | RecipeCategory::CampfireCooking),
        ) => {
            let comps = json_result_components(recipe);
            let output = recipe.results.first().and_then(|s| item_stack_entry(ids, s, comps))?;
            let input = recipe.ingredients.first().map(ingredient_entries).unwrap_or_default();
            if input.is_empty() {
                return None;
            }
            let infini_burn = matches!(cat, RecipeCategory::CampfireCooking);
            Some(RecipeEntry {
                id: recipe.id.clone(),
                category: cat,
                kind: RecipeKind::Cooking {
                    input,
                    output,
                    ticks: recipe.cooking_time,
                    experience: recipe.experience,
                    infini_burn,
                },
                transferable: false,
                supports_tree: true,
            })
        }
        _ => generic_entry(host, ids, recipe),
    }
}

/// Synthesize VanillaPlugin's Anvil Repairing, Grinding, Special Crafting, Fuel, Composting,
/// Fluid Container, and World Interaction recipes.
fn add_builtin_vanilla_recipes(
    host: &dyn ClientHost,
    ids: &HashMap<ItemKey, String>,
    id_to_key: &HashMap<String, ItemKey>,
    entries: &mut Vec<RecipeEntry>,
) {
    let mut sorted_items: Vec<(&String, ItemKey)> = id_to_key.iter().map(|(s, k)| (s, *k)).collect();
    sorted_items.sort_by(|a, b| a.0.cmp(b.0));

    // 1. Fuel & Composting recipes from Horizon's live resolved item components.
    for (id, key) in &sorted_items {
        if let Some(ticks) = host.item_burn_time(*key).filter(|&t| t > 0) {
            entries.push(RecipeEntry {
                id: format!("emi:fuel/{id}"),
                category: RecipeCategory::Fuel,
                kind: RecipeKind::Fuel { item: ItemEntry::plain(id.as_str()), burn_ticks: ticks as u32 },
                transferable: false,
                supports_tree: false,
            });
        }
        if let Some(chance) = host.item_compost_chance(*key).filter(|&c| c > 0.0) {
            entries.push(RecipeEntry {
                id: format!("emi:composting/{id}"),
                category: RecipeCategory::Composting,
                kind: RecipeKind::Composting { input: ItemEntry::plain(id.as_str()), chance },
                transferable: false,
                supports_tree: false,
            });
        }
    }

    // 2. Anvil Repairing & Grindstone (`VanillaPlugin.addRepair`).
    add_anvil_and_grinding_recipes(host, id_to_key, &sorted_items, entries);

    // 3. Additional Special Crafting recipes (`MapCloning`, `SuspiciousStew`, `RepairItem`).
    if id_to_key.contains_key("minecraft:filled_map") && id_to_key.contains_key("minecraft:map") {
        entries.push(RecipeEntry {
            id: "emi:special/map_cloning".into(),
            category: RecipeCategory::Crafting,
            kind: RecipeKind::Crafting {
                slots: normalize_shapeless_grid(vec![
                    vec![ItemEntry::plain("minecraft:filled_map")],
                    vec![ItemEntry::plain("minecraft:map")],
                ]),
                output: ItemEntry::with_count("minecraft:filled_map", 2),
                shapeless: true,
                note: tr(host, "special.map_copy", "copies the map"),
            },
            transferable: false,
            supports_tree: false,
        });
    }
    if id_to_key.contains_key("minecraft:suspicious_stew")
        && id_to_key.contains_key("minecraft:bowl")
        && id_to_key.contains_key("minecraft:red_mushroom")
        && id_to_key.contains_key("minecraft:brown_mushroom")
    {
        let flowers: Vec<ItemEntry> = [
            "minecraft:dandelion",
            "minecraft:poppy",
            "minecraft:blue_orchid",
            "minecraft:allium",
            "minecraft:azure_bluet",
            "minecraft:red_tulip",
            "minecraft:oxeye_daisy",
            "minecraft:cornflower",
            "minecraft:lily_of_the_valley",
            "minecraft:wither_rose",
            "minecraft:torchflower",
        ]
        .into_iter()
        .filter(|id| id_to_key.contains_key(*id))
        .map(ItemEntry::plain)
        .collect();
        if !flowers.is_empty() {
            entries.push(RecipeEntry {
                id: "emi:special/suspicious_stew".into(),
                category: RecipeCategory::Crafting,
                kind: RecipeKind::Crafting {
                    slots: normalize_shapeless_grid(vec![
                        vec![ItemEntry::plain("minecraft:red_mushroom")],
                        vec![ItemEntry::plain("minecraft:brown_mushroom")],
                        vec![ItemEntry::plain("minecraft:bowl")],
                        flowers,
                    ]),
                    output: ItemEntry::plain("minecraft:suspicious_stew"),
                    shapeless: true,
                    note: String::new(),
                },
                transferable: false,
                supports_tree: false,
            });
        }
    }

    // 4. Fluid container recipes (vanilla water/lava buckets + any modded fluid with a bucket).
    if let Some(fluids) = host.registry_entries("minecraft:fluid") {
        let mut fluid_ids: Vec<String> = fluids.into_iter().map(|f| f.to_string()).collect();
        fluid_ids.sort();
        for fid in fluid_ids {
            if fid == "minecraft:empty" || fid.contains("flowing_") {
                continue;
            }
            if let Some(bucket_key) = host.fluid_bucket(&fid) {
                if let Some(bucket_id) = ids.get(&bucket_key) {
                    if bucket_id != "minecraft:air" && id_to_key.contains_key("minecraft:bucket") {
                        entries.push(RecipeEntry {
                            id: format!("emi:fluid_fill/{fid}"),
                            category: RecipeCategory::WorldInteraction,
                            kind: RecipeKind::WorldInteraction {
                                left_items: vec![ItemEntry::plain("minecraft:bucket")],
                                left_fluid: None,
                                right_items: Vec::new(),
                                right_fluid: Some(FluidEntry::new(&fid, 1000)),
                                output_item: Some(ItemEntry::plain(bucket_id)),
                                output_fluid: None,
                                note: String::new(),
                            },
                            transferable: false,
                            supports_tree: false,
                        });
                        entries.push(RecipeEntry {
                            id: format!("emi:fluid_empty/{fid}"),
                            category: RecipeCategory::WorldInteraction,
                            kind: RecipeKind::WorldInteraction {
                                left_items: vec![ItemEntry::plain(bucket_id)],
                                left_fluid: None,
                                right_items: Vec::new(),
                                right_fluid: None,
                                output_item: Some(ItemEntry::plain("minecraft:bucket")),
                                output_fluid: Some(FluidEntry::new(&fid, 1000)),
                                note: String::new(),
                            },
                            transferable: false,
                            supports_tree: false,
                        });
                    }
                }
            }
        }
    }

    // 5. Fluid world interactions (water spring, cobblestone, stone, obsidian, basalt).
    let push_fluid_world = |entries: &mut Vec<RecipeEntry>, id: &str, l: &str, r: &str, out: &str, note: &str| {
        if id_to_key.contains_key(out) {
            entries.push(RecipeEntry {
                id: format!("emi:world/{id}"),
                category: RecipeCategory::WorldInteraction,
                kind: RecipeKind::WorldInteraction {
                    left_items: Vec::new(),
                    left_fluid: Some(FluidEntry::new(l, 1000)),
                    right_items: Vec::new(),
                    right_fluid: Some(FluidEntry::new(r, 1000)),
                    output_item: Some(ItemEntry::plain(out)),
                    output_fluid: None,
                    note: note.to_owned(),
                },
                transferable: false,
                supports_tree: false,
            });
        }
    };
    push_fluid_world(
        entries,
        "cobblestone_gen",
        "minecraft:water",
        "minecraft:lava",
        "minecraft:cobblestone",
        "flowing lava",
    );
    push_fluid_world(entries, "stone_gen", "minecraft:water", "minecraft:lava", "minecraft:stone", "water onto lava");
    push_fluid_world(entries, "obsidian_gen", "minecraft:water", "minecraft:lava", "minecraft:obsidian", "lava source");
    if id_to_key.contains_key("minecraft:basalt") && id_to_key.contains_key("minecraft:blue_ice") {
        entries.push(RecipeEntry {
            id: "emi:world/basalt_gen".into(),
            category: RecipeCategory::WorldInteraction,
            kind: RecipeKind::WorldInteraction {
                left_items: vec![ItemEntry::plain("minecraft:blue_ice")],
                left_fluid: None,
                right_items: Vec::new(),
                right_fluid: Some(FluidEntry::new("minecraft:lava", 1000)),
                output_item: Some(ItemEntry::plain("minecraft:basalt")),
                output_fluid: None,
                note: "over soul soil".into(),
            },
            transferable: false,
            supports_tree: false,
        });
    }

    // Water Bottle & Mud
    if id_to_key.contains_key("minecraft:glass_bottle") && id_to_key.contains_key("minecraft:potion") {
        let water_bottle = potion_entry("minecraft:potion", "minecraft:water");
        entries.push(RecipeEntry {
            id: "emi:world/water_bottle".into(),
            category: RecipeCategory::WorldInteraction,
            kind: RecipeKind::WorldInteraction {
                left_items: vec![ItemEntry::plain("minecraft:glass_bottle")],
                left_fluid: None,
                right_items: Vec::new(),
                right_fluid: Some(FluidEntry::new("minecraft:water", 333)),
                output_item: Some(water_bottle.clone()),
                output_fluid: None,
                note: String::new(),
            },
            transferable: false,
            supports_tree: false,
        });
        if id_to_key.contains_key("minecraft:dirt") && id_to_key.contains_key("minecraft:mud") {
            entries.push(RecipeEntry {
                id: "emi:world/mud".into(),
                category: RecipeCategory::WorldInteraction,
                kind: RecipeKind::WorldInteraction {
                    left_items: vec![ItemEntry::plain("minecraft:dirt")],
                    left_fluid: None,
                    right_items: vec![water_bottle],
                    right_fluid: None,
                    output_item: Some(ItemEntry::plain("minecraft:mud")),
                    output_fluid: None,
                    note: String::new(),
                },
                transferable: false,
                supports_tree: false,
            });
        }
    }

    // 6. Concrete powder + Water -> Concrete
    for (id, _) in &sorted_items {
        if let Some(prefix) = id.strip_suffix("_concrete_powder") {
            let hardened = format!("{prefix}_concrete");
            if id_to_key.contains_key(&hardened) {
                entries.push(RecipeEntry {
                    id: format!("emi:world/concrete/{prefix}"),
                    category: RecipeCategory::WorldInteraction,
                    kind: RecipeKind::WorldInteraction {
                        left_items: vec![ItemEntry::plain(id.as_str())],
                        left_fluid: None,
                        right_items: Vec::new(),
                        right_fluid: Some(FluidEntry::new("minecraft:water", 1000)),
                        output_item: Some(ItemEntry::plain(hardened)),
                        output_fluid: None,
                        note: String::new(),
                    },
                    transferable: false,
                    supports_tree: false,
                });
            }
        }
    }

    // 7. Axe stripping, copper oxidation scraping, copper waxing & unwaxing
    let axes: Vec<ItemEntry> = [
        "minecraft:wooden_axe",
        "minecraft:stone_axe",
        "minecraft:iron_axe",
        "minecraft:golden_axe",
        "minecraft:diamond_axe",
        "minecraft:netherite_axe",
    ]
    .into_iter()
    .filter(|id| id_to_key.contains_key(*id))
    .map(ItemEntry::plain)
    .collect();
    if !axes.is_empty() {
        for (id, _) in &sorted_items {
            if let Some((ns, path)) = id.split_once(':') {
                if let Some(base) = path.strip_prefix("stripped_") {
                    let unstripped = format!("{ns}:{base}");
                    if id_to_key.contains_key(&unstripped) {
                        entries.push(RecipeEntry {
                            id: format!("emi:world/strip/{ns}_{base}"),
                            category: RecipeCategory::WorldInteraction,
                            kind: RecipeKind::WorldInteraction {
                                left_items: vec![ItemEntry::plain(unstripped)],
                                left_fluid: None,
                                right_items: axes.clone(),
                                right_fluid: None,
                                output_item: Some(ItemEntry::plain(id.as_str())),
                                output_fluid: None,
                                note: String::new(),
                            },
                            transferable: false,
                            supports_tree: false,
                        });
                    }
                }
                if let Some(base) = path.strip_prefix("waxed_") {
                    let unwaxed = format!("{ns}:{base}");
                    if id_to_key.contains_key(&unwaxed) {
                        if id_to_key.contains_key("minecraft:honeycomb") {
                            entries.push(RecipeEntry {
                                id: format!("emi:world/wax/{ns}_{base}"),
                                category: RecipeCategory::WorldInteraction,
                                kind: RecipeKind::WorldInteraction {
                                    left_items: vec![ItemEntry::plain(&unwaxed)],
                                    left_fluid: None,
                                    right_items: vec![ItemEntry::plain("minecraft:honeycomb")],
                                    right_fluid: None,
                                    output_item: Some(ItemEntry::plain(id.as_str())),
                                    output_fluid: None,
                                    note: String::new(),
                                },
                                transferable: false,
                                supports_tree: false,
                            });
                        }
                        entries.push(RecipeEntry {
                            id: format!("emi:world/unwax/{ns}_{base}"),
                            category: RecipeCategory::WorldInteraction,
                            kind: RecipeKind::WorldInteraction {
                                left_items: vec![ItemEntry::plain(id.as_str())],
                                left_fluid: None,
                                right_items: axes.clone(),
                                right_fluid: None,
                                output_item: Some(ItemEntry::plain(unwaxed)),
                                output_fluid: None,
                                note: String::new(),
                            },
                            transferable: false,
                            supports_tree: false,
                        });
                    }
                }
                for (from_prefix, to_prefix) in
                    [("oxidized_", "weathered_"), ("weathered_", "exposed_"), ("exposed_", "")]
                {
                    if let Some(rest) = path.strip_prefix(from_prefix) {
                        let target = if to_prefix.is_empty() && rest == "copper" {
                            format!("{ns}:copper_block")
                        } else {
                            format!("{ns}:{to_prefix}{rest}")
                        };
                        if id_to_key.contains_key(&target) {
                            entries.push(RecipeEntry {
                                id: format!("emi:world/scrape/{ns}_{path}"),
                                category: RecipeCategory::WorldInteraction,
                                kind: RecipeKind::WorldInteraction {
                                    left_items: vec![ItemEntry::plain(id.as_str())],
                                    left_fluid: None,
                                    right_items: axes.clone(),
                                    right_fluid: None,
                                    output_item: Some(ItemEntry::plain(target)),
                                    output_fluid: None,
                                    note: String::new(),
                                },
                                transferable: false,
                                supports_tree: false,
                            });
                        }
                    }
                }
            }
        }
    }

    // 8. Pumpkin shearing -> Carved Pumpkin
    if id_to_key.contains_key("minecraft:pumpkin")
        && id_to_key.contains_key("minecraft:shears")
        && id_to_key.contains_key("minecraft:carved_pumpkin")
    {
        entries.push(RecipeEntry {
            id: "emi:world/carve_pumpkin".into(),
            category: RecipeCategory::WorldInteraction,
            kind: RecipeKind::WorldInteraction {
                left_items: vec![ItemEntry::plain("minecraft:pumpkin")],
                left_fluid: None,
                right_items: vec![ItemEntry::plain("minecraft:shears")],
                right_fluid: None,
                output_item: Some(ItemEntry::plain("minecraft:carved_pumpkin")),
                output_fluid: None,
                note: "+ 4 pumpkin seeds".into(),
            },
            transferable: false,
            supports_tree: false,
        });
    }

    // 9. Tall flower bonemeal duplication
    if id_to_key.contains_key("minecraft:bone_meal") {
        for flower in ["minecraft:sunflower", "minecraft:lilac", "minecraft:rose_bush", "minecraft:peony"] {
            if id_to_key.contains_key(flower) {
                entries.push(RecipeEntry {
                    id: format!("emi:world/bonemeal/{flower}"),
                    category: RecipeCategory::WorldInteraction,
                    kind: RecipeKind::WorldInteraction {
                        left_items: vec![ItemEntry::plain(flower)],
                        left_fluid: None,
                        right_items: vec![ItemEntry::plain("minecraft:bone_meal")],
                        right_fluid: None,
                        output_item: Some(ItemEntry::plain(flower)),
                        output_fluid: None,
                        note: String::new(),
                    },
                    transferable: false,
                    supports_tree: false,
                });
            }
        }
    }

    // 10. Tilling & Pathing
    let hoes: Vec<ItemEntry> = [
        "minecraft:wooden_hoe",
        "minecraft:stone_hoe",
        "minecraft:iron_hoe",
        "minecraft:golden_hoe",
        "minecraft:diamond_hoe",
        "minecraft:netherite_hoe",
    ]
    .into_iter()
    .filter(|id| id_to_key.contains_key(*id))
    .map(ItemEntry::plain)
    .collect();
    if !hoes.is_empty() && id_to_key.contains_key("minecraft:farmland") {
        let soil: Vec<ItemEntry> = ["minecraft:dirt", "minecraft:grass_block", "minecraft:dirt_path"]
            .into_iter()
            .filter(|id| id_to_key.contains_key(*id))
            .map(ItemEntry::plain)
            .collect();
        if !soil.is_empty() {
            entries.push(RecipeEntry {
                id: "emi:world/farmland".into(),
                category: RecipeCategory::WorldInteraction,
                kind: RecipeKind::WorldInteraction {
                    left_items: soil,
                    left_fluid: None,
                    right_items: hoes,
                    right_fluid: None,
                    output_item: Some(ItemEntry::plain("minecraft:farmland")),
                    output_fluid: None,
                    note: String::new(),
                },
                transferable: false,
                supports_tree: false,
            });
        }
    }
    let shovels: Vec<ItemEntry> = [
        "minecraft:wooden_shovel",
        "minecraft:stone_shovel",
        "minecraft:iron_shovel",
        "minecraft:golden_shovel",
        "minecraft:diamond_shovel",
        "minecraft:netherite_shovel",
    ]
    .into_iter()
    .filter(|id| id_to_key.contains_key(*id))
    .map(ItemEntry::plain)
    .collect();
    if !shovels.is_empty() && id_to_key.contains_key("minecraft:dirt_path") {
        let soil: Vec<ItemEntry> = [
            "minecraft:grass_block",
            "minecraft:dirt",
            "minecraft:podzol",
            "minecraft:coarse_dirt",
            "minecraft:mycelium",
            "minecraft:rooted_dirt",
        ]
        .into_iter()
        .filter(|id| id_to_key.contains_key(*id))
        .map(ItemEntry::plain)
        .collect();
        if !soil.is_empty() {
            entries.push(RecipeEntry {
                id: "emi:world/dirt_path".into(),
                category: RecipeCategory::WorldInteraction,
                kind: RecipeKind::WorldInteraction {
                    left_items: soil,
                    left_fluid: None,
                    right_items: shovels,
                    right_fluid: None,
                    output_item: Some(ItemEntry::plain("minecraft:dirt_path")),
                    output_fluid: None,
                    note: String::new(),
                },
                transferable: false,
                supports_tree: false,
            });
        }
    }
}

/// Add VanillaPlugin's Anvil Repairing (material repair, tool+tool, enchanting) and Grinding recipes.
fn add_anvil_and_grinding_recipes(
    host: &dyn ClientHost,
    id_to_key: &HashMap<String, ItemKey>,
    sorted_items: &[(&String, ItemKey)],
    entries: &mut Vec<RecipeEntry>,
) {
    let repair_materials: &[(&str, &str)] = &[
        ("wooden_", "minecraft:oak_planks"),
        ("stone_", "minecraft:cobblestone"),
        ("iron_", "minecraft:iron_ingot"),
        ("chainmail_", "minecraft:iron_ingot"),
        ("golden_", "minecraft:gold_ingot"),
        ("diamond_", "minecraft:diamond"),
        ("netherite_", "minecraft:netherite_ingot"),
        ("leather_", "minecraft:leather"),
        ("turtle_", "minecraft:turtle_scute"),
    ];
    let gear_suffixes =
        ["_sword", "_pickaxe", "_axe", "_shovel", "_hoe", "_helmet", "_chestplate", "_leggings", "_boots"];

    let mut repairable: Vec<(&String, ItemKey)> = Vec::new();
    for &(id, key) in sorted_items {
        let is_gear = gear_suffixes.iter().any(|s| id.ends_with(s))
            || matches!(
                id.as_str(),
                "minecraft:bow"
                    | "minecraft:crossbow"
                    | "minecraft:trident"
                    | "minecraft:mace"
                    | "minecraft:shield"
                    | "minecraft:elytra"
                    | "minecraft:fishing_rod"
                    | "minecraft:flint_and_steel"
                    | "minecraft:shears"
                    | "minecraft:brush"
            );
        if !is_gear {
            continue;
        }
        repairable.push((id, key));

        // Material repair on Anvil
        let mat = if id == "minecraft:elytra" {
            Some("minecraft:phantom_membrane")
        } else if id == "minecraft:shield" {
            Some("minecraft:oak_planks")
        } else if id == "minecraft:mace" {
            Some("minecraft:breeze_rod")
        } else {
            let path = id.split_once(':').map_or(id.as_str(), |(_, p)| p);
            repair_materials.iter().find(|(pre, _)| path.starts_with(pre)).map(|(_, m)| *m)
        };
        if let Some(material) = mat.filter(|m| id_to_key.contains_key(*m)) {
            entries.push(RecipeEntry {
                id: format!("emi:anvil/repair_mat/{id}"),
                category: RecipeCategory::AnvilRepairing,
                kind: RecipeKind::Anvil {
                    left: vec![ItemEntry::plain(id.as_str())],
                    right: vec![ItemEntry::plain(material)],
                    output: ItemEntry::plain(id.as_str()),
                    note: tr(host, "special.repair", "restores durability"),
                },
                transferable: false,
                supports_tree: false,
            });
        }

        // Tool + Tool repair on Anvil, Grindstone, and Crafting table
        entries.push(RecipeEntry {
            id: format!("emi:anvil/repair_tool/{id}"),
            category: RecipeCategory::AnvilRepairing,
            kind: RecipeKind::Anvil {
                left: vec![ItemEntry::plain(id.as_str())],
                right: vec![ItemEntry::plain(id.as_str())],
                output: ItemEntry::plain(id.as_str()),
                note: tr(host, "special.combine", "combines durability & enchants"),
            },
            transferable: false,
            supports_tree: false,
        });
        entries.push(RecipeEntry {
            id: format!("emi:grinding/repair/{id}"),
            category: RecipeCategory::Grinding,
            kind: RecipeKind::Grinding {
                top: vec![ItemEntry::plain(id.as_str())],
                bottom: vec![ItemEntry::plain(id.as_str())],
                output: ItemEntry::plain(id.as_str()),
                xp_range: None,
                note: tr(host, "special.repair", "restores durability"),
            },
            transferable: false,
            supports_tree: false,
        });
        entries.push(RecipeEntry {
            id: format!("emi:grinding/disenchant/{id}"),
            category: RecipeCategory::Grinding,
            kind: RecipeKind::Grinding {
                top: vec![ItemEntry::plain(id.as_str())],
                bottom: Vec::new(),
                output: ItemEntry::plain(id.as_str()),
                xp_range: Some((1, 15)),
                note: tr(host, "special.disenchant", "removes enchantments"),
            },
            transferable: false,
            supports_tree: false,
        });
    }

    // Enchanted book -> Grindstone disenchanting + Anvil enchanting (via live `host.enchantments()`)
    let enchants = host.enchantments();
    if id_to_key.contains_key("minecraft:enchanted_book") && id_to_key.contains_key("minecraft:book") {
        for ench in &enchants {
            if !ench.curse {
                let min_cost = host.enchantment_min_cost(&ench.id, ench.max_level).unwrap_or(5).max(1) as u32;
                let lo = (min_cost / 2).max(1);
                let hi = min_cost.max(lo + 1);
                let book_comp =
                    format!("json:{{\"minecraft:stored_enchantments\":{{\"{}\":{}}}}}", ench.id, ench.max_level);
                entries.push(RecipeEntry {
                    id: format!("emi:grinding/book/{}", ench.id),
                    category: RecipeCategory::Grinding,
                    kind: RecipeKind::Grinding {
                        top: vec![ItemEntry::with_components("minecraft:enchanted_book", 1, &book_comp)],
                        bottom: Vec::new(),
                        output: ItemEntry::plain("minecraft:book"),
                        xp_range: Some((lo, hi)),
                        note: String::new(),
                    },
                    transferable: false,
                    supports_tree: false,
                });
            }
        }
        // Representative Anvil enchanting recipes per enchantable gear item
        for &(id, key) in &repairable {
            let supported_books: Vec<ItemEntry> = enchants
                .iter()
                .filter(|e| host.enchantment_supports(&e.id, key))
                .map(|e| {
                    let book_comp =
                        format!("json:{{\"minecraft:stored_enchantments\":{{\"{}\":{}}}}}", e.id, e.max_level);
                    ItemEntry::with_components("minecraft:enchanted_book", 1, book_comp)
                })
                .collect();
            if !supported_books.is_empty() {
                entries.push(RecipeEntry {
                    id: format!("emi:anvil/enchant/{id}"),
                    category: RecipeCategory::AnvilRepairing,
                    kind: RecipeKind::Anvil {
                        left: vec![ItemEntry::plain(id.as_str())],
                        right: supported_books,
                        output: ItemEntry::plain(id.as_str()),
                        note: tr(host, "special.enchant", "applies enchantment"),
                    },
                    transferable: false,
                    supports_tree: false,
                });
            }
        }
    }

    if !entries.iter().any(|e| matches!(e.category, RecipeCategory::Brewing)) {
        add_vanilla_brewing_recipes(id_to_key, entries);
    }
}

/// Complete vanilla 26.3 potion & container brewing table (279 recipes), used when
/// `host.recipes_of_type("minecraft:brewing")` yields no datapack brewing recipes.
fn add_vanilla_brewing_recipes(id_to_key: &HashMap<String, ItemKey>, entries: &mut Vec<RecipeEntry>) {
    const CONTAINERS: [&str; 3] = ["minecraft:potion", "minecraft:splash_potion", "minecraft:lingering_potion"];
    const POTION_MIXES: &[(&str, &str, &str)] = &[
        ("minecraft:water", "minecraft:nether_wart", "minecraft:awkward"),
        ("minecraft:water", "minecraft:glowstone_dust", "minecraft:thick"),
        ("minecraft:water", "minecraft:fermented_spider_eye", "minecraft:weakness"),
        ("minecraft:water", "minecraft:redstone", "minecraft:mundane"),
        ("minecraft:water", "minecraft:sugar", "minecraft:mundane"),
        ("minecraft:water", "minecraft:rabbit_foot", "minecraft:mundane"),
        ("minecraft:water", "minecraft:blaze_powder", "minecraft:mundane"),
        ("minecraft:water", "minecraft:ghast_tear", "minecraft:mundane"),
        ("minecraft:water", "minecraft:glistering_melon_slice", "minecraft:mundane"),
        ("minecraft:water", "minecraft:magma_cream", "minecraft:mundane"),
        ("minecraft:water", "minecraft:spider_eye", "minecraft:mundane"),
        ("minecraft:water", "minecraft:breeze_rod", "minecraft:mundane"),
        ("minecraft:water", "minecraft:cobweb", "minecraft:mundane"),
        ("minecraft:water", "minecraft:slime_block", "minecraft:mundane"),
        ("minecraft:water", "minecraft:stone", "minecraft:mundane"),
        ("minecraft:awkward", "minecraft:blaze_powder", "minecraft:strength"),
        ("minecraft:awkward", "minecraft:breeze_rod", "minecraft:wind_charged"),
        ("minecraft:awkward", "minecraft:cobweb", "minecraft:weaving"),
        ("minecraft:awkward", "minecraft:ghast_tear", "minecraft:regeneration"),
        ("minecraft:awkward", "minecraft:glistering_melon_slice", "minecraft:healing"),
        ("minecraft:awkward", "minecraft:golden_carrot", "minecraft:night_vision"),
        ("minecraft:awkward", "minecraft:magma_cream", "minecraft:fire_resistance"),
        ("minecraft:awkward", "minecraft:phantom_membrane", "minecraft:slow_falling"),
        ("minecraft:awkward", "minecraft:pufferfish", "minecraft:water_breathing"),
        ("minecraft:awkward", "minecraft:rabbit_foot", "minecraft:leaping"),
        ("minecraft:awkward", "minecraft:slime_block", "minecraft:oozing"),
        ("minecraft:awkward", "minecraft:spider_eye", "minecraft:poison"),
        ("minecraft:awkward", "minecraft:stone", "minecraft:infested"),
        ("minecraft:awkward", "minecraft:sugar", "minecraft:swiftness"),
        ("minecraft:awkward", "minecraft:turtle_helmet", "minecraft:turtle_master"),
        ("minecraft:fire_resistance", "minecraft:redstone", "minecraft:long_fire_resistance"),
        ("minecraft:harming", "minecraft:glowstone_dust", "minecraft:strong_harming"),
        ("minecraft:healing", "minecraft:fermented_spider_eye", "minecraft:harming"),
        ("minecraft:healing", "minecraft:glowstone_dust", "minecraft:strong_healing"),
        ("minecraft:invisibility", "minecraft:redstone", "minecraft:long_invisibility"),
        ("minecraft:leaping", "minecraft:fermented_spider_eye", "minecraft:slowness"),
        ("minecraft:leaping", "minecraft:glowstone_dust", "minecraft:strong_leaping"),
        ("minecraft:leaping", "minecraft:redstone", "minecraft:long_leaping"),
        ("minecraft:long_leaping", "minecraft:fermented_spider_eye", "minecraft:long_slowness"),
        ("minecraft:long_night_vision", "minecraft:fermented_spider_eye", "minecraft:long_invisibility"),
        ("minecraft:long_poison", "minecraft:fermented_spider_eye", "minecraft:harming"),
        ("minecraft:long_swiftness", "minecraft:fermented_spider_eye", "minecraft:long_slowness"),
        ("minecraft:night_vision", "minecraft:fermented_spider_eye", "minecraft:invisibility"),
        ("minecraft:night_vision", "minecraft:redstone", "minecraft:long_night_vision"),
        ("minecraft:poison", "minecraft:fermented_spider_eye", "minecraft:harming"),
        ("minecraft:poison", "minecraft:glowstone_dust", "minecraft:strong_poison"),
        ("minecraft:poison", "minecraft:redstone", "minecraft:long_poison"),
        ("minecraft:regeneration", "minecraft:glowstone_dust", "minecraft:strong_regeneration"),
        ("minecraft:regeneration", "minecraft:redstone", "minecraft:long_regeneration"),
        ("minecraft:slow_falling", "minecraft:redstone", "minecraft:long_slow_falling"),
        ("minecraft:slowness", "minecraft:glowstone_dust", "minecraft:strong_slowness"),
        ("minecraft:slowness", "minecraft:redstone", "minecraft:long_slowness"),
        ("minecraft:strength", "minecraft:glowstone_dust", "minecraft:strong_strength"),
        ("minecraft:strength", "minecraft:redstone", "minecraft:long_strength"),
        ("minecraft:strong_healing", "minecraft:fermented_spider_eye", "minecraft:strong_harming"),
        ("minecraft:strong_poison", "minecraft:fermented_spider_eye", "minecraft:strong_harming"),
        ("minecraft:swiftness", "minecraft:fermented_spider_eye", "minecraft:slowness"),
        ("minecraft:swiftness", "minecraft:glowstone_dust", "minecraft:strong_swiftness"),
        ("minecraft:swiftness", "minecraft:redstone", "minecraft:long_swiftness"),
        ("minecraft:turtle_master", "minecraft:glowstone_dust", "minecraft:strong_turtle_master"),
        ("minecraft:turtle_master", "minecraft:redstone", "minecraft:long_turtle_master"),
        ("minecraft:water_breathing", "minecraft:redstone", "minecraft:long_water_breathing"),
        ("minecraft:weakness", "minecraft:redstone", "minecraft:long_weakness"),
    ];
    let mut all_potions: Vec<&str> = Vec::new();
    for &(inp, _, out) in POTION_MIXES {
        if !all_potions.contains(&inp) {
            all_potions.push(inp);
        }
        if !all_potions.contains(&out) {
            all_potions.push(out);
        }
    }
    for container in CONTAINERS {
        if !id_to_key.contains_key(container) {
            continue;
        }
        let cname = container.trim_start_matches("minecraft:");
        for &(inp, reagent, out) in POTION_MIXES {
            if !id_to_key.contains_key(reagent) {
                continue;
            }
            let in_short = inp.trim_start_matches("minecraft:");
            let r_short = reagent.trim_start_matches("minecraft:");
            entries.push(RecipeEntry {
                id: format!("minecraft:brewing/{cname}_{in_short}_{r_short}"),
                category: RecipeCategory::Brewing,
                kind: RecipeKind::Brewing {
                    bottle: vec![potion_entry(container, inp)],
                    reagent: vec![ItemEntry::plain(reagent)],
                    output: potion_entry(container, out),
                },
                transferable: true,
                supports_tree: true,
            });
        }
    }
    for (from_c, reagent, to_c) in [
        ("minecraft:potion", "minecraft:gunpowder", "minecraft:splash_potion"),
        ("minecraft:splash_potion", "minecraft:dragon_breath", "minecraft:lingering_potion"),
    ] {
        if !id_to_key.contains_key(from_c) || !id_to_key.contains_key(to_c) || !id_to_key.contains_key(reagent) {
            continue;
        }
        let cname = to_c.trim_start_matches("minecraft:");
        let r_short = reagent.trim_start_matches("minecraft:");
        for &pot in &all_potions {
            let p_short = pot.trim_start_matches("minecraft:");
            entries.push(RecipeEntry {
                id: format!("minecraft:brewing/{cname}_{p_short}_{r_short}"),
                category: RecipeCategory::Brewing,
                kind: RecipeKind::Brewing {
                    bottle: vec![potion_entry(from_c, pot)],
                    reagent: vec![ItemEntry::plain(reagent)],
                    output: potion_entry(to_c, pot),
                },
                transferable: true,
                supports_tree: true,
            });
        }
    }
}

/// Build the full `RecipeIndex` once per world load from Horizon's recipes, complete item tags,
/// fluids, fuel, composting, anvil, grinding, world interactions, and server-loaded loot tables.
pub fn build_index(
    host: &mut dyn ClientHost,
    ids: &HashMap<ItemKey, String>,
    id_to_key: &HashMap<String, ItemKey>,
    loot_tables: &[ParsedLootTable],
) -> RecipeIndex {
    let mut kinds: Vec<String> = host.recipe_types().to_vec();
    if !kinds.iter().any(|k| k == "minecraft:brewing") {
        kinds.push("minecraft:brewing".into());
    }

    let mut entries = Vec::new();
    let mut tag_names = Vec::new();

    for kind in &kinds {
        let list = host.recipes_of_type(kind);
        for recipe in list.iter() {
            extract_tag_names(&recipe.json.to_string(), &mut tag_names);
            if let Some(entry) = convert_recipe(host, ids, recipe) {
                entries.push(entry);
            }
        }
    }

    add_builtin_vanilla_recipes(host, ids, id_to_key, &mut entries);

    for table in loot_tables {
        entries.push(table.clone().into_recipe(|icon_id| id_to_key.contains_key(icon_id)));
    }

    let mut tags: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let tag_host = host.tags();
    for (&item_key, item_id) in ids {
        if let Some(tag_keys) = tag_host.item_tags(item_key) {
            for tk in tag_keys {
                if let Some(tag_id) = tag_host.name(tk) {
                    tags.entry(tag_id.to_string()).or_default().push(item_id.clone());
                }
            }
        }
    }
    for name in tag_names {
        if tags.contains_key(&name) {
            continue;
        }
        let Ok(id) = Identifier::try_from(name.clone()) else { continue };
        let Some(key) = tag_host.key(&id) else { continue };
        let items = tag_host.items(key).unwrap_or_default();
        let member_ids: Vec<String> = items.iter().filter_map(|k| ids.get(k).cloned()).collect();
        if !member_ids.is_empty() {
            tags.insert(name, member_ids);
        }
    }
    for members in tags.values_mut() {
        members.sort();
        members.dedup();
    }

    RecipeIndex::new(entries, tags)
}

/// Discover all distinct potion variants produced or consumed by brewing recipes.
fn brewing_potions(host: &dyn ClientHost, id_to_key: &HashMap<String, ItemKey>) -> Vec<(ItemEntry, ItemStack)> {
    let mut found: Vec<(ItemEntry, ItemStack)> = Vec::new();
    let mut seen: HashSet<StackKey> = HashSet::new();
    for recipe in host.recipes_of_type("minecraft:brewing").iter() {
        let Some(entry) = brewing_entry(host, recipe) else { continue };
        let RecipeKind::Brewing { bottle, output, .. } = entry.kind else { continue };
        for item in bottle.into_iter().chain(std::iter::once(output)) {
            if item.components.is_empty() {
                continue;
            }
            if !seen.insert(item.identity()) {
                continue;
            }
            if let Some(stack) = resolve_item_stack_uncached(host, id_to_key, &item) {
                found.push((item, stack));
            }
        }
    }
    found
}

/// Human-readable display name for an `ItemEntry` (handles cached stacks, potions, enchanted books).
pub fn display_name(host: &dyn ClientHost, id_to_key: &HashMap<String, ItemKey>, id: &str, components: &str) -> String {
    if !components.is_empty() {
        let entry = ItemEntry::with_components(id, 1, components);
        if let Some(stack) = resolve_item_stack_uncached(host, id_to_key, &entry) {
            let name = host.hover_name(&stack);
            if !name.is_empty() {
                return name;
            }
        }
    }
    let effect = components.split("potion:\"").nth(1).and_then(|rest| rest.split('"').next());
    if let Some(effect) = effect {
        let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
        let effect = effect.split_once(':').map_or(effect, |(_, p)| p);
        if let Some(name) = host.translate(&format!("item.{namespace}.{path}.effect.{effect}")) {
            return name;
        }
    }
    if let Some(&key) = id_to_key.get(id) {
        let name = host.hover_name(&ItemStack::of(key));
        if !name.is_empty() {
            return name;
        }
    }
    crate::name_of(host, id)
}

/// Snapshot the local player's inventory into a `StackKey -> count` map (component-aware).
pub fn inventory_snapshot(host: &dyn ClientHost, ids: &HashMap<ItemKey, String>) -> HashMap<StackKey, u32> {
    let mut have = HashMap::new();
    let stacks = host.local_player().and_then(|player| player.inventory(host)).unwrap_or_default();
    for stack in stacks {
        if let Some(entry) = stack_to_item_entry(host, ids, &stack) {
            *have.entry(entry.identity()).or_insert(0) += entry.count;
        }
    }
    have
}

/// Build an `ItemStack` for rendering or creative giving, checking `cache` first and falling back
/// to `host.item_from_json` / `host.recipe_result` for component-bearing stacks.
pub fn resolve_item_stack(
    host: &dyn ClientHost,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    entry: &ItemEntry,
) -> Option<ItemStack> {
    if let Some(cached) = cache.get(&entry.identity()) {
        if entry.count <= 1 {
            return Some(cached.clone());
        }
    }
    resolve_item_stack_uncached(host, id_to_key, entry)
}

pub fn resolve_item_stack_uncached(
    host: &dyn ClientHost,
    id_to_key: &HashMap<String, ItemKey>,
    entry: &ItemEntry,
) -> Option<ItemStack> {
    if let Some(raw_json_obj) = entry.components.strip_prefix("json:") {
        let json = format!(
            "{{\"id\":\"{}\",\"count\":{},\"components\":{}}}",
            entry.id,
            entry.count.clamp(1, 99),
            raw_json_obj
        );
        if let Ok(Some(stack)) = host.item_from_json(&json) {
            return Some(stack);
        }
    }
    if let Some(potion_id) = entry.components.split("potion:\"").nth(1).and_then(|rest| rest.split('"').next()) {
        let json = format!(
            "{{\"id\":\"{}\",\"count\":{},\"components\":{{\"minecraft:potion_contents\":{{\"potion\":\"{}\"}}}}}}",
            entry.id,
            entry.count.clamp(1, 99),
            potion_id
        );
        if let Ok(Some(stack)) = host.item_from_json(&json) {
            return Some(stack);
        }
        if let Ok(Some(stack)) = host.recipe_result(&json) {
            return Some(stack);
        }
    }
    let &key = id_to_key.get(&entry.id)?;
    ItemStack::new(key, entry.count.clamp(1, 99)).or_else(|| Some(ItemStack::of(key)))
}

/// Execute a crafting grid or workstation `+` recipe transfer via `MenuRef::click` and `MenuRef::click_button`.
/// When `take_output` is true (e.g. `craft_one_to_inventory` / `craft_all_to_inventory`), also
/// quick-moves the station's output slot into the player's inventory.
pub fn execute_station_transfer(
    host: &mut dyn ClientHost,
    ids: &HashMap<ItemKey, String>,
    index: &RecipeIndex,
    station: StationMenu,
    recipe: &RecipeEntry,
    max: bool,
    take_output: bool,
) -> bool {
    let Some(menu) = host.screen_menu() else {
        return false;
    };
    let Some(slot_count) = menu.slot_count(host) else {
        return false;
    };
    let cursor_empty = menu.carried(host).is_some_and(|c| c.is_none());
    let mut snapshots = Vec::with_capacity(slot_count);
    for idx in 0..slot_count {
        let item = menu.slot(host, idx).flatten().and_then(|stack| stack_to_item_entry(host, ids, &stack));
        snapshots.push(SlotSnapshot { item });
    }

    let stonecutter_button = if station == StationMenu::Stonecutter {
        if let RecipeKind::Stonecutting { input, .. } = &recipe.kind {
            let chosen_input = snapshots
                .iter()
                .filter_map(|s| s.item.as_ref())
                .find(|held| input.iter().any(|cand| held.matches(cand)))
                .map(|e| e.id.as_str())
                .or_else(|| input.first().map(|e| e.id.as_str()));
            chosen_input.and_then(|in_id| index.stonecutter_button_index(in_id, &recipe.id))
        } else {
            None
        }
    } else {
        None
    };

    let Ok(mut steps) = plan_station_transfer(station, recipe, &snapshots, cursor_empty, max, stonecutter_button)
    else {
        return false;
    };

    if take_output {
        if let Some(out_slot) = station.output_slot() {
            steps.push(TransferStep::QuickMove(out_slot));
        }
    }

    let mut click_batch: Vec<MenuClick> = Vec::new();
    let mut any_sent = false;
    for step in steps {
        match step {
            TransferStep::PickupLeft(slot) => {
                click_batch.push(MenuClick::Pickup { slot: Some(slot), button: MouseButton::Left });
            }
            TransferStep::PickupRight(slot) => {
                click_batch.push(MenuClick::Pickup { slot: Some(slot), button: MouseButton::Right });
            }
            TransferStep::QuickMove(slot) => {
                click_batch.push(MenuClick::QuickMove { slot });
            }
            TransferStep::ClickButton(btn) => {
                if !click_batch.is_empty() {
                    any_sent |= menu.click(host, &click_batch);
                    click_batch.clear();
                }
                any_sent |= menu.click_button(host, btn);
            }
        }
    }
    if !click_batch.is_empty() {
        any_sent |= menu.click(host, &click_batch);
    }
    any_sent
}
