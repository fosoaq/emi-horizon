//! Horizon-to-`emi-core` recipe extraction, potion variant discovery, and inventory snapshot.

use std::collections::{BTreeMap, HashMap};

use emi_core::loot::ParsedLootTable;
use emi_core::model::{
    format_mod_name, FluidEntry, ItemEntry, RecipeCategory, RecipeEntry, RecipeKind, StackKey,
};
use emi_core::recipes::{
    extract_tag_names, is_vanilla_type, normalize_shaped_grid, normalize_shapeless_grid,
    RecipeIndex,
};
use emi_core::transfer::{plan_station_transfer, SlotSnapshot, StationMenu, TransferStep};
use mod_api::{
    ClientHost, Identifier, Ingredient, ItemKey, ItemStack, MenuClick, MouseButton, Recipe,
    RecipeRule, RecipeTemplate, Stack,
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
    if id.contains(':') {
        id.to_owned()
    } else {
        format!("minecraft:{id}")
    }
}

fn ingredient_entries(ingredient: &Ingredient) -> Vec<ItemEntry> {
    let mut ids: Vec<&String> = if ingredient.order.is_empty() {
        ingredient.items.iter().collect()
    } else {
        ingredient.order.iter().collect()
    };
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
        None => ingredient_entries(fallback)
            .into_iter()
            .next()
            .map(|mut e| {
                e.count = count;
                e
            }),
    }
}

/// Extract output components string from a recipe JSON's `result.components` object, if any.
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

