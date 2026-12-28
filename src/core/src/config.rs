//! Complete EMI configuration model, presets, keybind definitions, and INI/TOML persistence
//! (ported from `EmiConfig.java` and `ConfigPresets.java`, https://github.com/emilyploszaj/emi, MIT).

use std::fmt;

/// Cheat mode behavior matching `EmiConfig.CheatMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheatMode {
    False,
    Creative,
    True,
}

impl CheatMode {
    pub fn next(self) -> Self {
        match self {
            Self::False => Self::Creative,
            Self::Creative => Self::True,
            Self::True => Self::False,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::False => "false",
            Self::Creative => "creative",
            Self::True => "true",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "false" | "off" | "0" => Some(Self::False),
            "creative" => Some(Self::Creative),
            "true" | "on" | "1" => Some(Self::True),
            _ => None,
        }
    }

    pub fn is_active(self, player_is_creative: bool) -> bool {
        match self {
            Self::False => false,
            Self::Creative => player_is_creative,
            Self::True => true,
        }
    }
}

/// How much hint text EMI adds to tooltips (`EmiConfig.HelpLevel`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpLevel {
    Verbose,
    Normal,
    None,
}

impl HelpLevel {
    pub fn next(self) -> Self {
        match self {
            Self::Verbose => Self::Normal,
            Self::Normal => Self::None,
            Self::None => Self::Verbose,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verbose => "verbose",
            Self::Normal => "normal",
            Self::None => "none",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "verbose" => Some(Self::Verbose),
            "normal" => Some(Self::Normal),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// Where EMI populates its item index from (`EmiConfig.IndexSource`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexSource {
    Creative,
    Registered,
    CreativePlusRegistered,
}

impl IndexSource {
    pub fn next(self) -> Self {
        match self {
            Self::Creative => Self::Registered,
            Self::Registered => Self::CreativePlusRegistered,
            Self::CreativePlusRegistered => Self::Creative,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Creative => "creative",
            Self::Registered => "registered",
            Self::CreativePlusRegistered => "creative_plus_registered",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "creative" => Some(Self::Creative),
            "registered" => Some(Self::Registered),
            "creative_plus_registered" | "creative+registered" => Some(Self::CreativePlusRegistered),
            _ => None,
        }
    }
}

/// Ordering applied to items in the Index sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemOrder {
    Creative,
    Id,
    Name,
    Registry,
}

impl ItemOrder {
    pub fn next(self) -> Self {
        match self {
            Self::Creative => Self::Id,
            Self::Id => Self::Name,
            Self::Name => Self::Registry,
            Self::Registry => Self::Creative,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Creative => "creative",
            Self::Id => "id",
            Self::Name => "name",
            Self::Registry => "registry",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "creative" => Some(Self::Creative),
            "id" => Some(Self::Id),
            "name" => Some(Self::Name),
            "registry" => Some(Self::Registry),
            _ => None,
        }
    }

    pub fn from_choice(choice: usize) -> Self {
        match choice {
            0 => Self::Creative,
            1 => Self::Id,
            2 => Self::Name,
            3 => Self::Registry,
            _ => Self::Creative,
        }
    }

    pub fn to_choice(self) -> usize {
        match self {
            Self::Creative => 0,
            Self::Id => 1,
            Self::Name => 2,
            Self::Registry => 3,
        }
    }
}

/// Fluid amount display unit (`EmiConfig.FluidUnit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FluidUnit {
    Millibuckets,
    Liters,
    Droplets,
}

impl FluidUnit {
    pub fn next(self) -> Self {
        match self {
            Self::Millibuckets => Self::Liters,
            Self::Liters => Self::Droplets,
            Self::Droplets => Self::Millibuckets,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Millibuckets => "millibuckets",
            Self::Liters => "liters",
            Self::Droplets => "droplets",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "millibuckets" | "mb" => Some(Self::Millibuckets),
            "liters" | "l" => Some(Self::Liters),
            "droplets" => Some(Self::Droplets),
            _ => None,
        }
    }

    /// Format `amount_mb` (where 1000 mB = 1 bucket = 1 L = 81000 droplets).
    pub fn format_amount(self, amount_mb: u32) -> String {
        if amount_mb == 0 {
            return String::new();
        }
        match self {
            Self::Millibuckets => {
                if amount_mb % 1000 == 0 {
                    format!("{}B", amount_mb / 1000)
                } else if amount_mb > 1000 && amount_mb % 100 == 0 {
                    format!("{}.{}B", amount_mb / 1000, (amount_mb % 1000) / 100)
                } else {
                    format!("{amount_mb}mB")
                }
            }
            Self::Liters => {
                if amount_mb % 1000 == 0 {
                    format!("{}L", amount_mb / 1000)
                } else if amount_mb % 100 == 0 {
                    format!("{}.{}L", amount_mb / 1000, (amount_mb % 1000) / 100)
                } else {
                    format!("{amount_mb}mL")
                }
            }
            Self::Droplets => {
                let droplets = (amount_mb as u64).saturating_mul(81);
                if droplets >= 1000 && droplets % 1000 == 0 {
                    format!("{}k", droplets / 1000)
                } else {
                    format!("{droplets}")
                }
            }
        }
    }
}

/// Visibility mode for bottom-corner EMI buttons (`EmiConfig.ButtonVisibility`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVisibility {
    Auto,
    Shown,
    Hidden,
}

impl ButtonVisibility {
    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Shown,
            Self::Shown => Self::Hidden,
            Self::Hidden => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Shown => "shown",
            Self::Hidden => "hidden",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "shown" => Some(Self::Shown),
            "hidden" => Some(Self::Hidden),
            _ => None,
        }
    }

    pub fn visible(self, auto_condition: bool) -> bool {
        match self {
            Self::Auto => auto_condition,
            Self::Shown => true,
            Self::Hidden => false,
        }
    }
}

/// Which side of the screen a sidebar or workstation bar sits on (`SidebarSide`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SidebarSide {
    None,
    Left,
    Right,
    Top,
    Bottom,
}

impl SidebarSide {
    pub fn next_all(self) -> Self {
        match self {
            Self::None => Self::Left,
            Self::Left => Self::Right,
            Self::Right => Self::Top,
            Self::Top => Self::Bottom,
            Self::Bottom => Self::None,
        }
    }

    pub fn next_workstation(self) -> Self {
        match self {
            Self::Bottom => Self::Left,
            Self::Left => Self::Right,
            Self::Right => Self::None,
            Self::None | Self::Top => Self::Bottom,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "top" => Some(Self::Top),
            "bottom" => Some(Self::Bottom),
            _ => None,
        }
    }
}

