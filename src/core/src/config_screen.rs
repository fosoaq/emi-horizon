//! Pure layout, state, filtering, and interaction model for EMI's in-game Config Screen
//! (ported from `ConfigScreen.java` & `ConfigEntryWidget.java`, https://github.com/emilyploszaj/emi, MIT).

use crate::config::{ConfigPreset, EmiConfig, KeyBind, SidebarSide, SidebarSubpanel, SidebarType};
use crate::layout::rect_contains;

/// Config sections selectable via the top jump tabs.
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
    ShowHoverOverlay,
    AppendModId,
    AppendItemModId,
    MiscraftPrevention,
    FluidUnit,
    CenterSearchBar,
    SearchSidebarFocus,
    EmptySearchSidebarFocus,
    ConfigButtonVisibility,
    RecipeTreeButtonVisibility,
    MaxRecipeScreenHeight,
    MinRecipeScreenWidth,
    VerticalMargin,
    WorkstationLocation,
    ShowCostPerBatch,
    RecipeDefaultButton,
    RecipeTreeButton,
    RecipeFillButton,

    // Sidebars
    SidebarPages(SidebarSide),
    SidebarSubpanels(SidebarSide),
    SidebarColumns(SidebarSide),
    SidebarRows(SidebarSide),
    SidebarMargin(SidebarSide),
    SidebarAlignH(SidebarSide),
    SidebarAlignV(SidebarSide),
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
    BindViewTree,
    BindViewStackTree,
    BindBack,
    BindForward,
    BindCopyId,
    BindHideStack,
    BindHideStackById,

    // Dev
    DevMode,
    EditMode,
    ShowRecipeIds,
    HighlightDefaulted,
    HighlightExclusionAreas,

    // Presets
    Preset(ConfigPreset),
}

/// Visual widget kind for a config row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigControlKind {
    Toggle(bool),
    Cycle(String),
    IntStepper { value: u32, min: u32, max: u32, step: u32 },
    Pages(Vec<SidebarType>),
    Subpanels(Vec<SidebarSubpanel>),
    KeyBind { label: String, listening: bool },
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

/// Persistent UI state of the open EMI Config Screen.
#[derive(Clone, Debug)]
pub struct ConfigScreenState {
    pub active_tab: ConfigTab,
    pub search: String,
    pub search_focused: bool,
    pub scroll: f32,
    pub listening_bind: Option<ConfigField>,
    pub backup: EmiConfig,
}

impl ConfigScreenState {
    pub fn open(current: &EmiConfig) -> Self {
        Self {
            active_tab: ConfigTab::All,
            search: String::new(),
            search_focused: false,
            scroll: 0.0,
            listening_bind: None,
            backup: current.clone(),
        }
    }

    pub fn is_listening(&self) -> bool {
        self.listening_bind.is_some()
    }
}

/// Laid-out group header inside the scrollable list.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigGroupLayout {
    pub rect: [f32; 4],
    pub title_key: &'static str,
    pub title_fallback: &'static str,
}

/// Laid-out interactive config row inside the scrollable list.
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
    pub minus_btn: Option<[f32; 4]>,
    pub plus_btn: Option<[f32; 4]>,
    pub reset_btn: Option<[f32; 4]>,
}

/// Complete computed geometry for one frame of the EMI Config Screen.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigScreenLayout {
    pub panel: [f32; 4],
    pub search_box: [f32; 4],
    pub tabs: Vec<(ConfigTab, [f32; 4])>,
    pub list_clip: [f32; 4],
    pub scrollbar_track: Option<[f32; 4]>,
    pub scrollbar_thumb: Option<[f32; 4]>,
    pub max_scroll: f32,
    pub groups: Vec<ConfigGroupLayout>,
    pub rows: Vec<ConfigRowLayout>,
    pub revert_btn: [f32; 4],
    pub defaults_btn: [f32; 4],
    pub done_btn: [f32; 4],
}

/// Result of hit-testing a cursor coordinate against `ConfigScreenLayout`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigHit {
    SearchBox,
    Tab(ConfigTab),
    Primary(ConfigField),
    Minus(ConfigField),
    Plus(ConfigField),
    Reset(ConfigField),
    Row(ConfigField),
    Revert,
    Defaults,
    Done,
    Outside,
}

