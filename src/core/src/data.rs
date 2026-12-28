//! Pure, zero-dependency EMI resource/data-pack JSON loader and applier.
//!
//! Ported from `EmiData.java`, `RecipeDefaultLoader.java`, and `EmiTagExclusionsLoader.java`
//! (https://github.com/emilyploszaj/emi, MIT). Supports all 7 EMI JSON directories:
//! - `emi/aliases/*.json`
//! - `emi/index/stacks/*.json`
//! - `emi/recipe/defaults/*.json`
//! - `emi/tag/exclusions/*.json`
//! - `emi/category/properties/*.json`
//! - `emi/recipe/filters/*.json`
//! - `emi/recipe/additions/*.json` (`emi:info`, `emi:world_interaction`)

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::bom::DefaultRecipes;
use crate::model::{FluidEntry, ItemEntry, RecipeCategory, RecipeEntry, RecipeKind, StackKey};
use crate::search::{SearchItem, regex_search};

/// Minimal zero-dependency JSON AST for `emi-core`.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Array(Vec<JsonVal>),
    Object(Vec<(String, JsonVal)>),
}

impl JsonVal {
    pub fn parse(input: &str) -> Option<Self> {
        let mut p = JsonParser { bytes: input.as_bytes(), pos: 0 };
        let val = p.parse_value()?;
        p.skip_ws();
        Some(val)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Num(n) => Some(*n as i64),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, JsonVal)]> {
        match self {
            Self::Object(o) => Some(o.as_slice()),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonVal> {
        self.as_object()?.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n') {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Option<JsonVal> {
        self.skip_ws();
        match self.peek()? {
            b'"' => self.parse_string().map(JsonVal::Str),
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b't' => self.expect(b"true").then_some(JsonVal::Bool(true)),
            b'f' => self.expect(b"false").then_some(JsonVal::Bool(false)),
            b'n' => self.expect(b"null").then_some(JsonVal::Null),
            b'-' | b'0'..=b'9' => self.parse_number().map(JsonVal::Num),
            _ => None,
        }
    }

    fn expect(&mut self, lit: &[u8]) -> bool {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.peek() != Some(b'"') {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Some(out);
            }
            if b == b'\\' {
                let esc = *self.bytes.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.bytes.get(self.pos..self.pos + 4)?).ok()?;
                        self.pos += 4;
                        let cp = u32::from_str_radix(hex, 16).ok()?;
                        if let Some(ch) = char::from_u32(cp) {
                            out.push(ch);
                        }
                    }
                    other => out.push(other as char),
                }
            } else {
                // Decode valid UTF-8 slice up to next `"` or `\`.
                let start = self.pos - 1;
                while self.pos < self.bytes.len() && !matches!(self.bytes[self.pos], b'"' | b'\\') {
                    self.pos += 1;
                }
                let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                out.push_str(s);
            }
        }
        None
    }

    fn parse_number(&mut self) -> Option<f64> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
        {
            self.pos += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.pos]).ok()?.parse::<f64>().ok()
    }

    fn parse_array(&mut self) -> Option<JsonVal> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Some(JsonVal::Array(items));
            }
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(JsonVal::Array(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_object(&mut self) -> Option<JsonVal> {
        self.pos += 1; // '{'
        let mut pairs = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Some(JsonVal::Object(pairs));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return None;
            }
            self.pos += 1;
            let val = self.parse_value()?;
            pairs.push((key, val));
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(JsonVal::Object(pairs));
                }
                _ => return None,
            }
        }
    }
}

/// Exact or `/regex/` string matcher used by EMI filters (`index/stacks`, `recipe/filters`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StringFilter {
    Exact(String),
    Regex(String),
}

impl StringFilter {
    pub fn parse(raw: &str) -> Self {
        if raw.len() >= 2 && raw.starts_with('/') && raw.ends_with('/') {
            Self::Regex(raw[1..raw.len() - 1].to_owned())
        } else {
            Self::Exact(raw.to_owned())
        }
    }

    pub fn matches(&self, target: &str) -> bool {
        match self {
            Self::Exact(s) => target == s,
            Self::Regex(pat) => regex_search(pat, target),
        }
    }
}

/// Parsed EMI stack reference (`item:minecraft:oak_planks`, `fluid:minecraft:water`, `#item:minecraft:planks`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmiStackRef {
    Item(ItemEntry),
    Fluid(FluidEntry),
    Tag(String),
}

