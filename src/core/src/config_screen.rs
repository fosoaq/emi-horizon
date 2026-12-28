//! Pure layout, state, filtering, and interaction model for EMI's in-game Config Screen,
//! ConfigEnumScreen, and ConfigPresetScreen
//! (ported 1:1 from `ConfigScreen.java`, `ConfigEnumScreen.java`, `ConfigPresetScreen.java`,
//! `ListWidget.java`, `IntEdit.java`, `IntGroupWidget.java`, `ScreenAlignWidget.java`,
//! `SidebarPagesWidget.java`, `SidebarSubpanelsWidget.java`, and `EmiBindWidget.java`,
//! https://github.com/emilyploszaj/emi, MIT).

use std::collections::BTreeSet;

use crate::config::{
    ButtonVisibility, CheatMode, ConfigPreset, EffectLocation, EmiButtonAnchor, EmiConfig, FluidUnit, HeaderType,
    HelpLevel, HorizontalAlign, IndexSource, InventoryHighlightStyle, ItemOrder, KeyBind, RecipeBookAction,
    SidebarSide, SidebarSubpanel, SidebarTheme, SidebarType, VerticalAlign,
};
use crate::layout::rect_contains;

/// Config sections selectable via filtering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigTab {
    All,
    General,
    Ui,
    Sidebars,
    Binds,
    Dev,
    Presets,
}

impl ConfigTab {
    pub const ALL: &'static [ConfigTab] = &[
        ConfigTab::All,
        ConfigTab::General,
        ConfigTab::Ui,
        ConfigTab::Sidebars,
        ConfigTab::Binds,
        ConfigTab::Dev,
        ConfigTab::Presets,
    ];

    pub fn label_key(self) -> (&'static str, &'static str) {
        match self {
            Self::All => ("config.tab.all", "All"),
            Self::General => ("config.tab.general", "General"),
            Self::Ui => ("config.tab.ui", "UI"),
            Self::Sidebars => ("config.tab.sidebars", "Sidebars"),
            Self::Binds => ("config.tab.binds", "Binds"),
            Self::Dev => ("config.tab.dev", "Dev"),
            Self::Presets => ("config.tab.presets", "Presets"),
        }
    }
}

/// Stable identifier for every configurable field or preset in the Config Screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigField {
    // General
    Enabled,
    CheatMode,
    HelpLevel,
    IndexSource,
    ItemOrder,
    SearchSidebar,
    SearchTooltipByDefault,
    SearchModNameByDefault,
    SearchTagsByDefault,

    // UI
    RecipeBookAction,
    EffectLocation,
    ShowHoverOverlay,
    AppendModId,
    AppendItemModId,
    MiscraftPrevention,
    FluidUnit,
    UseBatchedRenderer,
    CenterSearchBar,
    SearchSidebarFocus,
    EmptySearchSidebarFocus,
    ConfigButtonVisibility,
    RecipeTreeButtonVisibility,
    EmiButtonsAnchor,
    EmiButtonsOffset,
    InventorySearchHighlight,

    // UI -> Recipe Screen
    MaxRecipeScreenHeight,
    MinRecipeScreenWidth,
    VerticalMargin,
    WorkstationLocation,
    ShowCostPerBatch,

    // UI -> Recipe Buttons
    RecipeDefaultButton,
    RecipeTreeButton,
    RecipeFillButton,
    RecipeScreenshotButton,
    RecipeScreenshotScale,

    // UI -> Sidebars (Left, Right, Top, Bottom)
    SidebarPages(SidebarSide),
    SidebarSubpanels(SidebarSide),
    SidebarSize(SidebarSide),
    SidebarMargins(SidebarSide),
    SidebarAlign(SidebarSide),
    SidebarHeader(SidebarSide),
    SidebarTheme(SidebarSide),

    // Binds
    BindToggleVisibility,
    BindFocusSearch,
    BindClearSearch,
    BindDisplayAllRecipes,
    BindViewRecipes,
    BindViewUses,
    BindFavorite,
    BindDefaultStack,
    BindViewStackTree,
    BindViewTree,
    BindBack,
    BindForward,

    // Binds -> Crafts
    BindCraftOne,
    BindCraftAll,
    BindCraftOneToInventory,
    BindCraftAllToInventory,
    BindCraftOneToCursor,
    BindShowCraft,

    // Binds -> Cheats
    BindCheatOneToInventory,
    BindCheatStackToInventory,
    BindCheatOneToCursor,
    BindCheatStackToCursor,
    BindDeleteCursorStack,

    // Binds (trailing)
    BindCopyId,
    BindHideStack,
    BindHideStackById,

    // Dev
    DevMode,
    EditMode,
    LogUntranslatedTags,
    LogNonTagIngredients,
    ShowRecipeIds,
    ShowRecipeDecorators,
    HighlightDefaulted,
    HighlightExclusionAreas,

    // Presets
    Preset(ConfigPreset),
}

/// Which config field/sub-slot an open `ConfigEnumScreen` writes back to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnumTarget {
    CheatMode,
    HelpLevel,
    IndexSource,
    ItemOrder,
    SearchSidebar,
    RecipeBookAction,
    EffectLocation,
    FluidUnit,
    SearchSidebarFocus,
    EmptySearchSidebarFocus,
    ConfigButtonVisibility,
    RecipeTreeButtonVisibility,
    EmiButtonsAnchor,
    InventorySearchHighlight,
    WorkstationLocation,
    SidebarHeader(SidebarSide),
    SidebarTheme(SidebarSide),
    SidebarAlignH(SidebarSide),
    SidebarAlignV(SidebarSide),
    /// Replace page at `index` (choosing `None` removes it).
    SidebarPageReplace(SidebarSide, usize),
    /// Append a new page (`None` cancels).
    SidebarPageAdd(SidebarSide),
    /// Replace subpanel type at `index` (choosing `None` removes it).
    SidebarSubpanelReplace(SidebarSide, usize),
    /// Append a new subpanel (`None` cancels).
    SidebarSubpanelAdd(SidebarSide),
}

/// One selectable option displayed as a centered 200x20 button in `ConfigEnumScreen`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumChoice {
    pub value_key: &'static str,
    pub label: &'static str,
    pub tooltip: &'static str,
    pub selected: bool,
}

/// Persistent state for an open `ConfigEnumScreen` (`ConfigEnumScreen.java`).
#[derive(Clone, Debug)]
pub struct EnumPickerState {
    pub target: EnumTarget,
    pub choices: Vec<EnumChoice>,
    pub scroll: f32,
}

/// One laid-out choice button inside `ConfigEnumScreen`.
#[derive(Clone, Debug, PartialEq)]
pub struct EnumChoiceLayout {
    pub index: usize,
    pub rect: [f32; 4],
    pub label: &'static str,
    pub tooltip: &'static str,
    pub selected: bool,
}

/// Computed layout for `ConfigEnumScreen` (`ConfigEnumScreen.java:36-68`).
#[derive(Clone, Debug, PartialEq)]
pub struct EnumPickerLayout {
    pub list_clip: [f32; 4],
    pub choices: Vec<EnumChoiceLayout>,
    pub scrollbar_track: Option<[f32; 4]>,
    pub scrollbar_thumb: Option<[f32; 4]>,
    pub max_scroll: f32,
    pub done_btn: [f32; 4],
}

/// One `IntEdit` control (`EditBox` + stacked 12x10 Up/Down buttons, `IntEdit.java`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntEditSpec {
    pub sub: usize,
    pub label: &'static str,
    pub value: i32,
    pub min: i32,
    pub max: i32,
}

/// Laid-out `IntEdit` geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct IntEditLayout {
    pub sub: usize,
    pub label: &'static str,
    pub text_rect: [f32; 4],
    pub up_rect: [f32; 4],
    pub down_rect: [f32; 4],
    pub value: i32,
    pub min: i32,
    pub max: i32,
}

/// Visual widget kind for a config row (1:1 with `screen/widget/config/*.java`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigControlKind {
    /// `BooleanWidget`: 150x20 button with green `true` / red `false`.
    Toggle(bool),
    /// `EnumWidget`: 150x20 button opening `ConfigEnumScreen`.
    Enum { target: EnumTarget, label: String },
    /// `IntWidget` (1 edit, 150px) or `IntGroupWidget` (2 edits @ 99px, or 4 edits @ 40px).
    IntGroup(Vec<IntEditSpec>),
    /// `ScreenAlignWidget`: two 106x20 buttons (`Horizontal`, `Vertical`) opening `ConfigEnumScreen`.
    ScreenAlign { side: SidebarSide, h_label: String, v_label: String },
    /// `SidebarPagesWidget`: multi-row 194x20 buttons + 20x20 `+` button.
    Pages { side: SidebarSide, pages: Vec<SidebarType> },
    /// `SidebarSubpanelsWidget`: multi-row 40px `IntEdit` + 150x20 type button + 20x20 `+` button.
    Subpanels { side: SidebarSide, subpanels: Vec<SidebarSubpanel> },
    /// `EmiBindWidget`: 200x20 bind button + 20x20 aqua `+` button.
    KeyBind { label: String, listening: bool },
    /// `PresetWidget`: centered 200x20 button in `ConfigPresetScreen`.
    Action(String),
}

/// One row descriptor before layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigRowSpec {
    pub tab: ConfigTab,
    pub group_title: Option<(&'static str, &'static str)>,
    pub field: ConfigField,
    pub label_key: &'static str,
    pub label_fallback: &'static str,
    pub tooltip_key: &'static str,
    pub tooltip_fallback: &'static str,
    pub control: ConfigControlKind,
    pub modified: bool,
}

/// Persistent UI state of the open EMI Config Screen (`ConfigScreen.java`,
/// `ConfigEnumScreen.java`, & `ConfigPresetScreen.java`).
#[derive(Clone, Debug)]
pub struct ConfigScreenState {
    pub active_tab: ConfigTab,
    pub presets_open: bool,
    pub enum_picker: Option<EnumPickerState>,
    pub collapsed_groups: BTreeSet<&'static str>,
    pub search: String,
    pub search_focused: bool,
    pub scroll: f32,
    pub presets_scroll: f32,
    pub listening_bind: Option<ConfigField>,
    pub focused_int: Option<(ConfigField, usize)>,
    pub focused_int_text: String,
    pub scrollbar_dragging: bool,
    pub scrollbar_drag_offset: f32,
    pub backup: EmiConfig,
}

impl ConfigScreenState {
    pub fn open(current: &EmiConfig) -> Self {
        Self {
            active_tab: ConfigTab::All,
            presets_open: false,
            enum_picker: None,
            collapsed_groups: BTreeSet::new(),
            search: String::new(),
            search_focused: false,
            scroll: 0.0,
            presets_scroll: 0.0,
            listening_bind: None,
            focused_int: None,
            focused_int_text: String::new(),
            scrollbar_dragging: false,
            scrollbar_drag_offset: 0.0,
            backup: current.clone(),
        }
    }

    pub fn is_listening(&self) -> bool {
        self.listening_bind.is_some()
    }

    pub fn toggle_group(&mut self, id: &'static str) {
        if !self.collapsed_groups.remove(id) {
            self.collapsed_groups.insert(id);
        }
    }

    pub fn active_scroll_mut(&mut self) -> &mut f32 {
        if let Some(picker) = self.enum_picker.as_mut() {
            &mut picker.scroll
        } else if self.presets_open || self.active_tab == ConfigTab::Presets {
            &mut self.presets_scroll
        } else {
            &mut self.scroll
        }
    }

    /// Update scroll position while dragging the 6px scrollbar thumb (`ListWidget.java:292-311`).
    pub fn update_scrollbar_drag(&mut self, layout: &ConfigScreenLayout, mouse_y: f32) {
        if !self.scrollbar_dragging {
            return;
        }
        let (track, thumb, max_scroll) = if let Some(ep) = &layout.enum_picker {
            (ep.scrollbar_track, ep.scrollbar_thumb, ep.max_scroll)
        } else {
            (layout.scrollbar_track, layout.scrollbar_thumb, layout.max_scroll)
        };
        let (Some(track), Some(thumb)) = (track, thumb) else {
            self.scrollbar_dragging = false;
            return;
        };
        let travel = (track[3] - thumb[3]).max(1.0);
        let frac = ((mouse_y - self.scrollbar_drag_offset - track[1]) / travel).clamp(0.0, 1.0);
        *self.active_scroll_mut() = frac * max_scroll;
    }

    /// Count how many config lines differ from `backup` (`ConfigScreen.updateChanges`).
    pub fn change_count(&self, current: &EmiConfig) -> usize {
        let a = self.backup.to_text();
        let b = current.to_text();
        let a_lines: Vec<&str> = a.lines().filter(|l| l.contains('=')).collect();
        let b_lines: Vec<&str> = b.lines().filter(|l| l.contains('=')).collect();
        let mut diff = 0usize;
        let max_len = a_lines.len().max(b_lines.len());
        for i in 0..max_len {
            if a_lines.get(i) != b_lines.get(i) {
                diff += 1;
            }
        }
        diff
    }
}

/// Left-edge vertical category jump icon (`ConfigJumpButton.java`, `config.png`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConfigJumpLayout {
    pub id: &'static str,
    pub title_key: &'static str,
    pub title_fallback: &'static str,
    pub rect: [f32; 4],
    pub u: f32,
    pub v: f32,
    pub is_subgroup: bool,
}