fn rule_entry(host: &dyn ClientHost, ids: &HashMap<ItemKey, String>, recipe: &Recipe, rule: &RecipeRule) -> Option<RecipeEntry> {
    let special = |key: &str, english: &str| tr(host, &format!("special.{key}"), english);
    let make_shapeless = |slots: Vec<Vec<ItemEntry>>, output: Option<ItemEntry>, note: String| -> Option<RecipeEntry> {
        let output = output?;
        if slots.iter().all(Vec::is_empty) {
            return None;
        }
        Some(RecipeEntry {
            id: recipe.id.clone(),
            category: RecipeCategory::Crafting,
            kind: RecipeKind::Crafting {
                slots: normalize_shapeless_grid(slots),
                output,
                shapeless: true,
                note,
            },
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
    let mut reagents: Vec<ItemEntry> = json_strings!(reagent.get("item"))
        .into_iter()
        .map(|id| ItemEntry::plain(canonical_id(&id)))
        .collect();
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
        transferable: false,
        supports_tree: true,
    })
}

/// Extract fluid inputs/outputs from a recipe JSON object without naming `serde_json` directly.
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
                        if let Some(raw_id) = obj
                            .get("id")
                            .or_else(|| obj.get("fluid"))
                            .and_then(|v| v.as_str())
                        {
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

fn generic_entry(
    host: &mut dyn ClientHost,
    ids: &HashMap<ItemKey, String>,
    recipe: &Recipe,
) -> Option<RecipeEntry> {
    let inputs: Vec<Vec<ItemEntry>> =
        json_list!(recipe.json, ["ingredients", "ingredient", "inputs", "input", "item_input"].iter())
            .iter()
            .filter_map(|json| host.recipe_ingredient(json).ok().flatten())
            .map(|ingredient| ingredient_entries(&ingredient))
            .filter(|slot| !slot.is_empty())
            .take(9)
            .collect();

    let fluid_inputs = json_fluids!(
        recipe.json,
        ["fluid_inputs", "fluid_input", "fluid_ingredient", "fluid_ingredients"].iter()
    );

    let mut outputs: Vec<ItemEntry> =
        json_list!(recipe.json, ["result", "results", "output", "outputs"].iter())
            .iter()
            .filter_map(|json| host.recipe_result(json).ok().flatten())
            .take(4)
            .filter_map(|stack| item_stack_entry(ids, &stack, String::new()))
            .collect();

    if outputs.is_empty() {
        outputs = recipe
            .results
            .iter()
            .filter_map(|s| item_stack_entry(ids, s, String::new()))
            .collect();
    }

    let fluid_outputs = json_fluids!(
        recipe.json,
        ["fluid_outputs", "fluid_output", "fluid_result", "fluid_results"].iter()
    );

    if (inputs.is_empty() && fluid_inputs.is_empty())
        || (outputs.is_empty() && fluid_outputs.is_empty())
    {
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
        kind: RecipeKind::Generic {
            width,
            height,
            inputs,
            fluid_inputs,
            outputs,
            fluid_outputs,
            note: String::new(),
        },
        transferable: false,
        supports_tree: false,
    })
}

fn convert_recipe(
    host: &mut dyn ClientHost,
    ids: &HashMap<ItemKey, String>,
    recipe: &Recipe,
) -> Option<RecipeEntry> {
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
            let output = recipe
                .results
                .first()
                .and_then(|s| item_stack_entry(ids, s, comps))?;

            if is_vanilla_type(json_type, "crafting_shaped") {
                let pattern: Vec<&str> = recipe
                    .json
                    .get("pattern")?
                    .as_array()?
                    .iter()
                    .filter_map(|row| row.as_str())
                    .collect();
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
        Some(cat @ (RecipeCategory::Smelting | RecipeCategory::Blasting | RecipeCategory::Smoking | RecipeCategory::CampfireCooking)) => {
            let comps = json_result_components(recipe);
            let output = recipe
                .results
                .first()
                .and_then(|s| item_stack_entry(ids, s, comps))?;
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
        // Modded or unknown recipe types: parse directly from JSON (even when `recipe.results` is empty!).
        _ => generic_entry(host, ids, recipe),
    }
}

/// Synthesize EMI's Fuel, Composting, Fluid Container, and Vanilla World Interaction recipes.
fn add_builtin_world_recipes(
    host: &dyn ClientHost,
    ids: &HashMap<ItemKey, String>,
    id_to_key: &HashMap<String, ItemKey>,
    entries: &mut Vec<RecipeEntry>,
) {
    // 1. Fuel & Composting recipes from Horizon's live resolved item components (`item_burn_time`, `item_compost_chance`).
    let mut sorted_items: Vec<(&String, ItemKey)> = id_to_key.iter().map(|(s, k)| (s, *k)).collect();
    sorted_items.sort_by(|a, b| a.0.cmp(b.0));

    for (id, key) in &sorted_items {
        if let Some(ticks) = host.item_burn_time(*key).filter(|&t| t > 0) {
            entries.push(RecipeEntry {
                id: format!("emi:fuel/{id}"),
                category: RecipeCategory::Fuel,
                kind: RecipeKind::Fuel {
                    item: ItemEntry::plain(id.as_str()),
                    burn_ticks: ticks as u32,
                },
                transferable: false,
                supports_tree: false,
            });
        }
        if let Some(chance) = host.item_compost_chance(*key).filter(|&c| c > 0.0) {
            entries.push(RecipeEntry {
                id: format!("emi:composting/{id}"),
                category: RecipeCategory::Composting,
                kind: RecipeKind::Composting {
                    input: ItemEntry::plain(id.as_str()),
                    chance,
                },
                transferable: false,
                supports_tree: false,
            });
        }
    }

    // 2. Fluid container recipes (vanilla water/lava buckets + any modded fluid with a bucket!).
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
                        // Bucket + Fluid (1000mB) -> Filled Bucket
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
                        // Filled Bucket -> Empty Bucket + Fluid (1000mB)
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

    // Water Bottle from Glass Bottle + Water (333 mB)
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

    // 3. Concrete powder + Water -> Concrete (all 16 colors)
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

    // 4. Axe stripping (`<ns>:stripped_<base>` from `<ns>:<base>`)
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
            }
        }
    }

    // 5. Tilling -> Farmland & Pathing -> Dirt Path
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