fn canonical_id(id: &str) -> String {
    if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") }
}

impl EmiStackRef {
    pub fn parse_val(v: &JsonVal) -> Option<Self> {
        if let Some(s) = v.as_str() {
            return Self::parse_str(s);
        }
        // Object form: {"type":"item","id":"minecraft:stone","amount":1} or {"stack":"item:..."}
        if let Some(obj_stack) = v.get("stack").and_then(JsonVal::as_str) {
            return Self::parse_str(obj_stack);
        }
        let kind = v.get("type").and_then(JsonVal::as_str).unwrap_or("item");
        let id = v.get("id").and_then(JsonVal::as_str)?;
        let amount = v.get("amount").and_then(JsonVal::as_i64).unwrap_or(1).max(1) as u32;
        match kind {
            "fluid" | "emi:fluid" => Some(Self::Fluid(FluidEntry::new(canonical_id(id), amount.max(1000)))),
            "tag" | "emi:tag" => Some(Self::Tag(canonical_id(id.trim_start_matches('#')))),
            _ => Some(Self::Item(ItemEntry::with_count(canonical_id(id), amount))),
        }
    }

    pub fn parse_str(raw: &str) -> Option<Self> {
        let s = raw.trim();
        if s.is_empty() {
            return None;
        }
        if let Some(rest) = s.strip_prefix("#item:").or_else(|| s.strip_prefix("tag:item:")) {
            return Some(Self::Tag(canonical_id(rest)));
        }
        if let Some(rest) = s.strip_prefix('#') {
            return Some(Self::Tag(canonical_id(rest)));
        }
        if let Some(rest) = s.strip_prefix("fluid:") {
            let id = rest.split(['{', '[']).next().unwrap_or(rest);
            return Some(Self::Fluid(FluidEntry::new(canonical_id(id), 1000)));
        }
        let rest = s.strip_prefix("item:").unwrap_or(s);
        // Optional trailing SNBT/component block
        if let Some(idx) = rest.find('[') {
            let id = canonical_id(&rest[..idx]);
            let comps = &rest[idx..];
            return Some(Self::Item(ItemEntry::with_components(id, 1, comps)));
        }
        if let Some(idx) = rest.find('{') {
            let id = canonical_id(&rest[..idx]);
            let snbt = &rest[idx..];
            if let Some(p) = snbt.split("potion:\"").nth(1).and_then(|r| r.split('"').next()) {
                let comps = format!("[minecraft:potion_contents={{potion:\"{}\"}}]", canonical_id(p));
                return Some(Self::Item(ItemEntry::with_components(id, 1, comps)));
            }
            return Some(Self::Item(ItemEntry::plain(id)));
        }
        Some(Self::Item(ItemEntry::plain(canonical_id(rest))))
    }
}

fn array_or_singleton<'a>(obj: &'a JsonVal, key: &str) -> Vec<&'a JsonVal> {
    let Some(v) = obj.get(key) else {
        return Vec::new();
    };
    match v.as_array() {
        Some(arr) => arr.iter().collect(),
        None => vec![v],
    }
}

/// One search alias entry from `emi/aliases/*.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmiAlias {
    pub stacks: Vec<EmiStackRef>,
    pub texts: Vec<String>,
}

/// One added index stack with optional insertion anchor (`after`) from `emi/index/stacks/*.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddedStack {
    pub stack: EmiStackRef,
    pub after: Option<EmiStackRef>,
}

/// Index stack mutations from `emi/index/stacks/*.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexStackData {
    pub disable: bool,
    pub added: Vec<AddedStack>,
    pub removed: Vec<EmiStackRef>,
    pub filters: Vec<StringFilter>,
}

/// Recipe defaults from `emi/recipe/defaults/*.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackRecipeDefaults {
    pub replace: bool,
    pub disabled: Vec<String>,
    pub added: Vec<String>,
    pub resolutions: BTreeMap<String, Vec<EmiStackRef>>,
    pub tags: BTreeMap<String, EmiStackRef>,
}

/// Tag exclusions from `emi/tag/exclusions/*.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagExclusions {
    pub replace: bool,
    pub global: HashSet<String>,
    pub by_type: BTreeMap<String, HashSet<String>>,
}

impl TagExclusions {
    pub fn is_excluded(&self, tag_id: &str) -> bool {
        let canon = canonical_id(tag_id);
        self.global.contains(&canon)
            || self.by_type.get("minecraft:item").is_some_and(|set| set.contains(&canon))
            || self.by_type.get("item").is_some_and(|set| set.contains(&canon))
    }
}

