//! Centered EMI Recipe Screen & BoM layout engine + hit testing.
//!
//! Ported directly from `RecipeScreen.java` and `RecipeTab.java`
//! (https://github.com/emilyploszaj/emi, MIT).

use crate::bom::{BomReport, DefaultRecipes, TreeNode, TreeResolutions};
use crate::config::{EmiConfig, SidebarSide};
use crate::model::{CategoryTab, FluidEntry, ItemEntry, RecipeEntry, RecipeKind, StackKey};
use crate::transfer::StationMenu;

/// Recipe Screen layout options derived from `EmiConfig`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecipeScreenOpts {
    pub min_width: f32,
    pub max_height: f32,
    pub vertical_margin: f32,
    pub workstation_location: SidebarSide,
    pub show_default_button: bool,
    pub show_tree_button: bool,
    pub show_fill_button: bool,
    pub bom_crafting_mode: bool,
    pub bom_pan: [f32; 2],
    pub bom_zoom: i32,
    pub left_panel_right: Option<f32>,
}

impl Default for RecipeScreenOpts {
    fn default() -> Self {
        Self {
            min_width: MIN_WIDTH,
            max_height: MAX_HEIGHT,
            vertical_margin: 20.0,
            workstation_location: SidebarSide::Bottom,
            show_default_button: true,
            show_tree_button: true,
            show_fill_button: true,
            bom_crafting_mode: false,
            bom_pan: [0.0, 0.0],
            bom_zoom: 0,
            left_panel_right: None,
        }
    }
}

impl RecipeScreenOpts {
    pub fn from_config(cfg: &EmiConfig, bom_crafting_mode: bool, bom_pan: [f32; 2], bom_zoom: i32) -> Self {
        Self {
            min_width: cfg.minimum_recipe_screen_width as f32,
            max_height: cfg.maximum_recipe_screen_height as f32,
            vertical_margin: cfg.vertical_margin as f32,
            workstation_location: cfg.workstation_location,
            show_default_button: cfg.recipe_default_button,
            show_tree_button: cfg.recipe_tree_button,
            show_fill_button: cfg.recipe_fill_button,
            bom_crafting_mode,
            bom_pan,
            bom_zoom,
            left_panel_right: None,
        }
    }

    pub fn with_left_panel_right(mut self, left_panel_right: Option<f32>) -> Self {
        self.left_panel_right = left_panel_right;
        self
    }
}

pub const MIN_WIDTH: f32 = 176.0;
pub const MAX_HEIGHT: f32 = 256.0;
pub const TAB_W: f32 = 24.0;
pub const TAB_H: f32 = 24.0;
pub const TAB_SELECTED_LIFT: f32 = 2.0;
pub const TAB_PAGE_SIZE: usize = 6; // (176 - 32) / 24
pub const RECIPE_PADDING: f32 = 10.0;
pub const SLOT_SIZE: f32 = 18.0;
pub const LARGE_SLOT_SIZE: f32 = 26.0;
pub const ACTION_BTN_SIZE: f32 = 12.0;

pub fn rect_contains(rect: [f32; 4], mx: f32, my: f32) -> bool {
    mx >= rect[0] && my >= rect[1] && mx < rect[0] + rect[2] && my < rect[1] + rect[3]
}

pub fn wrap_index(value: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    value.rem_euclid(len as isize) as usize
}

/// Which node in the parent Recipe Tree is being resolved when the Recipe Screen is opened in
/// EMI's Recipe Picker mode (`RecipeScreen.resolve`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolveTarget {
    /// Current item identity key of the node being resolved.
    pub key: StackKey,
    /// Canonical default key of the parent's ingredient slot (for tag substitutions).
    pub slot_key: StackKey,
    /// Whether this target is the root node of the tree (choosing a new root recipe).
    pub is_root: bool,
}

/// Active view inside the centered EMI screen.
#[derive(Clone, Debug, PartialEq)]
pub enum RecipeScreenState {
    /// Standard EMI Recipe Screen (category tabs, paged recipes, workstations).
    /// When `resolve_target` is `Some`, each recipe displays a `✓` Select button to assign that
    /// recipe inside the parent Recipe Tree (matching `RecipeScreen.resolve`).
    Recipes { tabs: Vec<CategoryTab>, tab: usize, tab_page: usize, page: usize, resolve_target: Option<ResolveTarget> },
    /// EMI Recipe Tree / Bill of Materials view for a specific recipe.
    Bom { recipe: RecipeEntry, batches: u32, resolutions: TreeResolutions },
}

impl RecipeScreenState {
    pub fn recipes(tabs: Vec<CategoryTab>) -> Option<Self> {
        if tabs.is_empty() {
            return None;
        }
        Some(Self::Recipes { tabs, tab: 0, tab_page: 0, page: 0, resolve_target: None })
    }

    /// Open the Recipe Screen in EMI's Recipe Tree resolution-picker mode (`RecipeScreen.resolve`).
    pub fn resolve(tabs: Vec<CategoryTab>, target: ResolveTarget) -> Option<Self> {
        if tabs.is_empty() {
            return None;
        }
        Some(Self::Recipes { tabs, tab: 0, tab_page: 0, page: 0, resolve_target: Some(target) })
    }

    pub fn bom(recipe: RecipeEntry) -> Self {
        Self::Bom { recipe, batches: 1, resolutions: TreeResolutions::default() }
    }

    /// Switch tab with wrapping (matching `RecipeScreen.setPage`), snapping `tab_page` when tab moves.
    pub fn set_tab(&mut self, next_tab: isize) {
        if let Self::Recipes { tabs, tab, tab_page, page, .. } = self {
            if tabs.is_empty() {
                return;
            }
            *tab = wrap_index(next_tab, tabs.len());
            *tab_page = *tab / TAB_PAGE_SIZE;
            *page = 0;
        }
    }

    /// Switch tab page with wrapping.
    pub fn step_tab_page(&mut self, delta: isize) {
        if let Self::Recipes { tabs, tab_page, .. } = self {
            let pages = tabs.len().div_ceil(TAB_PAGE_SIZE).max(1);
            *tab_page = wrap_index(*tab_page as isize + delta, pages);
        }
    }

    /// Switch recipe page with wrapping (needs `page_count` for the current viewport height).
    pub fn step_page(&mut self, delta: isize, page_count: usize) {
        if let Self::Recipes { page, .. } = self {
            let count = page_count.max(1);
            *page = wrap_index(*page as isize + delta, count);
        }
    }

    /// Adjust BoM batch multiplier (`1..=64`).
    pub fn step_bom_batches(&mut self, delta: i32) {
        if let Self::Bom { batches, .. } = self {
            let next = (*batches as i32 + delta).clamp(1, 64) as u32;
            *batches = next;
        }
    }

    /// Set BoM batch multiplier directly (e.g. snapping to `ideal_batch`).
    pub fn set_bom_batches(&mut self, value: u32) {
        if let Self::Bom { batches, .. } = self {
            *batches = value.clamp(1, 64);
        }
    }

    pub fn active_tab(&self) -> Option<&CategoryTab> {
        match self {
            Self::Recipes { tabs, tab, .. } => tabs.get(*tab),
            Self::Bom { .. } => None,
        }
    }
}

/// One visual tab along the top edge of the Recipe Screen.
#[derive(Clone, Debug, PartialEq)]
pub struct TabLayout {
    pub index: usize,
    pub rect: [f32; 4],
    pub icon_pos: [f32; 2],
    pub icon_id: String,
    pub selected: bool,
    pub title_key: String,
    pub title_fallback: String,
}

/// One slot inside a laid-out recipe.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotLayout {
    pub rect: [f32; 4],
    pub item_pos: [f32; 2],
    pub is_output: bool,
    pub is_large: bool,
    /// Index into `recipe.input_slots()` if `!is_output` and non-empty.
    pub input_index: Option<usize>,
    pub stacks: Vec<ItemEntry>,
    /// Present when this slot renders a fluid tank instead of an item stack.
    pub fluid: Option<FluidEntry>,
    /// Optional drop/output chance in `0.0..=1.0` shown in tooltips.
    pub chance: Option<f32>,
}

impl SlotLayout {
    fn item_slot(
        rect: [f32; 4],
        item_pos: [f32; 2],
        is_output: bool,
        is_large: bool,
        input_index: Option<usize>,
        stacks: Vec<ItemEntry>,
    ) -> Self {
        Self { rect, item_pos, is_output, is_large, input_index, stacks, fluid: None, chance: None }
    }