/// Laid-out collapsible group or subgroup header inside the scrollable list.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigGroupLayout {
    pub id: &'static str,
    pub rect: [f32; 4],
    pub title_key: &'static str,
    pub title_fallback: &'static str,
    pub is_subgroup: bool,
    pub collapsed: bool,
}

/// One extra interactive button inside a multi-button row (ScreenAlign, Pages, Subpanels, Bind).
#[derive(Clone, Debug, PartialEq)]
pub struct SubButtonLayout {
    pub rect: [f32; 4],
    pub label: String,
    pub enum_target: Option<EnumTarget>,
    pub aqua: bool,
}

/// Laid-out interactive config row inside the scrollable list (`ConfigEntryWidget.java`).
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigRowLayout {
    pub field: ConfigField,
    pub rect: [f32; 4],
    pub label_pos: [f32; 2],
    pub label_key: &'static str,
    pub label_fallback: &'static str,
    pub tooltip_key: &'static str,
    pub tooltip_fallback: &'static str,
    pub control: ConfigControlKind,
    pub primary_btn: [f32; 4],
    pub int_edits: Vec<IntEditLayout>,
    pub sub_buttons: Vec<SubButtonLayout>,
    pub in_subgroup: bool,
    pub end_subgroup: bool,
    pub is_preset: bool,
}

/// Complete computed geometry for one frame of the full-screen EMI Config / Enum / Presets Screen.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigScreenLayout {
    pub panel: [f32; 4],
    pub title_pos: [f32; 2],
    pub presets_open: bool,
    pub enum_picker: Option<EnumPickerLayout>,
    pub change_count: usize,
    pub search_box: [f32; 4],
    pub tabs: Vec<(ConfigTab, [f32; 4])>,
    pub jump_buttons: Vec<ConfigJumpLayout>,
    pub list_clip: [f32; 4],
    pub scrollbar_track: Option<[f32; 4]>,
    pub scrollbar_thumb: Option<[f32; 4]>,
    pub max_scroll: f32,
    pub groups: Vec<ConfigGroupLayout>,
    pub rows: Vec<ConfigRowLayout>,
    pub presets_btn: Option<[f32; 4]>,
    pub global_btn: Option<[f32; 4]>,
    pub revert_btn: [f32; 4],
    pub done_btn: [f32; 4],
}