/// Recipe sorting override from `emi/category/properties/*.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategorySort {
    None,
    InputThenOutput,
    OutputThenInput,
    Identifier,
}

/// Category display/ordering overrides from `emi/category/properties/*.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CategoryProperties {
    pub order: Option<i32>,
    pub icon_stack: Option<String>,
    pub sort: Option<CategorySort>,
}

/// Recipe hide filter from `emi/recipe/filters/*.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecipeFilter {
    pub id: Option<StringFilter>,
    pub category: Option<StringFilter>,
}

impl RecipeFilter {
    pub fn matches(&self, recipe: &RecipeEntry) -> bool {
        if self.id.is_none() && self.category.is_none() {
            return false;
        }
        let id_ok = self.id.as_ref().is_none_or(|f| f.matches(&recipe.id));
        let cat_id = category_canonical_id(&recipe.category);
        let cat_ok = self.category.as_ref().is_none_or(|f| f.matches(&cat_id));
        id_ok && cat_ok
    }
}

/// Canonical EMI category identifier (e.g. `minecraft:crafting`, `emi:world_interaction`).
pub fn category_canonical_id(cat: &RecipeCategory) -> String {
    match cat {
        RecipeCategory::Crafting => "minecraft:crafting".into(),
        RecipeCategory::Smelting => "minecraft:smelting".into(),
        RecipeCategory::Blasting => "minecraft:blasting".into(),
        RecipeCategory::Smoking => "minecraft:smoking".into(),
        RecipeCategory::CampfireCooking => "minecraft:campfire_cooking".into(),
        RecipeCategory::Stonecutting => "minecraft:stonecutting".into(),
        RecipeCategory::Smithing => "minecraft:smithing".into(),
        RecipeCategory::AnvilRepairing => "emi:anvil_repairing".into(),
        RecipeCategory::Brewing => "minecraft:brewing".into(),
        RecipeCategory::Grinding => "emi:grinding".into(),
        RecipeCategory::WorldInteraction => "emi:world_interaction".into(),
        RecipeCategory::Composting => "emi:composting".into(),
        RecipeCategory::Fuel => "emi:fuel".into(),
        RecipeCategory::BlockDrops => "emi:block_drops".into(),
        RecipeCategory::MobDrops => "emi:mob_drops".into(),
        RecipeCategory::ChestLoot => "emi:chest_loot".into(),
        RecipeCategory::Info => "emi:info".into(),
        RecipeCategory::Modded { kind, .. } => kind.clone(),
        RecipeCategory::Tag => "emi:tag".into(),
    }
}

/// Aggregated EMI pack data parsed across all 7 reload listeners.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EmiPackData {
    pub aliases: Vec<EmiAlias>,
    pub index_stacks: Vec<IndexStackData>,
    pub defaults: PackRecipeDefaults,
    pub tag_exclusions: TagExclusions,
    pub category_properties: HashMap<String, CategoryProperties>,
    pub recipe_filters: Vec<RecipeFilter>,
    pub recipe_additions: Vec<RecipeEntry>,
}

impl EmiPackData {
    /// Parse an `emi/aliases/*.json` file.
    pub fn parse_aliases_json(&mut self, text: &str) {
        let Some(root) = JsonVal::parse(text) else { return };
        for el in root.get("aliases").and_then(JsonVal::as_array).unwrap_or(&[]) {
            let stacks: Vec<EmiStackRef> =
                array_or_singleton(el, "stacks").into_iter().filter_map(EmiStackRef::parse_val).collect();
            let texts: Vec<String> =
                array_or_singleton(el, "text").into_iter().filter_map(JsonVal::as_str).map(str::to_owned).collect();
            if !stacks.is_empty() && !texts.is_empty() {
                self.aliases.push(EmiAlias { stacks, texts });
            }
        }
    }