    fn fluid_slot(rect: [f32; 4], is_output: bool, fluid: FluidEntry) -> Self {
        Self {
            rect,
            item_pos: [rect[0] + 1.0, rect[1] + 1.0],
            is_output,
            is_large: false,
            input_index: None,
            stacks: Vec::new(),
            fluid: Some(fluid),
            chance: None,
        }
    }
}

/// Arrow/flame/shapeless decorative widget inside a recipe block.
#[derive(Clone, Debug, PartialEq)]
pub enum DecorationLayout {
    Arrow { rect: [f32; 4], tooltip: Option<String> },
    Flame { rect: [f32; 4], infini_burn: bool },
    Shapeless { rect: [f32; 4] },
    BrewingArrow { rect: [f32; 4] },
    Text { pos: [f32; 2], text: String, color: u32 },
}

/// One recipe row laid out on the current page.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeBlockLayout {
    pub recipe_index: usize,
    pub recipe_id: String,
    pub rect: [f32; 4],
    pub slots: Vec<SlotLayout>,
    pub decorations: Vec<DecorationLayout>,
    pub fill_button: Option<[f32; 4]>,
    pub tree_button: Option<[f32; 4]>,
    pub default_button: Option<[f32; 4]>,
    pub is_default: bool,
    /// Present in Recipe Tree resolution-picker mode (`✓` to choose this recipe for the tree node).
    pub resolve_button: Option<[f32; 4]>,
}

/// One workstation slot in the bottom workstation strip.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkstationLayout {
    pub rect: [f32; 4],
    pub item_pos: [f32; 2],
    pub item_id: String,
}

/// One interactive node rendered in the Recipe Tree graph.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeNodeLayout {
    pub rect: [f32; 4],
    pub item_pos: [f32; 2],
    pub item: ItemEntry,
    pub key: StackKey,
    pub slot_key: StackKey,
    pub needed: u32,
    pub recipe_id: Option<String>,
    pub recipe_icon: Option<String>,
    pub custom_resolved: bool,
    pub alternative_count: usize,
    pub slot_alternatives: Vec<ItemEntry>,
    pub collapsed: bool,
    pub satisfied: bool,
    pub is_root: bool,
}

/// Laid-out interactive BoM / Recipe Tree screen contents.
#[derive(Clone, Debug, PartialEq)]
pub struct BomLayout {
    pub back_button: [f32; 4],
    pub reset_button: Option<[f32; 4]>,
    pub crafting_mode_button: [f32; 4],
    pub crafting_mode: bool,
    pub tree_clip: [f32; 4],
    pub batch_minus: [f32; 4],
    pub batch_plus: [f32; 4],
    pub batch_label_rect: [f32; 4],
    pub batch_label_pos: [f32; 2],
    pub batch_text: String,
    pub ideal_batch: u32,
    pub root_slot: [f32; 4],
    pub root_item: ItemEntry,
    /// Interactive node-by-node tree graph (`MaterialNode` layout).
    pub tree_nodes: Vec<TreeNodeLayout>,
    /// Orthogonal connector line rectangles `[x, y, w, h]` linking parent and child tree nodes.
    pub tree_edges: Vec<[f32; 4]>,
    /// Horizontal divider line separating the tree graph from the totals footer.
    pub divider_y: f32,
    pub raw_header_pos: [f32; 2],
    pub raw_slots: Vec<([f32; 4], ItemEntry)>,
    pub missing_header_pos: [f32; 2],
    pub missing_slots: Vec<([f32; 4], ItemEntry)>,
    pub missing_complete_pos: Option<[f32; 2]>,
    pub leftover_header_pos: Option<[f32; 2]>,
    pub leftover_slots: Vec<([f32; 4], ItemEntry)>,
}

/// Complete computed geometry for one frame of the centered EMI window.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenLayout {
    /// Main nine-slice panel body `[x, y, bg_width, bg_height]`.
    pub panel: [f32; 4],
    /// Outer bounding box including top tabs (for click hit-testing).
    pub outer: [f32; 4],
    /// Top category tabs (empty in BoM mode).
    pub tabs: Vec<TabLayout>,
    pub tab_prev: Option<[f32; 4]>,
    pub tab_next: Option<[f32; 4]>,
    /// Category title bar and prev/next category arrows.
    pub category_bar: [f32; 4],
    pub category_prev: Option<[f32; 4]>,
    pub category_next: Option<[f32; 4]>,
    pub category_title_key: String,
    pub category_title_fallback: String,
    /// True when the Recipe Screen is picking a resolution for a Recipe Tree node.
    pub resolving: bool,
    /// Optional button in resolution-picker mode to mark the node as a Raw/Base leaf.
    pub resolve_raw_button: Option<[f32; 4]>,
    /// Page bar and prev/next page arrows.
    pub page_bar: Option<[f32; 4]>,
    pub page_prev: Option<[f32; 4]>,
    pub page_next: Option<[f32; 4]>,
    pub page_index: usize,
    pub page_count: usize,
    /// Workstation strip along the bottom edge (matching EMI's default `BOTTOM` location).
    pub workstation_strip: Option<[f32; 4]>,
    pub workstations: Vec<WorkstationLayout>,
    /// Recipe blocks visible on the current page.
    pub recipes: Vec<RecipeBlockLayout>,
    /// BoM / Recipe Tree layout when in `Bom` mode.
    pub bom: Option<BomLayout>,
}

/// Bake recipe indices into pages that fit vertically in `recipe_space` (exact port of `RecipeTab.bakePages`).
pub fn bake_pages(recipes: &[RecipeEntry], recipe_space: f32) -> Vec<Vec<usize>> {
    let mut pages: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut used = 0.0_f32;

    for (i, recipe) in recipes.iter().enumerate() {
        let rh = recipe.display_height();
        if !current.is_empty() && used + rh > recipe_space {
            pages.push(std::mem::take(&mut current));
            used = 0.0;
        }
        used += rh + RECIPE_PADDING;
        current.push(i);
    }
    if !current.is_empty() {
        pages.push(current);
    }
    pages
}

/// Compute the centered near-top window rectangle `[x, y, bg_width, bg_height]`.
///
/// Mirrors EMI's `RecipeScreen.init` / `setRecipePageWidth`:
/// - `bg_height = min(MAX_HEIGHT, screen_h - 52)`
/// - `bg_width = max(MIN_WIDTH, content_width)` rounded up to an even integer
/// - Horizontally centered on screen (never overlapping `right_panel_left` if provided)
/// - Vertically centered near the top so top tabs (`y - 24`) always sit cleanly inside the viewport
pub fn compute_window_rect(
    screen_w: f32,
    screen_h: f32,
    content_width: f32,
    right_panel_left: Option<f32>,
) -> [f32; 4] {
    compute_window_rect_with_opts(screen_w, screen_h, content_width, right_panel_left, RecipeScreenOpts::default())
}

pub fn compute_window_rect_with_opts(
    screen_w: f32,
    screen_h: f32,
    content_width: f32,
    right_panel_left: Option<f32>,
    opts: RecipeScreenOpts,
) -> [f32; 4] {
    let min_w = opts.min_width.max(160.0);
    let max_h = opts.max_height.max(120.0);
    let v_margin = opts.vertical_margin.clamp(0.0, 64.0);
    let mut bg_w = min_w.max(content_width).ceil();
    if (bg_w as i32) & 1 == 1 {
        bg_w += 1.0;
    }

    let min_x = opts.left_panel_right.map_or(4.0, |lp| (lp + 4.0).max(4.0));
    let max_x = right_panel_left.map_or(screen_w - 4.0, |rp| (rp - 4.0).min(screen_w - 4.0));
    let avail_between = (max_x - min_x).floor();
    if avail_between >= 140.0 {
        bg_w = bg_w.min(avail_between);
        if (bg_w as i32) & 1 == 1 && bg_w > 140.0 {
            bg_w -= 1.0;
        }
    } else {
        let max_avail_w = right_panel_left.map_or(screen_w - 8.0, |rp| (rp - 8.0).max(min_w));
        bg_w = bg_w.min(max_avail_w.max(min_w));
    }

    let bg_h = max_h.min((screen_h - (v_margin * 2.0 + 12.0)).max(120.0)).floor();

    let mut x = ((screen_w - bg_w) / 2.0).floor();
    if x + bg_w > max_x {
        x = (max_x - bg_w).floor();
    }
    if avail_between >= 140.0 && x < min_x {
        x = min_x.ceil();
    }
    x = x.max(4.0);

    let min_y = (v_margin + 8.0).max(28.0);
    let centered_y = ((screen_h - bg_h) / 2.0).floor() + 1.0;
    let top_cap = (screen_h * 0.16).floor().max(min_y);
    let y = centered_y.min(top_cap).max(min_y);

    [x, y, bg_w, bg_h]
}

