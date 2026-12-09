//! Pure data types for EMI for Horizon (ported from emilyploszaj/emi, MIT).

use std::cmp::Ordering;

/// A canonical item stack identity + count, independent of Horizon's runtime `ItemKey`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemEntry {
    pub id: String,
    pub count: u32,
    pub components: String,
}

impl ItemEntry {
    pub fn plain(id: impl Into<String>) -> Self {
        Self { id: id.into(), count: 1, components: String::new() }
    }

    pub fn with_count(id: impl Into<String>, count: u32) -> Self {
        Self { id: id.into(), count: count.max(1), components: String::new() }
    }

    pub fn with_components(id: impl Into<String>, count: u32, components: impl Into<String>) -> Self {
        Self { id: id.into(), count: count.max(1), components: components.into() }
    }

    /// Identity key ignoring stack count (item id + components).
    pub fn identity(&self) -> StackKey {
        StackKey { id: self.id.clone(), components: self.components.clone() }
    }

    /// Whether `self` (shown in a recipe slot/output) matches the queried `picked` stack.
    /// When `picked` has components (e.g. a specific potion), components must match strictly.
    pub fn matches(&self, picked: &ItemEntry) -> bool {
        self.id == picked.id && (picked.components.is_empty() || self.components == picked.components)
    }

    /// The namespace of this item id (`"minecraft"` if bare).
    pub fn namespace(&self) -> &str {
        self.id.split(':').next().unwrap_or("minecraft")
    }

    /// The path of this item id (after `:`).
    pub fn path(&self) -> &str {
        self.id.split_once(':').map_or(self.id.as_str(), |(_, p)| p)
    }
}

/// Count-independent stack identity for favorites, inventory maps, and BoM remainders.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StackKey {
    pub id: String,
    pub components: String,
}

impl StackKey {
    pub fn plain(id: impl Into<String>) -> Self {
        Self { id: id.into(), components: String::new() }
    }

    pub fn new(id: impl Into<String>, components: impl Into<String>) -> Self {
        Self { id: id.into(), components: components.into() }
    }

    /// Serialize to a single line for `favorites.txt`.
    pub fn to_line(&self) -> String {
        if self.components.is_empty() {
            self.id.clone()
        } else {
            format!("{}{}", self.id, self.components)
        }
    }

    /// Parse a single line from `favorites.txt` (compatible with legacy plain-id lines).
    pub fn from_line(line: &str) -> Option<Self> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(bracket) = trimmed.find('[') {
            let id = trimmed[..bracket].trim();
            let components = trimmed[bracket..].trim();
            if id.is_empty() {
                return None;
            }
            Some(Self { id: id.to_owned(), components: components.to_owned() })
        } else {
            Some(Self::plain(trimmed))
        }
    }
}

/// Recipe categories ordered identically to EMI's `VanillaPlugin` (crafting first, then cooking,
/// stonecutting, smithing, brewing, modded categories, and tags last).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RecipeCategory {
    Crafting,
    Smelting,
    Blasting,
    Smoking,
    CampfireCooking,
    Stonecutting,
    Smithing,
    Brewing,
    Modded {
        kind: String,
        icon: String,
        name: String,
    },
    Tag,
}

impl RecipeCategory {
    /// Canonical category priority matching EMI's `VanillaPlugin` registration order.
    pub fn priority(&self) -> u8 {
        match self {
            Self::Crafting => 0,
            Self::Smelting => 1,
            Self::Blasting => 2,
            Self::Smoking => 3,
            Self::CampfireCooking => 4,
            Self::Stonecutting => 5,
            Self::Smithing => 6,
            Self::Brewing => 7,
            Self::Modded { .. } => 8,
            Self::Tag => 9,
        }
    }

    /// Stable category identifier (e.g. `"minecraft:crafting"`).
    pub fn id(&self) -> &str {
        match self {
            Self::Crafting => "minecraft:crafting",
            Self::Smelting => "minecraft:smelting",
            Self::Blasting => "minecraft:blasting",
            Self::Smoking => "minecraft:smoking",
            Self::CampfireCooking => "minecraft:campfire_cooking",
            Self::Stonecutting => "minecraft:stonecutting",
            Self::Smithing => "minecraft:smithing",
            Self::Brewing => "minecraft:brewing",
            Self::Modded { kind, .. } => kind.as_str(),
            Self::Tag => "emi:tag",
        }
    }

    /// Tab icon item id.
    pub fn icon_id(&self) -> &str {
        match self {
            Self::Crafting => "minecraft:crafting_table",
            Self::Smelting => "minecraft:furnace",
            Self::Blasting => "minecraft:blast_furnace",
            Self::Smoking => "minecraft:smoker",
            Self::CampfireCooking => "minecraft:campfire",
            Self::Stonecutting => "minecraft:stonecutter",
            Self::Smithing => "minecraft:smithing_table",
            Self::Brewing => "minecraft:brewing_stand",
            Self::Modded { icon, .. } => icon.as_str(),
            Self::Tag => "minecraft:name_tag",
        }
    }