    /// Parse an `emi/index/stacks/*.json` file.
    pub fn parse_index_stacks_json(&mut self, text: &str) {
        let Some(root) = JsonVal::parse(text) else { return };
        let disable = root.get("disable").and_then(JsonVal::as_bool).unwrap_or(false);
        let mut added = Vec::new();
        for el in root.get("added").and_then(JsonVal::as_array).unwrap_or(&[]) {
            if let Some(stack) = el.get("stack").and_then(EmiStackRef::parse_val) {
                let after = el.get("after").and_then(EmiStackRef::parse_val);
                added.push(AddedStack { stack, after });
            }
        }
        let removed: Vec<EmiStackRef> = root
            .get("removed")
            .and_then(JsonVal::as_array)
            .unwrap_or(&[])
            .iter()
            .filter_map(EmiStackRef::parse_val)
            .collect();
        let filters: Vec<StringFilter> = root
            .get("filters")
            .and_then(JsonVal::as_array)
            .unwrap_or(&[])
            .iter()
            .filter_map(JsonVal::as_str)
            .map(StringFilter::parse)
            .collect();
        self.index_stacks.push(IndexStackData { disable, added, removed, filters });
    }

    /// Parse an `emi/recipe/defaults/*.json` file.
    pub fn parse_recipe_defaults_json(&mut self, text: &str) {
        let Some(root) = JsonVal::parse(text) else { return };
        if root.get("replace").and_then(JsonVal::as_bool).unwrap_or(false) {
            self.defaults = PackRecipeDefaults { replace: true, ..Default::default() };
        }
        for el in root.get("disabled").and_then(JsonVal::as_array).unwrap_or(&[]) {
            if let Some(s) = el.as_str() {
                let id = canonical_id(s);
                self.defaults.added.retain(|a| a != &id);
                self.defaults.disabled.push(id);
            }
        }
        for key in ["added", "recipes"] {
            for el in root.get(key).and_then(JsonVal::as_array).unwrap_or(&[]) {
                if let Some(s) = el.as_str() {
                    let id = canonical_id(s);
                    if !self.defaults.added.contains(&id) {
                        self.defaults.added.push(id);
                    }
                }
            }
        }
        if let Some(res_obj) = root.get("resolutions").and_then(JsonVal::as_object) {
            for (k, v) in res_obj {
                let stacks: Vec<EmiStackRef> =
                    v.as_array().unwrap_or(&[]).iter().filter_map(EmiStackRef::parse_val).collect();
                if !stacks.is_empty() {
                    self.defaults.resolutions.insert(canonical_id(k), stacks);
                }
            }
        }
        if let Some(tags_obj) = root.get("tags").and_then(JsonVal::as_object) {
            for (k, v) in tags_obj {
                if let Some(sr) = EmiStackRef::parse_val(v) {
                    self.defaults.tags.insert(canonical_id(k.trim_start_matches('#')), sr);
                }
            }
        }
    }

    /// Parse an `emi/tag/exclusions/*.json` file.
    pub fn parse_tag_exclusions_json(&mut self, text: &str) {
        let Some(root) = JsonVal::parse(text) else { return };
        if root.get("replace").and_then(JsonVal::as_bool).unwrap_or(false) {
            self.tag_exclusions = TagExclusions { replace: true, ..Default::default() };
        }
        for (key, val) in root.as_object().unwrap_or(&[]) {
            let Some(arr) = val.as_array() else { continue };
            for el in arr {
                let Some(raw) = el.as_str() else { continue };
                let eid = canonical_id(raw.trim_start_matches('#'));
                let forge_alias = eid.strip_prefix("c:").map(|p| format!("forge:{p}"));
                if key == "exclusions" {
                    self.tag_exclusions.global.insert(eid);
                    if let Some(fa) = forge_alias {
                        self.tag_exclusions.global.insert(fa);
                    }
                } else {
                    let set = self.tag_exclusions.by_type.entry(canonical_id(key)).or_default();
                    set.insert(eid);
                    if let Some(fa) = forge_alias {
                        set.insert(fa);
                    }
                }
            }
        }
    }

    /// Parse an `emi/category/properties/*.json` file.
    pub fn parse_category_properties_json(&mut self, text: &str) {
        let Some(root) = JsonVal::parse(text) else { return };
        for (cat_id, val) in root.as_object().unwrap_or(&[]) {
            if val.as_object().is_none() {
                continue;
            }
            let props = self.category_properties.entry(canonical_id(cat_id)).or_default();
            if let Some(order) = val.get("order").and_then(JsonVal::as_i64) {
                props.order = Some(order as i32);
            }
            if let Some(icon_stack) = val.get("icon").and_then(|i| i.get("stack")).and_then(EmiStackRef::parse_val) {
                if let EmiStackRef::Item(item) = icon_stack {
                    props.icon_stack = Some(item.id);
                }
            }
            if let Some(sort) = val.get("sort").and_then(JsonVal::as_str) {
                props.sort = match sort {
                    "none" => Some(CategorySort::None),
                    "input_then_output" => Some(CategorySort::InputThenOutput),
                    "output_then_input" => Some(CategorySort::OutputThenInput),
                    "identifier" => Some(CategorySort::Identifier),
                    _ => props.sort,
                };
            }
        }
    }