/// All sidebar content types matching upstream `SidebarType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SidebarType {
    None,
    Index,
    Craftables,
    Favorites,
    LookupHistory,
    CraftHistory,
    Empty,
    Chess,
}

impl SidebarType {
    pub const ALL_PAGES: &'static [SidebarType] = &[
        SidebarType::Index,
        SidebarType::Craftables,
        SidebarType::Favorites,
        SidebarType::LookupHistory,
        SidebarType::CraftHistory,
        SidebarType::Empty,
        SidebarType::Chess,
    ];

    pub fn next_focus(self) -> Self {
        match self {
            Self::None => Self::Index,
            Self::Index => Self::Craftables,
            Self::Craftables => Self::Favorites,
            Self::Favorites => Self::LookupHistory,
            Self::LookupHistory => Self::CraftHistory,
            Self::CraftHistory => Self::Empty,
            Self::Empty | Self::Chess => Self::None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Index => "index",
            Self::Craftables => "craftables",
            Self::Favorites => "favorites",
            Self::LookupHistory => "lookup-history",
            Self::CraftHistory => "craft-history",
            Self::Empty => "empty",
            Self::Chess => "chess",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "index" => Some(Self::Index),
            "craftables" => Some(Self::Craftables),
            "favorites" => Some(Self::Favorites),
            "lookup-history" | "lookup_history" => Some(Self::LookupHistory),
            "craft-history" | "craft_history" => Some(Self::CraftHistory),
            "empty" => Some(Self::Empty),
            "chess" => Some(Self::Chess),
            _ => None,
        }
    }

    pub fn translation_key(self) -> &'static str {
        match self {
            Self::None => "sidebar.type.none",
            Self::Index => "sidebar.type.index",
            Self::Craftables => "sidebar.type.craftables",
            Self::Favorites => "sidebar.type.favorites",
            Self::LookupHistory => "sidebar.type.lookup_history",
            Self::CraftHistory => "sidebar.type.craft_history",
            Self::Empty => "sidebar.type.empty",
            Self::Chess => "sidebar.type.chess",
        }
    }

    pub fn fallback_label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Index => "Index",
            Self::Craftables => "Craftables",
            Self::Favorites => "Favorites",
            Self::LookupHistory => "Lookup History",
            Self::CraftHistory => "Craft History",
            Self::Empty => "Empty",
            Self::Chess => "Chess",
        }
    }
}

/// Sidebar visual theme (`SidebarTheme`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarTheme {
    Transparent,
    Vanilla,
    Modern,
}

impl SidebarTheme {
    pub fn next(self) -> Self {
        match self {
            Self::Transparent => Self::Vanilla,
            Self::Vanilla => Self::Modern,
            Self::Modern => Self::Transparent,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Transparent => "transparent",
            Self::Vanilla => "vanilla",
            Self::Modern => "modern",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "transparent" => Some(Self::Transparent),
            "vanilla" => Some(Self::Vanilla),
            "modern" => Some(Self::Modern),
            _ => None,
        }
    }
}

/// Sidebar header visibility (`HeaderType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderType {
    Visible,
    Invisible,
}

impl HeaderType {
    pub fn next(self) -> Self {
        match self {
            Self::Visible => Self::Invisible,
            Self::Invisible => Self::Visible,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Visible => "visible",
            Self::Invisible => "invisible",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "visible" => Some(Self::Visible),
            "invisible" => Some(Self::Invisible),
            _ => None,
        }
    }
}

/// Horizontal alignment for a sidebar (`ScreenAlign.Horizontal`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HorizontalAlign {
    Left,
    Center,
    Right,
}

impl HorizontalAlign {
    pub fn next(self) -> Self {
        match self {
            Self::Left => Self::Center,
            Self::Center => Self::Right,
            Self::Right => Self::Left,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "left" => Some(Self::Left),
            "center" => Some(Self::Center),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

/// Vertical alignment for a sidebar (`ScreenAlign.Vertical`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerticalAlign {
    Top,
    Center,
    Bottom,
}

impl VerticalAlign {
    pub fn next(self) -> Self {
        match self {
            Self::Top => Self::Center,
            Self::Center => Self::Bottom,
            Self::Bottom => Self::Top,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Center => "center",
            Self::Bottom => "bottom",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "top" => Some(Self::Top),
            "center" | "middle" => Some(Self::Center),
            "bottom" => Some(Self::Bottom),
            _ => None,
        }
    }
}

/// What clicking the vanilla recipe book button does (`ui.recipe-book-action`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipeBookAction {
    Default,
    ToggleCraftables,
    ToggleVisibility,
}

impl RecipeBookAction {
    pub fn next(self) -> Self {
        match self {
            Self::Default => Self::ToggleCraftables,
            Self::ToggleCraftables => Self::ToggleVisibility,
            Self::ToggleVisibility => Self::Default,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::ToggleCraftables => "toggle_craftables",
            Self::ToggleVisibility => "toggle_visibility",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "default" => Some(Self::Default),
            "toggle_craftables" => Some(Self::ToggleCraftables),
            "toggle_visibility" => Some(Self::ToggleVisibility),
            _ => None,
        }
    }
}

/// Where status effect icons are positioned relative to container screens (`ui.effect-location`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectLocation {
    Top,
    LeftCompressed,
    RightCompressed,
    Left,
    Right,
    Hidden,
}

impl EffectLocation {
    pub fn next(self) -> Self {
        match self {
            Self::Top => Self::LeftCompressed,
            Self::LeftCompressed => Self::RightCompressed,
            Self::RightCompressed => Self::Left,
            Self::Left => Self::Right,
            Self::Right => Self::Hidden,
            Self::Hidden => Self::Top,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::LeftCompressed => "left_compressed",
            Self::RightCompressed => "right_compressed",
            Self::Left => "left",
            Self::Right => "right",
            Self::Hidden => "hidden",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "top" => Some(Self::Top),
            "left_compressed" => Some(Self::LeftCompressed),
            "right_compressed" => Some(Self::RightCompressed),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "hidden" => Some(Self::Hidden),
            _ => None,
        }
    }
}

/// Where the EMI Config and Recipe Tree buttons anchor (`ui.emi-buttons-anchor`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmiButtonAnchor {
    BottomLeft,
    BottomRight,
    TopLeft,
    TopRight,
    SearchLeft,
    SearchRight,
}