/// Build the ordered list of config rows matching the active tab and search query.
pub fn build_config_rows(
    cfg: &EmiConfig,
    tab: ConfigTab,
    search: &str,
    listening: Option<ConfigField>,
) -> Vec<ConfigRowSpec> {
    let def = EmiConfig::default();
    let mut rows = Vec::with_capacity(64);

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

    // General
    push(
        ConfigTab::General,
        Some(("config.group.general", "General")),
        ConfigField::Enabled,
        "config.general.enabled",
        "EMI enabled",
        "config.general.enabled.tooltip",
        "Whether EMI sidebars and overlays are visible (toggle anytime with Ctrl+O).",
        ConfigControlKind::Toggle(cfg.enabled),
        cfg.enabled != def.enabled,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::CheatMode,
        "config.general.cheat_mode",
        "Cheat mode",
        "config.general.cheat_mode.tooltip",
        "Whether clicking items in the list gives them (Off, Creative only, or Always).",
        ConfigControlKind::Cycle(cfg.cheat_mode.as_str().to_owned()),
        cfg.cheat_mode != def.cheat_mode,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::HelpLevel,
        "config.general.help_level",
        "Help level",
        "config.general.help_level.tooltip",
        "How much control hint text EMI adds to tooltips.",
        ConfigControlKind::Cycle(cfg.help_level.as_str().to_owned()),
        cfg.help_level != def.help_level,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::IndexSource,
        "config.general.index_source",
        "Index source",
        "config.general.index_source.tooltip",
        "Where EMI gathers stacks for the item list: Creative catalog, Registry, or both.",
        ConfigControlKind::Cycle(cfg.index_source.as_str().to_owned()),
        cfg.index_source != def.index_source,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::ItemOrder,
        "config.general.item_order",
        "Item list order",
        "config.general.item_order.tooltip",
        "Sort order for the item index: Creative tabs, ID, Name, or Registry.",
        ConfigControlKind::Cycle(cfg.item_order.as_str().to_owned()),
        cfg.item_order != def.item_order,
    );
    push(
        ConfigTab::General,
        Some(("config.group.search", "Search")),
        ConfigField::SearchSidebar,
        "config.general.search_sidebar",
        "Search sidebar",
        "config.general.search_sidebar.tooltip",
        "Which sidebar the search bar filters and attaches to when not centered.",
        ConfigControlKind::Cycle(cfg.search_sidebar.as_str().to_owned()),
        cfg.search_sidebar != def.search_sidebar,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::SearchTooltipByDefault,
        "config.general.search_tooltip",
        "Search tooltips by default",
        "config.general.search_tooltip.tooltip",
        "Include item tooltips, enchantments, and potion effects in plain search terms.",
        ConfigControlKind::Toggle(cfg.search_tooltip_by_default),
        cfg.search_tooltip_by_default != def.search_tooltip_by_default,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::SearchModNameByDefault,
        "config.general.search_mod_name",
        "Search mod names by default",
        "config.general.search_mod_name.tooltip",
        "Include mod namespaces and names in plain search terms without @.",
        ConfigControlKind::Toggle(cfg.search_mod_name_by_default),
        cfg.search_mod_name_by_default != def.search_mod_name_by_default,
    );
    push(
        ConfigTab::General,
        None,
        ConfigField::SearchTagsByDefault,
        "config.general.search_tags",
        "Search tags by default",
        "config.general.search_tags.tooltip",
        "Include item tags in plain search terms without #.",
        ConfigControlKind::Toggle(cfg.search_tags_by_default),
        cfg.search_tags_by_default != def.search_tags_by_default,
    );

    // UI
    push(
        ConfigTab::Ui,
        Some(("config.group.ui", "Interface")),
        ConfigField::CenterSearchBar,
        "config.ui.center_search_bar",
        "Center search bar",
        "config.ui.center_search_bar.tooltip",
        "Place the EMI search bar at the bottom center of the screen instead of under a sidebar.",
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
        "Sidebar page to switch to automatically when typing a search query.",
        ConfigControlKind::Cycle(cfg.search_sidebar_focus.fallback_label().to_owned()),
        cfg.search_sidebar_focus != def.search_sidebar_focus,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::EmptySearchSidebarFocus,
        "config.ui.empty_search_sidebar_focus",
        "Empty search sidebar focus",
        "config.ui.empty_search_sidebar_focus.tooltip",
        "Sidebar page to switch to automatically when the search query is cleared.",
        ConfigControlKind::Cycle(cfg.empty_search_sidebar_focus.fallback_label().to_owned()),
        cfg.empty_search_sidebar_focus != def.empty_search_sidebar_focus,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::ConfigButtonVisibility,
        "config.ui.config_button",
        "Config button visibility",
        "config.ui.config_button.tooltip",
        "Visibility of the bottom-left EMI settings button.",
        ConfigControlKind::Cycle(cfg.emi_config_button_visibility.as_str().to_owned()),
        cfg.emi_config_button_visibility != def.emi_config_button_visibility,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::RecipeTreeButtonVisibility,
        "config.ui.tree_button",
        "Recipe tree button visibility",
        "config.ui.tree_button.tooltip",
        "Visibility of the bottom-left Recipe Tree shortcut button.",
        ConfigControlKind::Cycle(cfg.recipe_tree_button_visibility.as_str().to_owned()),
        cfg.recipe_tree_button_visibility != def.recipe_tree_button_visibility,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::ShowHoverOverlay,
        "config.ui.hover_overlay",
        "Show hover overlay",
        "config.ui.hover_overlay.tooltip",
        "Highlight hovered item slots in EMI sidebars and recipe views.",
        ConfigControlKind::Toggle(cfg.show_hover_overlay),
        cfg.show_hover_overlay != def.show_hover_overlay,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::AppendModId,
        "config.ui.append_mod_id",
        "Mod name in EMI tooltips",
        "config.ui.append_mod_id.tooltip",
        "Show the source mod name at the bottom of EMI tooltips.",
        ConfigControlKind::Toggle(cfg.append_mod_id),
        cfg.append_mod_id != def.append_mod_id,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::AppendItemModId,
        "config.ui.append_item_mod_id",
        "Mod name in item tooltips",
        "config.ui.append_item_mod_id.tooltip",
        "Show the source mod name on vanilla inventory and container item tooltips.",
        ConfigControlKind::Toggle(cfg.append_item_mod_id),
        cfg.append_item_mod_id != def.append_item_mod_id,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::MiscraftPrevention,
        "config.ui.miscraft_prevention",
        "Miscraft prevention",
        "config.ui.miscraft_prevention.tooltip",
        "Keep craftable items stable under the cursor while quick-crafting.",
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
        "Display fluid quantities in Millibuckets (mB), Liters (L), or Droplets.",
        ConfigControlKind::Cycle(cfg.fluid_unit.as_str().to_owned()),
        cfg.fluid_unit != def.fluid_unit,
    );
    push(
        ConfigTab::Ui,
        Some(("config.group.recipe_screen", "Recipe Screen")),
        ConfigField::MaxRecipeScreenHeight,
        "config.ui.max_recipe_height",
        "Max recipe screen height",
        "config.ui.max_recipe_height.tooltip",
        "Maximum height of the centered EMI Recipe Screen in GUI pixels.",
        ConfigControlKind::IntStepper { value: cfg.maximum_recipe_screen_height, min: 120, max: 512, step: 8 },
        cfg.maximum_recipe_screen_height != def.maximum_recipe_screen_height,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::MinRecipeScreenWidth,
        "config.ui.min_recipe_width",
        "Min recipe screen width",
        "config.ui.min_recipe_width.tooltip",
        "Minimum width of the centered EMI Recipe Screen in GUI pixels.",
        ConfigControlKind::IntStepper { value: cfg.minimum_recipe_screen_width, min: 160, max: 400, step: 8 },
        cfg.minimum_recipe_screen_width != def.minimum_recipe_screen_width,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::VerticalMargin,
        "config.ui.vertical_margin",
        "Vertical margin",
        "config.ui.vertical_margin.tooltip",
        "Minimum top and bottom screen margin around the Recipe Screen.",
        ConfigControlKind::IntStepper { value: cfg.vertical_margin, min: 0, max: 64, step: 2 },
        cfg.vertical_margin != def.vertical_margin,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::WorkstationLocation,
        "config.ui.workstation_location",
        "Workstation location",
        "config.ui.workstation_location.tooltip",
        "Where to place workstation icons on the Recipe Screen (Bottom, Left, Right, None).",
        ConfigControlKind::Cycle(cfg.workstation_location.as_str().to_owned()),
        cfg.workstation_location != def.workstation_location,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::ShowCostPerBatch,
        "config.ui.show_cost_per_batch",
        "Show cost per batch",
        "config.ui.show_cost_per_batch.tooltip",
        "Display raw material cost per craft when hovering a recipe output.",
        ConfigControlKind::Toggle(cfg.show_cost_per_batch),
        cfg.show_cost_per_batch != def.show_cost_per_batch,
    );
    push(
        ConfigTab::Ui,
        None,
        ConfigField::RecipeDefaultButton,
        "config.ui.recipe_default_button",
        "Default recipe button",
        "config.ui.recipe_default_button.tooltip",
        "Show the button to set a recipe as the default for Recipe Tree resolution.",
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
        "Show the T button on recipes to open the interactive Recipe Tree.",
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
        "Show the + button on recipes to move ingredients into the open station.",
        ConfigControlKind::Toggle(cfg.recipe_fill_button),
        cfg.recipe_fill_button != def.recipe_fill_button,
    );

    // Sidebars (Left, Right, Top, Bottom)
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
            "Click to cycle or add/remove pages shown in this sidebar (Right-click removes last).",
            ConfigControlKind::Pages(sb.pages.clone()),
            sb.pages != dsb.pages,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarSubpanels(side),
            "config.sidebar.subpanels",
            "Subpanels",
            "config.sidebar.subpanels.tooltip",
            "Stacked subpanels below the main page (Click adds, Right-click removes).",
            ConfigControlKind::Subpanels(sb.subpanels.clone()),
            sb.subpanels != dsb.subpanels,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarColumns(side),
            "config.sidebar.columns",
            "Max columns",
            "config.sidebar.columns.tooltip",
            "Maximum number of item columns in this sidebar.",
            ConfigControlKind::IntStepper { value: sb.columns, min: 1, max: 24, step: 1 },
            sb.columns != dsb.columns,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarRows(side),
            "config.sidebar.rows",
            "Max rows",
            "config.sidebar.rows.tooltip",
            "Maximum number of item rows in this sidebar.",
            ConfigControlKind::IntStepper { value: sb.rows, min: 1, max: 200, step: 1 },
            sb.rows != dsb.rows,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarMargin(side),
            "config.sidebar.margin",
            "Margin",
            "config.sidebar.margin.tooltip",
            "Padding in pixels maintained between this sidebar and screen edges or obstructions.",
            ConfigControlKind::IntStepper { value: sb.margins[0], min: 0, max: 32, step: 1 },
            sb.margins != dsb.margins,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarAlignH(side),
            "config.sidebar.align_h",
            "Horizontal align",
            "config.sidebar.align_h.tooltip",
            "Horizontal alignment inside available sidebar space.",
            ConfigControlKind::Cycle(sb.align_h.as_str().to_owned()),
            sb.align_h != dsb.align_h,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarAlignV(side),
            "config.sidebar.align_v",
            "Vertical align",
            "config.sidebar.align_v.tooltip",
            "Vertical alignment inside available sidebar space.",
            ConfigControlKind::Cycle(sb.align_v.as_str().to_owned()),
            sb.align_v != dsb.align_v,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarHeader(side),
            "config.sidebar.header",
            "Header",
            "config.sidebar.header.tooltip",
            "Show or hide the sidebar page buttons and counter.",
            ConfigControlKind::Cycle(sb.header.as_str().to_owned()),
            sb.header != dsb.header,
        );
        push(
            ConfigTab::Sidebars,
            None,
            ConfigField::SidebarTheme(side),
            "config.sidebar.theme",
            "Theme",
            "config.sidebar.theme.tooltip",
            "Visual theme: Transparent, Vanilla frame, or Modern grid.",
            ConfigControlKind::Cycle(sb.theme.as_str().to_owned()),
            sb.theme != dsb.theme,
        );
    }

    // Binds
    let bind_rows: &[(ConfigField, &'static str, &'static str, &KeyBind, &KeyBind)] = &[
        (
            ConfigField::BindToggleVisibility,
            "config.bind.toggle_visibility",
            "Toggle EMI visibility",
            &cfg.binds.toggle_visibility,
            &def.binds.toggle_visibility,
        ),
        (
            ConfigField::BindFocusSearch,
            "config.bind.focus_search",
            "Focus search bar",
            &cfg.binds.focus_search,
            &def.binds.focus_search,
        ),
        (
            ConfigField::BindClearSearch,
            "config.bind.clear_search",
            "Clear search",
            &cfg.binds.clear_search,
            &def.binds.clear_search,
        ),
        (
            ConfigField::BindDisplayAllRecipes,
            "config.bind.display_all_recipes",
            "Display all recipes",
            &cfg.binds.display_all_recipes,
            &def.binds.display_all_recipes,
        ),
        (
            ConfigField::BindViewRecipes,
            "config.bind.view_recipes",
            "View recipes",
            &cfg.binds.view_recipes,
            &def.binds.view_recipes,
        ),
        (ConfigField::BindViewUses, "config.bind.view_uses", "View uses", &cfg.binds.view_uses, &def.binds.view_uses),
        (
            ConfigField::BindFavorite,
            "config.bind.favorite",
            "Toggle favorite",
            &cfg.binds.favorite,
            &def.binds.favorite,
        ),
        (
            ConfigField::BindDefaultStack,
            "config.bind.default_stack",
            "Set default recipe",
            &cfg.binds.default_stack,
            &def.binds.default_stack,
        ),
        (
            ConfigField::BindViewTree,
            "config.bind.view_tree",
            "Open Recipe Tree",
            &cfg.binds.view_tree,
            &def.binds.view_tree,
        ),
        (
            ConfigField::BindViewStackTree,
            "config.bind.view_stack_tree",
            "View item Recipe Tree",
            &cfg.binds.view_stack_tree,
            &def.binds.view_stack_tree,
        ),
        (ConfigField::BindBack, "config.bind.back", "History back", &cfg.binds.back, &def.binds.back),
        (ConfigField::BindForward, "config.bind.forward", "History forward", &cfg.binds.forward, &def.binds.forward),
        (ConfigField::BindCopyId, "config.bind.copy_id", "Copy recipe/item ID", &cfg.binds.copy_id, &def.binds.copy_id),
        (
            ConfigField::BindHideStack,
            "config.bind.hide_stack",
            "Hide stack (Edit mode)",
            &cfg.binds.hide_stack,
            &def.binds.hide_stack,
        ),
        (
            ConfigField::BindHideStackById,
            "config.bind.hide_stack_by_id",
            "Hide item ID (Edit mode)",
            &cfg.binds.hide_stack_by_id,
            &def.binds.hide_stack_by_id,
        ),
    ];
    for (idx, &(field, key, label, cur, dval)) in bind_rows.iter().enumerate() {
        let is_listening = listening == Some(field);
        push(
            ConfigTab::Binds,
            if idx == 0 { Some(("config.group.binds", "Keybinds")) } else { None },
            field,
            key,
            label,
            "config.bind.tooltip",
            "Click to record a new keybind (with Ctrl/Shift/Alt). Press Escape to unbind.",
            ConfigControlKind::KeyBind {
                label: if is_listening { "> ... <".into() } else { cur.display_label() },
                listening: is_listening,
            },
            cur != dval,
        );
    }

    // Dev
    push(
        ConfigTab::Dev,
        Some(("config.group.dev", "Developer")),
        ConfigField::DevMode,
        "config.dev.dev_mode",
        "Developer mode",
        "config.dev.dev_mode.tooltip",
        "Enable developer diagnostic information in tooltips.",
        ConfigControlKind::Toggle(cfg.dev_mode),
        cfg.dev_mode != def.dev_mode,
    );
    push(
        ConfigTab::Dev,
        None,
        ConfigField::EditMode,
        "config.dev.edit_mode",
        "Index edit mode",
        "config.dev.edit_mode.tooltip",
        "Show hidden items tinted red and allow hiding/unhiding items in the index.",
        ConfigControlKind::Toggle(cfg.edit_mode),
        cfg.edit_mode != def.edit_mode,
    );
    push(
        ConfigTab::Dev,
        None,
        ConfigField::ShowRecipeIds,
        "config.dev.show_recipe_ids",
        "Show recipe IDs",
        "config.dev.show_recipe_ids.tooltip",
        "Display the recipe identifier in recipe output tooltips.",
        ConfigControlKind::Toggle(cfg.show_recipe_ids),
        cfg.show_recipe_ids != def.show_recipe_ids,
    );
    push(
        ConfigTab::Dev,
        None,
        ConfigField::HighlightDefaulted,
        "config.dev.highlight_defaulted",
        "Highlight defaulted items",
        "config.dev.highlight_defaulted.tooltip",
        "Tint items in the index green when they have a default recipe assigned.",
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
        "Draw debug outlines over screen exclusion areas.",
        ConfigControlKind::Toggle(cfg.highlight_exclusion_areas),
        cfg.highlight_exclusion_areas != def.highlight_exclusion_areas,
    );

    // Presets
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