    /// Parse an `emi/recipe/filters/*.json` file.
    pub fn parse_recipe_filters_json(&mut self, text: &str) {
        let Some(root) = JsonVal::parse(text) else { return };
        for el in root.get("filters").and_then(JsonVal::as_array).unwrap_or(&[]) {
            let id = el.get("id").and_then(JsonVal::as_str).map(StringFilter::parse);
            let category = el.get("category").and_then(JsonVal::as_str).map(StringFilter::parse);
            if id.is_some() || category.is_some() {
                self.recipe_filters.push(RecipeFilter { id, category });
            }
        }
    }

    /// Parse an `emi/recipe/additions/*.json` file (`emi:info` and `emi:world_interaction`).
    pub fn parse_recipe_addition_json(&mut self, resource_id: &str, text: &str) {
        let Some(root) = JsonVal::parse(text) else { return };
        let Some(kind) = root.get("type").and_then(JsonVal::as_str) else { return };
        let path = resource_id.split_once(':').map_or(resource_id, |(_, p)| p);
        let id = format!("emi:/generated/{path}");
        match kind {
            "emi:info" => {
                let stacks: Vec<ItemEntry> = array_or_singleton(&root, "stacks")
                    .into_iter()
                    .filter_map(EmiStackRef::parse_val)
                    .filter_map(|r| match r {
                        EmiStackRef::Item(e) => Some(e),
                        _ => None,
                    })
                    .collect();
                let lines: Vec<String> = array_or_singleton(&root, "text")
                    .into_iter()
                    .filter_map(JsonVal::as_str)
                    .map(str::to_owned)
                    .collect();
                if !stacks.is_empty() && !lines.is_empty() {
                    self.recipe_additions.push(RecipeEntry {
                        id,
                        category: RecipeCategory::Info,
                        kind: RecipeKind::Info { stacks, text: lines.join("\n") },
                        transferable: false,
                        supports_tree: false,
                    });
                }
            }
            "emi:world_interaction" => {
                let mut left_items = Vec::new();
                let mut left_fluid = None;
                for sr in array_or_singleton(&root, "left").into_iter().filter_map(EmiStackRef::parse_val) {
                    match sr {
                        EmiStackRef::Item(e) => left_items.push(e),
                        EmiStackRef::Fluid(f) => left_fluid = Some(f),
                        EmiStackRef::Tag(_) => {}
                    }
                }
                let mut right_items = Vec::new();
                let mut right_fluid = None;
                for sr in array_or_singleton(&root, "right").into_iter().filter_map(EmiStackRef::parse_val) {
                    match sr {
                        EmiStackRef::Item(e) => right_items.push(e),
                        EmiStackRef::Fluid(f) => right_fluid = Some(f),
                        EmiStackRef::Tag(_) => {}
                    }
                }
                let mut output_item = None;
                let mut output_fluid = None;
                for sr in array_or_singleton(&root, "output").into_iter().filter_map(EmiStackRef::parse_val) {
                    match sr {
                        EmiStackRef::Item(e) if output_item.is_none() => output_item = Some(e),
                        EmiStackRef::Fluid(f) if output_fluid.is_none() => output_fluid = Some(f),
                        _ => {}
                    }
                }
                if output_item.is_some() || output_fluid.is_some() {
                    self.recipe_additions.push(RecipeEntry {
                        id,
                        category: RecipeCategory::WorldInteraction,
                        kind: RecipeKind::WorldInteraction {
                            left_items,
                            left_fluid,
                            right_items,
                            right_fluid,
                            output_item,
                            output_fluid,
                            note: String::new(),
                        },
                        transferable: false,
                        supports_tree: false,
                    });
                }
            }
            _ => {}
        }
    }