impl EmiButtonAnchor {
    pub fn next(self) -> Self {
        match self {
            Self::BottomLeft => Self::BottomRight,
            Self::BottomRight => Self::TopLeft,
            Self::TopLeft => Self::TopRight,
            Self::TopRight => Self::SearchLeft,
            Self::SearchLeft => Self::SearchRight,
            Self::SearchRight => Self::BottomLeft,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::BottomLeft => "bottom_left",
            Self::BottomRight => "bottom_right",
            Self::TopLeft => "top_left",
            Self::TopRight => "top_right",
            Self::SearchLeft => "search_left",
            Self::SearchRight => "search_right",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "bottom_left" => Some(Self::BottomLeft),
            "bottom_right" => Some(Self::BottomRight),
            "top_left" => Some(Self::TopLeft),
            "top_right" => Some(Self::TopRight),
            "search_left" => Some(Self::SearchLeft),
            "search_right" => Some(Self::SearchRight),
            _ => None,
        }
    }
}

/// How matching inventory slots are highlighted during search highlight mode (`ui.inventory-search-highlight`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryHighlightStyle {
    Dim,
    Outline,
    None,
}

impl InventoryHighlightStyle {
    pub fn next(self) -> Self {
        match self {
            Self::Dim => Self::Outline,
            Self::Outline => Self::None,
            Self::None => Self::Dim,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dim => "dim",
            Self::Outline => "outline",
            Self::None => "none",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dim" => Some(Self::Dim),
            "outline" => Some(Self::Outline),
            "none" | "off" => Some(Self::None),
            _ => None,
        }
    }
}

/// A stacked subpanel inside a sidebar (`SidebarSubpanels.Subpanel`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarSubpanel {
    pub kind: SidebarType,
    pub rows: u32,
}

/// Full configuration for one of the four EMI sidebars (`Left`, `Right`, `Top`, `Bottom`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarConfig {
    pub pages: Vec<SidebarType>,
    pub subpanels: Vec<SidebarSubpanel>,
    pub columns: u32,
    pub rows: u32,
    /// `[top, right, bottom, left]` margins in GUI pixels.
    pub margins: [u32; 4],
    pub align_h: HorizontalAlign,
    pub align_v: VerticalAlign,
    pub header: HeaderType,
    pub theme: SidebarTheme,
}

impl SidebarConfig {
    pub fn default_for(side: SidebarSide) -> Self {
        match side {
            SidebarSide::Left => Self {
                pages: vec![SidebarType::Favorites],
                subpanels: Vec::new(),
                columns: 12,
                rows: 100,
                margins: [2, 2, 2, 2],
                align_h: HorizontalAlign::Left,
                align_v: VerticalAlign::Top,
                header: HeaderType::Visible,
                theme: SidebarTheme::Transparent,
            },
            SidebarSide::Right => Self {
                pages: vec![SidebarType::Index, SidebarType::Craftables],
                subpanels: Vec::new(),
                columns: 12,
                rows: 100,
                margins: [2, 2, 2, 2],
                align_h: HorizontalAlign::Right,
                align_v: VerticalAlign::Top,
                header: HeaderType::Visible,
                theme: SidebarTheme::Transparent,
            },
            SidebarSide::Top | SidebarSide::Bottom | SidebarSide::None => Self {
                pages: Vec::new(),
                subpanels: Vec::new(),
                columns: 9,
                rows: 9,
                margins: [2, 2, 2, 2],
                align_h: HorizontalAlign::Center,
                align_v: VerticalAlign::Center,
                header: HeaderType::Visible,
                theme: SidebarTheme::Transparent,
            },
        }
    }

    pub fn format_pages(&self) -> String {
        self.pages.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(",")
    }

    pub fn parse_pages(raw: &str) -> Vec<SidebarType> {
        raw.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .filter_map(SidebarType::parse)
            .filter(|t| *t != SidebarType::None)
            .collect()
    }

    pub fn format_subpanels(&self) -> String {
        self.subpanels.iter().map(|s| format!("{}:{}", s.kind.as_str(), s.rows)).collect::<Vec<_>>().join(",")
    }

    pub fn parse_subpanels(raw: &str) -> Vec<SidebarSubpanel> {
        raw.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .filter_map(|part| {
                let (k, r) = part.split_once(':')?;
                let kind = SidebarType::parse(k)?;
                let rows = r.trim().parse::<u32>().ok()?.clamp(1, 20);
                Some(SidebarSubpanel { kind, rows })
            })
            .collect()
    }
}

/// One configurable EMI keybind (keyboard key + modifier flags; empty `key` = unbound).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyBind {
    /// Horizon/Minecraft key name (e.g. `"key.keyboard.r"`, `"key.keyboard.o"`, `""` if unbound).
    pub key: String,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl KeyBind {
    pub fn unbound() -> Self {
        Self { key: String::new(), ctrl: false, shift: false, alt: false }
    }

    pub fn key(key: impl Into<String>) -> Self {
        Self { key: key.into(), ctrl: false, shift: false, alt: false }
    }

    pub fn ctrl(key: impl Into<String>) -> Self {
        Self { key: key.into(), ctrl: true, shift: false, alt: false }
    }

    pub fn ctrl_shift(key: impl Into<String>) -> Self {
        Self { key: key.into(), ctrl: true, shift: true, alt: false }
    }

    pub fn is_unbound(&self) -> bool {
        self.key.is_empty()
    }

    /// Match against a Horizon key event (`modifiers`: bit 0 = Shift, bit 1 = Ctrl, bit 2 = Alt, bit 3 = Super).
    /// Treats macOS Cmd (Super, bit 3) as equivalent to Ctrl so `Ctrl+O`/`Ctrl+F` work naturally on macOS.
    pub fn matches(&self, event_key: &str, modifiers: u32) -> bool {
        if self.key.is_empty() || self.key != event_key {
            return false;
        }
        let shift = (modifiers & 1) != 0;
        let ctrl = (modifiers & 2) != 0 || (modifiers & 8) != 0;
        let alt = (modifiers & 4) != 0;
        self.shift == shift && self.ctrl == ctrl && self.alt == alt
    }

    /// Serialize to compact config notation (e.g. `ctrl+key.keyboard.o`, `none`).
    pub fn to_config_str(&self) -> String {
        if self.key.is_empty() {
            return "none".into();
        }
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("ctrl");
        }
        if self.shift {
            parts.push("shift");
        }
        if self.alt {
            parts.push("alt");
        }
        parts.push(self.key.as_str());
        parts.join("+")
    }

    /// Parse from compact config notation.
    pub fn parse_config_str(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") || trimmed.eq_ignore_ascii_case("unbound") {
            return Self::unbound();
        }
        let mut ctrl = false;
        let mut shift = false;
        let mut alt = false;
        let mut key = String::new();
        for part in trimmed.split('+') {
            let p = part.trim();
            match p.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "shift" => shift = true,
                "alt" => alt = true,
                _ => key = p.to_owned(),
            }
        }
        Self { key, ctrl, shift, alt }
    }

    /// Short human-readable label for UI buttons (e.g. `Ctrl+O`, `R`, `Unbound`).
    pub fn display_label(&self) -> String {
        if self.key.is_empty() {
            return "Unbound".into();
        }
        let short = self.key.strip_prefix("key.keyboard.").unwrap_or(&self.key);
        let pretty: String = match short {
            "backspace" => "Backspace".into(),
            "escape" => "Esc".into(),
            "enter" => "Enter".into(),
            "space" => "Space".into(),
            "tab" => "Tab".into(),
            "delete" => "Del".into(),
            "left" => "Left".into(),
            "right" => "Right".into(),
            "up" => "Up".into(),
            "down" => "Down".into(),
            other => {
                let mut chars = other.chars();
                chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
            }
        };
        let mut out = String::new();
        if self.ctrl {
            out.push_str("Ctrl+");
        }
        if self.shift {
            out.push_str("Shift+");
        }
        if self.alt {
            out.push_str("Alt+");
        }
        out.push_str(&pretty);
        out
    }
}