/// Apply a user click/stepper/reset action on `field` to `cfg`. Returns `true` if index reload is needed.
pub fn mutate_config_field(cfg: &mut EmiConfig, field: ConfigField, action: ConfigMutation) -> bool {
    let def = EmiConfig::default();
    let mut needs_reload = false;
    match action {
        ConfigMutation::Reset => match field {
            ConfigField::Enabled => cfg.enabled = def.enabled,
            ConfigField::CheatMode => cfg.cheat_mode = def.cheat_mode,
            ConfigField::HelpLevel => cfg.help_level = def.help_level,
            ConfigField::IndexSource => {
                cfg.index_source = def.index_source;
                needs_reload = true;
            }
            ConfigField::ItemOrder => {
                cfg.item_order = def.item_order;
                needs_reload = true;
            }
            ConfigField::SearchSidebar => cfg.search_sidebar = def.search_sidebar,
            ConfigField::SearchTooltipByDefault => cfg.search_tooltip_by_default = def.search_tooltip_by_default,
            ConfigField::SearchModNameByDefault => cfg.search_mod_name_by_default = def.search_mod_name_by_default,
            ConfigField::SearchTagsByDefault => cfg.search_tags_by_default = def.search_tags_by_default,
            ConfigField::ShowHoverOverlay => cfg.show_hover_overlay = def.show_hover_overlay,
            ConfigField::AppendModId => cfg.append_mod_id = def.append_mod_id,
            ConfigField::AppendItemModId => cfg.append_item_mod_id = def.append_item_mod_id,
            ConfigField::MiscraftPrevention => cfg.miscraft_prevention = def.miscraft_prevention,
            ConfigField::FluidUnit => cfg.fluid_unit = def.fluid_unit,
            ConfigField::CenterSearchBar => cfg.center_search_bar = def.center_search_bar,
            ConfigField::SearchSidebarFocus => cfg.search_sidebar_focus = def.search_sidebar_focus,
            ConfigField::EmptySearchSidebarFocus => cfg.empty_search_sidebar_focus = def.empty_search_sidebar_focus,
            ConfigField::ConfigButtonVisibility => cfg.emi_config_button_visibility = def.emi_config_button_visibility,
            ConfigField::RecipeTreeButtonVisibility => {
                cfg.recipe_tree_button_visibility = def.recipe_tree_button_visibility
            }
            ConfigField::MaxRecipeScreenHeight => cfg.maximum_recipe_screen_height = def.maximum_recipe_screen_height,
            ConfigField::MinRecipeScreenWidth => cfg.minimum_recipe_screen_width = def.minimum_recipe_screen_width,
            ConfigField::VerticalMargin => cfg.vertical_margin = def.vertical_margin,
            ConfigField::WorkstationLocation => cfg.workstation_location = def.workstation_location,
            ConfigField::ShowCostPerBatch => cfg.show_cost_per_batch = def.show_cost_per_batch,
            ConfigField::RecipeDefaultButton => cfg.recipe_default_button = def.recipe_default_button,
            ConfigField::RecipeTreeButton => cfg.recipe_tree_button = def.recipe_tree_button,
            ConfigField::RecipeFillButton => cfg.recipe_fill_button = def.recipe_fill_button,
            ConfigField::SidebarPages(s) => cfg.sidebar_mut(s).pages = def.sidebar(s).pages.clone(),
            ConfigField::SidebarSubpanels(s) => cfg.sidebar_mut(s).subpanels = def.sidebar(s).subpanels.clone(),
            ConfigField::SidebarColumns(s) => cfg.sidebar_mut(s).columns = def.sidebar(s).columns,
            ConfigField::SidebarRows(s) => cfg.sidebar_mut(s).rows = def.sidebar(s).rows,
            ConfigField::SidebarMargin(s) => cfg.sidebar_mut(s).margins = def.sidebar(s).margins,
            ConfigField::SidebarAlignH(s) => cfg.sidebar_mut(s).align_h = def.sidebar(s).align_h,
            ConfigField::SidebarAlignV(s) => cfg.sidebar_mut(s).align_v = def.sidebar(s).align_v,
            ConfigField::SidebarHeader(s) => cfg.sidebar_mut(s).header = def.sidebar(s).header,
            ConfigField::SidebarTheme(s) => cfg.sidebar_mut(s).theme = def.sidebar(s).theme,
            ConfigField::BindToggleVisibility => cfg.binds.toggle_visibility = def.binds.toggle_visibility,
            ConfigField::BindFocusSearch => cfg.binds.focus_search = def.binds.focus_search,
            ConfigField::BindClearSearch => cfg.binds.clear_search = def.binds.clear_search,
            ConfigField::BindDisplayAllRecipes => cfg.binds.display_all_recipes = def.binds.display_all_recipes,
            ConfigField::BindViewRecipes => cfg.binds.view_recipes = def.binds.view_recipes,
            ConfigField::BindViewUses => cfg.binds.view_uses = def.binds.view_uses,
            ConfigField::BindFavorite => cfg.binds.favorite = def.binds.favorite,
            ConfigField::BindDefaultStack => cfg.binds.default_stack = def.binds.default_stack,
            ConfigField::BindViewTree => cfg.binds.view_tree = def.binds.view_tree,
            ConfigField::BindViewStackTree => cfg.binds.view_stack_tree = def.binds.view_stack_tree,
            ConfigField::BindBack => cfg.binds.back = def.binds.back,
            ConfigField::BindForward => cfg.binds.forward = def.binds.forward,
            ConfigField::BindCopyId => cfg.binds.copy_id = def.binds.copy_id,
            ConfigField::BindHideStack => cfg.binds.hide_stack = def.binds.hide_stack,
            ConfigField::BindHideStackById => cfg.binds.hide_stack_by_id = def.binds.hide_stack_by_id,
            ConfigField::DevMode => cfg.dev_mode = def.dev_mode,
            ConfigField::EditMode => cfg.edit_mode = def.edit_mode,
            ConfigField::ShowRecipeIds => cfg.show_recipe_ids = def.show_recipe_ids,
            ConfigField::HighlightDefaulted => cfg.highlight_defaulted = def.highlight_defaulted,
            ConfigField::HighlightExclusionAreas => cfg.highlight_exclusion_areas = def.highlight_exclusion_areas,
            ConfigField::Preset(_) => {}
        },
        ConfigMutation::Primary { right_click } => match field {
            ConfigField::Enabled => cfg.enabled = !cfg.enabled,
            ConfigField::CheatMode => cfg.cheat_mode = cfg.cheat_mode.next(),
            ConfigField::HelpLevel => cfg.help_level = cfg.help_level.next(),
            ConfigField::IndexSource => {
                cfg.index_source = cfg.index_source.next();
                needs_reload = true;
            }
            ConfigField::ItemOrder => {
                cfg.item_order = cfg.item_order.next();
                needs_reload = true;
            }
            ConfigField::SearchSidebar => cfg.search_sidebar = cfg.search_sidebar.next_all(),
            ConfigField::SearchTooltipByDefault => cfg.search_tooltip_by_default = !cfg.search_tooltip_by_default,
            ConfigField::SearchModNameByDefault => cfg.search_mod_name_by_default = !cfg.search_mod_name_by_default,
            ConfigField::SearchTagsByDefault => cfg.search_tags_by_default = !cfg.search_tags_by_default,
            ConfigField::ShowHoverOverlay => cfg.show_hover_overlay = !cfg.show_hover_overlay,
            ConfigField::AppendModId => cfg.append_mod_id = !cfg.append_mod_id,
            ConfigField::AppendItemModId => cfg.append_item_mod_id = !cfg.append_item_mod_id,
            ConfigField::MiscraftPrevention => cfg.miscraft_prevention = !cfg.miscraft_prevention,
            ConfigField::FluidUnit => cfg.fluid_unit = cfg.fluid_unit.next(),
            ConfigField::CenterSearchBar => cfg.center_search_bar = !cfg.center_search_bar,
            ConfigField::SearchSidebarFocus => cfg.search_sidebar_focus = cfg.search_sidebar_focus.next_focus(),
            ConfigField::EmptySearchSidebarFocus => {
                cfg.empty_search_sidebar_focus = cfg.empty_search_sidebar_focus.next_focus()
            }
            ConfigField::ConfigButtonVisibility => {
                cfg.emi_config_button_visibility = cfg.emi_config_button_visibility.next()
            }
            ConfigField::RecipeTreeButtonVisibility => {
                cfg.recipe_tree_button_visibility = cfg.recipe_tree_button_visibility.next()
            }
            ConfigField::WorkstationLocation => cfg.workstation_location = cfg.workstation_location.next_workstation(),
            ConfigField::ShowCostPerBatch => cfg.show_cost_per_batch = !cfg.show_cost_per_batch,
            ConfigField::RecipeDefaultButton => cfg.recipe_default_button = !cfg.recipe_default_button,
            ConfigField::RecipeTreeButton => cfg.recipe_tree_button = !cfg.recipe_tree_button,
            ConfigField::RecipeFillButton => cfg.recipe_fill_button = !cfg.recipe_fill_button,
            ConfigField::SidebarPages(side) => {
                let pages = &mut cfg.sidebar_mut(side).pages;
                if right_click {
                    pages.pop();
                } else {
                    let next = SidebarType::ALL_PAGES
                        .iter()
                        .copied()
                        .find(|t| !pages.contains(t))
                        .unwrap_or(SidebarType::Index);
                    if !pages.contains(&next) {
                        pages.push(next);
                    }
                }
            }
            ConfigField::SidebarSubpanels(side) => {
                let subs = &mut cfg.sidebar_mut(side).subpanels;
                if right_click {
                    subs.pop();
                } else if subs.len() < 3 {
                    let next = [
                        SidebarType::Craftables,
                        SidebarType::Favorites,
                        SidebarType::LookupHistory,
                        SidebarType::CraftHistory,
                    ]
                    .into_iter()
                    .find(|t| !subs.iter().any(|s| s.kind == *t))
                    .unwrap_or(SidebarType::Favorites);
                    subs.push(SidebarSubpanel { kind: next, rows: 3 });
                }
            }
            ConfigField::SidebarAlignH(s) => cfg.sidebar_mut(s).align_h = cfg.sidebar(s).align_h.next(),
            ConfigField::SidebarAlignV(s) => cfg.sidebar_mut(s).align_v = cfg.sidebar(s).align_v.next(),
            ConfigField::SidebarHeader(s) => cfg.sidebar_mut(s).header = cfg.sidebar(s).header.next(),
            ConfigField::SidebarTheme(s) => cfg.sidebar_mut(s).theme = cfg.sidebar(s).theme.next(),
            ConfigField::DevMode => cfg.dev_mode = !cfg.dev_mode,
            ConfigField::EditMode => cfg.edit_mode = !cfg.edit_mode,
            ConfigField::ShowRecipeIds => cfg.show_recipe_ids = !cfg.show_recipe_ids,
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
        ConfigMutation::StepInt(delta) => match field {
            ConfigField::MaxRecipeScreenHeight => {
                cfg.maximum_recipe_screen_height =
                    (cfg.maximum_recipe_screen_height as i32 + delta).clamp(120, 512) as u32;
            }
            ConfigField::MinRecipeScreenWidth => {
                cfg.minimum_recipe_screen_width =
                    (cfg.minimum_recipe_screen_width as i32 + delta).clamp(160, 400) as u32;
            }
            ConfigField::VerticalMargin => {
                cfg.vertical_margin = (cfg.vertical_margin as i32 + delta).clamp(0, 64) as u32;
            }
            ConfigField::SidebarColumns(s) => {
                let sb = cfg.sidebar_mut(s);
                sb.columns = (sb.columns as i32 + delta).clamp(1, 24) as u32;
            }
            ConfigField::SidebarRows(s) => {
                let sb = cfg.sidebar_mut(s);
                sb.rows = (sb.rows as i32 + delta).clamp(1, 200) as u32;
            }
            ConfigField::SidebarMargin(s) => {
                let sb = cfg.sidebar_mut(s);
                let next = (sb.margins[0] as i32 + delta).clamp(0, 32) as u32;
                sb.margins = [next; 4];
            }
            _ => {}
        },
        ConfigMutation::SetBind(bind) => match field {
            ConfigField::BindToggleVisibility => cfg.binds.toggle_visibility = bind,
            ConfigField::BindFocusSearch => cfg.binds.focus_search = bind,
            ConfigField::BindClearSearch => cfg.binds.clear_search = bind,
            ConfigField::BindDisplayAllRecipes => cfg.binds.display_all_recipes = bind,
            ConfigField::BindViewRecipes => cfg.binds.view_recipes = bind,
            ConfigField::BindViewUses => cfg.binds.view_uses = bind,
            ConfigField::BindFavorite => cfg.binds.favorite = bind,
            ConfigField::BindDefaultStack => cfg.binds.default_stack = bind,
            ConfigField::BindViewTree => cfg.binds.view_tree = bind,
            ConfigField::BindViewStackTree => cfg.binds.view_stack_tree = bind,
            ConfigField::BindBack => cfg.binds.back = bind,
            ConfigField::BindForward => cfg.binds.forward = bind,
            ConfigField::BindCopyId => cfg.binds.copy_id = bind,
            ConfigField::BindHideStack => cfg.binds.hide_stack = bind,
            ConfigField::BindHideStackById => cfg.binds.hide_stack_by_id = bind,
            _ => {}
        },
    }
    needs_reload
}

/// Action to apply to a `ConfigField`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigMutation {
    Primary { right_click: bool },
    StepInt(i32),
    Reset,
    SetBind(KeyBind),
}

