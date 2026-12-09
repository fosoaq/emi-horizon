//! Pure loot-table JSON parser for Block Drops, Mob Drops, and Chest Loot views.
//!
//! Zero external dependencies (operates on raw JSON text or structured mini-parser in `emi-core`
//! so `emi-core` remains 100% dependency-free and unit-testable).

use std::collections::HashSet;

use crate::model::{format_mod_name, ItemEntry, LootDrop, RecipeCategory, RecipeEntry, RecipeKind};

/// Parsed loot table summary ready to be converted into a `RecipeEntry`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedLootTable {
    pub id: String,
    pub category: RecipeCategory,
    pub source_label: String,
    pub source_icon: ItemEntry,
    pub drops: Vec<LootDrop>,
}

fn canonical_id(id: &str) -> String {
    if id.contains(':') {
        id.to_owned()
    } else {
        format!("minecraft:{id}")
    }
}

/// Classify a loot table id (`minecraft:blocks/diamond_ore`, `minecraft:entities/zombie`,
/// `minecraft:chests/simple_dungeon`) into its EMI category, human label, and representative icon.
pub fn classify_loot_table(id: &str) -> Option<(RecipeCategory, String, ItemEntry)> {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    if let Some(block_name) = path.strip_prefix("blocks/") {
        if block_name.contains('/') {
            return None;
        }
        let item_id = format!("{ns}:{block_name}");
        return Some((
            RecipeCategory::BlockDrops,
            format_mod_name(block_name),
            ItemEntry::plain(item_id),
        ));
    }
    if let Some(mob_name) = path.strip_prefix("entities/") {
        if mob_name.contains('/') {
            return None;
        }
        let egg_id = format!("{ns}:{mob_name}_spawn_egg");
        return Some((
            RecipeCategory::MobDrops,
            format_mod_name(mob_name),
            ItemEntry::plain(egg_id),
        ));
    }
    if let Some(chest_name) = path.strip_prefix("chests/") {
        let pretty = chest_name
            .split('/')
            .map(format_mod_name)
            .collect::<Vec<_>>()
            .join(" / ");
        return Some((
            RecipeCategory::ChestLoot,
            pretty,
            ItemEntry::plain("minecraft:chest"),
        ));
    }
    None
}

/// Extract item drop entries from a loot table's JSON string without external JSON crate deps.
///
/// Recognizes every `"type": "minecraft:item"` (or bare `"item"`) entry with its `"name"` field
/// and optional `"chance"` condition (`random_chance`), deduplicating by item id while preserving
/// first-seen order.
pub fn parse_loot_table_json(table_id: &str, json: &str) -> Option<ParsedLootTable> {
    let (category, source_label, source_icon) = classify_loot_table(table_id)?;
    let mut drops = Vec::new();
    let mut seen = HashSet::new();

    // Scan JSON object slices containing `"name"` next to `"minecraft:item"` or `"item"`.
    // Loot table entries always look like `{"type":"minecraft:item","name":"minecraft:diamond",...}`
    // (field order may vary, so inspect a local window around each `"name"` occurrence).
    let bytes = json.as_bytes();
    let needle = "\"name\"";
    let mut pos = 0usize;
    while let Some(rel) = json[pos..].find(needle) {
        let abs = pos + rel;
        pos = abs + needle.len();

        // Find the string value after `"name"` : `"..."`
        let after = json[pos..].trim_start();
        let Some(after) = after.strip_prefix(':') else { continue };
        let after = after.trim_start();
        let Some(after) = after.strip_prefix('"') else { continue };
        let Some(end_quote) = after.find('"') else { continue };
        let raw_name = &after[..end_quote];
        if raw_name.is_empty() || raw_name.contains(' ') {
            continue;
        }

        // Find enclosing `{ ... }` around `abs` to verify this object is a loot item entry
        // (and not a loot function/condition/tag name).
        let obj_start = find_enclosing_brace_open(bytes, abs);
        let obj_end = find_enclosing_brace_close(bytes, abs);
        let (Some(s), Some(e)) = (obj_start, obj_end) else { continue };
        let obj = &json[s..=e];
        let is_item_entry = obj.contains("\"minecraft:item\"")
            || obj.contains("\"type\":\"item\"")
            || obj.contains("\"type\": \"item\"");
        if !is_item_entry {
            continue;
        }

        let item_id = canonical_id(raw_name);
        if item_id == "minecraft:air" || !seen.insert(item_id.clone()) {
            continue;
        }

        let chance = extract_chance(obj);
        drops.push(LootDrop { item: ItemEntry::plain(item_id), chance });
        if drops.len() >= 21 {
            break;
        }
    }

    if drops.is_empty() {
        return None;
    }

    Some(ParsedLootTable {
        id: table_id.to_owned(),
        category,
        source_label,
        source_icon,
        drops,
    })
}

fn find_enclosing_brace_open(bytes: &[u8], from: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut i = from;
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b'}' => depth += 1,
            b'{' => {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

fn find_enclosing_brace_close(bytes: &[u8], from: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut i = from;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn extract_chance(obj: &str) -> Option<f32> {
    let idx = obj.find("\"chance\"")?;
    let rest = obj[idx + "\"chance\"".len()..].trim_start().strip_prefix(':')?.trim_start();
    let num_end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
        .unwrap_or(rest.len());
    let val: f32 = rest[..num_end].parse().ok()?;
    (val > 0.0 && val <= 1.0).then_some(val)
}

impl ParsedLootTable {
    /// Convert into a `RecipeEntry` ready for `RecipeIndex` (falling back to a valid icon if the
    /// spawn egg / block item doesn't exist in the item registry).
    pub fn into_recipe(mut self, fallback_icon_exists: impl Fn(&str) -> bool) -> RecipeEntry {
        if !fallback_icon_exists(&self.source_icon.id) {
            self.source_icon = match self.category {
                RecipeCategory::BlockDrops => ItemEntry::plain("minecraft:iron_pickaxe"),
                RecipeCategory::MobDrops => ItemEntry::plain("minecraft:iron_sword"),
                _ => ItemEntry::plain("minecraft:chest"),
            };
        }
        RecipeEntry {
            id: format!("emi:loot/{}", self.id),
            category: self.category,
            kind: RecipeKind::Loot {
                source_label: self.source_label,
                source_icon: self.source_icon,
                drops: self.drops,
            },
            transferable: false,
            supports_tree: false,
        }
    }
}