    /// Apply `index/stacks` mutations and `aliases` onto the built item index.
    pub fn apply_to_items(
        &self,
        items: &mut Vec<(ItemEntry, SearchItem)>,
        tags: &BTreeMap<String, Vec<String>>,
        translate: &dyn Fn(&str) -> String,
    ) {
        if self.index_stacks.iter().any(|d| d.disable) {
            items.clear();
        }
        // Removals & filters
        let mut removed_keys: HashSet<StackKey> = HashSet::new();
        let mut filters: Vec<&StringFilter> = Vec::new();
        for data in &self.index_stacks {
            for r in &data.removed {
                match r {
                    EmiStackRef::Item(e) => {
                        removed_keys.insert(e.identity());
                    }
                    EmiStackRef::Tag(t) => {
                        if let Some(members) = tags.get(t) {
                            for m in members {
                                removed_keys.insert(StackKey::plain(m));
                            }
                        }
                    }
                    EmiStackRef::Fluid(_) => {}
                }
            }
            filters.extend(data.filters.iter());
        }
        if !removed_keys.is_empty() || !filters.is_empty() {
            items.retain(|(entry, _)| {
                !removed_keys.contains(&entry.identity()) && !filters.iter().any(|f| f.matches(&entry.id))
            });
        }
        // Additions (honoring optional `after` anchor)
        for data in &self.index_stacks {
            for added in &data.added {
                let EmiStackRef::Item(ref entry) = added.stack else { continue };
                let key = entry.identity();
                if items.iter().any(|(e, _)| e.identity() == key) {
                    continue;
                }
                let item_tags: Vec<String> =
                    tags.iter().filter(|(_, ms)| ms.iter().any(|m| m == &entry.id)).map(|(t, _)| t.clone()).collect();
                let search = SearchItem::new(key, &entry.id, &item_tags);
                let pos = added
                    .after
                    .as_ref()
                    .and_then(|after| match after {
                        EmiStackRef::Item(a) => items.iter().position(|(e, _)| e.identity() == a.identity()),
                        _ => None,
                    })
                    .map(|idx| idx + 1);
                match pos {
                    Some(p) if p <= items.len() => items.insert(p, (entry.clone(), search)),
                    _ => items.push((entry.clone(), search)),
                }
            }
        }
        // Search aliases: append resolved alias text to matching SearchItem's `name_lower`
        if !self.aliases.is_empty() {
            let mut by_key: HashMap<StackKey, Vec<String>> = HashMap::new();
            for alias in &self.aliases {
                let resolved: Vec<String> = alias.texts.iter().map(|t| translate(t).to_lowercase()).collect();
                for sr in &alias.stacks {
                    match sr {
                        EmiStackRef::Item(e) => {
                            by_key.entry(e.identity()).or_default().extend(resolved.iter().cloned());
                        }
                        EmiStackRef::Tag(t) => {
                            if let Some(members) = tags.get(t) {
                                for m in members {
                                    by_key.entry(StackKey::plain(m)).or_default().extend(resolved.iter().cloned());
                                }
                            }
                        }
                        EmiStackRef::Fluid(_) => {}
                    }
                }
            }
            for (entry, search) in items.iter_mut() {
                if let Some(extra) = by_key.get(&entry.identity()) {
                    for word in extra {
                        if !word.is_empty() && !search.name_lower.contains(word.as_str()) {
                            search.name_lower.push(' ');
                            search.name_lower.push_str(word);
                        }
                    }
                }
            }
        }
    }

    /// Merge pack-defined recipe defaults (`emi/recipe/defaults/*.json`) into `defaults` without
    /// clobbering explicit user overrides unless `replace` was specified.
    pub fn apply_to_defaults(&self, defaults: &mut DefaultRecipes, recipes: &[RecipeEntry]) {
        if self.defaults.replace {
            defaults.by_output.clear();
        }
        if !self.defaults.disabled.is_empty() {
            defaults.by_output.retain(|_, rec_id| !self.defaults.disabled.contains(rec_id));
        }
        let by_id: HashMap<&str, &RecipeEntry> = recipes.iter().map(|r| (r.id.as_str(), r)).collect();
        for rec_id in &self.defaults.added {
            if let Some(rec) = by_id.get(rec_id.as_str()) {
                if let Some(out) = rec.primary_output() {
                    defaults.by_output.entry(out.identity()).or_insert_with(|| rec.id.clone());
                }
            }
        }
        for (rec_id, outputs) in &self.defaults.resolutions {
            if by_id.contains_key(rec_id.as_str()) {
                for sr in outputs {
                    if let EmiStackRef::Item(e) = sr {
                        defaults.by_output.entry(e.identity()).or_insert_with(|| rec_id.clone());
                    }
                }
            }
        }
    }
}