impl fmt::Display for KeyBind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display_label())
    }
}

/// Complete EMI keybind table (`EmiConfig` `binds.*`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmiBinds {
    pub toggle_visibility: KeyBind,
    pub focus_search: KeyBind,
    pub clear_search: KeyBind,
    pub display_all_recipes: KeyBind,
    pub view_recipes: KeyBind,
    pub view_uses: KeyBind,
    pub favorite: KeyBind,
    pub default_stack: KeyBind,
    pub view_tree: KeyBind,
    pub view_stack_tree: KeyBind,
    pub back: KeyBind,
    pub forward: KeyBind,
    pub craft_one: KeyBind,
    pub craft_all: KeyBind,
    pub craft_one_to_inventory: KeyBind,
    pub craft_all_to_inventory: KeyBind,
    pub craft_one_to_cursor: KeyBind,
    pub show_craft: KeyBind,
    pub cheat_one_to_inventory: KeyBind,
    pub cheat_stack_to_inventory: KeyBind,
    pub cheat_one_to_cursor: KeyBind,
    pub cheat_stack_to_cursor: KeyBind,
    pub delete_cursor_stack: KeyBind,
    pub copy_id: KeyBind,
    pub hide_stack: KeyBind,
    pub hide_stack_by_id: KeyBind,
}

impl Default for EmiBinds {
    fn default() -> Self {
        Self {
            toggle_visibility: KeyBind::ctrl("key.keyboard.o"),
            focus_search: KeyBind::ctrl("key.keyboard.f"),
            clear_search: KeyBind::unbound(),
            display_all_recipes: KeyBind::ctrl("key.keyboard.y"),
            view_recipes: KeyBind::key("key.keyboard.r"),
            view_uses: KeyBind::key("key.keyboard.u"),
            favorite: KeyBind::key("key.keyboard.a"),
            default_stack: KeyBind::ctrl("key.keyboard.d"),
            view_tree: KeyBind::unbound(),
            view_stack_tree: KeyBind::unbound(),
            back: KeyBind::key("key.keyboard.backspace"),
            forward: KeyBind::unbound(),
            craft_one: KeyBind::unbound(),
            craft_all: KeyBind::unbound(),
            craft_one_to_inventory: KeyBind::unbound(),
            craft_all_to_inventory: KeyBind::unbound(),
            craft_one_to_cursor: KeyBind::unbound(),
            show_craft: KeyBind::key("key.keyboard.left.shift"),
            cheat_one_to_inventory: KeyBind::unbound(),
            cheat_stack_to_inventory: KeyBind::unbound(),
            cheat_one_to_cursor: KeyBind::unbound(),
            cheat_stack_to_cursor: KeyBind::unbound(),
            delete_cursor_stack: KeyBind::unbound(),
            copy_id: KeyBind::unbound(),
            hide_stack: KeyBind::ctrl("key.keyboard.h"),
            hide_stack_by_id: KeyBind::ctrl_shift("key.keyboard.h"),
        }
    }
}

/// Built-in EMI configuration presets (`ConfigPresets.java`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigPreset {
    Productive,
    RecipeBookPlus,
    LowDistraction,
    EmptySearchCraftable,
    AuthorBinds,
    Defaults,
}

/// Complete EMI configuration (`EmiConfig.java`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmiConfig {
    // General
    pub enabled: bool,
    pub cheat_mode: CheatMode,
    pub help_level: HelpLevel,
    pub index_source: IndexSource,
    pub item_order: ItemOrder,
    pub search_sidebar: SidebarSide,
    pub search_tooltip_by_default: bool,
    pub search_mod_name_by_default: bool,
    pub search_tags_by_default: bool,

    // UI
    pub recipe_book_action: RecipeBookAction,
    pub effect_location: EffectLocation,
    pub show_hover_overlay: bool,
    pub append_mod_id: bool,
    pub append_item_mod_id: bool,
    pub miscraft_prevention: bool,
    pub fluid_unit: FluidUnit,
    pub use_batched_renderer: bool,
    pub center_search_bar: bool,
    pub search_sidebar_focus: SidebarType,
    pub empty_search_sidebar_focus: SidebarType,
    pub emi_config_button_visibility: ButtonVisibility,
    pub recipe_tree_button_visibility: ButtonVisibility,
    pub emi_buttons_anchor: EmiButtonAnchor,
    pub emi_buttons_offset: [i32; 2],
    pub inventory_search_highlight: InventoryHighlightStyle,
    pub maximum_recipe_screen_height: u32,
    pub minimum_recipe_screen_width: u32,
    pub vertical_margin: u32,
    pub workstation_location: SidebarSide,
    pub show_cost_per_batch: bool,
    pub recipe_default_button: bool,
    pub recipe_tree_button: bool,
    pub recipe_fill_button: bool,
    pub recipe_screenshot_button: bool,
    pub recipe_screenshot_scale: u32,

    // Sidebars
    pub left_sidebar: SidebarConfig,
    pub right_sidebar: SidebarConfig,
    pub top_sidebar: SidebarConfig,
    pub bottom_sidebar: SidebarConfig,

    // Keybinds
    pub binds: EmiBinds,

    // Dev
    pub dev_mode: bool,
    pub edit_mode: bool,
    pub log_untranslated_tags: bool,
    pub log_non_tag_ingredients: bool,
    pub show_recipe_ids: bool,
    pub show_recipe_decorators: bool,
    pub highlight_defaulted: bool,
    pub highlight_exclusion_areas: bool,
}