    /// Workstation item id(s) associated with this category (shown in EMI's workstation bar).
    pub fn workstations(&self) -> Vec<String> {
        match self {
            Self::Crafting => vec!["minecraft:crafting_table".into()],
            Self::Smelting => vec!["minecraft:furnace".into()],
            Self::Blasting => vec!["minecraft:blast_furnace".into()],
            Self::Smoking => vec!["minecraft:smoker".into()],
            Self::CampfireCooking => vec!["minecraft:campfire".into(), "minecraft:soul_campfire".into()],
            Self::Stonecutting => vec!["minecraft:stonecutter".into()],
            Self::Smithing => vec!["minecraft:smithing_table".into()],
            Self::Brewing => vec!["minecraft:brewing_stand".into()],
            Self::Modded { icon, .. } => vec![icon.clone()],
            Self::Tag => Vec::new(),
        }
    }

    /// Translation key + English fallback for the category header bar.
    pub fn title_key_and_fallback(&self) -> (&str, String) {
        match self {
            Self::Crafting => ("emi.category.crafting", "Crafting".into()),
            Self::Smelting => ("emi.category.smelting", "Smelting".into()),
            Self::Blasting => ("emi.category.blasting", "Blasting".into()),
            Self::Smoking => ("emi.category.smoking", "Smoking".into()),
            Self::CampfireCooking => ("emi.category.campfire_cooking", "Campfire Cooking".into()),
            Self::Stonecutting => ("emi.category.stonecutting", "Stonecutting".into()),
            Self::Smithing => ("emi.category.smithing", "Smithing".into()),
            Self::Brewing => ("emi.category.brewing", "Brewing".into()),
            Self::Modded { name, .. } => ("", name.clone()),
            Self::Tag => ("emi.category.tag", "Tag".into()),
        }
    }

    /// Map a recipe kind string (`minecraft:crafting`, `crafting`, etc.) to a vanilla category.
    pub fn from_vanilla_kind(kind: &str) -> Option<Self> {
        match kind.strip_prefix("minecraft:").unwrap_or(kind) {
            "crafting" => Some(Self::Crafting),
            "smelting" => Some(Self::Smelting),
            "blasting" => Some(Self::Blasting),
            "smoking" => Some(Self::Smoking),
            "campfire_cooking" => Some(Self::CampfireCooking),
            "stonecutting" => Some(Self::Stonecutting),
            "smithing" | "smithing_transform" | "smithing_trim" => Some(Self::Smithing),
            "brewing" => Some(Self::Brewing),
            _ => None,
        }
    }
}

impl Ord for RecipeCategory {
    fn cmp(&self, other: &Self) -> Ordering {
        self.priority().cmp(&other.priority()).then_with(|| self.id().cmp(other.id()))
    }
}

impl PartialOrd for RecipeCategory {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The structured contents of a single recipe, matching EMI's recipe widget layouts.
#[derive(Clone, Debug, PartialEq)]
pub enum RecipeKind {
    /// 3x3 crafting grid (always 9 slots, padded & centered like `EmiCraftingRecipe`).
    Crafting {
        slots: [Vec<ItemEntry>; 9],
        output: ItemEntry,
        shapeless: bool,
        note: String,
    },
    /// Furnace / Blast Furnace / Smoker / Campfire cooking (`EmiCookingRecipe`).
    Cooking {
        input: Vec<ItemEntry>,
        output: ItemEntry,
        ticks: Option<u32>,
        experience: Option<f32>,
        infini_burn: bool,
    },
    /// Stonecutter (`EmiStonecuttingRecipe`).
    Stonecutting {
        input: Vec<ItemEntry>,
        output: ItemEntry,
    },
    /// Smithing Table (`EmiSmithingRecipe`).
    Smithing {
        template: Vec<ItemEntry>,
        base: Vec<ItemEntry>,
        addition: Vec<ItemEntry>,
        output: ItemEntry,
        note: String,
    },
    /// Brewing Stand (`EmiBrewingRecipe`).
    Brewing {
        bottle: Vec<ItemEntry>,
        reagent: Vec<ItemEntry>,
        output: ItemEntry,
    },
    /// Modded / unknown recipe type laid out as a compact grid -> outputs.
    Generic {
        width: usize,
        height: usize,
        inputs: Vec<Vec<ItemEntry>>,
        outputs: Vec<ItemEntry>,
        note: String,
    },
    /// Tag membership view (`EmiTagRecipe`): tag name and member stacks (no crafting arrow).
    Tag {
        tag_name: String,
        members: Vec<ItemEntry>,
    },
}

/// One indexed recipe ready for lookup, layout, transfer, and BoM expansion.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeEntry {
    pub id: String,
    pub category: RecipeCategory,
    pub kind: RecipeKind,
    /// Whether the `+` recipe-transfer button is available (standard crafting recipes with an id).
    pub transferable: bool,
    /// Whether this recipe is eligible for BoM / Recipe Tree expansion.
    pub supports_tree: bool,
}