/// Build the full `RecipeIndex` once per world load from Horizon's recipes, complete item tags,
/// fluids, fuel, composting, world interactions, and server-loaded loot tables.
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

    // Add Fuel, Composting, Fluid Containers, and Vanilla World Interaction recipes.
    add_builtin_world_recipes(host, ids, id_to_key, &mut entries);

    // Add Block Drops, Mob Drops, and Chest Loot from server-loaded loot tables.
    for table in loot_tables {
        entries.push(table.clone().into_recipe(|icon_id| id_to_key.contains_key(icon_id)));
    }

    // Complete item tag discovery via `Tags::item_tags` + `Tags::name` (discovers ALL item tags,
    // including tags that no recipe ever references!).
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
    // Also resolve any recipe-referenced tags in case `item_tags` wasn't ready yet.
    for name in tag_names {
        if tags.contains_key(&name) {
            continue;
        }
        let Ok(id) = Identifier::try_from(name.clone()) else { continue };
        let Some(key) = tag_host.key(&id) else { continue };
        let items = tag_host.items(key).unwrap_or_default();
        let member_ids: Vec<String> = items
            .iter()
            .filter_map(|k| ids.get(k).cloned())
            .collect();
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
pub fn potions(host: &dyn ClientHost, id_to_key: &HashMap<String, ItemKey>) -> Vec<Stack> {
    let mut found: Vec<Stack> = Vec::new();
    for recipe in host.recipes_of_type("minecraft:brewing").iter() {
        let Some(entry) = brewing_entry(host, recipe) else { continue };
        let RecipeKind::Brewing { bottle, output, .. } = entry.kind else { continue };
        for item in bottle.into_iter().chain(std::iter::once(output)) {
            if item.components.is_empty() {
                continue;
            }
            let Some(&key) = id_to_key.get(&item.id) else { continue };
            let stack = Stack { item: key, count: 1, components: item.components };
            if !found.contains(&stack) {
                found.push(stack);
            }
        }
    }
    found
}

/// Human-readable display name for an `ItemEntry` (handles potion effect names).
pub fn display_name(host: &dyn ClientHost, id_to_key: &HashMap<String, ItemKey>, id: &str, components: &str) -> String {
    let effect = components
        .split("potion:\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next());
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

/// Snapshot the local player's inventory into a `StackKey -> count` map.
pub fn inventory_snapshot(host: &dyn ClientHost, ids: &HashMap<ItemKey, String>) -> HashMap<StackKey, u32> {
    let mut have = HashMap::new();
    let stacks = host
        .local_player()
        .and_then(|player| player.inventory(host))
        .unwrap_or_default();
    for stack in stacks {
        let Some(id) = ids.get(&stack.item()) else { continue };
        *have.entry(StackKey::plain(id)).or_insert(0) += stack.count();
    }
    have
}

/// Build an `ItemStack` for rendering in `DrawContext::gui_draw_item_with`, preserving potion
/// components via `host.recipe_result(...)` when components are present.
pub fn resolve_item_stack(
    host: &dyn ClientHost,
    id_to_key: &HashMap<String, ItemKey>,
    entry: &ItemEntry,
) -> Option<ItemStack> {
    if let Some(potion_id) = entry
        .components
        .split("potion:\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
    {
        let json = format!(
            "{{\"id\":\"{}\",\"count\":{},\"components\":{{\"minecraft:potion_contents\":{{\"potion\":\"{}\"}}}}}}",
            entry.id,
            entry.count.clamp(1, 99),
            potion_id
        );
        if let Ok(Some(stack)) = host.recipe_result(&json) {
            return Some(stack);
        }
    }
    let &key = id_to_key.get(&entry.id)?;
    ItemStack::new(key, entry.count.clamp(1, 99)).or_else(|| Some(ItemStack::of(key)))
}

/// Execute a non-crafting station `+` recipe transfer (Furnace, Blast Furnace, Smoker,
/// Stonecutter, Smithing Table, Brewing Stand) via `MenuRef::click` and `MenuRef::click_button`.
pub fn execute_station_transfer(
    host: &mut dyn ClientHost,
    ids: &HashMap<ItemKey, String>,
    index: &RecipeIndex,
    station: StationMenu,
    recipe: &RecipeEntry,
    max: bool,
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
        let item = menu
            .slot(host, idx)
            .flatten()
            .and_then(|stack| {
                let id = ids.get(&stack.item())?.clone();
                Some(ItemEntry::with_count(id, stack.count().max(1)))
            });
        snapshots.push(SlotSnapshot { item });
    }

    let stonecutter_button = if station == StationMenu::Stonecutter {
        if let RecipeKind::Stonecutting { input, .. } = &recipe.kind {
            // Pick the input item the player actually has in slot 0 or inventory.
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

    let Ok(steps) = plan_station_transfer(station, recipe, &snapshots, cursor_empty, max, stonecutter_button) else {
        return false;
    };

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