impl Default for EmiConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            cheat_mode: CheatMode::Creative,
            help_level: HelpLevel::Normal,
            index_source: IndexSource::Creative,
            item_order: ItemOrder::Creative,
            search_sidebar: SidebarSide::Right,
            search_tooltip_by_default: true,
            search_mod_name_by_default: false,
            search_tags_by_default: false,

            recipe_book_action: RecipeBookAction::Default,
            effect_location: EffectLocation::Top,
            show_hover_overlay: true,
            append_mod_id: true,
            append_item_mod_id: true,
            miscraft_prevention: true,
            fluid_unit: FluidUnit::Millibuckets,
            use_batched_renderer: true,
            center_search_bar: true,
            search_sidebar_focus: SidebarType::Index,
            empty_search_sidebar_focus: SidebarType::None,
            emi_config_button_visibility: ButtonVisibility::Shown,
            recipe_tree_button_visibility: ButtonVisibility::Auto,
            emi_buttons_anchor: EmiButtonAnchor::BottomLeft,
            emi_buttons_offset: [0, 0],
            inventory_search_highlight: InventoryHighlightStyle::Dim,
            maximum_recipe_screen_height: 256,
            minimum_recipe_screen_width: 176,
            vertical_margin: 20,
            workstation_location: SidebarSide::Bottom,
            show_cost_per_batch: true,
            recipe_default_button: true,
            recipe_tree_button: true,
            recipe_fill_button: true,
            recipe_screenshot_button: false,
            recipe_screenshot_scale: 0,

            left_sidebar: SidebarConfig::default_for(SidebarSide::Left),
            right_sidebar: SidebarConfig::default_for(SidebarSide::Right),
            top_sidebar: SidebarConfig::default_for(SidebarSide::Top),
            bottom_sidebar: SidebarConfig::default_for(SidebarSide::Bottom),

            binds: EmiBinds::default(),

            dev_mode: false,
            edit_mode: false,
            log_untranslated_tags: false,
            log_non_tag_ingredients: false,
            show_recipe_ids: false,
            show_recipe_decorators: true,
            highlight_defaulted: false,
            highlight_exclusion_areas: false,
        }
    }
}

impl EmiConfig {
    pub fn sidebar(&self, side: SidebarSide) -> &SidebarConfig {
        match side {
            SidebarSide::Left => &self.left_sidebar,
            SidebarSide::Right => &self.right_sidebar,
            SidebarSide::Top => &self.top_sidebar,
            SidebarSide::Bottom | SidebarSide::None => &self.bottom_sidebar,
        }
    }

    pub fn sidebar_mut(&mut self, side: SidebarSide) -> &mut SidebarConfig {
        match side {
            SidebarSide::Left => &mut self.left_sidebar,
            SidebarSide::Right => &mut self.right_sidebar,
            SidebarSide::Top => &mut self.top_sidebar,
            SidebarSide::Bottom | SidebarSide::None => &mut self.bottom_sidebar,
        }
    }

    /// Apply one of EMI's built-in presets (`ConfigPresets.java`).
    pub fn apply_preset(&mut self, preset: ConfigPreset) {
        match preset {
            ConfigPreset::Productive => {
                self.left_sidebar.pages = vec![SidebarType::Favorites];
                self.left_sidebar.subpanels = vec![SidebarSubpanel { kind: SidebarType::Craftables, rows: 4 }];
                self.left_sidebar.header = HeaderType::Visible;
                self.left_sidebar.theme = SidebarTheme::Modern;
                self.right_sidebar.pages = vec![SidebarType::Index, SidebarType::LookupHistory];
                self.right_sidebar.subpanels.clear();
                self.right_sidebar.header = HeaderType::Visible;
                self.right_sidebar.theme = SidebarTheme::Modern;
                self.center_search_bar = true;
                self.search_sidebar_focus = SidebarType::Index;
                self.empty_search_sidebar_focus = SidebarType::None;
            }
            ConfigPreset::RecipeBookPlus => {
                self.left_sidebar.pages = vec![SidebarType::Craftables, SidebarType::Favorites];
                self.left_sidebar.subpanels.clear();
                self.left_sidebar.theme = SidebarTheme::Vanilla;
                self.right_sidebar.pages = vec![SidebarType::Index];
                self.right_sidebar.subpanels.clear();
                self.right_sidebar.theme = SidebarTheme::Vanilla;
                self.center_search_bar = false;
                self.search_sidebar = SidebarSide::Right;
            }
            ConfigPreset::LowDistraction => {
                self.left_sidebar.pages = vec![SidebarType::Favorites];
                self.left_sidebar.subpanels.clear();
                self.left_sidebar.theme = SidebarTheme::Transparent;
                self.right_sidebar.pages = vec![SidebarType::Empty, SidebarType::Index, SidebarType::Craftables];
                self.right_sidebar.subpanels.clear();
                self.right_sidebar.theme = SidebarTheme::Transparent;
                self.search_sidebar_focus = SidebarType::Index;
                self.empty_search_sidebar_focus = SidebarType::Empty;
                self.center_search_bar = true;
            }
            ConfigPreset::EmptySearchCraftable => {
                self.right_sidebar.pages = vec![SidebarType::Craftables, SidebarType::Index];
                self.search_sidebar_focus = SidebarType::Index;
                self.empty_search_sidebar_focus = SidebarType::Craftables;
            }
            ConfigPreset::AuthorBinds => {
                self.binds = EmiBinds {
                    toggle_visibility: KeyBind::ctrl("key.keyboard.o"),
                    focus_search: KeyBind::ctrl("key.keyboard.f"),
                    clear_search: KeyBind::ctrl("key.keyboard.backspace"),
                    display_all_recipes: KeyBind::ctrl("key.keyboard.y"),
                    view_recipes: KeyBind::key("key.keyboard.r"),
                    view_uses: KeyBind::key("key.keyboard.u"),
                    favorite: KeyBind::key("key.keyboard.a"),
                    default_stack: KeyBind::ctrl("key.keyboard.d"),
                    view_tree: KeyBind::key("key.keyboard.t"),
                    view_stack_tree: KeyBind::ctrl("key.keyboard.t"),
                    back: KeyBind::key("key.keyboard.backspace"),
                    forward: KeyBind::ctrl("key.keyboard.right"),
                    copy_id: KeyBind::ctrl("key.keyboard.c"),
                    hide_stack: KeyBind::ctrl("key.keyboard.h"),
                    hide_stack_by_id: KeyBind::ctrl_shift("key.keyboard.h"),
                    ..EmiBinds::default()
                };
            }
            ConfigPreset::Defaults => {
                *self = Self::default();
            }
        }
    }