/// Compute the full frame layout for `state` (with no open non-crafting station context).
pub fn compute_layout(
    state: &RecipeScreenState,
    screen_w: f32,
    screen_h: f32,
    right_panel_left: Option<f32>,
    bom_report: Option<&BomReport>,
) -> ScreenLayout {
    compute_layout_with_station(state, screen_w, screen_h, right_panel_left, bom_report, None)
}

/// Compute the full frame layout for `state`, enabling `+` fill buttons on non-crafting recipes
/// that match `open_station` (Furnace, Blast Furnace, Smoker, Stonecutter, Smithing, Brewing).
pub fn compute_layout_with_station(
    state: &RecipeScreenState,
    screen_w: f32,
    screen_h: f32,
    right_panel_left: Option<f32>,
    bom_report: Option<&BomReport>,
    open_station: Option<StationMenu>,
) -> ScreenLayout {
    compute_layout_full(
        state,
        screen_w,
        screen_h,
        right_panel_left,
        bom_report,
        open_station,
        &DefaultRecipes::default(),
        RecipeScreenOpts::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn compute_layout_full(
    state: &RecipeScreenState,
    screen_w: f32,
    screen_h: f32,
    right_panel_left: Option<f32>,
    bom_report: Option<&BomReport>,
    open_station: Option<StationMenu>,
    defaults: &DefaultRecipes,
    opts: RecipeScreenOpts,
) -> ScreenLayout {
    match state {
        RecipeScreenState::Recipes { tabs, tab, tab_page, page, resolve_target } => compute_recipes_layout(
            tabs,
            *tab,
            *tab_page,
            *page,
            resolve_target.as_ref(),
            screen_w,
            screen_h,
            right_panel_left,
            open_station,
            defaults,
            opts,
        ),
        RecipeScreenState::Bom { recipe, batches, resolutions } => {
            compute_bom_layout(recipe, *batches, resolutions, bom_report, screen_w, screen_h, right_panel_left, opts)
        }
    }
}

fn recipe_can_fill(recipe: &RecipeEntry, open_station: Option<StationMenu>) -> bool {
    recipe.transferable
        || open_station
            .is_some_and(|station| !station.is_crafting_grid() && station.supports_category(&recipe.category))
}

#[allow(clippy::too_many_arguments)]
fn compute_recipes_layout(
    tabs: &[CategoryTab],
    active_tab: usize,
    tab_page: usize,
    active_page: usize,
    resolve_target: Option<&ResolveTarget>,
    screen_w: f32,
    screen_h: f32,
    right_panel_left: Option<f32>,
    open_station: Option<StationMenu>,
    defaults: &DefaultRecipes,
    opts: RecipeScreenOpts,
) -> ScreenLayout {
    let tab_idx = active_tab.min(tabs.len().saturating_sub(1));
    let current_tab = &tabs[tab_idx];
    let resolving = resolve_target.is_some();

    let max_recipe_w = current_tab
        .recipes
        .iter()
        .map(|r| {
            let has_btn = if resolving {
                r.supports_tree
            } else {
                (opts.show_fill_button && recipe_can_fill(r, open_station))
                    || (opts.show_tree_button && r.supports_tree)
                    || (opts.show_default_button && r.supports_tree)
            };
            let extra = if has_btn { 18.0 } else { 0.0 };
            r.display_width() + extra
        })
        .fold(0.0_f32, f32::max);

    let panel = compute_window_rect_with_opts(screen_w, screen_h, max_recipe_w + 16.0, right_panel_left, opts);
    let [x, y, bg_w, bg_h] = panel;

    let min_w = opts.min_width.max(160.0).min(bg_w);
    let button_off = ((bg_w - min_w) / 2.0).floor().max(0.0);
    let tab_extra = (((min_w - 32.0) as i32 % (TAB_W as i32)) / 2) as f32;
    let tab_off = button_off + tab_extra;

    // Top tabs (matching `RecipeScreen.java:171-179`).
    let tab_pages = tabs.len().div_ceil(TAB_PAGE_SIZE).max(1);
    let tp = tab_page.min(tab_pages - 1) * TAB_PAGE_SIZE;
    let mut tab_layouts = Vec::new();
    for (off, i) in (tp..tabs.len().min(tp + TAB_PAGE_SIZE)).enumerate() {
        let selected = i == tab_idx;
        let lift = if selected { TAB_SELECTED_LIFT } else { 0.0 };
        let tx = x + tab_off + off as f32 * TAB_W + 16.0;
        let ty = y - TAB_H - lift;
        let (title_key, title_fallback) = tabs[i].category.title_key_and_fallback();
        tab_layouts.push(TabLayout {
            index: i,
            rect: [tx, ty, TAB_W, 27.0 + lift],
            icon_pos: [tx + 4.0, ty + 4.0],
            icon_id: tabs[i].category.icon_id().to_owned(),
            selected,
            title_key: title_key.to_owned(),
            title_fallback,
        });
    }

    let (tab_prev, tab_next) = if tabs.len() > TAB_PAGE_SIZE {
        (
            Some([x + 2.0 + tab_off, y - 18.0, 12.0, 12.0]),
            Some([x + min_w - 14.0 + button_off - tab_extra, y - 18.0, 12.0, 12.0]),
        )
    } else {
        (None, None)
    };

    // Category header bar (`y + 5`) and page bar (`y + 19`).
    let category_bar = [x + 19.0 + button_off, y + 5.0, min_w - 38.0, 12.0];
    let (category_prev, category_next) = if tabs.len() > 1 {
        (Some([x + 5.0 + button_off, y + 5.0, 12.0, 12.0]), Some([x + min_w - 17.0 + button_off, y + 5.0, 12.0, 12.0]))
    } else {
        (None, None)
    };

    let page_bar = [x + 19.0 + button_off, y + 19.0, min_w - 38.0, 12.0];

    // Workstations (`BOTTOM`, `LEFT`, `RIGHT`, or `NONE` per `EmiConfig.workstationLocation`).
    let ws_ids = current_tab.category.workstations();
    let mut workstations = Vec::new();
    let workstation_strip = match opts.workstation_location {
        SidebarSide::None => None,
        SidebarSide::Left | SidebarSide::Right if !ws_ids.is_empty() => {
            let max_ws = ((bg_h - 16.0) / SLOT_SIZE).floor().max(1.0) as usize;
            let ws_count = ws_ids.len().min(max_ws);
            let strip_x = if opts.workstation_location == SidebarSide::Left {
                (x - SLOT_SIZE - 5.0).max(2.0)
            } else {
                x + bg_w + 3.0
            };
            let strip_y = y + 6.0;
            for (k, id) in ws_ids.into_iter().take(ws_count).enumerate() {
                let wy = strip_y + k as f32 * SLOT_SIZE;
                workstations.push(WorkstationLayout {
                    rect: [strip_x, wy, SLOT_SIZE, SLOT_SIZE],
                    item_pos: [strip_x + 1.0, wy + 1.0],
                    item_id: id,
                });
            }
            Some([strip_x - 2.0, strip_y - 2.0, SLOT_SIZE + 4.0, ws_count as f32 * SLOT_SIZE + 4.0])
        }
        _ => {
            let max_ws = ((bg_w - 18.0) / SLOT_SIZE).floor().max(0.0) as usize;
            let ws_count = ws_ids.len().min(max_ws);
            if ws_count > 0 {
                let strip_y = y + bg_h - 23.0;
                for (k, id) in ws_ids.into_iter().take(ws_count).enumerate() {
                    let wx = x + 5.0 + k as f32 * SLOT_SIZE;
                    workstations.push(WorkstationLayout {
                        rect: [wx, strip_y, SLOT_SIZE, SLOT_SIZE],
                        item_pos: [wx + 1.0, strip_y + 1.0],
                        item_id: id,
                    });
                }
                Some([x + 4.0, strip_y - 1.0, ws_count as f32 * SLOT_SIZE + 2.0, SLOT_SIZE + 2.0])
            } else {
                None
            }
        }
    };

    // In resolution-picker mode for a non-root node, provide a compact "Raw" button on the bottom-right.
    let resolve_raw_button =
        resolve_target.filter(|t| !t.is_root).map(|_| [x + bg_w - 46.0, y + bg_h - 19.0, 40.0, 13.0]);

    // Bake pages inside vertical recipe space (`RecipeTab.getVerticalRecipeSpace`).
    let mut recipe_space = bg_h - 46.0;
    if (workstation_strip.is_some() && opts.workstation_location == SidebarSide::Bottom) || resolve_raw_button.is_some()
    {
        recipe_space -= 23.0;
    }
    recipe_space = recipe_space.max(54.0);

    let pages = bake_pages(&current_tab.recipes, recipe_space);
    let page_count = pages.len().max(1);
    let page_index = active_page.min(page_count - 1);

    let (page_prev, page_next) = if page_count > 1 {
        (
            Some([x + 5.0 + button_off, y + 19.0, 12.0, 12.0]),
            Some([x + min_w - 17.0 + button_off, y + 19.0, 12.0, 12.0]),
        )
    } else {
        (None, None)
    };

    // Lay out recipes on the active page.
    let mut recipe_blocks = Vec::new();
    let inner_w = bg_w - 16.0;
    let mut ry = y + 37.0;
    if let Some(indices) = pages.get(page_index) {
        for &recipe_idx in indices {
            let recipe = &current_tab.recipes[recipe_idx];
            let block =
                layout_recipe_block(recipe_idx, recipe, x + 8.0, ry, inner_w, resolving, open_station, defaults, opts);
            ry += recipe.display_height() + RECIPE_PADDING;
            recipe_blocks.push(block);
        }
    }

    let (title_key, title_fallback) = current_tab.category.title_key_and_fallback();
    let mut outer_x0 = x;
    let mut outer_x1 = x + bg_w;
    if let Some(ws) = workstation_strip {
        outer_x0 = outer_x0.min(ws[0]);
        outer_x1 = outer_x1.max(ws[0] + ws[2]);
    }
    let outer = [outer_x0, y - TAB_H - TAB_SELECTED_LIFT, outer_x1 - outer_x0, bg_h + TAB_H + TAB_SELECTED_LIFT];

    ScreenLayout {
        panel,
        outer,
        tabs: tab_layouts,
        tab_prev,
        tab_next,
        category_bar,
        category_prev,
        category_next,
        category_title_key: title_key.to_owned(),
        category_title_fallback: title_fallback,
        resolving,
        resolve_raw_button,
        page_bar: Some(page_bar),
        page_prev,
        page_next,
        page_index,
        page_count,
        workstation_strip,
        workstations,
        recipes: recipe_blocks,
        bom: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_recipe_block(
    recipe_index: usize,
    recipe: &RecipeEntry,
    area_x: f32,
    area_y: f32,
    inner_w: f32,
    resolving: bool,
    open_station: Option<StationMenu>,
    defaults: &DefaultRecipes,
    opts: RecipeScreenOpts,
) -> RecipeBlockLayout {
    let show_fill = !resolving && opts.show_fill_button && recipe_can_fill(recipe, open_station);
    let show_tree = !resolving && opts.show_tree_button && recipe.supports_tree;
    let show_default = !resolving && opts.show_default_button && recipe.supports_tree;
    let show_resolve = resolving && recipe.supports_tree;
    let has_actions = show_fill || show_tree || show_default || show_resolve;
    let content_w = recipe.display_width() + if has_actions { 16.0 } else { 0.0 };
    let ox = area_x + ((inner_w - content_w) / 2.0).floor().max(0.0);
    let oy = area_y;
    let rh = recipe.display_height();

    let mut slots = Vec::new();
    let mut decorations = Vec::new();
    let mut action_x = ox + recipe.display_width() + 4.0;
    let mut action_y = oy + ((rh - 26.0) / 2.0).floor().max(0.0);

    match &recipe.kind {
        RecipeKind::Crafting { slots: grid, output, shapeless, note } => {
            // Exact `EmiCraftingRecipe` geometry: 3x3 slots (0..54), arrow (60, 18), large output (92, 14).
            let mut input_counter = 0usize;
            for i in 0..9 {
                let sx = ox + (i % 3) as f32 * SLOT_SIZE;
                let sy = oy + (i / 3) as f32 * SLOT_SIZE;
                let has_items = !grid[i].is_empty();
                let input_index = if has_items {
                    let idx = input_counter;
                    input_counter += 1;
                    Some(idx)
                } else {
                    None
                };
                slots.push(SlotLayout::item_slot(
                    [sx, sy, SLOT_SIZE, SLOT_SIZE],
                    [sx + 1.0, sy + 1.0],
                    false,
                    false,
                    input_index,
                    grid[i].clone(),
                ));
            }
            decorations.push(DecorationLayout::Arrow { rect: [ox + 60.0, oy + 19.0, 24.0, 16.0], tooltip: None });
            if *shapeless {
                decorations.push(DecorationLayout::Shapeless { rect: [ox + 96.0, oy + 1.0, 10.0, 9.0] });
            }
            slots.push(SlotLayout::item_slot(
                [ox + 92.0, oy + 14.0, LARGE_SLOT_SIZE, LARGE_SLOT_SIZE],
                [ox + 97.0, oy + 19.0],
                true,
                true,
                None,
                vec![output.clone()],
            ));
            if !note.is_empty() {
                decorations.push(DecorationLayout::Text {
                    pos: [ox, oy + 56.0],
                    text: note.clone(),
                    color: 0xFF404040,
                });
            }
            action_x = ox + 122.0;
            action_y = oy + 14.0;
        }
        RecipeKind::Cooking { input, output, ticks, experience, infini_burn } => {
            // Exact `EmiCookingRecipe` geometry: input (0, 4), flame (2, 24), arrow (24, 5), XP (26, 28), output (56, 0).
            slots.push(SlotLayout::item_slot(
                [ox, oy + 4.0, SLOT_SIZE, SLOT_SIZE],
                [ox + 1.0, oy + 5.0],
                false,
                false,
                Some(0),
                input.clone(),
            ));
            decorations
                .push(DecorationLayout::Flame { rect: [ox + 2.0, oy + 24.0, 14.0, 14.0], infini_burn: *infini_burn });
            let time_tip = ticks.map(|t| format!("{:.1}s", t as f32 / 20.0));
            decorations.push(DecorationLayout::Arrow { rect: [ox + 24.0, oy + 5.0, 24.0, 16.0], tooltip: time_tip });
            if let Some(xp) = experience.filter(|v| *v > 0.0) {
                let xp_str = if (xp - xp.round()).abs() < 0.005 {
                    format!("{} XP", xp.round() as i32)
                } else {
                    format!("{xp:.2} XP")
                };
                decorations.push(DecorationLayout::Text {
                    pos: [ox + 24.0, oy + 28.0],
                    text: xp_str,
                    color: 0xFF404040,
                });
            }
            slots.push(SlotLayout::item_slot(
                [ox + 56.0, oy, LARGE_SLOT_SIZE, LARGE_SLOT_SIZE],
                [ox + 61.0, oy + 5.0],
                true,
                true,
                None,
                vec![output.clone()],
            ));
            action_x = ox + 86.0;
            action_y = oy + 6.0;
        }
        RecipeKind::Stonecutting { input, output } => {
            // Exact `EmiStonecuttingRecipe` geometry: input (0, 0), arrow (26, 1), output (58, 0).
            slots.push(SlotLayout::item_slot(
                [ox, oy, SLOT_SIZE, SLOT_SIZE],
                [ox + 1.0, oy + 1.0],
                false,
                false,
                Some(0),
                input.clone(),
            ));
            decorations.push(DecorationLayout::Arrow { rect: [ox + 26.0, oy + 1.0, 24.0, 16.0], tooltip: None });
            slots.push(SlotLayout::item_slot(
                [ox + 58.0, oy, SLOT_SIZE, SLOT_SIZE],
                [ox + 59.0, oy + 1.0],
                true,
                false,
                None,
                vec![output.clone()],
            ));
            action_x = ox + 80.0;
            action_y = oy + 3.0;
        }
        RecipeKind::Smithing { template, base, addition, output, note } => {
            // Exact `EmiSmithingRecipe` geometry: 3 slots (0, 18, 36), arrow (62, 1), output (94, 0).
            let mut input_counter = 0usize;
            for (k, slot_stacks) in [template, base, addition].into_iter().enumerate() {
                let sx = ox + k as f32 * SLOT_SIZE;
                let input_index = if !slot_stacks.is_empty() {
                    let idx = input_counter;
                    input_counter += 1;
                    Some(idx)
                } else {
                    None
                };
                slots.push(SlotLayout::item_slot(
                    [sx, oy, SLOT_SIZE, SLOT_SIZE],
                    [sx + 1.0, oy + 1.0],
                    false,
                    false,
                    input_index,
                    slot_stacks.clone(),
                ));
            }
            decorations.push(DecorationLayout::Arrow { rect: [ox + 62.0, oy + 1.0, 24.0, 16.0], tooltip: None });
            slots.push(SlotLayout::item_slot(
                [ox + 94.0, oy, SLOT_SIZE, SLOT_SIZE],
                [ox + 95.0, oy + 1.0],
                true,
                false,
                None,
                vec![output.clone()],
            ));
            if !note.is_empty() {
                decorations.push(DecorationLayout::Text {
                    pos: [area_x + 2.0, oy + 20.0],
                    text: note.clone(),
                    color: 0xFF404040,
                });
            }
            action_x = ox + 116.0;
            action_y = oy + 3.0;
        }
        RecipeKind::Anvil { left, right, output, note } => {
            slots.push(SlotLayout::item_slot(
                [ox, oy + 1.0, SLOT_SIZE, SLOT_SIZE],
                [ox + 1.0, oy + 2.0],
                false,
                false,
                Some(0),
                left.clone(),
            ));
            decorations.push(DecorationLayout::Text {
                pos: [ox + 22.0, oy + 6.0],
                text: "+".into(),
                color: 0xFF404040,
            });
            slots.push(SlotLayout::item_slot(
                [ox + 34.0, oy + 1.0, SLOT_SIZE, SLOT_SIZE],
                [ox + 35.0, oy + 2.0],
                false,
                false,
                Some(1),
                right.clone(),
            ));
            decorations.push(DecorationLayout::Arrow { rect: [ox + 58.0, oy + 2.0, 24.0, 16.0], tooltip: None });
            slots.push(SlotLayout::item_slot(
                [ox + 88.0, oy + 1.0, SLOT_SIZE, SLOT_SIZE],
                [ox + 89.0, oy + 2.0],
                true,
                false,
                None,
                vec![output.clone()],
            ));
            if !note.is_empty() {
                decorations.push(DecorationLayout::Text {
                    pos: [area_x + 2.0, oy + 21.0],
                    text: note.clone(),
                    color: 0xFF404040,
                });
            }
        }
        RecipeKind::Grinding { top, bottom, output, xp_range, note } => {
            slots.push(SlotLayout::item_slot(
                [ox, oy, SLOT_SIZE, SLOT_SIZE],
                [ox + 1.0, oy + 1.0],
                false,
                false,
                Some(0),
                top.clone(),
            ));
            if !bottom.is_empty() {
                slots.push(SlotLayout::item_slot(
                    [ox, oy + 20.0, SLOT_SIZE, SLOT_SIZE],
                    [ox + 1.0, oy + 21.0],
                    false,
                    false,
                    Some(1),
                    bottom.clone(),
                ));
            }
            decorations.push(DecorationLayout::Arrow { rect: [ox + 26.0, oy + 10.0, 24.0, 16.0], tooltip: None });
            slots.push(SlotLayout::item_slot(
                [ox + 58.0, oy + 10.0, SLOT_SIZE, SLOT_SIZE],
                [ox + 59.0, oy + 11.0],
                true,
                false,
                None,
                vec![output.clone()],
            ));
            if let Some((lo, hi)) = xp_range {
                decorations.push(DecorationLayout::Text {
                    pos: [ox + 24.0, oy + 38.0],
                    text: format!("{lo}-{hi} XP"),
                    color: 0xFF286828,
                });
            } else if !note.is_empty() {
                decorations.push(DecorationLayout::Text {
                    pos: [area_x + 2.0, oy + 38.0],
                    text: note.clone(),
                    color: 0xFF404040,
                });
            }
        }
        RecipeKind::Info { stacks, text } => {
            for (i, item) in stacks.iter().take(7).enumerate() {
                let sx = ox + i as f32 * SLOT_SIZE;
                slots.push(SlotLayout::item_slot(
                    [sx, oy, SLOT_SIZE, SLOT_SIZE],
                    [sx + 1.0, oy + 1.0],
                    false,
                    false,
                    None,
                    vec![item.clone()],
                ));
            }
            for (i, line) in text.lines().take(8).enumerate() {
                decorations.push(DecorationLayout::Text {
                    pos: [ox, oy + 22.0 + i as f32 * 10.0],
                    text: line.to_owned(),
                    color: 0xFF303030,
                });
            }
        }
        RecipeKind::Brewing { bottle, reagent, output } => {
            // Bottle + Reagent -> Arrow -> Output potion.
            slots.push(SlotLayout::item_slot(
                [ox, oy + 9.0, SLOT_SIZE, SLOT_SIZE],
                [ox + 1.0, oy + 10.0],
                false,
                false,
                Some(0),
                bottle.clone(),
            ));
            slots.push(SlotLayout::item_slot(
                [ox + 22.0, oy + 9.0, SLOT_SIZE, SLOT_SIZE],
                [ox + 23.0, oy + 10.0],
                false,
                false,
                Some(1),
                reagent.clone(),
            ));
            decorations.push(DecorationLayout::BrewingArrow { rect: [ox + 44.0, oy + 10.0, 24.0, 16.0] });
            slots.push(SlotLayout::item_slot(
                [ox + 72.0, oy + 5.0, LARGE_SLOT_SIZE, LARGE_SLOT_SIZE],
                [ox + 77.0, oy + 10.0],
                true,
                true,
                None,
                vec![output.clone()],
            ));
            action_x = ox + 100.0;
            action_y = oy + 12.0;
        }
        RecipeKind::WorldInteraction {
            left_items,
            left_fluid,
            right_items,
            right_fluid,
            output_item,
            output_fluid,
            note,
        } => {
            // Left (+ Right) -> Arrow -> Output(s) matching `EmiWorldInteractionRecipe`.
            let mut cur_x = ox;
            if let Some(fl) = left_fluid {
                slots.push(SlotLayout::fluid_slot([cur_x, oy + 1.0, SLOT_SIZE, SLOT_SIZE], false, fl.clone()));
                cur_x += SLOT_SIZE + 2.0;
            } else if !left_items.is_empty() {
                slots.push(SlotLayout::item_slot(
                    [cur_x, oy + 1.0, SLOT_SIZE, SLOT_SIZE],
                    [cur_x + 1.0, oy + 2.0],
                    false,
                    false,
                    Some(0),
                    left_items.clone(),
                ));
                cur_x += SLOT_SIZE + 2.0;
            }
            let has_right = right_fluid.is_some() || !right_items.is_empty();
            if has_right {
                decorations.push(DecorationLayout::Text {
                    pos: [cur_x + 1.0, oy + 6.0],
                    text: "+".into(),
                    color: 0xFF404040,
                });
                cur_x += 10.0;
                if let Some(fl) = right_fluid {
                    slots.push(SlotLayout::fluid_slot([cur_x, oy + 1.0, SLOT_SIZE, SLOT_SIZE], false, fl.clone()));
                } else {
                    slots.push(SlotLayout::item_slot(
                        [cur_x, oy + 1.0, SLOT_SIZE, SLOT_SIZE],
                        [cur_x + 1.0, oy + 2.0],
                        false,
                        false,
                        Some(1),
                        right_items.clone(),
                    ));
                }
                cur_x += SLOT_SIZE + 4.0;
            } else {
                cur_x += 4.0;
            }
            decorations.push(DecorationLayout::Arrow { rect: [cur_x, oy + 2.0, 24.0, 16.0], tooltip: None });
            let mut out_x = cur_x + 28.0;
            if let Some(item) = output_item {
                slots.push(SlotLayout::item_slot(
                    [out_x, oy + 1.0, SLOT_SIZE, SLOT_SIZE],
                    [out_x + 1.0, oy + 2.0],
                    true,
                    false,
                    None,
                    vec![item.clone()],
                ));
                out_x += SLOT_SIZE + 2.0;
            }
            if let Some(fl) = output_fluid {
                slots.push(SlotLayout::fluid_slot([out_x, oy + 1.0, SLOT_SIZE, SLOT_SIZE], true, fl.clone()));
            }
            if !note.is_empty() {
                decorations.push(DecorationLayout::Text {
                    pos: [area_x + 2.0, oy + 21.0],
                    text: note.clone(),
                    color: 0xFF404040,
                });
            }
        }
        RecipeKind::Composting { input, chance } => {
            slots.push(SlotLayout::item_slot(
                [ox, oy + 1.0, SLOT_SIZE, SLOT_SIZE],
                [ox + 1.0, oy + 2.0],
                false,
                false,
                Some(0),
                vec![input.clone()],
            ));
            let pct = format!("{}%", (chance * 100.0).round() as i32);
            decorations
                .push(DecorationLayout::Arrow { rect: [ox + 22.0, oy + 2.0, 24.0, 16.0], tooltip: Some(pct.clone()) });
            slots.push(SlotLayout::item_slot(
                [ox + 50.0, oy + 1.0, SLOT_SIZE, SLOT_SIZE],
                [ox + 51.0, oy + 2.0],
                true,
                false,
                None,
                vec![ItemEntry::plain("minecraft:bone_meal")],
            ));
            decorations.push(DecorationLayout::Text { pos: [ox + 72.0, oy + 6.0], text: pct, color: 0xFF286828 });
        }
        RecipeKind::Fuel { item, burn_ticks } => {
            slots.push(SlotLayout::item_slot(
                [ox, oy + 1.0, SLOT_SIZE, SLOT_SIZE],
                [ox + 1.0, oy + 2.0],
                false,
                false,
                Some(0),
                vec![item.clone()],
            ));
            decorations.push(DecorationLayout::Flame { rect: [ox + 22.0, oy + 3.0, 14.0, 14.0], infini_burn: false });
            let items = *burn_ticks as f32 / 200.0;
            let secs = *burn_ticks as f32 / 20.0;
            let label = if (items - items.round()).abs() < 0.01 {
                format!("{} items ({:.0}s)", items.round() as i32, secs)
            } else {
                format!("{items:.2} items ({secs:.1}s)")
            };
            decorations.push(DecorationLayout::Text { pos: [ox + 40.0, oy + 6.0], text: label, color: 0xFF404040 });
        }
        RecipeKind::Loot { source_label, source_icon, drops } => {
            slots.push(SlotLayout::item_slot(
                [ox, oy, SLOT_SIZE, SLOT_SIZE],
                [ox + 1.0, oy + 1.0],
                false,
                false,
                None,
                vec![source_icon.clone()],
            ));
            decorations.push(DecorationLayout::Text {
                pos: [ox + 22.0, oy + 5.0],
                text: source_label.clone(),
                color: 0xFF303030,
            });
            for (i, drop) in drops.iter().take(21).enumerate() {
                let sx = ox + (i % 7) as f32 * SLOT_SIZE;
                let sy = oy + 20.0 + (i / 7) as f32 * SLOT_SIZE;
                let mut slot = SlotLayout::item_slot(
                    [sx, sy, SLOT_SIZE, SLOT_SIZE],
                    [sx + 1.0, sy + 1.0],
                    true,
                    false,
                    None,
                    vec![drop.item.clone()],
                );
                slot.chance = drop.chance;
                slots.push(slot);
            }
        }
        RecipeKind::Generic { width, height, inputs, fluid_inputs, outputs, fluid_outputs, note } => {
            let w = (*width).clamp(1, 3);
            let h = (*height).clamp(1, 3);
            let mut input_counter = 0usize;
            for (i, slot_stacks) in inputs.iter().take(w * h).enumerate() {
                let sx = ox + (i % w) as f32 * SLOT_SIZE;
                let sy = oy + (i / w) as f32 * SLOT_SIZE;
                let input_index = if !slot_stacks.is_empty() {
                    let idx = input_counter;
                    input_counter += 1;
                    Some(idx)
                } else {
                    None
                };
                slots.push(SlotLayout::item_slot(
                    [sx, sy, SLOT_SIZE, SLOT_SIZE],
                    [sx + 1.0, sy + 1.0],
                    false,
                    false,
                    input_index,
                    slot_stacks.clone(),
                ));
            }
            let mut in_end_x = ox + w as f32 * SLOT_SIZE;
            let mid_slot_y = oy + ((h as f32 * SLOT_SIZE - SLOT_SIZE) / 2.0).floor().max(0.0);
            if !fluid_inputs.is_empty() {
                in_end_x += 2.0;
                for fl in fluid_inputs.iter().take(2) {
                    slots.push(SlotLayout::fluid_slot([in_end_x, mid_slot_y, SLOT_SIZE, SLOT_SIZE], false, fl.clone()));
                    in_end_x += SLOT_SIZE;
                }
            }
            let mid_y = oy + ((h as f32 * SLOT_SIZE - 16.0) / 2.0).floor().max(0.0);
            decorations.push(DecorationLayout::Arrow { rect: [in_end_x + 3.0, mid_y, 24.0, 16.0], tooltip: None });
            let mut out_x = in_end_x + 30.0;
            for out in outputs.iter().take(4) {
                slots.push(SlotLayout::item_slot(
                    [out_x, mid_slot_y, SLOT_SIZE, SLOT_SIZE],
                    [out_x + 1.0, mid_slot_y + 1.0],
                    true,
                    false,
                    None,
                    vec![out.clone()],
                ));
                out_x += SLOT_SIZE;
            }
            for fl in fluid_outputs.iter().take(2) {
                slots.push(SlotLayout::fluid_slot([out_x, mid_slot_y, SLOT_SIZE, SLOT_SIZE], true, fl.clone()));
                out_x += SLOT_SIZE;
            }
            if !note.is_empty() {
                decorations.push(DecorationLayout::Text {
                    pos: [ox, oy + h as f32 * SLOT_SIZE + 2.0],
                    text: note.clone(),
                    color: 0xFF404040,
                });
            }
        }
        RecipeKind::Tag { tag_name, members } => {
            decorations.push(DecorationLayout::Text {
                pos: [ox, oy + 1.0],
                text: format!("#{tag_name}"),
                color: 0xFF404040,
            });
            for (i, item) in members.iter().take(32).enumerate() {
                let sx = ox + (i % 8) as f32 * SLOT_SIZE;
                let sy = oy + 12.0 + (i / 8) as f32 * SLOT_SIZE;
                slots.push(SlotLayout::item_slot(
                    [sx, sy, SLOT_SIZE, SLOT_SIZE],
                    [sx + 1.0, sy + 1.0],
                    false,
                    false,
                    None,
                    vec![item.clone()],
                ));
            }
        }
    }

    let is_default = defaults.is_default(recipe);
    let (fill_button, tree_button, default_button, resolve_button) = if show_resolve {
        (None, None, None, Some([action_x, action_y, ACTION_BTN_SIZE, ACTION_BTN_SIZE]))
    } else {
        let mut cur_y = action_y;
        let fill = if show_fill {
            let r = [action_x, cur_y, ACTION_BTN_SIZE, ACTION_BTN_SIZE];
            cur_y += ACTION_BTN_SIZE + 2.0;
            Some(r)
        } else {
            None
        };
        let tree = if show_tree {
            let r = [action_x, cur_y, ACTION_BTN_SIZE, ACTION_BTN_SIZE];
            cur_y += ACTION_BTN_SIZE + 2.0;
            Some(r)
        } else {
            None
        };
        let def_btn = if show_default { Some([action_x, cur_y, ACTION_BTN_SIZE, ACTION_BTN_SIZE]) } else { None };
        (fill, tree, def_btn, None)
    };

    RecipeBlockLayout {
        recipe_index,
        recipe_id: recipe.id.clone(),
        rect: [area_x, area_y, inner_w, rh],
        slots,
        decorations,
        fill_button,
        tree_button,
        default_button,
        is_default,
        resolve_button,
    }
}

/// Subtree leaf-slot width (in horizontal node units) for clean non-overlapping tree layout.
fn subtree_units(node: &TreeNode, max_depth: usize, depth: usize) -> usize {
    if node.children.is_empty() || depth >= max_depth {
        return 1;
    }
    node.children.iter().map(|c| subtree_units(c, max_depth, depth + 1)).sum::<usize>().max(1)
}

/// Tree height in levels (1 = root only).
fn subtree_depth(node: &TreeNode, max_depth: usize, depth: usize) -> usize {
    if node.children.is_empty() || depth >= max_depth {
        return 1;
    }
    1 + node.children.iter().map(|c| subtree_depth(c, max_depth, depth + 1)).max().unwrap_or(0)
}

/// Recursively place `TreeNodeLayout` boxes and orthogonal connector edges inside `[x0, x1]`.
fn layout_tree_recursive(
    node: &TreeNode,
    x0: f32,
    x1: f32,
    y: f32,
    row_step: f32,
    max_depth: usize,
    depth: usize,
    nodes_out: &mut Vec<TreeNodeLayout>,
    edges_out: &mut Vec<[f32; 4]>,
) -> f32 {
    let cx = ((x0 + x1) / 2.0).floor();
    let rect = [cx - 9.0, y, SLOT_SIZE, SLOT_SIZE];
    nodes_out.push(TreeNodeLayout {
        rect,
        item_pos: [rect[0] + 1.0, rect[1] + 1.0],
        item: node.item.clone(),
        key: node.key.clone(),
        slot_key: node.slot_key.clone(),
        needed: node.needed,
        recipe_id: node.recipe_id.clone(),
        recipe_icon: node.recipe_icon.clone(),
        custom_resolved: node.custom_resolved,
        alternative_count: node.alternative_count,
        slot_alternatives: node.slot_alternatives.clone(),
        collapsed: node.collapsed,
        satisfied: node.satisfied,
        is_root: depth == 0,
    });

    if node.children.is_empty() || depth >= max_depth {
        return cx;
    }

    let total_units = subtree_units(node, max_depth, depth) as f32;
    let span = (x1 - x0).max(SLOT_SIZE);
    let child_y = y + row_step;
    let mid_y = (y + SLOT_SIZE + (row_step - SLOT_SIZE) / 2.0).floor();

    // Vertical stem down from parent bottom center to midpoint.
    edges_out.push([cx, y + SLOT_SIZE, 1.0, (mid_y - (y + SLOT_SIZE)).max(1.0)]);

    let mut cur_x = x0;
    let mut child_centers = Vec::with_capacity(node.children.len());
    for child in &node.children {
        let cu = subtree_units(child, max_depth, depth + 1) as f32;
        let cw = span * (cu / total_units);
        let child_cx = layout_tree_recursive(
            child,
            cur_x,
            cur_x + cw,
            child_y,
            row_step,
            max_depth,
            depth + 1,
            nodes_out,
            edges_out,
        );
        // Vertical stem down from midpoint to child top center.
        edges_out.push([child_cx, mid_y, 1.0, (child_y - mid_y).max(1.0)]);
        child_centers.push(child_cx);
        cur_x += cw;
    }

    // Horizontal bar spanning all children at `mid_y`.
    if let (Some(&first_cx), Some(&last_cx)) = (child_centers.first(), child_centers.last()) {
        let left = first_cx.min(last_cx).min(cx);
        let right = first_cx.max(last_cx).max(cx);
        edges_out.push([left, mid_y, (right - left + 1.0).max(1.0), 1.0]);
    }

    cx
}

#[allow(clippy::too_many_arguments)]
fn compute_bom_layout(
    recipe: &RecipeEntry,
    batches: u32,
    resolutions: &TreeResolutions,
    bom_report: Option<&BomReport>,
    screen_w: f32,
    screen_h: f32,
    right_panel_left: Option<f32>,
    opts: RecipeScreenOpts,
) -> ScreenLayout {
    let max_tree_depth = 4usize;
    let tree_units = bom_report.map(|r| subtree_units(&r.tree, max_tree_depth, 0)).unwrap_or(1);
    let desired_w = (tree_units as f32 * 26.0 + 24.0).clamp(216.0, 290.0);
    let panel = compute_window_rect_with_opts(screen_w, screen_h, desired_w, right_panel_left, opts);
    let [x, y, bg_w, bg_h] = panel;
    let inner_x = x + 8.0;
    let inner_w = bg_w - 16.0;
    let cols = ((inner_w / SLOT_SIZE).floor() as usize).max(1);

    let has_custom =
        !resolutions.recipes.is_empty() || !resolutions.substitutions.is_empty() || !resolutions.collapsed.is_empty();

    let back_button = [x + 5.0, y + 5.0, 12.0, 12.0];
    let (category_bar, reset_button) = if has_custom {
        ([x + 19.0, y + 5.0, bg_w - 38.0, 12.0], Some([x + bg_w - 17.0, y + 5.0, 12.0, 12.0]))
    } else {
        ([x + 19.0, y + 5.0, bg_w - 24.0, 12.0], None)
    };

    let root_item = bom_report
        .map(|r| r.root.clone())
        .or_else(|| recipe.primary_output().cloned())
        .unwrap_or_else(|| ItemEntry::plain("minecraft:barrier"));
    let ideal_batch = bom_report.map_or(batches, |r| r.ideal_batch);

    let batch_minus = [inner_x, y + 21.0, 12.0, 12.0];
    let batch_label_rect = [inner_x + 13.0, y + 21.0, 28.0, 12.0];
    let batch_label_pos = [inner_x + 16.0, y + 23.0];
    let batch_plus = [inner_x + 42.0, y + 21.0, 12.0, 12.0];
    let batch_text = format!("x{batches}");
    let crafting_mode_button = [inner_x + inner_w - 58.0, y + 21.0, 58.0, 12.0];

    let has_leftovers = bom_report.is_some_and(|r| !r.leftovers.is_empty());
    let footer_h = if has_leftovers { 94.0 } else { 66.0 };
    let tree_top = y + 36.0;
    let avail_tree_h = (bg_h - 36.0 - footer_h - 8.0).max(24.0);
    let tree_clip = [inner_x, tree_top - 1.0, inner_w, avail_tree_h + 2.0];

    let zoom_scale = 1.0 + (opts.bom_zoom.clamp(-3, 3) as f32) * 0.15;
    let mut tree_nodes = Vec::new();
    let mut tree_edges = Vec::new();
    let mut root_slot = [inner_x, tree_top, SLOT_SIZE, SLOT_SIZE];

    let tree_bottom = if let Some(report) = bom_report {
        let levels = subtree_depth(&report.tree, max_tree_depth, 0).max(1);
        let base_step = if levels <= 1 {
            SLOT_SIZE
        } else {
            ((avail_tree_h - SLOT_SIZE) / (levels - 1) as f32).clamp(22.0, 30.0).floor()
        };
        let row_step = (base_step * zoom_scale).clamp(20.0, 42.0).floor();
        let tree_w = ((tree_units as f32 * 24.0 * zoom_scale).max(SLOT_SIZE)).min(inner_w * 2.5);
        let tx0 = inner_x + ((inner_w - tree_w) / 2.0).floor() + opts.bom_pan[0];
        let ty0 = tree_top + opts.bom_pan[1];
        layout_tree_recursive(
            &report.tree,
            tx0,
            tx0 + tree_w,
            ty0,
            row_step,
            max_tree_depth,
            0,
            &mut tree_nodes,
            &mut tree_edges,
        );
        if let Some(first) = tree_nodes.first() {
            root_slot = first.rect;
        }
        tree_nodes
            .iter()
            .map(|n| n.rect[1] + n.rect[3])
            .fold(tree_top + SLOT_SIZE, f32::max)
            .min(tree_top + avail_tree_h)
    } else {
        tree_top + SLOT_SIZE
    };

    let divider_y = (tree_bottom + 5.0).min(y + bg_h - footer_h);
    let mut cur_y = divider_y + 4.0;
    let raw_header_pos = [inner_x, cur_y];
    cur_y += 10.0;

    let mut raw_slots = Vec::new();
    if let Some(report) = bom_report {
        for (i, (item, _)) in report.raw_costs.iter().take(cols).enumerate() {
            let sx = inner_x + i as f32 * SLOT_SIZE;
            raw_slots.push(([sx, cur_y, SLOT_SIZE, SLOT_SIZE], item.clone()));
        }
        cur_y += SLOT_SIZE + 4.0;
    } else {
        cur_y += SLOT_SIZE + 4.0;
    }

    let missing_header_pos = [inner_x, cur_y];
    cur_y += 10.0;

    let mut missing_slots = Vec::new();
    let mut missing_complete_pos = None;
    if let Some(report) = bom_report {
        if report.missing_costs.is_empty() {
            missing_complete_pos = Some([inner_x, cur_y + 1.0]);
            cur_y += 13.0;
        } else {
            for (i, (item, _)) in report.missing_costs.iter().take(cols).enumerate() {
                let sx = inner_x + i as f32 * SLOT_SIZE;
                missing_slots.push(([sx, cur_y, SLOT_SIZE, SLOT_SIZE], item.clone()));
            }
            cur_y += SLOT_SIZE + 4.0;
        }
    }

    let mut leftover_header_pos = None;
    let mut leftover_slots = Vec::new();
    if let Some(report) = bom_report {
        if !report.leftovers.is_empty() && cur_y + 28.0 <= y + bg_h - 4.0 {
            leftover_header_pos = Some([inner_x, cur_y]);
            cur_y += 10.0;
            for (i, (item, _)) in report.leftovers.iter().take(cols).enumerate() {
                let sx = inner_x + i as f32 * SLOT_SIZE;
                leftover_slots.push(([sx, cur_y, SLOT_SIZE, SLOT_SIZE], item.clone()));
            }
        }
    }

    ScreenLayout {
        panel,
        outer: panel,
        tabs: Vec::new(),
        tab_prev: None,
        tab_next: None,
        category_bar,
        category_prev: None,
        category_next: None,
        category_title_key: "emi.bom.title".into(),
        category_title_fallback: "Recipe Tree".into(),
        resolving: false,
        resolve_raw_button: None,
        page_bar: None,
        page_prev: None,
        page_next: None,
        page_index: 0,
        page_count: 1,
        workstation_strip: None,
        workstations: Vec::new(),
        recipes: Vec::new(),
        bom: Some(BomLayout {
            back_button,
            reset_button,
            crafting_mode_button,
            crafting_mode: opts.bom_crafting_mode,
            tree_clip,
            batch_minus,
            batch_plus,
            batch_label_rect,
            batch_label_pos,
            batch_text,
            ideal_batch,
            root_slot,
            root_item,
            tree_nodes,
            tree_edges,
            divider_y,
            raw_header_pos,
            raw_slots,
            missing_header_pos,
            missing_slots,
            missing_complete_pos,
            leftover_header_pos,
            leftover_slots,
        }),
    }
}

/// Interactive target under the mouse pointer inside `ScreenLayout`.
#[derive(Clone, Debug, PartialEq)]
pub enum HitTarget {
    TabPrev,
    TabNext,
    Tab(usize),
    CategoryPrev,
    CategoryNext,
    CategoryHeader,
    PagePrev,
    PageNext,
    Workstation(String),
    RecipeSlot {
        recipe_index: usize,
        slot_index: usize,
        is_output: bool,
        stacks: Vec<ItemEntry>,
        chance: Option<f32>,
    },
    FluidSlot(FluidEntry),
    FillButton {
        recipe_index: usize,
        recipe_id: String,
    },
    TreeButton {
        recipe_index: usize,
    },
    DefaultButton {
        recipe_index: usize,
        recipe_id: String,
    },
    ResolveButton {
        recipe_index: usize,
    },
    ResolveRawButton,
    DecorationTooltip(String),
    BomBack,
    BomResetResolutions,
    BomCraftingMode,
    BomBatchDelta(i32),
    BomIdealBatch,
    BomTreeNode(usize),
    BomItem(ItemEntry),
    /// Inside the panel frame, but not on a specific interactive widget (swallows click).
    PanelBody,
    /// Outside the entire EMI Recipe Screen (including its top tabs).
    Outside,
}

/// Hit-test `(mx, my)` against a computed `ScreenLayout`.
pub fn hit_test(layout: &ScreenLayout, mx: f32, my: f32) -> HitTarget {
    if let Some(r) = layout.tab_prev.filter(|r| rect_contains(*r, mx, my)) {
        let _ = r;
        return HitTarget::TabPrev;
    }
    if let Some(r) = layout.tab_next.filter(|r| rect_contains(*r, mx, my)) {
        let _ = r;
        return HitTarget::TabNext;
    }
    for tab in &layout.tabs {
        if rect_contains(tab.rect, mx, my) {
            return HitTarget::Tab(tab.index);
        }
    }

    if let Some(bom) = &layout.bom {
        if rect_contains(bom.back_button, mx, my) {
            return HitTarget::BomBack;
        }
        if bom.reset_button.is_some_and(|r| rect_contains(r, mx, my)) {
            return HitTarget::BomResetResolutions;
        }
        if rect_contains(bom.crafting_mode_button, mx, my) {
            return HitTarget::BomCraftingMode;
        }
        if rect_contains(bom.batch_minus, mx, my) {
            return HitTarget::BomBatchDelta(-1);
        }
        if rect_contains(bom.batch_plus, mx, my) {
            return HitTarget::BomBatchDelta(1);
        }
        if rect_contains(bom.batch_label_rect, mx, my) {
            return HitTarget::BomIdealBatch;
        }
        if rect_contains(bom.tree_clip, mx, my) {
            for (idx, node) in bom.tree_nodes.iter().enumerate() {
                if rect_contains(node.rect, mx, my) {
                    return HitTarget::BomTreeNode(idx);
                }
            }
        }
        for (rect, item) in bom.raw_slots.iter().chain(&bom.missing_slots).chain(&bom.leftover_slots) {
            if rect_contains(*rect, mx, my) {
                return HitTarget::BomItem(item.clone());
            }
        }
        return if rect_contains(layout.panel, mx, my) { HitTarget::PanelBody } else { HitTarget::Outside };
    }

    if layout.resolve_raw_button.is_some_and(|r| rect_contains(r, mx, my)) {
        return HitTarget::ResolveRawButton;
    }
    if layout.category_prev.is_some_and(|r| rect_contains(r, mx, my)) {
        return HitTarget::CategoryPrev;
    }
    if layout.category_next.is_some_and(|r| rect_contains(r, mx, my)) {
        return HitTarget::CategoryNext;
    }
    if rect_contains(layout.category_bar, mx, my) {
        return HitTarget::CategoryHeader;
    }
    if layout.page_prev.is_some_and(|r| rect_contains(r, mx, my)) {
        return HitTarget::PagePrev;
    }
    if layout.page_next.is_some_and(|r| rect_contains(r, mx, my)) {
        return HitTarget::PageNext;
    }
    for ws in &layout.workstations {
        if rect_contains(ws.rect, mx, my) {
            return HitTarget::Workstation(ws.item_id.clone());
        }
    }
    for block in &layout.recipes {
        if let Some(r) = block.resolve_button.filter(|r| rect_contains(*r, mx, my)) {
            let _ = r;
            return HitTarget::ResolveButton { recipe_index: block.recipe_index };
        }
        if let Some(r) = block.fill_button.filter(|r| rect_contains(*r, mx, my)) {
            let _ = r;
            return HitTarget::FillButton { recipe_index: block.recipe_index, recipe_id: block.recipe_id.clone() };
        }
        if let Some(r) = block.tree_button.filter(|r| rect_contains(*r, mx, my)) {
            let _ = r;
            return HitTarget::TreeButton { recipe_index: block.recipe_index };
        }
        if let Some(r) = block.default_button.filter(|r| rect_contains(*r, mx, my)) {
            let _ = r;
            return HitTarget::DefaultButton { recipe_index: block.recipe_index, recipe_id: block.recipe_id.clone() };
        }
        for (slot_index, slot) in block.slots.iter().enumerate() {
            if rect_contains(slot.rect, mx, my) {
                if let Some(fluid) = &slot.fluid {
                    return HitTarget::FluidSlot(fluid.clone());
                }
                if !slot.stacks.is_empty() {
                    return HitTarget::RecipeSlot {
                        recipe_index: block.recipe_index,
                        slot_index,
                        is_output: slot.is_output,
                        stacks: slot.stacks.clone(),
                        chance: slot.chance,
                    };
                }
            }
        }
        for dec in &block.decorations {
            if let DecorationLayout::Arrow { rect, tooltip: Some(tip) } = dec {
                if rect_contains(*rect, mx, my) {
                    return HitTarget::DecorationTooltip(tip.clone());
                }
            }
        }
    }

    if rect_contains(layout.panel, mx, my) { HitTarget::PanelBody } else { HitTarget::Outside }
}