impl RecipeEntry {
    /// Every non-empty input slot's candidate list (in slot order).
    pub fn input_slots(&self) -> Vec<&[ItemEntry]> {
        match &self.kind {
            RecipeKind::Crafting { slots, .. } => slots.iter().map(Vec::as_slice).filter(|s| !s.is_empty()).collect(),
            RecipeKind::Cooking { input, .. } => vec![input.as_slice()],
            RecipeKind::Stonecutting { input, .. } => vec![input.as_slice()],
            RecipeKind::Smithing { template, base, addition, .. } => {
                [template.as_slice(), base.as_slice(), addition.as_slice()]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect()
            }
            RecipeKind::Brewing { bottle, reagent, .. } => vec![bottle.as_slice(), reagent.as_slice()],
            RecipeKind::Generic { inputs, .. } => inputs.iter().map(Vec::as_slice).filter(|s| !s.is_empty()).collect(),
            RecipeKind::Tag { .. } => Vec::new(),
        }
    }

    /// Every output stack this recipe produces.
    pub fn outputs(&self) -> Vec<&ItemEntry> {
        match &self.kind {
            RecipeKind::Crafting { output, .. }
            | RecipeKind::Cooking { output, .. }
            | RecipeKind::Stonecutting { output, .. }
            | RecipeKind::Smithing { output, .. }
            | RecipeKind::Brewing { output, .. } => vec![output],
            RecipeKind::Generic { outputs, .. } => outputs.iter().collect(),
            RecipeKind::Tag { .. } => Vec::new(),
        }
    }

    pub fn primary_output(&self) -> Option<&ItemEntry> {
        self.outputs().into_iter().next()
    }

    pub fn matches_output(&self, picked: &ItemEntry) -> bool {
        self.outputs().into_iter().any(|out| out.matches(picked))
    }

    pub fn matches_input(&self, picked: &ItemEntry) -> bool {
        self.input_slots().into_iter().any(|slot| slot.iter().any(|s| s.matches(picked)))
    }

    /// Exact port of EMI's `EmiApi.getSmallestPresence`: prefers recipes that specifically ask for
    /// `picked` (ingredient list length 1) over recipes taking a large tag containing `picked`.
    pub fn smallest_presence(&self, picked: &ItemEntry) -> usize {
        self.input_slots()
            .into_iter()
            .filter(|slot| slot.iter().any(|s| s.matches(picked)))
            .map(|slot| slot.len())
            .min()
            .unwrap_or(usize::MAX)
    }

    /// Display width in GUI pixels matching EMI's recipe widgets.
    pub fn display_width(&self) -> f32 {
        match &self.kind {
            RecipeKind::Crafting { .. } => 118.0,
            RecipeKind::Cooking { .. } => 82.0,
            RecipeKind::Stonecutting { .. } => 76.0,
            RecipeKind::Smithing { .. } => 112.0,
            RecipeKind::Brewing { .. } => 96.0,
            RecipeKind::Generic { width, outputs, .. } => {
                let in_w = (*width).clamp(1, 3) as f32 * 18.0;
                let out_w = outputs.len().clamp(1, 4) as f32 * 18.0;
                in_w + 30.0 + out_w
            }
            RecipeKind::Tag { members, .. } => {
                let cols = members.len().clamp(1, 8) as f32;
                (cols * 18.0).max(126.0)
            }
        }
    }

    /// Display height in GUI pixels matching EMI's recipe widgets.
    pub fn display_height(&self) -> f32 {
        match &self.kind {
            RecipeKind::Crafting { note, .. } => if note.is_empty() { 54.0 } else { 65.0 },
            RecipeKind::Cooking { .. } => 38.0,
            RecipeKind::Stonecutting { .. } => 18.0,
            RecipeKind::Smithing { note, .. } => if note.is_empty() { 18.0 } else { 29.0 },
            RecipeKind::Brewing { .. } => 36.0,
            RecipeKind::Generic { height, note, .. } => {
                let base = ((*height).clamp(1, 3) as f32 * 18.0).max(26.0);
                if note.is_empty() { base } else { base + 11.0 }
            }
            RecipeKind::Tag { members, .. } => {
                let rows = members.len().min(32).div_ceil(8).max(1) as f32;
                12.0 + rows * 18.0
            }
        }
    }
}

/// One category tab in the Recipe Screen.
#[derive(Clone, Debug, PartialEq)]
pub struct CategoryTab {
    pub category: RecipeCategory,
    pub recipes: Vec<RecipeEntry>,
}

/// Human-readable mod name from a namespace, matching EMI's tooltip formatting:
/// `"minecraft"` -> `"Minecraft"`, `"create_deco"` -> `"Create Deco"`.
pub fn format_mod_name(namespace: &str) -> String {
    if namespace == "minecraft" {
        return "Minecraft".into();
    }
    namespace
        .split(['_', '-'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|c| c.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Format a `/give` command preserving item components (e.g. potion effects).
pub fn format_give_command(entry: &ItemEntry, count: u32) -> String {
    let count = count.max(1);
    if entry.components.is_empty() {
        format!("/give @s {} {}", entry.id, count)
    } else {
        format!("/give @s {}{} {}", entry.id, entry.components, count)
    }
}