    /// Serialize to a clean, human-editable `config/emi.toml` text format.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str("# EMI for Horizon configuration\n\n");
        out.push_str("[general]\n");
        out.push_str(&format!("enabled = {}\n", self.enabled));
        out.push_str(&format!("cheat_mode = \"{}\"\n", self.cheat_mode.as_str()));
        out.push_str(&format!("help_level = \"{}\"\n", self.help_level.as_str()));
        out.push_str(&format!("index_source = \"{}\"\n", self.index_source.as_str()));
        out.push_str(&format!("item_order = \"{}\"\n", self.item_order.as_str()));
        out.push_str(&format!("search_sidebar = \"{}\"\n", self.search_sidebar.as_str()));
        out.push_str(&format!("search_tooltip_by_default = {}\n", self.search_tooltip_by_default));
        out.push_str(&format!("search_mod_name_by_default = {}\n", self.search_mod_name_by_default));
        out.push_str(&format!("search_tags_by_default = {}\n", self.search_tags_by_default));

        out.push_str("\n[ui]\n");
        out.push_str(&format!("recipe_book_action = \"{}\"\n", self.recipe_book_action.as_str()));
        out.push_str(&format!("effect_location = \"{}\"\n", self.effect_location.as_str()));
        out.push_str(&format!("show_hover_overlay = {}\n", self.show_hover_overlay));
        out.push_str(&format!("append_mod_id = {}\n", self.append_mod_id));
        out.push_str(&format!("append_item_mod_id = {}\n", self.append_item_mod_id));
        out.push_str(&format!("miscraft_prevention = {}\n", self.miscraft_prevention));
        out.push_str(&format!("fluid_unit = \"{}\"\n", self.fluid_unit.as_str()));
        out.push_str(&format!("use_batched_renderer = {}\n", self.use_batched_renderer));
        out.push_str(&format!("center_search_bar = {}\n", self.center_search_bar));
        out.push_str(&format!("search_sidebar_focus = \"{}\"\n", self.search_sidebar_focus.as_str()));
        out.push_str(&format!("empty_search_sidebar_focus = \"{}\"\n", self.empty_search_sidebar_focus.as_str()));
        out.push_str(&format!("emi_config_button_visibility = \"{}\"\n", self.emi_config_button_visibility.as_str()));
        out.push_str(&format!("recipe_tree_button_visibility = \"{}\"\n", self.recipe_tree_button_visibility.as_str()));
        out.push_str(&format!("emi_buttons_anchor = \"{}\"\n", self.emi_buttons_anchor.as_str()));
        out.push_str(&format!(
            "emi_buttons_offset = \"{},{}\"\n",
            self.emi_buttons_offset[0], self.emi_buttons_offset[1]
        ));
        out.push_str(&format!("inventory_search_highlight = \"{}\"\n", self.inventory_search_highlight.as_str()));
        out.push_str(&format!("maximum_recipe_screen_height = {}\n", self.maximum_recipe_screen_height));
        out.push_str(&format!("minimum_recipe_screen_width = {}\n", self.minimum_recipe_screen_width));
        out.push_str(&format!("vertical_margin = {}\n", self.vertical_margin));
        out.push_str(&format!("workstation_location = \"{}\"\n", self.workstation_location.as_str()));
        out.push_str(&format!("show_cost_per_batch = {}\n", self.show_cost_per_batch));
        out.push_str(&format!("recipe_default_button = {}\n", self.recipe_default_button));
        out.push_str(&format!("recipe_tree_button = {}\n", self.recipe_tree_button));
        out.push_str(&format!("recipe_fill_button = {}\n", self.recipe_fill_button));
        out.push_str(&format!("recipe_screenshot_button = {}\n", self.recipe_screenshot_button));
        out.push_str(&format!("recipe_screenshot_scale = {}\n", self.recipe_screenshot_scale));

        for (name, sb) in [
            ("left", &self.left_sidebar),
            ("right", &self.right_sidebar),
            ("top", &self.top_sidebar),
            ("bottom", &self.bottom_sidebar),
        ] {
            out.push_str(&format!("\n[sidebar.{name}]\n"));
            out.push_str(&format!("pages = \"{}\"\n", sb.format_pages()));
            out.push_str(&format!("subpanels = \"{}\"\n", sb.format_subpanels()));
            out.push_str(&format!("columns = {}\n", sb.columns));
            out.push_str(&format!("rows = {}\n", sb.rows));
            out.push_str(&format!(
                "margins = \"{},{},{},{}\"\n",
                sb.margins[0], sb.margins[1], sb.margins[2], sb.margins[3]
            ));
            out.push_str(&format!("align_h = \"{}\"\n", sb.align_h.as_str()));
            out.push_str(&format!("align_v = \"{}\"\n", sb.align_v.as_str()));
            out.push_str(&format!("header = \"{}\"\n", sb.header.as_str()));
            out.push_str(&format!("theme = \"{}\"\n", sb.theme.as_str()));
        }

        out.push_str("\n[binds]\n");
        out.push_str(&format!("toggle_visibility = \"{}\"\n", self.binds.toggle_visibility.to_config_str()));
        out.push_str(&format!("focus_search = \"{}\"\n", self.binds.focus_search.to_config_str()));
        out.push_str(&format!("clear_search = \"{}\"\n", self.binds.clear_search.to_config_str()));
        out.push_str(&format!("display_all_recipes = \"{}\"\n", self.binds.display_all_recipes.to_config_str()));
        out.push_str(&format!("view_recipes = \"{}\"\n", self.binds.view_recipes.to_config_str()));
        out.push_str(&format!("view_uses = \"{}\"\n", self.binds.view_uses.to_config_str()));
        out.push_str(&format!("favorite = \"{}\"\n", self.binds.favorite.to_config_str()));
        out.push_str(&format!("default_stack = \"{}\"\n", self.binds.default_stack.to_config_str()));
        out.push_str(&format!("view_tree = \"{}\"\n", self.binds.view_tree.to_config_str()));
        out.push_str(&format!("view_stack_tree = \"{}\"\n", self.binds.view_stack_tree.to_config_str()));
        out.push_str(&format!("back = \"{}\"\n", self.binds.back.to_config_str()));
        out.push_str(&format!("forward = \"{}\"\n", self.binds.forward.to_config_str()));
        out.push_str(&format!("craft_one = \"{}\"\n", self.binds.craft_one.to_config_str()));
        out.push_str(&format!("craft_all = \"{}\"\n", self.binds.craft_all.to_config_str()));
        out.push_str(&format!("craft_one_to_inventory = \"{}\"\n", self.binds.craft_one_to_inventory.to_config_str()));
        out.push_str(&format!("craft_all_to_inventory = \"{}\"\n", self.binds.craft_all_to_inventory.to_config_str()));
        out.push_str(&format!("craft_one_to_cursor = \"{}\"\n", self.binds.craft_one_to_cursor.to_config_str()));
        out.push_str(&format!("show_craft = \"{}\"\n", self.binds.show_craft.to_config_str()));
        out.push_str(&format!("cheat_one_to_inventory = \"{}\"\n", self.binds.cheat_one_to_inventory.to_config_str()));
        out.push_str(&format!(
            "cheat_stack_to_inventory = \"{}\"\n",
            self.binds.cheat_stack_to_inventory.to_config_str()
        ));
        out.push_str(&format!("cheat_one_to_cursor = \"{}\"\n", self.binds.cheat_one_to_cursor.to_config_str()));
        out.push_str(&format!("cheat_stack_to_cursor = \"{}\"\n", self.binds.cheat_stack_to_cursor.to_config_str()));
        out.push_str(&format!("delete_cursor_stack = \"{}\"\n", self.binds.delete_cursor_stack.to_config_str()));
        out.push_str(&format!("copy_id = \"{}\"\n", self.binds.copy_id.to_config_str()));
        out.push_str(&format!("hide_stack = \"{}\"\n", self.binds.hide_stack.to_config_str()));
        out.push_str(&format!("hide_stack_by_id = \"{}\"\n", self.binds.hide_stack_by_id.to_config_str()));