/// Compute geometry for the EMI Config Screen (`ConfigScreen.java`).
pub fn compute_config_screen_layout(
    cfg: &EmiConfig,
    state: &ConfigScreenState,
    screen_w: f32,
    screen_h: f32,
) -> ConfigScreenLayout {
    let pw = (screen_w - 32.0).clamp(280.0, 460.0).floor();
    let ph = (screen_h - 24.0).clamp(180.0, 340.0).floor();
    let px = ((screen_w - pw) / 2.0).floor().max(8.0);
    let py = ((screen_h - ph) / 2.0).floor().max(8.0);
    let panel = [px, py, pw, ph];

    // Search box across the top inside the panel.
    let search_box = [px + 10.0, py + 22.0, pw - 20.0, 16.0];

    // Category jump tabs below search box.
    let tab_y = py + 42.0;
    let tab_count = ConfigTab::ALL.len() as f32;
    let tab_gap = 3.0;
    let tab_w = ((pw - 20.0 - tab_gap * (tab_count - 1.0)) / tab_count).floor().max(28.0);
    let mut tabs = Vec::with_capacity(ConfigTab::ALL.len());
    for (i, &t) in ConfigTab::ALL.iter().enumerate() {
        let tx = px + 10.0 + i as f32 * (tab_w + tab_gap);
        tabs.push((t, [tx, tab_y, tab_w, 14.0]));
    }

    // Scrollable list area.
    let list_y = tab_y + 18.0;
    let footer_h = 26.0;
    let list_h = (ph - (list_y - py) - footer_h - 6.0).max(40.0);
    let list_w = pw - 26.0;
    let list_clip = [px + 10.0, list_y, list_w, list_h];

    let specs = build_config_rows(cfg, state.active_tab, &state.search, state.listening_bind);

    let group_h = 16.0;
    let row_h = 22.0;
    let mut content_h = 2.0_f32;
    for spec in &specs {
        if spec.group_title.is_some() {
            content_h += group_h;
        }
        content_h += row_h;
    }
    content_h += 4.0;

    let max_scroll = (content_h - list_h).max(0.0);
    let scroll = state.scroll.clamp(0.0, max_scroll);

    let mut groups = Vec::new();
    let mut rows = Vec::new();
    let mut cy = list_y + 2.0 - scroll;

    for spec in specs {
        if let Some((title_key, title_fallback)) = spec.group_title {
            groups.push(ConfigGroupLayout { rect: [list_clip[0], cy, list_w, group_h], title_key, title_fallback });
            cy += group_h;
        }
        let r = [list_clip[0], cy, list_w, row_h - 2.0];
        let reset_w = 16.0;
        let reset_btn =
            if spec.modified { Some([r[0] + r[2] - reset_w - 2.0, r[1] + 2.0, reset_w, 16.0]) } else { None };
        let ctrl_right = r[0] + r[2] - reset_w - 6.0;
        let (primary_btn, minus_btn, plus_btn) = match &spec.control {
            ConfigControlKind::IntStepper { .. } => {
                let plus = [ctrl_right - 16.0, r[1] + 2.0, 16.0, 16.0];
                let val_box = [ctrl_right - 56.0, r[1] + 2.0, 38.0, 16.0];
                let minus = [ctrl_right - 74.0, r[1] + 2.0, 16.0, 16.0];
                (val_box, Some(minus), Some(plus))
            }
            ConfigControlKind::Pages(_) | ConfigControlKind::Subpanels(_) => {
                ([ctrl_right - 134.0, r[1] + 2.0, 134.0, 16.0], None, None)
            }
            _ => ([ctrl_right - 96.0, r[1] + 2.0, 96.0, 16.0], None, None),
        };
        rows.push(ConfigRowLayout {
            field: spec.field,
            rect: r,
            label_pos: [r[0] + 4.0, r[1] + 6.0],
            label_key: spec.label_key,
            label_fallback: spec.label_fallback,
            tooltip_key: spec.tooltip_key,
            tooltip_fallback: spec.tooltip_fallback,
            control: spec.control,
            primary_btn,
            minus_btn,
            plus_btn,
            reset_btn,
        });
        cy += row_h;
    }

    let (scrollbar_track, scrollbar_thumb) = if max_scroll > 0.5 {
        let track = [list_clip[0] + list_w + 3.0, list_y, 5.0, list_h];
        let thumb_h = ((list_h / content_h) * list_h).clamp(18.0, list_h);
        let thumb_y = list_y + (scroll / max_scroll) * (list_h - thumb_h);
        (Some(track), Some([track[0], thumb_y, track[2], thumb_h]))
    } else {
        (None, None)
    };

    // Footer buttons: Revert | Reset Defaults | Done.
    let fy = py + ph - 22.0;
    let btn_w = ((pw - 32.0) / 3.0).floor().clamp(64.0, 110.0);
    let revert_btn = [px + 10.0, fy, btn_w, 16.0];
    let defaults_btn = [px + ((pw - btn_w) / 2.0).floor(), fy, btn_w, 16.0];
    let done_btn = [px + pw - 10.0 - btn_w, fy, btn_w, 16.0];

    ConfigScreenLayout {
        panel,
        search_box,
        tabs,
        list_clip,
        scrollbar_track,
        scrollbar_thumb,
        max_scroll,
        groups,
        rows,
        revert_btn,
        defaults_btn,
        done_btn,
    }
}