/// Result of hit-testing a cursor coordinate against `ConfigScreenLayout`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigHit {
    EnumChoice(usize),
    EnumDone,
    ScrollbarThumb,
    ScrollbarTrack,
    SearchBox,
    Jump(&'static str),
    GroupToggle(&'static str),
    Presets,
    GlobalToggle,
    Primary(ConfigField),
    OpenEnum(EnumTarget),
    IntText(ConfigField, usize),
    IntUp(ConfigField, usize),
    IntDown(ConfigField, usize),
    BindClear(ConfigField),
    Row(ConfigField),
    Revert,
    Done,
    Outside,
}

/// Build the `EnumPickerState` (`ConfigEnumScreen`) for any enum target.
pub fn build_enum_picker(cfg: &EmiConfig, target: EnumTarget) -> EnumPickerState {
    let choices = match target {
        EnumTarget::CheatMode => vec![
            EnumChoice {
                value_key: "true",
                label: "Always",
                tooltip: "Always allow cheating in items (requires operator permissions on servers).",
                selected: cfg.cheat_mode == CheatMode::True,
            },
            EnumChoice {
                value_key: "false",
                label: "Never",
                tooltip: "Never cheat in items when clicking stacks in EMI.",
                selected: cfg.cheat_mode == CheatMode::False,
            },
            EnumChoice {
                value_key: "creative",
                label: "Creative Only",
                tooltip: "Allow cheating in items only while in Creative mode.",
                selected: cfg.cheat_mode == CheatMode::Creative,
            },
        ],
        EnumTarget::HelpLevel => vec![
            EnumChoice {
                value_key: "verbose",
                label: "Verbose",
                tooltip: "Show detailed EMI control hints in tooltips.",
                selected: cfg.help_level == HelpLevel::Verbose,
            },
            EnumChoice {
                value_key: "normal",
                label: "Normal",
                tooltip: "Show standard EMI tooltips and popups.",
                selected: cfg.help_level == HelpLevel::Normal,
            },
            EnumChoice {
                value_key: "none",
                label: "None",
                tooltip: "Hide optional EMI hint tooltips.",
                selected: cfg.help_level == HelpLevel::None,
            },
        ],
        EnumTarget::IndexSource => vec![
            EnumChoice {
                value_key: "creative",
                label: "Creative",
                tooltip: "Populate the index from the Creative inventory tabs.",
                selected: cfg.index_source == IndexSource::Creative,
            },
            EnumChoice {
                value_key: "registered",
                label: "Registered",
                tooltip: "Populate the index from the item registry.",
                selected: cfg.index_source == IndexSource::Registered,
            },
            EnumChoice {
                value_key: "creative_plus_registered",
                label: "Creative & Registry",
                tooltip: "Populate from Creative tabs first, then append any remaining registered items.",
                selected: cfg.index_source == IndexSource::CreativePlusRegistered,
            },
        ],
        EnumTarget::ItemOrder => vec![
            EnumChoice {
                value_key: "creative",
                label: "Creative",
                tooltip: "Match vanilla Creative tab order.",
                selected: cfg.item_order == ItemOrder::Creative,
            },
            EnumChoice {
                value_key: "id",
                label: "ID",
                tooltip: "Sort items alphabetically by resource identifier.",
                selected: cfg.item_order == ItemOrder::Id,
            },
            EnumChoice {
                value_key: "name",
                label: "Name",
                tooltip: "Sort items alphabetically by display name.",
                selected: cfg.item_order == ItemOrder::Name,
            },
            EnumChoice {
                value_key: "registry",
                label: "Registry",
                tooltip: "Preserve internal item registry order.",
                selected: cfg.item_order == ItemOrder::Registry,
            },
        ],
        EnumTarget::SearchSidebar => vec![
            EnumChoice {
                value_key: "left",
                label: "Left",
                tooltip: "Search the left sidebar.",
                selected: cfg.search_sidebar == SidebarSide::Left,
            },
            EnumChoice {
                value_key: "right",
                label: "Right",
                tooltip: "Search the right sidebar.",
                selected: cfg.search_sidebar == SidebarSide::Right,
            },
            EnumChoice {
                value_key: "top",
                label: "Top",
                tooltip: "Search the top sidebar.",
                selected: cfg.search_sidebar == SidebarSide::Top,
            },
            EnumChoice {
                value_key: "bottom",
                label: "Bottom",
                tooltip: "Search the bottom sidebar.",
                selected: cfg.search_sidebar == SidebarSide::Bottom,
            },
            EnumChoice {
                value_key: "none",
                label: "None",
                tooltip: "Hide the search bar.",
                selected: cfg.search_sidebar == SidebarSide::None,
            },
        ],
        EnumTarget::RecipeBookAction => vec![
            EnumChoice {
                value_key: "default",
                label: "Default",
                tooltip: "Open the vanilla recipe book normally.",
                selected: cfg.recipe_book_action == RecipeBookAction::Default,
            },
            EnumChoice {
                value_key: "toggle_craftables",
                label: "Toggle Craftables",
                tooltip: "Switch the search sidebar between Index and Craftables.",
                selected: cfg.recipe_book_action == RecipeBookAction::ToggleCraftables,
            },
            EnumChoice {
                value_key: "toggle_visibility",
                label: "Toggle Visibility",
                tooltip: "Toggle EMI visibility on and off.",
                selected: cfg.recipe_book_action == RecipeBookAction::ToggleVisibility,
            },
        ],
        EnumTarget::EffectLocation => vec![
            EnumChoice {
                value_key: "top",
                label: "Top",
                tooltip: "Display status effects along the top of the inventory.",
                selected: cfg.effect_location == EffectLocation::Top,
            },
            EnumChoice {
                value_key: "left_compressed",
                label: "Left Compressed",
                tooltip: "Compact status effect icons to the left of the inventory.",
                selected: cfg.effect_location == EffectLocation::LeftCompressed,
            },
            EnumChoice {
                value_key: "right_compressed",
                label: "Right Compressed",
                tooltip: "Compact status effect icons to the right of the inventory.",
                selected: cfg.effect_location == EffectLocation::RightCompressed,
            },
            EnumChoice {
                value_key: "left",
                label: "Left",
                tooltip: "Full status effect cards to the left of the inventory.",
                selected: cfg.effect_location == EffectLocation::Left,
            },
            EnumChoice {
                value_key: "right",
                label: "Right",
                tooltip: "Full status effect cards to the right of the inventory.",
                selected: cfg.effect_location == EffectLocation::Right,
            },
            EnumChoice {
                value_key: "hidden",
                label: "Hidden",
                tooltip: "Hide status effects in the inventory screen.",
                selected: cfg.effect_location == EffectLocation::Hidden,
            },
        ],
        EnumTarget::FluidUnit => vec![
            EnumChoice {
                value_key: "liters",
                label: "Liters (L)",
                tooltip: "Display 1 bucket as 1000 mB / 1 L.",
                selected: cfg.fluid_unit == FluidUnit::Liters,
            },
            EnumChoice {
                value_key: "millibuckets",
                label: "Millibuckets (mB)",
                tooltip: "Display 1 bucket as 1000 mB.",
                selected: cfg.fluid_unit == FluidUnit::Millibuckets,
            },
            EnumChoice {
                value_key: "droplets",
                label: "Droplets",
                tooltip: "Display 1 bucket as 81000 droplets.",
                selected: cfg.fluid_unit == FluidUnit::Droplets,
            },
        ],
        EnumTarget::SearchSidebarFocus | EnumTarget::EmptySearchSidebarFocus => {
            let cur = if target == EnumTarget::SearchSidebarFocus {
                cfg.search_sidebar_focus
            } else {
                cfg.empty_search_sidebar_focus
            };
            sidebar_type_choices(cur, false, true)
        }
        EnumTarget::ConfigButtonVisibility | EnumTarget::RecipeTreeButtonVisibility => {
            let cur = if target == EnumTarget::ConfigButtonVisibility {
                cfg.emi_config_button_visibility
            } else {
                cfg.recipe_tree_button_visibility
            };
            vec![
                EnumChoice {
                    value_key: "auto",
                    label: "Auto",
                    tooltip: "Show automatically when EMI is enabled.",
                    selected: cur == ButtonVisibility::Auto,
                },
                EnumChoice {
                    value_key: "shown",
                    label: "Shown",
                    tooltip: "Always display this button.",
                    selected: cur == ButtonVisibility::Shown,
                },
                EnumChoice {
                    value_key: "hidden",
                    label: "Hidden",
                    tooltip: "Never display this button.",
                    selected: cur == ButtonVisibility::Hidden,
                },
            ]
        }
        EnumTarget::EmiButtonsAnchor => vec![
            EnumChoice {
                value_key: "bottom_left",
                label: "Bottom Left",
                tooltip: "Anchor EMI buttons in the bottom-left corner of the screen.",
                selected: cfg.emi_buttons_anchor == EmiButtonAnchor::BottomLeft,
            },
            EnumChoice {
                value_key: "bottom_right",
                label: "Bottom Right",
                tooltip: "Anchor EMI buttons in the bottom-right corner of the screen.",
                selected: cfg.emi_buttons_anchor == EmiButtonAnchor::BottomRight,
            },
            EnumChoice {
                value_key: "search_left",
                label: "Search Left",
                tooltip: "Anchor EMI buttons immediately to the left of the search bar.",
                selected: cfg.emi_buttons_anchor == EmiButtonAnchor::SearchLeft,
            },
            EnumChoice {
                value_key: "search_right",
                label: "Search Right",
                tooltip: "Anchor EMI buttons immediately to the right of the search bar.",
                selected: cfg.emi_buttons_anchor == EmiButtonAnchor::SearchRight,
            },
            EnumChoice {
                value_key: "top_left",
                label: "Top Left",
                tooltip: "Anchor EMI buttons at the top-left beside the left sidebar.",
                selected: cfg.emi_buttons_anchor == EmiButtonAnchor::TopLeft,
            },
            EnumChoice {
                value_key: "top_right",
                label: "Top Right",
                tooltip: "Anchor EMI buttons at the top-right beside the right sidebar.",
                selected: cfg.emi_buttons_anchor == EmiButtonAnchor::TopRight,
            },
        ],
        EnumTarget::InventorySearchHighlight => vec![
            EnumChoice {
                value_key: "dim",
                label: "Dim",
                tooltip: "Dim non-matching inventory slots with a dark overlay (EMI default).",
                selected: cfg.inventory_search_highlight == InventoryHighlightStyle::Dim,
            },
            EnumChoice {
                value_key: "outline",
                label: "Outline",
                tooltip: "Highlight matching inventory slots with a bright border.",
                selected: cfg.inventory_search_highlight == InventoryHighlightStyle::Outline,
            },
            EnumChoice {
                value_key: "none",
                label: "None",
                tooltip: "Disable inventory search slot highlighting.",
                selected: cfg.inventory_search_highlight == InventoryHighlightStyle::None,
            },
        ],
        EnumTarget::WorkstationLocation => vec![
            EnumChoice {
                value_key: "bottom",
                label: "Bottom",
                tooltip: "Show workstations along the bottom of the recipe screen.",
                selected: cfg.workstation_location == SidebarSide::Bottom,
            },
            EnumChoice {
                value_key: "left",
                label: "Left",
                tooltip: "Show workstations along the left edge of the recipe screen.",
                selected: cfg.workstation_location == SidebarSide::Left,
            },
            EnumChoice {
                value_key: "right",
                label: "Right",
                tooltip: "Show workstations along the right edge of the recipe screen.",
                selected: cfg.workstation_location == SidebarSide::Right,
            },
            EnumChoice {
                value_key: "none",
                label: "None",
                tooltip: "Hide the workstation strip.",
                selected: cfg.workstation_location == SidebarSide::None,
            },
        ],
        EnumTarget::SidebarHeader(side) => {
            let cur = cfg.sidebar(side).header;
            vec![
                EnumChoice {
                    value_key: "visible",
                    label: "Visible",
                    tooltip: "Show page navigation buttons, type icon, and page counter.",
                    selected: cur == HeaderType::Visible,
                },
                EnumChoice {
                    value_key: "invisible",
                    label: "Invisible",
                    tooltip: "Hide the sidebar header to maximize item grid rows.",
                    selected: cur == HeaderType::Invisible,
                },
            ]
        }
        EnumTarget::SidebarTheme(side) => {
            let cur = cfg.sidebar(side).theme;
            vec![
                EnumChoice {
                    value_key: "transparent",
                    label: "Transparent",
                    tooltip: "No background panel behind sidebar items.",
                    selected: cur == SidebarTheme::Transparent,
                },
                EnumChoice {
                    value_key: "vanilla",
                    label: "Vanilla",
                    tooltip: "Classic Minecraft 9-slice stone frame around the sidebar.",
                    selected: cur == SidebarTheme::Vanilla,
                },
                EnumChoice {
                    value_key: "modern",
                    label: "Modern",
                    tooltip: "Clean translucent grid cells behind sidebar items.",
                    selected: cur == SidebarTheme::Modern,
                },
            ]
        }
        EnumTarget::SidebarAlignH(side) => {
            let cur = cfg.sidebar(side).align_h;
            vec![
                EnumChoice {
                    value_key: "left",
                    label: "Left",
                    tooltip: "Align sidebar horizontally to the left edge.",
                    selected: cur == HorizontalAlign::Left,
                },
                EnumChoice {
                    value_key: "center",
                    label: "Center",
                    tooltip: "Center sidebar horizontally in available space.",
                    selected: cur == HorizontalAlign::Center,
                },
                EnumChoice {
                    value_key: "right",
                    label: "Right",
                    tooltip: "Align sidebar horizontally to the right edge.",
                    selected: cur == HorizontalAlign::Right,
                },
            ]
        }
        EnumTarget::SidebarAlignV(side) => {
            let cur = cfg.sidebar(side).align_v;
            vec![
                EnumChoice {
                    value_key: "top",
                    label: "Top",
                    tooltip: "Align sidebar vertically to the top edge.",
                    selected: cur == VerticalAlign::Top,
                },
                EnumChoice {
                    value_key: "center",
                    label: "Center",
                    tooltip: "Center sidebar vertically in available space.",
                    selected: cur == VerticalAlign::Center,
                },
                EnumChoice {
                    value_key: "bottom",
                    label: "Bottom",
                    tooltip: "Align sidebar vertically to the bottom edge.",
                    selected: cur == VerticalAlign::Bottom,
                },
            ]
        }
        EnumTarget::SidebarPageReplace(side, idx) => {
            let cur = cfg.sidebar(side).pages.get(idx).copied().unwrap_or(SidebarType::None);
            let can_chess = matches!(side, SidebarSide::Left | SidebarSide::Right);
            sidebar_type_choices(cur, can_chess, true)
        }
        EnumTarget::SidebarPageAdd(side) => {
            let can_chess = matches!(side, SidebarSide::Left | SidebarSide::Right);
            sidebar_type_choices(SidebarType::Index, can_chess, true)
        }
        EnumTarget::SidebarSubpanelReplace(side, idx) => {
            let cur = cfg.sidebar(side).subpanels.get(idx).map(|s| s.kind).unwrap_or(SidebarType::None);
            sidebar_type_choices(cur, false, true)
        }
        EnumTarget::SidebarSubpanelAdd(_) => sidebar_type_choices(SidebarType::Index, false, true),
    };
    EnumPickerState { target, choices, scroll: 0.0 }
}

fn sidebar_type_choices(selected: SidebarType, include_chess: bool, include_none: bool) -> Vec<EnumChoice> {
    let mut out = vec![
        EnumChoice {
            value_key: "index",
            label: "Index",
            tooltip: "Browse all indexed items and search results.",
            selected: selected == SidebarType::Index,
        },
        EnumChoice {
            value_key: "craftables",
            label: "Craftables",
            tooltip: "Items you can currently craft with your inventory.",
            selected: selected == SidebarType::Craftables,
        },
        EnumChoice {
            value_key: "favorites",
            label: "Favorites",
            tooltip: "Pinned items and recipe tree goals.",
            selected: selected == SidebarType::Favorites,
        },
        EnumChoice {
            value_key: "lookup_history",
            label: "Lookup History",
            tooltip: "Items whose recipes or uses you recently viewed.",
            selected: selected == SidebarType::LookupHistory,
        },
        EnumChoice {
            value_key: "craft_history",
            label: "Craft History",
            tooltip: "Recipes you recently crafted or quick-filled.",
            selected: selected == SidebarType::CraftHistory,
        },
        EnumChoice {
            value_key: "empty",
            label: "Empty",
            tooltip: "Empty placeholder sidebar page.",
            selected: selected == SidebarType::Empty,
        },
    ];
    if include_chess {
        out.push(EnumChoice {
            value_key: "chess",
            label: "Chess",
            tooltip: "Play a game of EMI Chess in your sidebar.",
            selected: selected == SidebarType::Chess,
        });
    }
    if include_none {
        out.push(EnumChoice {
            value_key: "none",
            label: "None",
            tooltip: "Remove this entry or disable automatic focus.",
            selected: selected == SidebarType::None,
        });
    }
    out
}

/// Apply a selected choice from `ConfigEnumScreen` to `cfg`. Returns `true` if index reload is needed.
pub fn apply_enum_choice(cfg: &mut EmiConfig, target: EnumTarget, value_key: &str) -> bool {
    let mut needs_reload = false;
    match target {
        EnumTarget::CheatMode => {
            if let Some(v) = CheatMode::parse(value_key) {
                cfg.cheat_mode = v;
            }
        }
        EnumTarget::HelpLevel => {
            if let Some(v) = HelpLevel::parse(value_key) {
                cfg.help_level = v;
            }
        }
        EnumTarget::IndexSource => {
            if let Some(v) = IndexSource::parse(value_key) {
                if cfg.index_source != v {
                    cfg.index_source = v;
                    needs_reload = true;
                }
            }
        }
        EnumTarget::ItemOrder => {
            if let Some(v) = ItemOrder::parse(value_key) {
                if cfg.item_order != v {
                    cfg.item_order = v;
                    needs_reload = true;
                }
            }
        }
        EnumTarget::SearchSidebar => {
            if let Some(v) = SidebarSide::parse(value_key) {
                cfg.search_sidebar = v;
            }
        }
        EnumTarget::RecipeBookAction => {
            if let Some(v) = RecipeBookAction::parse(value_key) {
                cfg.recipe_book_action = v;
            }
        }
        EnumTarget::EffectLocation => {
            if let Some(v) = EffectLocation::parse(value_key) {
                cfg.effect_location = v;
            }
        }
        EnumTarget::FluidUnit => {
            if let Some(v) = FluidUnit::parse(value_key) {
                cfg.fluid_unit = v;
            }
        }
        EnumTarget::SearchSidebarFocus => {
            if let Some(v) = SidebarType::parse(value_key) {
                cfg.search_sidebar_focus = v;
            }
        }
        EnumTarget::EmptySearchSidebarFocus => {
            if let Some(v) = SidebarType::parse(value_key) {
                cfg.empty_search_sidebar_focus = v;
            }
        }
        EnumTarget::ConfigButtonVisibility => {
            if let Some(v) = ButtonVisibility::parse(value_key) {
                cfg.emi_config_button_visibility = v;
            }
        }
        EnumTarget::RecipeTreeButtonVisibility => {
            if let Some(v) = ButtonVisibility::parse(value_key) {
                cfg.recipe_tree_button_visibility = v;
            }
        }
        EnumTarget::EmiButtonsAnchor => {
            if let Some(v) = EmiButtonAnchor::parse(value_key) {
                cfg.emi_buttons_anchor = v;
            }
        }
        EnumTarget::InventorySearchHighlight => {
            if let Some(v) = InventoryHighlightStyle::parse(value_key) {
                cfg.inventory_search_highlight = v;
            }
        }
        EnumTarget::WorkstationLocation => {
            if let Some(v) = SidebarSide::parse(value_key) {
                cfg.workstation_location = v;
            }
        }
        EnumTarget::SidebarHeader(side) => {
            if let Some(v) = HeaderType::parse(value_key) {
                cfg.sidebar_mut(side).header = v;
            }
        }
        EnumTarget::SidebarTheme(side) => {
            if let Some(v) = SidebarTheme::parse(value_key) {
                cfg.sidebar_mut(side).theme = v;
            }
        }
        EnumTarget::SidebarAlignH(side) => {
            if let Some(v) = HorizontalAlign::parse(value_key) {
                cfg.sidebar_mut(side).align_h = v;
            }
        }
        EnumTarget::SidebarAlignV(side) => {
            if let Some(v) = VerticalAlign::parse(value_key) {
                cfg.sidebar_mut(side).align_v = v;
            }
        }
        EnumTarget::SidebarPageReplace(side, idx) => {
            if let Some(v) = SidebarType::parse(value_key) {
                let pages = &mut cfg.sidebar_mut(side).pages;
                if idx < pages.len() {
                    pages[idx] = v;
                }
                dedup_sidebar_pages(pages);
            }
        }
        EnumTarget::SidebarPageAdd(side) => {
            if let Some(v) = SidebarType::parse(value_key) {
                if v != SidebarType::None {
                    let pages = &mut cfg.sidebar_mut(side).pages;
                    pages.push(v);
                    dedup_sidebar_pages(pages);
                }
            }
        }
        EnumTarget::SidebarSubpanelReplace(side, idx) => {
            if let Some(v) = SidebarType::parse(value_key) {
                let subs = &mut cfg.sidebar_mut(side).subpanels;
                if idx < subs.len() {
                    subs[idx].kind = v;
                }
                dedup_sidebar_subpanels(subs);
            }
        }
        EnumTarget::SidebarSubpanelAdd(side) => {
            if let Some(v) = SidebarType::parse(value_key) {
                if v != SidebarType::None {
                    let subs = &mut cfg.sidebar_mut(side).subpanels;
                    subs.push(SidebarSubpanel { kind: v, rows: 1 });
                    dedup_sidebar_subpanels(subs);
                }
            }
        }
    }
    needs_reload
}

fn dedup_sidebar_pages(pages: &mut Vec<SidebarType>) {
    let mut seen = Vec::new();
    pages.retain(|t| {
        if *t == SidebarType::None || seen.contains(t) {
            false
        } else {
            seen.push(*t);
            true
        }
    });
}

fn dedup_sidebar_subpanels(subs: &mut Vec<SidebarSubpanel>) {
    let mut seen = Vec::new();
    subs.retain(|s| {
        if s.kind == SidebarType::None || seen.contains(&s.kind) {
            false
        } else {
            seen.push(s.kind);
            true
        }
    });
}

/// Format enum identifiers cleanly matching `EnumWidget.java`.
pub fn format_enum_label(raw: &str) -> String {
    match raw {
        "creative_and_registry" => "Creative & Registry".into(),
        "millibuckets" => "Millibuckets (mB)".into(),
        "liters" => "Liters".into(),
        "droplets" => "Droplets".into(),
        "id" => "ID".into(),
        _ => raw
            .split('_')
            .filter(|w| !w.is_empty())
            .map(|w| {
                let mut chs = w.chars();
                match chs.next() {
                    Some(c) => format!("{}{}", c.to_uppercase(), chs.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Build the ordered list of config rows matching `EmiConfig.java` exact ordering & groups.
pub fn build_config_rows(
    cfg: &EmiConfig,
    tab: ConfigTab,
    search: &str,
    listening: Option<ConfigField>,
) -> Vec<ConfigRowSpec> {
    let def = EmiConfig::default();
    let mut rows = Vec::with_capacity(96);

    let mut push = |r_tab: ConfigTab,
                    group: Option<(&'static str, &'static str)>,
                    field: ConfigField,
                    label_key: &'static str,
                    label_fallback: &'static str,
                    tooltip_key: &'static str,
                    tooltip_fallback: &'static str,
                    control: ConfigControlKind,
                    modified: bool| {
        rows.push(ConfigRowSpec {
            tab: r_tab,
            group_title: group,
            field,
            label_key,
            label_fallback,
            tooltip_key,
            tooltip_fallback,
            control,
            modified,
        });
    };

    // ── General ──────────────────────────────────────────────────────────────
    push(
        ConfigTab::General,
        Some(("config.group.general", "General")),
        ConfigField::Enabled,
        "config.general.enabled",
        "Enabled",
        "config.general.enabled.tooltip",
        "Whether EMI is enabled and visible.",
        ConfigControlKind::Toggle(cfg.enabled),
        cfg.enabled != def.enabled,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::CheatMode,
        "config.general.cheat_mode",
        "Cheat Mode",
        "config.general.cheat_mode.tooltip",
        "Whether cheating in items is enabled.",
        ConfigControlKind::Enum {
            target: EnumTarget::CheatMode,
            label: match cfg.cheat_mode {
                CheatMode::True => "Always".into(),
                CheatMode::False => "Never".into(),
                CheatMode::Creative => "Creative Only".into(),
            },
        },
        cfg.cheat_mode != def.cheat_mode,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::HelpLevel,
        "config.general.help_level",
        "Help Level",
        "config.general.help_level.tooltip",
        "How much EMI should use tooltips and popups to show controls and information.",
        ConfigControlKind::Enum { target: EnumTarget::HelpLevel, label: format_enum_label(cfg.help_level.as_str()) },
        cfg.help_level != def.help_level,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::IndexSource,
        "config.general.index_source",
        "Index Source",
        "config.general.index_source.tooltip",
        "Where EMI should pull stacks from to populate the index.",
        ConfigControlKind::Enum {
            target: EnumTarget::IndexSource,
            label: format_enum_label(cfg.index_source.as_str()),
        },
        cfg.index_source != def.index_source,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::ItemOrder,
        "config.general.item_order",
        "Item List Order",
        "config.general.item_order.tooltip",
        "Sort order for the item index: Creative tabs, ID, Name, or Registry.",
        ConfigControlKind::Enum { target: EnumTarget::ItemOrder, label: format_enum_label(cfg.item_order.as_str()) },
        cfg.item_order != def.item_order,
    );

    // General -> Search
    push(
        ConfigTab::General,
        Some(("config.group.search", "Search")),
        ConfigField::SearchSidebar,
        "config.general.search_sidebar",
        "Search Sidebar",
        "config.general.search_sidebar.tooltip",
        "Which sidebar should be searched using the search bar.",
        ConfigControlKind::Enum {
            target: EnumTarget::SearchSidebar,
            label: format_enum_label(cfg.search_sidebar.as_str()),
        },
        cfg.search_sidebar != def.search_sidebar,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::SearchTooltipByDefault,
        "config.general.search_tooltip",
        "Search Tooltip by Default",
        "config.general.search_tooltip.tooltip",
        "Whether normal search queries should include the tooltip.",
        ConfigControlKind::Toggle(cfg.search_tooltip_by_default),
        cfg.search_tooltip_by_default != def.search_tooltip_by_default,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::SearchModNameByDefault,
        "config.general.search_mod_name",
        "Search Mod Name by Default",
        "config.general.search_mod_name.tooltip",
        "Whether normal search queries should include the mod name.",
        ConfigControlKind::Toggle(cfg.search_mod_name_by_default),
        cfg.search_mod_name_by_default != def.search_mod_name_by_default,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::SearchTagsByDefault,
        "config.general.search_tags",
        "Search Tags by Default",
        "config.general.search_tags.tooltip",
        "Whether normal search queries should include the stack's tags.",
        ConfigControlKind::Toggle(cfg.search_tags_by_default),
        cfg.search_tags_by_default != def.search_tags_by_default,
    );

    // ── UI ───────────────────────────────────────────────────────────────────
    push(
        ConfigTab::Ui,
        Some(("config.group.ui", "UI")),
        ConfigField::RecipeBookAction,
        "config.ui.recipe_book_action",
        "Recipe Book Action",
        "config.ui.recipe_book_action.tooltip",
        "Which action should be performed when clicking the recipe book.",
        ConfigControlKind::Enum {
            target: EnumTarget::RecipeBookAction,
            label: format_enum_label(cfg.recipe_book_action.as_str()),
        },
        cfg.recipe_book_action != def.recipe_book_action,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::EffectLocation,
        "config.ui.effect_location",
        "Effect Location",
        "config.ui.effect_location.tooltip",
        "Where to display status effects in the inventory.",
        ConfigControlKind::Enum {
            target: EnumTarget::EffectLocation,
            label: format_enum_label(cfg.effect_location.as_str()),
        },
        cfg.effect_location != def.effect_location,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::ShowHoverOverlay,
        "config.ui.hover_overlay",
        "Show Hover Overlay",
        "config.ui.hover_overlay.tooltip",
        "Whether to display a gray overlay when hovering over a stack.",
        ConfigControlKind::Toggle(cfg.show_hover_overlay),
        cfg.show_hover_overlay != def.show_hover_overlay,
    );
    // UI -> Mod ID
    push(
        ConfigTab::Ui,
        Some(("config.group.mod_id", "Mod ID")),
        ConfigField::AppendModId,
        "config.ui.append_mod_id",
        "Append Mod ID",
        "config.ui.append_mod_id.tooltip",
        "Whether to add mod name to tooltips.",
        ConfigControlKind::Toggle(cfg.append_mod_id),
        cfg.append_mod_id != def.append_mod_id,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::AppendItemModId,
        "config.ui.append_item_mod_id",
        "Append Item Mod ID",
        "config.ui.append_item_mod_id.tooltip",
        "Whether to add mod name to item tooltips, in case another mod provides behavior.",
        ConfigControlKind::Toggle(cfg.append_item_mod_id),
        cfg.append_item_mod_id != def.append_item_mod_id,
    );
    // UI (resumed — ends mod-id subgroup!)
    push(
        ConfigTab::Ui,
        Some(("config.group.ui.resume", "")),
        ConfigField::MiscraftPrevention,
        "config.ui.miscraft_prevention",
        "Miscraft Prevention",
        "config.ui.miscraft_prevention.tooltip",
        "Prevents recipes being quick crafted from shifting around under the cursor.",
        ConfigControlKind::Toggle(cfg.miscraft_prevention),
        cfg.miscraft_prevention != def.miscraft_prevention,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::FluidUnit,
        "config.ui.fluid_unit",
        "Fluid unit",
        "config.ui.fluid_unit.tooltip",
        "The unit to display fluids as.",
        ConfigControlKind::Enum { target: EnumTarget::FluidUnit, label: format_enum_label(cfg.fluid_unit.as_str()) },
        cfg.fluid_unit != def.fluid_unit,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::UseBatchedRenderer,
        "config.ui.use_batched_renderer",
        "Use batched renderer",
        "config.ui.use_batched_renderer.tooltip",
        "Whether to use the batched render system for stack icons.",
        ConfigControlKind::Toggle(cfg.use_batched_renderer),
        cfg.use_batched_renderer != def.use_batched_renderer,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::CenterSearchBar,
        "config.ui.center_search_bar",
        "Center search bar",
        "config.ui.center_search_bar.tooltip",
        "Whether to have the search bar in the center of the screen, instead of to the side.",
        ConfigControlKind::Toggle(cfg.center_search_bar),
        cfg.center_search_bar != def.center_search_bar,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::SearchSidebarFocus,
        "config.ui.search_sidebar_focus",
        "Search sidebar focus",
        "config.ui.search_sidebar_focus.tooltip",
        "Which sidebar type to switch to when searching.",
        ConfigControlKind::Enum {
            target: EnumTarget::SearchSidebarFocus,
            label: cfg.search_sidebar_focus.fallback_label().to_owned(),
        },
        cfg.search_sidebar_focus != def.search_sidebar_focus,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::EmptySearchSidebarFocus,
        "config.ui.empty_search_sidebar_focus",
        "Empty search sidebar focus",
        "config.ui.empty_search_sidebar_focus.tooltip",
        "Which sidebar type to focus when the search is empty.",
        ConfigControlKind::Enum {
            target: EnumTarget::EmptySearchSidebarFocus,
            label: cfg.empty_search_sidebar_focus.fallback_label().to_owned(),
        },
        cfg.empty_search_sidebar_focus != def.empty_search_sidebar_focus,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::ConfigButtonVisibility,
        "config.ui.config_button",
        "EMI config button visibility",
        "config.ui.config_button.tooltip",
        "Whether the EMI config button should be visible.",
        ConfigControlKind::Enum {
            target: EnumTarget::ConfigButtonVisibility,
            label: format_enum_label(cfg.emi_config_button_visibility.as_str()),
        },
        cfg.emi_config_button_visibility != def.emi_config_button_visibility,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::RecipeTreeButtonVisibility,
        "config.ui.tree_button",
        "Recipe tree button visibility",
        "config.ui.tree_button.tooltip",
        "Whether the recipe tree button should be visible.",
        ConfigControlKind::Enum {
            target: EnumTarget::RecipeTreeButtonVisibility,
            label: format_enum_label(cfg.recipe_tree_button_visibility.as_str()),
        },
        cfg.recipe_tree_button_visibility != def.recipe_tree_button_visibility,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::EmiButtonsAnchor,
        "config.ui.emi_buttons_anchor",
        "EMI buttons anchor",
        "config.ui.emi_buttons_anchor.tooltip",
        "Where to place the EMI config and recipe tree buttons.",
        ConfigControlKind::Enum {
            target: EnumTarget::EmiButtonsAnchor,
            label: format_enum_label(cfg.emi_buttons_anchor.as_str()),
        },
        cfg.emi_buttons_anchor != def.emi_buttons_anchor,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::EmiButtonsOffset,
        "config.ui.emi_buttons_offset",
        "EMI buttons offset",
        "config.ui.emi_buttons_offset.tooltip",
        "Additional X and Y offsets (in GUI pixels) for the EMI buttons.",
        ConfigControlKind::IntGroup(vec![
            IntEditSpec { sub: 0, label: "X Offset", value: cfg.emi_buttons_offset[0], min: -2048, max: 2048 },
            IntEditSpec { sub: 1, label: "Y Offset", value: cfg.emi_buttons_offset[1], min: -2048, max: 2048 },
        ]),
        cfg.emi_buttons_offset != def.emi_buttons_offset,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::InventorySearchHighlight,
        "config.ui.inventory_search_highlight",
        "Inventory search highlight",
        "config.ui.inventory_search_highlight.tooltip",
        "How inventory slots are highlighted when searching.",
        ConfigControlKind::Enum {
            target: EnumTarget::InventorySearchHighlight,
            label: format_enum_label(cfg.inventory_search_highlight.as_str()),
        },
        cfg.inventory_search_highlight != def.inventory_search_highlight,
    );

    // UI -> Recipe Screen
    push(
        ConfigTab::Ui,
        Some(("config.group.recipe_screen", "Recipe Screen")),
        ConfigField::MaxRecipeScreenHeight,
        "config.ui.max_recipe_height",
        "Maximum recipe screen height",
        "config.ui.max_recipe_height.tooltip",
        "The maximum height the recipe screen will grow to be if space is available in pixels.",
        ConfigControlKind::IntGroup(vec![IntEditSpec {
            sub: 0,
            label: "Height",
            value: cfg.maximum_recipe_screen_height as i32,
            min: 120,
            max: 1024,
        }]),
        cfg.maximum_recipe_screen_height != def.maximum_recipe_screen_height,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::MinRecipeScreenWidth,
        "config.ui.min_recipe_width",
        "Minimum recipe screen width",
        "config.ui.min_recipe_width.tooltip",
        "The minimum width of the recipe screen in pixels. The default is 176.",
        ConfigControlKind::IntGroup(vec![IntEditSpec {
            sub: 0,
            label: "Width",
            value: cfg.minimum_recipe_screen_width as i32,
            min: 160,
            max: 640,
        }]),
        cfg.minimum_recipe_screen_width != def.minimum_recipe_screen_width,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::VerticalMargin,
        "config.ui.vertical_margin",
        "Vertical margin",
        "config.ui.vertical_margin.tooltip",
        "The amount of vertical margin to give in the recipe screen.",
        ConfigControlKind::IntGroup(vec![IntEditSpec {
            sub: 0,
            label: "Margin",
            value: cfg.vertical_margin as i32,
            min: 0,
            max: 128,
        }]),
        cfg.vertical_margin != def.vertical_margin,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::WorkstationLocation,
        "config.ui.workstation_location",
        "Workstation location",
        "config.ui.workstation_location.tooltip",
        "Where to show workstations in the recipe screen.",
        ConfigControlKind::Enum {
            target: EnumTarget::WorkstationLocation,
            label: format_enum_label(cfg.workstation_location.as_str()),
        },
        cfg.workstation_location != def.workstation_location,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::ShowCostPerBatch,
        "config.ui.show_cost_per_batch",
        "Show cost per batch",
        "config.ui.show_cost_per_batch.tooltip",
        "Display cost per batch when hovering a recipe output.",
        ConfigControlKind::Toggle(cfg.show_cost_per_batch),
        cfg.show_cost_per_batch != def.show_cost_per_batch,
    );

    // UI -> Recipe Buttons
    push(
        ConfigTab::Ui,
        Some(("config.group.recipe_buttons", "Recipe Buttons")),
        ConfigField::RecipeDefaultButton,
        "config.ui.recipe_default_button",
        "Recipe default button",
        "config.ui.recipe_default_button.tooltip",
        "Whether recipes should have a button to set as default.",
        ConfigControlKind::Toggle(cfg.recipe_default_button),
        cfg.recipe_default_button != def.recipe_default_button,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::RecipeTreeButton,
        "config.ui.recipe_tree_button",
        "Recipe tree button",
        "config.ui.recipe_tree_button.tooltip",
        "Whether recipes should have a button to show the recipe tree.",
        ConfigControlKind::Toggle(cfg.recipe_tree_button),
        cfg.recipe_tree_button != def.recipe_tree_button,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::RecipeFillButton,
        "config.ui.recipe_fill_button",
        "Recipe fill button",
        "config.ui.recipe_fill_button.tooltip",
        "Whether recipes should have a button to fill the ingredients in a handler.",
        ConfigControlKind::Toggle(cfg.recipe_fill_button),
        cfg.recipe_fill_button != def.recipe_fill_button,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::RecipeScreenshotButton,
        "config.ui.recipe_screenshot_button",
        "Recipe screenshot button",
        "config.ui.recipe_screenshot_button.tooltip",
        "Whether recipes should have a button to take a screenshot of the recipe.",
        ConfigControlKind::Toggle(cfg.recipe_screenshot_button),
        cfg.recipe_screenshot_button != def.recipe_screenshot_button,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::RecipeScreenshotScale,
        "config.ui.recipe_screenshot_scale",
        "Recipe screenshot scale",
        "config.ui.recipe_screenshot_scale.tooltip",
        "The GUI scale at which recipe screenshots are saved. Use 0 for current scale.",
        ConfigControlKind::IntGroup(vec![IntEditSpec {
            sub: 0,
            label: "Scale",
            value: cfg.recipe_screenshot_scale as i32,
            min: 0,
            max: 8,
        }]),
        cfg.recipe_screenshot_scale != def.recipe_screenshot_scale,
    );

    // ── UI -> Sidebars (Left, Right, Top, Bottom) ────────────────────────────
    for (side, grp_key, grp_name) in [
        (SidebarSide::Left, "config.group.left_sidebar", "Left Sidebar"),
        (SidebarSide::Right, "config.group.right_sidebar", "Right Sidebar"),
        (SidebarSide::Top, "config.group.top_sidebar", "Top Sidebar"),
        (SidebarSide::Bottom, "config.group.bottom_sidebar", "Bottom Sidebar"),
    ] {
        let sb = cfg.sidebar(side);
        let dsb = def.sidebar(side);
        push(
            ConfigTab::Sidebars,
            Some((grp_key, grp_name)),
            ConfigField::SidebarPages(side),
            "config.sidebar.pages",
            "Pages",
            "config.sidebar.pages.tooltip",
            "The pages in this sidebar. Click a page to change or set to None to remove.",
            ConfigControlKind::Pages { side, pages: sb.pages.clone() },
            sb.pages != dsb.pages,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarSubpanels(side),
            "config.sidebar.subpanels",
            "Subpanels",
            "config.sidebar.subpanels.tooltip",
            "The subpanels stacked below this sidebar.",
            ConfigControlKind::Subpanels { side, subpanels: sb.subpanels.clone() },
            sb.subpanels != dsb.subpanels,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarSize(side),
            "config.sidebar.size",
            "Size",
            "config.sidebar.size.tooltip",
            "How many columns and rows of ingredients to limit this sidebar to.",
            ConfigControlKind::IntGroup(vec![
                IntEditSpec { sub: 0, label: "Columns", value: sb.columns as i32, min: 1, max: 48 },
                IntEditSpec { sub: 1, label: "Rows", value: sb.rows as i32, min: 1, max: 200 },
            ]),
            sb.columns != dsb.columns || sb.rows != dsb.rows,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarMargins(side),
            "config.sidebar.margins",
            "Margins",
            "config.sidebar.margins.tooltip",
            "Space to maintain between this sidebar and obstructions (Top, Right, Bottom, Left).",
            ConfigControlKind::IntGroup(vec![
                IntEditSpec { sub: 0, label: "Top", value: sb.margins[0] as i32, min: 0, max: 64 },
                IntEditSpec { sub: 1, label: "Right", value: sb.margins[1] as i32, min: 0, max: 64 },
                IntEditSpec { sub: 2, label: "Bottom", value: sb.margins[2] as i32, min: 0, max: 64 },
                IntEditSpec { sub: 3, label: "Left", value: sb.margins[3] as i32, min: 0, max: 64 },
            ]),
            sb.margins != dsb.margins,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarAlign(side),
            "config.sidebar.align",
            "Alignment",
            "config.sidebar.align.tooltip",
            "Where to position this sidebar horizontally and vertically.",
            ConfigControlKind::ScreenAlign {
                side,
                h_label: format_enum_label(sb.align_h.as_str()),
                v_label: format_enum_label(sb.align_v.as_str()),
            },
            sb.align_h != dsb.align_h || sb.align_v != dsb.align_v,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarHeader(side),
            "config.sidebar.header",
            "Header",
            "config.sidebar.header.tooltip",
            "Whether to render the header buttons and page count for this sidebar.",
            ConfigControlKind::Enum {
                target: EnumTarget::SidebarHeader(side),
                label: format_enum_label(sb.header.as_str()),
            },
            sb.header != dsb.header,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarTheme(side),
            "config.sidebar.theme",
            "Theme",
            "config.sidebar.theme.tooltip",
            "Which theme to use for this sidebar.",
            ConfigControlKind::Enum {
                target: EnumTarget::SidebarTheme(side),
                label: format_enum_label(sb.theme.as_str()),
            },
            sb.theme != dsb.theme,
        );
    }

    // ── Binds ────────────────────────────────────────────────────────────────
    let bind_rows_main: &[(ConfigField, &'static str, &'static str, &'static str, &KeyBind, &KeyBind)] = &[
        (
            ConfigField::BindToggleVisibility,
            "config.bind.toggle_visibility",
            "Toggle EMI visibility",
            "Toggle the visibility of EMI.",
            &cfg.binds.toggle_visibility,
            &def.binds.toggle_visibility,
        ),
        (
            ConfigField::BindFocusSearch,
            "config.bind.focus_search",
            "Focus search bar",
            "Focuses the search bar.",
            &cfg.binds.focus_search,
            &def.binds.focus_search,
        ),
        (
            ConfigField::BindClearSearch,
            "config.bind.clear_search",
            "Clear search",
            "Clears the search bar.",
            &cfg.binds.clear_search,
            &def.binds.clear_search,
        ),
        (
            ConfigField::BindDisplayAllRecipes,
            "config.bind.display_all_recipes",
            "Display all recipes",
            "Open the recipe screen showing all categories.",
            &cfg.binds.display_all_recipes,
            &def.binds.display_all_recipes,
        ),
        (
            ConfigField::BindViewRecipes,
            "config.bind.view_recipes",
            "View recipes",
            "Display the recipes for creating a stack.",
            &cfg.binds.view_recipes,
            &def.binds.view_recipes,
        ),
        (
            ConfigField::BindViewUses,
            "config.bind.view_uses",
            "View uses",
            "Display the recipes that can be created using a stack.",
            &cfg.binds.view_uses,
            &def.binds.view_uses,
        ),
        (
            ConfigField::BindFavorite,
            "config.bind.favorite",
            "Favorite",
            "Favorite the item for quick access.",
            &cfg.binds.favorite,
            &def.binds.favorite,
        ),
        (
            ConfigField::BindDefaultStack,
            "config.bind.default_stack",
            "Set default recipe",
            "Set the default recipe for a stack when hovering a recipe output.",
            &cfg.binds.default_stack,
            &def.binds.default_stack,
        ),
        (
            ConfigField::BindViewStackTree,
            "config.bind.view_stack_tree",
            "View stack recipe tree",
            "Display the recipe tree for a given stack.",
            &cfg.binds.view_stack_tree,
            &def.binds.view_stack_tree,
        ),
        (
            ConfigField::BindViewTree,
            "config.bind.view_tree",
            "View recipe tree",
            "Display the active recipe tree.",
            &cfg.binds.view_tree,
            &def.binds.view_tree,
        ),
        (
            ConfigField::BindBack,
            "config.bind.back",
            "Back",
            "Return to the previous page in EMI.",
            &cfg.binds.back,
            &def.binds.back,
        ),
        (
            ConfigField::BindForward,
            "config.bind.forward",
            "Forward",
            "Return to the next page in EMI after going back.",
            &cfg.binds.forward,
            &def.binds.forward,
        ),
    ];
    for (idx, &(field, key, label, tip, cur, dval)) in bind_rows_main.iter().enumerate() {
        let is_listening = listening == Some(field);
        push(
            ConfigTab::Binds,
            if idx == 0 { Some(("config.group.binds", "Binds")) } else { None },
            field,
            key,
            label,
            "config.bind.tooltip",
            tip,
            ConfigControlKind::KeyBind {
                label: if is_listening { "...".into() } else { cur.display_label() },
                listening: is_listening,
            },
            cur != dval,
        );
    }

    // Binds -> Crafts
    let bind_rows_crafts: &[(ConfigField, &'static str, &'static str, &'static str, &KeyBind, &KeyBind)] = &[
        (
            ConfigField::BindCraftOne,
            "config.bind.craft_one",
            "Craft one",
            "Move ingredients for a single result.",
            &cfg.binds.craft_one,
            &def.binds.craft_one,
        ),
        (
            ConfigField::BindCraftAll,
            "config.bind.craft_all",
            "Craft all",
            "Move ingredients for as many results as possible.",
            &cfg.binds.craft_all,
            &def.binds.craft_all,
        ),
        (
            ConfigField::BindCraftOneToInventory,
            "config.bind.craft_one_to_inventory",
            "Craft one to inventory",
            "Move ingredients for a single result and place the output into inventory.",
            &cfg.binds.craft_one_to_inventory,
            &def.binds.craft_one_to_inventory,
        ),
        (
            ConfigField::BindCraftAllToInventory,
            "config.bind.craft_all_to_inventory",
            "Craft all to inventory",
            "Move ingredients for as many results as possible into inventory.",
            &cfg.binds.craft_all_to_inventory,
            &def.binds.craft_all_to_inventory,
        ),
        (
            ConfigField::BindCraftOneToCursor,
            "config.bind.craft_one_to_cursor",
            "Craft one to cursor",
            "Move ingredients for a single result and pick up the output.",
            &cfg.binds.craft_one_to_cursor,
            &def.binds.craft_one_to_cursor,
        ),
        (
            ConfigField::BindShowCraft,
            "config.bind.show_craft",
            "Show craft",
            "Display the recipe used to craft a stack while held.",
            &cfg.binds.show_craft,
            &def.binds.show_craft,
        ),
    ];
    for (idx, &(field, key, label, tip, cur, dval)) in bind_rows_crafts.iter().enumerate() {
        let is_listening = listening == Some(field);
        push(
            ConfigTab::Binds,
            if idx == 0 { Some(("config.group.binds_crafts", "Crafts")) } else { None },
            field,
            key,
            label,
            "config.bind.tooltip",
            tip,
            ConfigControlKind::KeyBind {
                label: if is_listening { "...".into() } else { cur.display_label() },
                listening: is_listening,
            },
            cur != dval,
        );
    }

    // Binds -> Cheats
    let bind_rows_cheats: &[(ConfigField, &'static str, &'static str, &'static str, &KeyBind, &KeyBind)] = &[
        (
            ConfigField::BindCheatOneToInventory,
            "config.bind.cheat_one_to_inventory",
            "Cheat one to inventory",
            "Cheat in one of an item into the inventory.",
            &cfg.binds.cheat_one_to_inventory,
            &def.binds.cheat_one_to_inventory,
        ),
        (
            ConfigField::BindCheatStackToInventory,
            "config.bind.cheat_stack_to_inventory",
            "Cheat stack to inventory",
            "Cheat in a full stack of an item into the inventory.",
            &cfg.binds.cheat_stack_to_inventory,
            &def.binds.cheat_stack_to_inventory,
        ),
        (
            ConfigField::BindCheatOneToCursor,
            "config.bind.cheat_one_to_cursor",
            "Cheat one to cursor",
            "Cheat in one of an item onto the cursor.",
            &cfg.binds.cheat_one_to_cursor,
            &def.binds.cheat_one_to_cursor,
        ),
        (
            ConfigField::BindCheatStackToCursor,
            "config.bind.cheat_stack_to_cursor",
            "Cheat stack to cursor",
            "Cheat in a full stack of an item onto the cursor.",
            &cfg.binds.cheat_stack_to_cursor,
            &def.binds.cheat_stack_to_cursor,
        ),
        (
            ConfigField::BindDeleteCursorStack,
            "config.bind.delete_cursor_stack",
            "Delete cursor stack",
            "Delete the stack on the cursor when clicking the index in cheat mode.",
            &cfg.binds.delete_cursor_stack,
            &def.binds.delete_cursor_stack,
        ),
    ];
    for (idx, &(field, key, label, tip, cur, dval)) in bind_rows_cheats.iter().enumerate() {
        let is_listening = listening == Some(field);
        push(
            ConfigTab::Binds,
            if idx == 0 { Some(("config.group.binds_cheats", "Cheats")) } else { None },
            field,
            key,
            label,
            "config.bind.tooltip",
            tip,
            ConfigControlKind::KeyBind {
                label: if is_listening { "...".into() } else { cur.display_label() },
                listening: is_listening,
            },
            cur != dval,
        );
    }

    // Binds (trailing outside cheats subgroup)
    let bind_rows_tail: &[(ConfigField, &'static str, &'static str, &'static str, &KeyBind, &KeyBind)] = &[
        (
            ConfigField::BindCopyId,
            "config.bind.copy_id",
            "Copy recipe ID",
            "Copies the hovered recipe's or stack's ID to the clipboard.",
            &cfg.binds.copy_id,
            &def.binds.copy_id,
        ),
        (
            ConfigField::BindHideStack,
            "config.bind.hide_stack",
            "Hide stack",
            "In edit mode, hide the hovered stack.",
            &cfg.binds.hide_stack,
            &def.binds.hide_stack,
        ),
        (
            ConfigField::BindHideStackById,
            "config.bind.hide_stack_by_id",
            "Hide stack by ID",
            "In edit mode, hide stacks with the hovered stack's ID.",
            &cfg.binds.hide_stack_by_id,
            &def.binds.hide_stack_by_id,
        ),
    ];
    for (idx, &(field, key, label, tip, cur, dval)) in bind_rows_tail.iter().enumerate() {
        let is_listening = listening == Some(field);
        push(
            ConfigTab::Binds,
            if idx == 0 { Some(("config.group.binds.resume", "")) } else { None },
            field,
            key,
            label,
            "config.bind.tooltip",
            tip,
            ConfigControlKind::KeyBind {
                label: if is_listening { "...".into() } else { cur.display_label() },
                listening: is_listening,
            },
            cur != dval,
        );
    }

    // ── Dev ──────────────────────────────────────────────────────────────────
    push(
        ConfigTab::Dev,
        Some(("config.group.dev", "Dev")),
        ConfigField::DevMode,
        "config.dev.dev_mode",
        "Dev mode",
        "config.dev.dev_mode.tooltip",
        "Whether development functions should be enabled. Not recommended for general play.",
        ConfigControlKind::Toggle(cfg.dev_mode),
        cfg.dev_mode != def.dev_mode,
    );
    push(
        ConfigTab::Dev,
        None,
        ConfigField::EditMode,
        "config.dev.edit_mode",
        "Edit mode",
        "config.dev.edit_mode.tooltip",
        "Whether editing the index is enabled.",
        ConfigControlKind::Toggle(cfg.edit_mode),
        cfg.edit_mode != def.edit_mode,
    );
    push(
        ConfigTab::Dev,
        None,
        ConfigField::LogUntranslatedTags,
        "config.dev.log_untranslated_tags",
        "Log untranslated tags",
        "config.dev.log_untranslated_tags.tooltip",
        "Whether to log untranslated tags as warnings.",
        ConfigControlKind::Toggle(cfg.log_untranslated_tags),
        cfg.log_untranslated_tags != def.log_untranslated_tags,
    );
    push(
        ConfigTab::Dev,
        None,
        ConfigField::LogNonTagIngredients,
        "config.dev.log_non_tag_ingredients",
        "Log non-tag ingredients",
        "config.dev.log_non_tag_ingredients.tooltip",
        "Whether to log ingredients that don't have a representative tag as warnings.",
        ConfigControlKind::Toggle(cfg.log_non_tag_ingredients),
        cfg.log_non_tag_ingredients != def.log_non_tag_ingredients,
    );
    push(
        ConfigTab::Dev,
        None,
        ConfigField::ShowRecipeIds,
        "config.dev.show_recipe_ids",
        "Show recipe IDs",
        "config.dev.show_recipe_ids.tooltip",
        "Whether hovering the output of a recipe should show the recipe's EMI ID.",
        ConfigControlKind::Toggle(cfg.show_recipe_ids),
        cfg.show_recipe_ids != def.show_recipe_ids,
    );
    push(
        ConfigTab::Dev,
        None,
        ConfigField::ShowRecipeDecorators,
        "config.dev.show_recipe_decorators",
        "Show recipe decorators",
        "config.dev.show_recipe_decorators.tooltip",
        "Whether to display additional diagnostic widgets on recipes.",
        ConfigControlKind::Toggle(cfg.show_recipe_decorators),
        cfg.show_recipe_decorators != def.show_recipe_decorators,
    );
    push(
        ConfigTab::Dev,
        None,
        ConfigField::HighlightDefaulted,
        "config.dev.highlight_defaulted",
        "Highlight defaulted",
        "config.dev.highlight_defaulted.tooltip",
        "Whether stacks in the index should display a highlight if they have a recipe default.",
        ConfigControlKind::Toggle(cfg.highlight_defaulted),
        cfg.highlight_defaulted != def.highlight_defaulted,
    );
    push(
        ConfigTab::Dev,
        None,
        ConfigField::HighlightExclusionAreas,
        "config.dev.highlight_exclusions",
        "Highlight exclusion areas",
        "config.dev.highlight_exclusions.tooltip",
        "Whether to display exclusion areas.",
        ConfigControlKind::Toggle(cfg.highlight_exclusion_areas),
        cfg.highlight_exclusion_areas != def.highlight_exclusion_areas,
    );

    // ── Presets ──────────────────────────────────────────────────────────────
    let presets: &[(ConfigPreset, &'static str, &'static str, &'static str)] = &[
        (
            ConfigPreset::Productive,
            "config.preset.productive",
            "Productive",
            "Modern theme, Craftables subpanel on the left, Index + History on the right.",
        ),
        (
            ConfigPreset::RecipeBookPlus,
            "config.preset.recipe_book_plus",
            "Recipe Book+",
            "Vanilla frames, Craftables & Favorites on the left, Index on the right.",
        ),
        (
            ConfigPreset::LowDistraction,
            "config.preset.low_distraction",
            "Low Distraction",
            "Hides the right item list until you start typing a search query.",
        ),
        (
            ConfigPreset::EmptySearchCraftable,
            "config.preset.empty_search_craftable",
            "Empty Search Craftables",
            "Shows Craftables when search is empty and switches to Index when searching.",
        ),
        (
            ConfigPreset::AuthorBinds,
            "config.preset.author_binds",
            "Extended Binds",
            "Binds T for Recipe Tree, Ctrl+C for Copy ID, and Ctrl+Backspace to clear search.",
        ),
        (
            ConfigPreset::Defaults,
            "config.preset.defaults",
            "Restore Defaults",
            "Reset every EMI option and keybind back to default values.",
        ),
    ];
    for (idx, &(preset, key, label, tip)) in presets.iter().enumerate() {
        push(
            ConfigTab::Presets,
            if idx == 0 { Some(("config.group.presets", "Presets")) } else { None },
            ConfigField::Preset(preset),
            key,
            label,
            "config.preset.apply",
            tip,
            ConfigControlKind::Action("Apply".into()),
            false,
        );
    }

    let query = search.trim().to_lowercase();
    rows.into_iter()
        .filter(|r| {
            let tab_ok = tab == ConfigTab::All || r.tab == tab;
            if !tab_ok {
                return false;
            }
            if query.is_empty() {
                return true;
            }
            r.label_fallback.to_lowercase().contains(&query)
                || r.tooltip_fallback.to_lowercase().contains(&query)
                || r.label_key.to_lowercase().contains(&query)
        })
        .collect()
}

/// Read the current integer value for `(field, sub)`.
pub fn get_int_value(cfg: &EmiConfig, field: ConfigField, sub: usize) -> Option<i32> {
    match field {
        ConfigField::EmiButtonsOffset => cfg.emi_buttons_offset.get(sub).copied(),
        ConfigField::MaxRecipeScreenHeight => Some(cfg.maximum_recipe_screen_height as i32),
        ConfigField::MinRecipeScreenWidth => Some(cfg.minimum_recipe_screen_width as i32),
        ConfigField::VerticalMargin => Some(cfg.vertical_margin as i32),
        ConfigField::RecipeScreenshotScale => Some(cfg.recipe_screenshot_scale as i32),
        ConfigField::SidebarSize(s) => {
            let sb = cfg.sidebar(s);
            match sub {
                0 => Some(sb.columns as i32),
                1 => Some(sb.rows as i32),
                _ => None,
            }
        }
        ConfigField::SidebarMargins(s) => cfg.sidebar(s).margins.get(sub).map(|v| *v as i32),
        ConfigField::SidebarSubpanels(s) => cfg.sidebar(s).subpanels.get(sub).map(|sp| sp.rows as i32),
        _ => None,
    }
}

/// Set an integer value directly for `(field, sub)` (clamped to valid range).
pub fn set_int_value(cfg: &mut EmiConfig, field: ConfigField, sub: usize, val: i32) {
    match field {
        ConfigField::EmiButtonsOffset => {
            if let Some(slot) = cfg.emi_buttons_offset.get_mut(sub) {
                *slot = val.clamp(-2048, 2048);
            }
        }
        ConfigField::MaxRecipeScreenHeight => cfg.maximum_recipe_screen_height = val.clamp(120, 1024) as u32,
        ConfigField::MinRecipeScreenWidth => cfg.minimum_recipe_screen_width = val.clamp(160, 640) as u32,
        ConfigField::VerticalMargin => cfg.vertical_margin = val.clamp(0, 128) as u32,
        ConfigField::RecipeScreenshotScale => cfg.recipe_screenshot_scale = val.clamp(0, 8) as u32,
        ConfigField::SidebarSize(s) => {
            let sb = cfg.sidebar_mut(s);
            if sub == 0 {
                sb.columns = val.clamp(1, 48) as u32;
            } else if sub == 1 {
                sb.rows = val.clamp(1, 200) as u32;
            }
        }
        ConfigField::SidebarMargins(s) => {
            if let Some(m) = cfg.sidebar_mut(s).margins.get_mut(sub) {
                *m = val.clamp(0, 64) as u32;
            }
        }
        ConfigField::SidebarSubpanels(s) => {
            if let Some(sp) = cfg.sidebar_mut(s).subpanels.get_mut(sub) {
                sp.rows = val.clamp(1, 24) as u32;
            }
        }
        _ => {}
    }
}

/// Action to apply to a `ConfigField`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigMutation {
    Primary { right_click: bool },
    StepInt { sub: usize, delta: i32 },
    SetInt { sub: usize, value: i32 },
    SetBind(KeyBind),
    ClearBind,
}

/// Apply a user click/stepper/bind action on `field` to `cfg`. Returns `true` if index reload is needed.
pub fn mutate_config_field(cfg: &mut EmiConfig, field: ConfigField, action: ConfigMutation) -> bool {
    let mut needs_reload = false;
    match action {
        ConfigMutation::Primary { .. } => match field {
            ConfigField::Enabled => cfg.enabled = !cfg.enabled,
            ConfigField::SearchTooltipByDefault => cfg.search_tooltip_by_default = !cfg.search_tooltip_by_default,
            ConfigField::SearchModNameByDefault => cfg.search_mod_name_by_default = !cfg.search_mod_name_by_default,
            ConfigField::SearchTagsByDefault => cfg.search_tags_by_default = !cfg.search_tags_by_default,
            ConfigField::ShowHoverOverlay => cfg.show_hover_overlay = !cfg.show_hover_overlay,
            ConfigField::AppendModId => cfg.append_mod_id = !cfg.append_mod_id,
            ConfigField::AppendItemModId => cfg.append_item_mod_id = !cfg.append_item_mod_id,
            ConfigField::MiscraftPrevention => cfg.miscraft_prevention = !cfg.miscraft_prevention,
            ConfigField::UseBatchedRenderer => cfg.use_batched_renderer = !cfg.use_batched_renderer,
            ConfigField::CenterSearchBar => cfg.center_search_bar = !cfg.center_search_bar,
            ConfigField::ShowCostPerBatch => cfg.show_cost_per_batch = !cfg.show_cost_per_batch,
            ConfigField::RecipeDefaultButton => cfg.recipe_default_button = !cfg.recipe_default_button,
            ConfigField::RecipeTreeButton => cfg.recipe_tree_button = !cfg.recipe_tree_button,
            ConfigField::RecipeFillButton => cfg.recipe_fill_button = !cfg.recipe_fill_button,
            ConfigField::RecipeScreenshotButton => cfg.recipe_screenshot_button = !cfg.recipe_screenshot_button,
            ConfigField::DevMode => cfg.dev_mode = !cfg.dev_mode,
            ConfigField::EditMode => cfg.edit_mode = !cfg.edit_mode,
            ConfigField::LogUntranslatedTags => cfg.log_untranslated_tags = !cfg.log_untranslated_tags,
            ConfigField::LogNonTagIngredients => cfg.log_non_tag_ingredients = !cfg.log_non_tag_ingredients,
            ConfigField::ShowRecipeIds => cfg.show_recipe_ids = !cfg.show_recipe_ids,
            ConfigField::ShowRecipeDecorators => cfg.show_recipe_decorators = !cfg.show_recipe_decorators,
            ConfigField::HighlightDefaulted => cfg.highlight_defaulted = !cfg.highlight_defaulted,
            ConfigField::HighlightExclusionAreas => cfg.highlight_exclusion_areas = !cfg.highlight_exclusion_areas,
            ConfigField::Preset(p) => {
                cfg.apply_preset(p);
                if p == ConfigPreset::Defaults {
                    needs_reload = true;
                }
            }
            _ => {}
        },
        ConfigMutation::StepInt { sub, delta } => {
            if let Some(cur) = get_int_value(cfg, field, sub) {
                set_int_value(cfg, field, sub, cur.saturating_add(delta));
            }
        }
        ConfigMutation::SetInt { sub, value } => {
            set_int_value(cfg, field, sub, value);
        }
        ConfigMutation::SetBind(bind) => set_bind_field(cfg, field, bind),
        ConfigMutation::ClearBind => set_bind_field(cfg, field, KeyBind::unbound()),
    }
    needs_reload
}

fn set_bind_field(cfg: &mut EmiConfig, field: ConfigField, bind: KeyBind) {
    match field {
        ConfigField::BindToggleVisibility => cfg.binds.toggle_visibility = bind,
        ConfigField::BindFocusSearch => cfg.binds.focus_search = bind,
        ConfigField::BindClearSearch => cfg.binds.clear_search = bind,
        ConfigField::BindDisplayAllRecipes => cfg.binds.display_all_recipes = bind,
        ConfigField::BindViewRecipes => cfg.binds.view_recipes = bind,
        ConfigField::BindViewUses => cfg.binds.view_uses = bind,
        ConfigField::BindFavorite => cfg.binds.favorite = bind,
        ConfigField::BindDefaultStack => cfg.binds.default_stack = bind,
        ConfigField::BindViewStackTree => cfg.binds.view_stack_tree = bind,
        ConfigField::BindViewTree => cfg.binds.view_tree = bind,
        ConfigField::BindBack => cfg.binds.back = bind,
        ConfigField::BindForward => cfg.binds.forward = bind,
        ConfigField::BindCraftOne => cfg.binds.craft_one = bind,
        ConfigField::BindCraftAll => cfg.binds.craft_all = bind,
        ConfigField::BindCraftOneToInventory => cfg.binds.craft_one_to_inventory = bind,
        ConfigField::BindCraftAllToInventory => cfg.binds.craft_all_to_inventory = bind,
        ConfigField::BindCraftOneToCursor => cfg.binds.craft_one_to_cursor = bind,
        ConfigField::BindShowCraft => cfg.binds.show_craft = bind,
        ConfigField::BindCheatOneToInventory => cfg.binds.cheat_one_to_inventory = bind,
        ConfigField::BindCheatStackToInventory => cfg.binds.cheat_stack_to_inventory = bind,
        ConfigField::BindCheatOneToCursor => cfg.binds.cheat_one_to_cursor = bind,
        ConfigField::BindCheatStackToCursor => cfg.binds.cheat_stack_to_cursor = bind,
        ConfigField::BindDeleteCursorStack => cfg.binds.delete_cursor_stack = bind,
        ConfigField::BindCopyId => cfg.binds.copy_id = bind,
        ConfigField::BindHideStack => cfg.binds.hide_stack = bind,
        ConfigField::BindHideStackById => cfg.binds.hide_stack_by_id = bind,
        _ => {}
    }
}

fn group_meta(title_key: &'static str) -> (&'static str, bool, bool) {
    // Returns `(group_id, is_subgroup, emit_header)`
    match title_key {
        "config.group.general" => ("general", false, true),
        "config.group.search" => ("general.search", true, true),
        "config.group.ui" => ("ui", false, true),
        "config.group.mod_id" => ("ui.mod_id", true, true),
        "config.group.ui.resume" => ("ui", false, false),
        "config.group.recipe_screen" => ("ui.recipe_screen", true, true),
        "config.group.recipe_buttons" => ("ui.recipe_buttons", true, true),
        "config.group.left_sidebar" => ("ui.left_sidebar", true, true),
        "config.group.right_sidebar" => ("ui.right_sidebar", true, true),
        "config.group.top_sidebar" => ("ui.top_sidebar", true, true),
        "config.group.bottom_sidebar" => ("ui.bottom_sidebar", true, true),
        "config.group.binds" => ("binds", false, true),
        "config.group.binds_crafts" => ("binds.crafts", true, true),
        "config.group.binds_cheats" => ("binds.cheats", true, true),
        "config.group.binds.resume" => ("binds", false, false),
        "config.group.dev" => ("dev", false, true),
        "config.group.presets" => ("presets", false, true),
        _ => ("general", false, true),
    }
}

fn parent_group_of(group_id: &'static str) -> Option<&'static str> {
    if group_id.starts_with("general.") {
        Some("general")
    } else if group_id.starts_with("ui.") {
        Some("ui")
    } else if group_id.starts_with("binds.") {
        Some("binds")
    } else {
        None
    }
}

fn row_height_for(control: &ConfigControlKind) -> f32 {
    match control {
        ConfigControlKind::Pages { pages, .. } => {
            let count = pages.len().max(1);
            count as f32 * 24.0 - 4.0
        }
        ConfigControlKind::Subpanels { subpanels, .. } => {
            let count = subpanels.len().max(1);
            count as f32 * 24.0 - 4.0
        }
        _ => 20.0,
    }
}

/// Compute the scroll offset needed to jump to `target_group_id` (`ConfigScreen.jump`).
pub fn jump_scroll_offset(cfg: &EmiConfig, state: &ConfigScreenState, target_group_id: &str) -> f32 {
    let specs = build_config_rows(cfg, ConfigTab::All, &state.search, state.listening_bind);
    let mut y = 0.0_f32;
    let mut cur_group: &'static str = "general";
    for spec in &specs {
        if spec.tab == ConfigTab::Presets {
            continue;
        }
        if let Some((tk, _)) = spec.group_title {
            let (gid, _, emit) = group_meta(tk);
            cur_group = gid;
            if emit && gid == target_group_id {
                return y.max(0.0);
            }
            let parent_hidden = parent_group_of(gid).is_some_and(|p| state.collapsed_groups.contains(p));
            if emit && !parent_hidden {
                y += 24.0;
            }
        }
        let hidden = state.collapsed_groups.contains(cur_group)
            || parent_group_of(cur_group).is_some_and(|p| state.collapsed_groups.contains(p));
        if !hidden {
            y += row_height_for(&spec.control) + 4.0;
        }
    }
    0.0
}

fn compute_scrollbar(
    screen_w: f32,
    list_top: f32,
    list_h: f32,
    content_h: f32,
    scroll: f32,
    max_scroll: f32,
) -> (Option<[f32; 4]>, Option<[f32; 4]>) {
    if max_scroll > 0.5 {
        // Exact `ListWidget.java:182-192, 239`: 6px scrollbar flush right at `width - 6`.
        let sx = (screen_w - 6.0).max(0.0);
        let track = [sx, list_top, 6.0, list_h];
        let thumb_h = ((list_h * list_h) / content_h).clamp(32.0, (list_h - 8.0).max(32.0)).floor();
        let thumb_y = (list_top + (scroll / max_scroll) * (list_h - thumb_h)).floor();
        (Some(track), Some([sx, thumb_y, 6.0, thumb_h]))
    } else {
        (None, None)
    }
}

/// Compute geometry for `ConfigScreen`, `ConfigEnumScreen`, or `ConfigPresetScreen`.
pub fn compute_config_screen_layout(
    cfg: &EmiConfig,
    state: &ConfigScreenState,
    screen_w: f32,
    screen_h: f32,
) -> ConfigScreenLayout {
    let panel = [0.0, 0.0, screen_w, screen_h];
    let title_pos = [(screen_w / 2.0).floor(), 16.0];
    let change_count = state.change_count(cfg);

    // ── ConfigEnumScreen overlay (`ConfigEnumScreen.java:36-68`) ─────────────
    if let Some(picker) = &state.enum_picker {
        let list_top = 40.0;
        let list_bottom = (screen_h - 40.0).max(list_top + 40.0);
        let list_h = list_bottom - list_top;
        let list_clip = [0.0, list_top, screen_w, list_h];
        let content_h = 4.0 + picker.choices.len() as f32 * 24.0 + 4.0;
        let max_scroll = (content_h - list_h).max(0.0);
        let scroll = picker.scroll.clamp(0.0, max_scroll);

        let bw = 200.0_f32.min((screen_w - 40.0).max(120.0));
        let bx = ((screen_w - bw) / 2.0).floor();
        let mut cy = list_top + 4.0 - scroll;
        let mut choices = Vec::with_capacity(picker.choices.len());
        for (idx, c) in picker.choices.iter().enumerate() {
            choices.push(EnumChoiceLayout {
                index: idx,
                rect: [bx, cy, bw, 20.0],
                label: c.label,
                tooltip: c.tooltip,
                selected: c.selected,
            });
            cy += 24.0;
        }
        let (scrollbar_track, scrollbar_thumb) =
            compute_scrollbar(screen_w, list_top, list_h, content_h, scroll, max_scroll);
        let done_btn = [bx, (screen_h - 30.0).floor(), bw, 20.0];

        return ConfigScreenLayout {
            panel,
            title_pos,
            presets_open: false,
            enum_picker: Some(EnumPickerLayout {
                list_clip,
                choices,
                scrollbar_track,
                scrollbar_thumb,
                max_scroll,
                done_btn,
            }),
            change_count,
            search_box: [0.0; 4],
            tabs: Vec::new(),
            jump_buttons: Vec::new(),
            list_clip,
            scrollbar_track: None,
            scrollbar_thumb: None,
            max_scroll: 0.0,
            groups: Vec::new(),
            rows: Vec::new(),
            presets_btn: None,
            global_btn: None,
            revert_btn: [0.0; 4],
            done_btn,
        };
    }

    let presets_open = state.presets_open || state.active_tab == ConfigTab::Presets;

    let list_top = 40.0;
    let list_bottom = (screen_h - if presets_open { 40.0 } else { 60.0 }).max(list_top + 40.0);
    let list_h = list_bottom - list_top;
    let list_clip = [0.0, list_top, screen_w, list_h];

    let row_w = (screen_w - 60.0).min(400.0).max(200.0).floor();
    let row_x = ((screen_w - row_w) / 2.0).floor();

    let fw = (((screen_w - 40.0).min(400.0).max(200.0)) / 4.0).floor() * 4.0;
    let fx = ((screen_w - fw) / 2.0).floor();

    let (search_box, presets_btn, global_btn) = if presets_open {
        ([0.0; 4], None, None)
    } else {
        (
            [fx + 3.0, (screen_h - 51.0).floor(), (fw / 2.0 - 4.0).max(60.0), 18.0],
            Some([fx + fw / 2.0 + 2.0, (screen_h - 52.0).floor(), (fw / 2.0 - 24.0).max(40.0), 20.0]),
            Some([fx + fw - 20.0, (screen_h - 52.0).floor(), 20.0, 20.0]),
        )
    };
    let revert_btn = [fx + 2.0, (screen_h - 30.0).floor(), (fw / 2.0 - 2.0).max(60.0), 20.0];
    let done_btn = [fx + fw / 2.0 + 2.0, (screen_h - 30.0).floor(), (fw / 2.0 - 2.0).max(60.0), 20.0];

    // Exact 11 left-edge vertical jump buttons from `config.png` (`ConfigScreen.java:279-314`).
    let mut jump_buttons = Vec::new();
    if !presets_open {
        let mut jumps: Vec<(&'static str, &'static str, &'static str, f32, f32, bool)> = vec![
            ("general", "config.group.general", "General", 0.0, 0.0, false),
            ("general.search", "config.group.search", "Search", 16.0, 0.0, true),
            ("ui", "config.group.ui", "UI", 0.0, 16.0, false),
            ("ui.left_sidebar", "config.group.left_sidebar", "Left Sidebar", 16.0, 16.0, true),
            ("ui.right_sidebar", "config.group.right_sidebar", "Right Sidebar", 32.0, 16.0, true),
            ("ui.top_sidebar", "config.group.top_sidebar", "Top Sidebar", 48.0, 16.0, true),
            ("ui.bottom_sidebar", "config.group.bottom_sidebar", "Bottom Sidebar", 64.0, 16.0, true),
            ("binds", "config.group.binds", "Binds", 0.0, 32.0, false),
            ("binds.crafts", "config.group.binds_crafts", "Crafts", 16.0, 32.0, true),
            ("binds.cheats", "config.group.binds_cheats", "Cheats", 32.0, 32.0, true),
            ("dev", "config.group.dev", "Dev", 0.0, 48.0, false),
        ];
        let space = list_h - 10.0;
        let prune_order: &[&[&str]] = &[
            &["binds.cheats"],
            &["general.search"],
            &["ui.top_sidebar", "ui.bottom_sidebar"],
            &["binds.crafts"],
            &["ui.left_sidebar", "ui.right_sidebar"],
        ];
        for batch in prune_order {
            if (jumps.len() as f32) * 16.0 > space {
                jumps.retain(|j| !batch.contains(&j.0));
            }
        }
        let mut jy = (list_top + (list_h - jumps.len() as f32 * 16.0) / 2.0).floor();
        for (id, tk, tf, u, v, is_sub) in jumps {
            jump_buttons.push(ConfigJumpLayout {
                id,
                title_key: tk,
                title_fallback: tf,
                rect: [2.0 + if is_sub { 8.0 } else { 0.0 }, jy, 16.0, 16.0],
                u,
                v,
                is_subgroup: is_sub,
            });
            jy += 16.0;
        }
    }

    let query = if presets_open { "" } else { state.search.as_str() };
    let filter_tab = if presets_open { ConfigTab::Presets } else { state.active_tab };
    let raw_specs = build_config_rows(cfg, filter_tab, query, state.listening_bind);
    let specs: Vec<ConfigRowSpec> = raw_specs
        .into_iter()
        .filter(|s| if presets_open { s.tab == ConfigTab::Presets } else { s.tab != ConfigTab::Presets })
        .collect();

    let mut visible_items: Vec<(
        Option<(&'static str, &'static str, &'static str, bool)>,
        Option<ConfigRowSpec>,
        bool,
    )> = Vec::with_capacity(specs.len() + 16);
    let mut cur_group: &'static str = "general";
    let mut cur_is_sub = false;
    for spec in specs {
        if let Some((tk, tf)) = spec.group_title {
            let (gid, is_sub, emit) = group_meta(tk);
            cur_group = gid;
            cur_is_sub = is_sub;
            let parent_collapsed = parent_group_of(gid).is_some_and(|p| state.collapsed_groups.contains(p));
            if emit && !parent_collapsed {
                visible_items.push((Some((gid, tk, tf, is_sub)), None, false));
            }
        }
        let collapsed = !presets_open
            && state.search.trim().is_empty()
            && (state.collapsed_groups.contains(cur_group)
                || parent_group_of(cur_group).is_some_and(|p| state.collapsed_groups.contains(p)));
        if !collapsed {
            visible_items.push((None, Some(spec), cur_is_sub));
        }
    }

    let mut content_h = 4.0_f32;
    for (hdr, spec_opt, _) in &visible_items {
        if hdr.is_some() {
            content_h += 24.0;
        } else if let Some(spec) = spec_opt {
            content_h += row_height_for(&spec.control) + 4.0;
        }
    }
    content_h += 40.0; // Exact `ListWidget.getMaxScroll()` +40 bottom breathing room.

    let max_scroll = (content_h - list_h).max(0.0);
    let raw_scroll = if presets_open { state.presets_scroll } else { state.scroll };
    let scroll = raw_scroll.clamp(0.0, max_scroll);

    let mut groups = Vec::new();
    let mut rows = Vec::new();
    let mut cy = list_top + 4.0 - scroll;

    for idx in 0..visible_items.len() {
        let (hdr, spec_opt, in_sub) = &visible_items[idx];
        if let Some((gid, tk, tf, is_sub)) = hdr {
            groups.push(ConfigGroupLayout {
                id: gid,
                rect: [row_x, cy, row_w, 20.0],
                title_key: tk,
                title_fallback: tf,
                is_subgroup: *is_sub,
                collapsed: state.collapsed_groups.contains(gid),
            });
            cy += 24.0;
            continue;
        }
        let Some(spec) = spec_opt else { continue };
        let row_h = row_height_for(&spec.control);
        let next_is_same_sub = visible_items.get(idx + 1).is_some_and(|(nh, _, nsub)| nh.is_none() && *nsub && *in_sub);
        let end_subgroup = *in_sub && !next_is_same_sub;

        let rx = if *in_sub && !presets_open { row_x + 10.0 } else { row_x };
        let rw = if *in_sub && !presets_open { row_w - 10.0 } else { row_w };
        let r = [rx, cy, rw, row_h];

        if presets_open {
            let bw = 200.0_f32.min(rw);
            let bx = rx + ((rw - bw) / 2.0).floor();
            rows.push(ConfigRowLayout {
                field: spec.field,
                rect: r,
                label_pos: [bx + 6.0, cy + 6.0],
                label_key: spec.label_key,
                label_fallback: spec.label_fallback,
                tooltip_key: spec.tooltip_key,
                tooltip_fallback: spec.tooltip_fallback,
                control: spec.control.clone(),
                primary_btn: [bx, cy, bw, 20.0],
                int_edits: Vec::new(),
                sub_buttons: Vec::new(),
                in_subgroup: false,
                end_subgroup: false,
                is_preset: true,
            });
            cy += row_h + 4.0;
            continue;
        }

        let right = rx + rw;
        let primary_btn;
        let mut int_edits = Vec::new();
        let mut sub_buttons = Vec::new();

        match &spec.control {
            ConfigControlKind::Toggle(_) | ConfigControlKind::Enum { .. } | ConfigControlKind::Action(_) => {
                let bw = 150.0_f32.min((rw * 0.48).max(96.0)).floor();
                primary_btn = [right - bw, cy, bw, 20.0];
            }
            ConfigControlKind::IntGroup(edits) => {
                // Exact `IntWidget.java` (150px) & `IntGroupWidget.java` (2x 99px @ +20, 4x 40px @ +19).
                let es = edits.len();
                let (ew, spacing) = if es == 1 {
                    (150.0_f32.min((rw * 0.48).max(96.0)).floor(), 0.0)
                } else if es > 2 {
                    (40.0, 19.0)
                } else {
                    (99.0, 20.0)
                };
                for (i, e) in edits.iter().enumerate() {
                    let from_right = (es - i) as f32;
                    let extra = if es > 2 && i < 2 { -1.0 } else { 0.0 };
                    let ex = (right - ew * from_right - spacing * (from_right - 1.0) + extra).floor();
                    int_edits.push(layout_int_edit(ex, cy, ew, e));
                }
                primary_btn = [int_edits.first().map_or(right - 150.0, |e| e.text_rect[0] - 1.0), cy, 0.0, 0.0];
            }
            ConfigControlKind::ScreenAlign { side, h_label, v_label } => {
                // Exact `ScreenAlignWidget.java:20-49`: two 106x20 buttons separated by 7px.
                let bw = 106.0_f32.min(((rw - 90.0) / 2.0).max(60.0)).floor();
                let vx = right - bw;
                let hx = vx - bw - 7.0;
                sub_buttons.push(SubButtonLayout {
                    rect: [hx, cy, bw, 20.0],
                    label: h_label.clone(),
                    enum_target: Some(EnumTarget::SidebarAlignH(*side)),
                    aqua: false,
                });
                sub_buttons.push(SubButtonLayout {
                    rect: [vx, cy, bw, 20.0],
                    label: v_label.clone(),
                    enum_target: Some(EnumTarget::SidebarAlignV(*side)),
                    aqua: false,
                });
                primary_btn = [hx, cy, 0.0, 0.0];
            }
            ConfigControlKind::Pages { side, pages } => {
                // Exact `SidebarPagesWidget.java:32-59`: 194x20 per page at `right - 218`, `+` at `right - 20`.
                let pw = 194.0_f32.min((rw - 110.0).max(90.0)).floor();
                let px = right - pw - 24.0;
                for (i, p) in pages.iter().enumerate() {
                    sub_buttons.push(SubButtonLayout {
                        rect: [px, cy + i as f32 * 24.0, pw, 20.0],
                        label: p.fallback_label().to_owned(),
                        enum_target: Some(EnumTarget::SidebarPageReplace(*side, i)),
                        aqua: false,
                    });
                }
                sub_buttons.push(SubButtonLayout {
                    rect: [right - 20.0, cy, 20.0, 20.0],
                    label: "+".into(),
                    enum_target: Some(EnumTarget::SidebarPageAdd(*side)),
                    aqua: false,
                });
                primary_btn = [px, cy, 0.0, 0.0];
            }
            ConfigControlKind::Subpanels { side, subpanels } => {
                // Exact `SidebarSubpanelsWidget.java:36-86`: 40px IntEdit at `right - 218`,
                // 150x20 type button at `right - 174`, 20x20 `+` at `right - 20`.
                for (i, sp) in subpanels.iter().enumerate() {
                    let sy = cy + i as f32 * 24.0;
                    int_edits.push(layout_int_edit(
                        right - 218.0,
                        sy,
                        40.0,
                        &IntEditSpec { sub: i, label: "Rows", value: sp.rows as i32, min: 1, max: 24 },
                    ));
                    sub_buttons.push(SubButtonLayout {
                        rect: [right - 174.0, sy, 150.0, 20.0],
                        label: sp.kind.fallback_label().to_owned(),
                        enum_target: Some(EnumTarget::SidebarSubpanelReplace(*side, i)),
                        aqua: false,
                    });
                }
                sub_buttons.push(SubButtonLayout {
                    rect: [right - 20.0, cy, 20.0, 20.0],
                    label: "+".into(),
                    enum_target: Some(EnumTarget::SidebarSubpanelAdd(*side)),
                    aqua: false,
                });
                primary_btn = [right - 218.0, cy, 0.0, 0.0];
            }
            ConfigControlKind::KeyBind { .. } => {
                // Exact `EmiBindWidget.java:47-68`: 200x20 bind button at `right - 224` + 20x20 aqua button at `right - 20`.
                let bw = 200.0_f32.min((rw - 110.0).max(110.0)).floor();
                primary_btn = [right - bw - 24.0, cy, bw, 20.0];
                sub_buttons.push(SubButtonLayout {
                    rect: [right - 20.0, cy, 20.0, 20.0],
                    label: "×".into(),
                    enum_target: None,
                    aqua: true,
                });
            }
        }

        rows.push(ConfigRowLayout {
            field: spec.field,
            rect: r,
            label_pos: [rx + 6.0, cy + 6.0],
            label_key: spec.label_key,
            label_fallback: spec.label_fallback,
            tooltip_key: spec.tooltip_key,
            tooltip_fallback: spec.tooltip_fallback,
            control: spec.control.clone(),
            primary_btn,
            int_edits,
            sub_buttons,
            in_subgroup: *in_sub,
            end_subgroup,
            is_preset: false,
        });
        cy += row_h + 4.0;
    }

    let (scrollbar_track, scrollbar_thumb) =
        compute_scrollbar(screen_w, list_top, list_h, content_h, scroll, max_scroll);

    ConfigScreenLayout {
        panel,
        title_pos,
        presets_open,
        enum_picker: None,
        change_count,
        search_box,
        tabs: Vec::new(),
        jump_buttons,
        list_clip,
        scrollbar_track,
        scrollbar_thumb,
        max_scroll,
        groups,
        rows,
        presets_btn,
        global_btn,
        revert_btn,
        done_btn,
    }
}

fn layout_int_edit(x: f32, y: f32, width: f32, spec: &IntEditSpec) -> IntEditLayout {
    let tw = (width - 14.0).max(16.0);
    let up_x = x + tw + 2.0;
    IntEditLayout {
        sub: spec.sub,
        label: spec.label,
        text_rect: [x + 1.0, y + 1.0, tw, 18.0],
        up_rect: [up_x, y, 12.0, 10.0],
        down_rect: [up_x, y + 10.0, 12.0, 10.0],
        value: spec.value,
        min: spec.min,
        max: spec.max,
    }
}

/// Hit-test `(mx, my)` against `ConfigScreenLayout`.
pub fn hit_test_config_screen(layout: &ConfigScreenLayout, mx: f32, my: f32) -> ConfigHit {
    if let Some(ep) = &layout.enum_picker {
        if rect_contains(ep.done_btn, mx, my) {
            return ConfigHit::EnumDone;
        }
        if ep.scrollbar_thumb.is_some_and(|r| rect_contains(r, mx, my)) {
            return ConfigHit::ScrollbarThumb;
        }
        if ep.scrollbar_track.is_some_and(|r| rect_contains(r, mx, my)) {
            return ConfigHit::ScrollbarTrack;
        }
        if rect_contains(ep.list_clip, mx, my) {
            for c in &ep.choices {
                if rect_contains(c.rect, mx, my) {
                    return ConfigHit::EnumChoice(c.index);
                }
            }
        }
        return ConfigHit::Outside;
    }

    if !layout.presets_open && rect_contains(layout.search_box, mx, my) {
        return ConfigHit::SearchBox;
    }
    if layout.presets_btn.is_some_and(|r| rect_contains(r, mx, my)) {
        return ConfigHit::Presets;
    }
    if layout.global_btn.is_some_and(|r| rect_contains(r, mx, my)) {
        return ConfigHit::GlobalToggle;
    }
    if rect_contains(layout.revert_btn, mx, my) {
        return ConfigHit::Revert;
    }
    if rect_contains(layout.done_btn, mx, my) {
        return ConfigHit::Done;
    }
    for jb in &layout.jump_buttons {
        if rect_contains(jb.rect, mx, my) {
            return ConfigHit::Jump(jb.id);
        }
    }
    if layout.scrollbar_thumb.is_some_and(|r| rect_contains(r, mx, my)) {
        return ConfigHit::ScrollbarThumb;
    }
    if layout.scrollbar_track.is_some_and(|r| rect_contains(r, mx, my)) {
        return ConfigHit::ScrollbarTrack;
    }
    if rect_contains(layout.list_clip, mx, my) {
        for g in &layout.groups {
            if rect_contains(g.rect, mx, my) && !layout.presets_open {
                return ConfigHit::GroupToggle(g.id);
            }
        }
        for row in &layout.rows {
            if !rect_contains(row.rect, mx, my) {
                continue;
            }
            for edit in &row.int_edits {
                if rect_contains(edit.up_rect, mx, my) {
                    return ConfigHit::IntUp(row.field, edit.sub);
                }
                if rect_contains(edit.down_rect, mx, my) {
                    return ConfigHit::IntDown(row.field, edit.sub);
                }
                if rect_contains(edit.text_rect, mx, my) {
                    return ConfigHit::IntText(row.field, edit.sub);
                }
            }
            for sb in &row.sub_buttons {
                if rect_contains(sb.rect, mx, my) {
                    if let Some(target) = sb.enum_target {
                        return ConfigHit::OpenEnum(target);
                    }
                    if matches!(row.control, ConfigControlKind::KeyBind { .. }) {
                        return ConfigHit::BindClear(row.field);
                    }
                }
            }
            if row.primary_btn[2] > 0.0 && rect_contains(row.primary_btn, mx, my) {
                if let ConfigControlKind::Enum { target, .. } = row.control {
                    return ConfigHit::OpenEnum(target);
                }
                return ConfigHit::Primary(row.field);
            }
            return ConfigHit::Row(row.field);
        }
    }
    ConfigHit::Outside
}