        out.push_str("\n[dev]\n");
        out.push_str(&format!("dev_mode = {}\n", self.dev_mode));
        out.push_str(&format!("edit_mode = {}\n", self.edit_mode));
        out.push_str(&format!("log_untranslated_tags = {}\n", self.log_untranslated_tags));
        out.push_str(&format!("log_non_tag_ingredients = {}\n", self.log_non_tag_ingredients));
        out.push_str(&format!("show_recipe_ids = {}\n", self.show_recipe_ids));
        out.push_str(&format!("show_recipe_decorators = {}\n", self.show_recipe_decorators));
        out.push_str(&format!("highlight_defaulted = {}\n", self.highlight_defaulted));
        out.push_str(&format!("highlight_exclusion_areas = {}\n", self.highlight_exclusion_areas));
        out
    }

    /// Parse from `config/emi.toml` text; missing or malformed keys fall back to defaults.
    pub fn from_text(text: &str) -> Self {
        let mut cfg = Self::default();
        let mut section = String::new();
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(sec) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = sec.trim().to_ascii_lowercase();
                continue;
            }
            let Some((raw_key, raw_val)) = line.split_once('=') else { continue };
            let key = raw_key.trim().to_ascii_lowercase();
            let val = raw_val.trim().trim_matches('"');
            let parse_bool = |s: &str| match s.to_ascii_lowercase().as_str() {
                "true" | "1" | "yes" => Some(true),
                "false" | "0" | "no" => Some(false),
                _ => None,
            };

            match section.as_str() {
                "general" => match key.as_str() {
                    "enabled" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.enabled = b;
                        }
                    }
                    "cheat_mode" => {
                        if let Some(v) = CheatMode::parse(val) {
                            cfg.cheat_mode = v;
                        }
                    }
                    "help_level" => {
                        if let Some(v) = HelpLevel::parse(val) {
                            cfg.help_level = v;
                        }
                    }
                    "index_source" => {
                        if let Some(v) = IndexSource::parse(val) {
                            cfg.index_source = v;
                        }
                    }
                    "item_order" => {
                        if let Some(v) = ItemOrder::parse(val) {
                            cfg.item_order = v;
                        }
                    }
                    "search_sidebar" => {
                        if let Some(v) = SidebarSide::parse(val) {
                            cfg.search_sidebar = v;
                        }
                    }
                    "search_tooltip_by_default" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.search_tooltip_by_default = b;
                        }
                    }
                    "search_mod_name_by_default" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.search_mod_name_by_default = b;
                        }
                    }
                    "search_tags_by_default" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.search_tags_by_default = b;
                        }
                    }
                    _ => {}
                },
                "ui" => match key.as_str() {
                    "recipe_book_action" => {
                        if let Some(v) = RecipeBookAction::parse(val) {
                            cfg.recipe_book_action = v;
                        }
                    }
                    "effect_location" => {
                        if let Some(v) = EffectLocation::parse(val) {
                            cfg.effect_location = v;
                        }
                    }
                    "show_hover_overlay" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.show_hover_overlay = b;
                        }
                    }
                    "append_mod_id" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.append_mod_id = b;
                        }
                    }
                    "append_item_mod_id" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.append_item_mod_id = b;
                        }
                    }
                    "miscraft_prevention" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.miscraft_prevention = b;
                        }
                    }
                    "fluid_unit" => {
                        if let Some(v) = FluidUnit::parse(val) {
                            cfg.fluid_unit = v;
                        }
                    }
                    "use_batched_renderer" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.use_batched_renderer = b;
                        }
                    }
                    "center_search_bar" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.center_search_bar = b;
                        }
                    }
                    "search_sidebar_focus" => {
                        if let Some(v) = SidebarType::parse(val) {
                            cfg.search_sidebar_focus = v;
                        }
                    }
                    "empty_search_sidebar_focus" => {
                        if let Some(v) = SidebarType::parse(val) {
                            cfg.empty_search_sidebar_focus = v;
                        }
                    }
                    "emi_config_button_visibility" => {
                        if let Some(v) = ButtonVisibility::parse(val) {
                            cfg.emi_config_button_visibility = v;
                        }
                    }
                    "recipe_tree_button_visibility" => {
                        if let Some(v) = ButtonVisibility::parse(val) {
                            cfg.recipe_tree_button_visibility = v;
                        }
                    }
                    "emi_buttons_anchor" => {
                        if let Some(v) = EmiButtonAnchor::parse(val) {
                            cfg.emi_buttons_anchor = v;
                        }
                    }
                    "emi_buttons_offset" => {
                        let nums: Vec<i32> = val.split(',').filter_map(|p| p.trim().parse::<i32>().ok()).collect();
                        if nums.len() == 2 {
                            cfg.emi_buttons_offset = [nums[0].clamp(-512, 512), nums[1].clamp(-512, 512)];
                        }
                    }
                    "inventory_search_highlight" => {
                        if let Some(v) = InventoryHighlightStyle::parse(val) {
                            cfg.inventory_search_highlight = v;
                        }
                    }
                    "maximum_recipe_screen_height" => {
                        if let Ok(n) = val.parse::<u32>() {
                            cfg.maximum_recipe_screen_height = n.clamp(120, 512);
                        }
                    }
                    "minimum_recipe_screen_width" => {
                        if let Ok(n) = val.parse::<u32>() {
                            cfg.minimum_recipe_screen_width = n.clamp(160, 400);
                        }
                    }
                    "vertical_margin" => {
                        if let Ok(n) = val.parse::<u32>() {
                            cfg.vertical_margin = n.clamp(0, 64);
                        }
                    }
                    "workstation_location" => {
                        if let Some(v) = SidebarSide::parse(val) {
                            cfg.workstation_location = if v == SidebarSide::Top { SidebarSide::Bottom } else { v };
                        }
                    }
                    "show_cost_per_batch" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.show_cost_per_batch = b;
                        }
                    }
                    "recipe_default_button" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.recipe_default_button = b;
                        }
                    }
                    "recipe_tree_button" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.recipe_tree_button = b;
                        }
                    }
                    "recipe_fill_button" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.recipe_fill_button = b;
                        }
                    }
                    "recipe_screenshot_button" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.recipe_screenshot_button = b;
                        }
                    }
                    "recipe_screenshot_scale" => {
                        if let Ok(n) = val.parse::<u32>() {
                            cfg.recipe_screenshot_scale = n.clamp(0, 8);
                        }
                    }
                    _ => {}
                },
                "sidebar.left" | "sidebar.right" | "sidebar.top" | "sidebar.bottom" => {
                    let sb = match section.as_str() {
                        "sidebar.left" => &mut cfg.left_sidebar,
                        "sidebar.right" => &mut cfg.right_sidebar,
                        "sidebar.top" => &mut cfg.top_sidebar,
                        _ => &mut cfg.bottom_sidebar,
                    };
                    match key.as_str() {
                        "pages" => sb.pages = SidebarConfig::parse_pages(val),
                        "subpanels" => sb.subpanels = SidebarConfig::parse_subpanels(val),
                        "columns" => {
                            if let Ok(n) = val.parse::<u32>() {
                                sb.columns = n.clamp(1, 24);
                            }
                        }
                        "rows" => {
                            if let Ok(n) = val.parse::<u32>() {
                                sb.rows = n.clamp(1, 200);
                            }
                        }
                        "margins" => {
                            let nums: Vec<u32> = val.split(',').filter_map(|p| p.trim().parse::<u32>().ok()).collect();
                            if nums.len() == 4 {
                                sb.margins = [nums[0].min(64), nums[1].min(64), nums[2].min(64), nums[3].min(64)];
                            }
                        }
                        "align_h" => {
                            if let Some(v) = HorizontalAlign::parse(val) {
                                sb.align_h = v;
                            }
                        }
                        "align_v" => {
                            if let Some(v) = VerticalAlign::parse(val) {
                                sb.align_v = v;
                            }
                        }
                        "header" => {
                            if let Some(v) = HeaderType::parse(val) {
                                sb.header = v;
                            }
                        }
                        "theme" => {
                            if let Some(v) = SidebarTheme::parse(val) {
                                sb.theme = v;
                            }
                        }
                        _ => {}
                    }
                }
                "binds" => match key.as_str() {
                    "toggle_visibility" => cfg.binds.toggle_visibility = KeyBind::parse_config_str(val),
                    "focus_search" => cfg.binds.focus_search = KeyBind::parse_config_str(val),
                    "clear_search" => cfg.binds.clear_search = KeyBind::parse_config_str(val),
                    "display_all_recipes" => cfg.binds.display_all_recipes = KeyBind::parse_config_str(val),
                    "view_recipes" => cfg.binds.view_recipes = KeyBind::parse_config_str(val),
                    "view_uses" => cfg.binds.view_uses = KeyBind::parse_config_str(val),
                    "favorite" => cfg.binds.favorite = KeyBind::parse_config_str(val),
                    "default_stack" => cfg.binds.default_stack = KeyBind::parse_config_str(val),
                    "view_tree" => cfg.binds.view_tree = KeyBind::parse_config_str(val),
                    "view_stack_tree" => cfg.binds.view_stack_tree = KeyBind::parse_config_str(val),
                    "back" => cfg.binds.back = KeyBind::parse_config_str(val),
                    "forward" => cfg.binds.forward = KeyBind::parse_config_str(val),
                    "craft_one" => cfg.binds.craft_one = KeyBind::parse_config_str(val),
                    "craft_all" => cfg.binds.craft_all = KeyBind::parse_config_str(val),
                    "craft_one_to_inventory" => cfg.binds.craft_one_to_inventory = KeyBind::parse_config_str(val),
                    "craft_all_to_inventory" => cfg.binds.craft_all_to_inventory = KeyBind::parse_config_str(val),
                    "craft_one_to_cursor" => cfg.binds.craft_one_to_cursor = KeyBind::parse_config_str(val),
                    "show_craft" => cfg.binds.show_craft = KeyBind::parse_config_str(val),
                    "cheat_one_to_inventory" => cfg.binds.cheat_one_to_inventory = KeyBind::parse_config_str(val),
                    "cheat_stack_to_inventory" => cfg.binds.cheat_stack_to_inventory = KeyBind::parse_config_str(val),
                    "cheat_one_to_cursor" => cfg.binds.cheat_one_to_cursor = KeyBind::parse_config_str(val),
                    "cheat_stack_to_cursor" => cfg.binds.cheat_stack_to_cursor = KeyBind::parse_config_str(val),
                    "delete_cursor_stack" => cfg.binds.delete_cursor_stack = KeyBind::parse_config_str(val),
                    "copy_id" => cfg.binds.copy_id = KeyBind::parse_config_str(val),
                    "hide_stack" => cfg.binds.hide_stack = KeyBind::parse_config_str(val),
                    "hide_stack_by_id" => cfg.binds.hide_stack_by_id = KeyBind::parse_config_str(val),
                    _ => {}
                },
                "dev" => match key.as_str() {
                    "dev_mode" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.dev_mode = b;
                        }
                    }
                    "edit_mode" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.edit_mode = b;
                        }
                    }
                    "log_untranslated_tags" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.log_untranslated_tags = b;
                        }
                    }
                    "log_non_tag_ingredients" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.log_non_tag_ingredients = b;
                        }
                    }
                    "show_recipe_ids" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.show_recipe_ids = b;
                        }
                    }
                    "show_recipe_decorators" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.show_recipe_decorators = b;
                        }
                    }
                    "highlight_defaulted" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.highlight_defaulted = b;
                        }
                    }
                    "highlight_exclusion_areas" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.highlight_exclusion_areas = b;
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        cfg
    }
}