/// Hit-test `(mx, my)` against `ConfigScreenLayout`.
pub fn hit_test_config_screen(layout: &ConfigScreenLayout, mx: f32, my: f32) -> ConfigHit {
    if !rect_contains(layout.panel, mx, my) {
        return ConfigHit::Outside;
    }
    if rect_contains(layout.search_box, mx, my) {
        return ConfigHit::SearchBox;
    }
    for &(tab, r) in &layout.tabs {
        if rect_contains(r, mx, my) {
            return ConfigHit::Tab(tab);
        }
    }
    if rect_contains(layout.revert_btn, mx, my) {
        return ConfigHit::Revert;
    }
    if rect_contains(layout.defaults_btn, mx, my) {
        return ConfigHit::Defaults;
    }
    if rect_contains(layout.done_btn, mx, my) {
        return ConfigHit::Done;
    }
    if rect_contains(layout.list_clip, mx, my) {
        for row in &layout.rows {
            if !rect_contains(row.rect, mx, my) {
                continue;
            }
            if row.reset_btn.is_some_and(|r| rect_contains(r, mx, my)) {
                return ConfigHit::Reset(row.field);
            }
            if row.minus_btn.is_some_and(|r| rect_contains(r, mx, my)) {
                return ConfigHit::Minus(row.field);
            }
            if row.plus_btn.is_some_and(|r| rect_contains(r, mx, my)) {
                return ConfigHit::Plus(row.field);
            }
            if rect_contains(row.primary_btn, mx, my) {
                return ConfigHit::Primary(row.field);
            }
            return ConfigHit::Row(row.field);
        }
    }
    ConfigHit::Outside
}
