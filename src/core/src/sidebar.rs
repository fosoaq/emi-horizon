//! Unified four-side EMI SidebarManager, search bar, and bottom corner buttons
//! (ported 1:1 from `EmiScreenManager.java` & `ScreenSpace.java`, https://github.com/emilyploszaj/emi, MIT).
//!
//! Renders identically on Survival, Container, Workstation, Creative, and Recipe screens:
//! - Left, Right, Top, Bottom sidebars with exclusion avoidance, margins, alignment, header, theme
//! - 16x16 `<` / `>` page buttons (`buttons.png`) + 16x16 sidebar type icon button (`widgets.png`)
//! - Centered `Page 1 / N` header text and 2px scroll indicator bar
//! - Multiple cyclable pages per sidebar (`Index`, `Craftables`, `Favorites`, `LookupHistory`,
//!   `CraftHistory`, `Empty`, `Chess`) + stacked subpanels separated by `dash.png`
//! - Bottom-center (`160x18`) or sidebar-attached Search Bar with inventory-highlight indicator
//! - Bottom-left 20x20 `EMI` Config and Recipe Tree buttons (`buttons.png`)

use crate::config::{
    EmiButtonAnchor, EmiConfig, HeaderType, HorizontalAlign, SidebarConfig, SidebarSide, SidebarTheme, SidebarType,
    VerticalAlign,
};
use crate::layout::{SLOT_SIZE, rect_contains, wrap_index};

const HEADER_H: f32 = 18.0;
const SEARCH_H: f32 = 18.0;
const CORNER_BTN: f32 = 20.0;
const SUBPANEL_SEPARATOR_SIZE: f32 = 3.0;

/// Per-sidebar runtime navigation state (active page index + scroll page per sidebar side).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SidebarSideState {
    /// Active index into `SidebarConfig::pages`.
    pub page_type_index: usize,
    /// Current item page within the active sidebar type.
    pub page: usize,
    /// Current item page for each subpanel (`subpanel_pages[i]`).
    pub subpanel_pages: Vec<usize>,
}

impl SidebarSideState {
    pub fn active_type(&self, cfg: &SidebarConfig) -> Option<SidebarType> {
        if cfg.pages.is_empty() {
            return None;
        }
        Some(cfg.pages[self.page_type_index % cfg.pages.len()])
    }

    pub fn cycle_type(&mut self, cfg: &SidebarConfig, delta: isize) {
        if cfg.pages.is_empty() {
            return;
        }
        self.page_type_index = wrap_index(self.page_type_index as isize + delta, cfg.pages.len());
        self.page = 0;
    }

    pub fn focus_type(&mut self, cfg: &SidebarConfig, target: SidebarType) {
        if target == SidebarType::None {
            return;
        }
        if let Some(idx) = cfg.pages.iter().position(|t| *t == target) {
            if self.page_type_index != idx {
                self.page_type_index = idx;
                self.page = 0;
            }
        }
    }
}

/// Runtime state across all four EMI sidebars.
#[derive(Clone, Debug, Default)]
pub struct SidebarManagerState {
    pub left: SidebarSideState,
    pub right: SidebarSideState,
    pub top: SidebarSideState,
    pub bottom: SidebarSideState,
}

impl SidebarManagerState {
    pub fn side(&self, side: SidebarSide) -> &SidebarSideState {
        match side {
            SidebarSide::Left => &self.left,
            SidebarSide::Right => &self.right,
            SidebarSide::Top => &self.top,
            SidebarSide::Bottom | SidebarSide::None => &self.bottom,
        }
    }

    pub fn side_mut(&mut self, side: SidebarSide) -> &mut SidebarSideState {
        match side {
            SidebarSide::Left => &mut self.left,
            SidebarSide::Right => &mut self.right,
            SidebarSide::Top => &mut self.top,
            SidebarSide::Bottom | SidebarSide::None => &mut self.bottom,
        }
    }
}

/// Item count provider for each `SidebarType`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SidebarCounts {
    pub index: usize,
    pub craftables: usize,
    pub favorites: usize,
    pub lookup_history: usize,
    pub craft_history: usize,
}

impl SidebarCounts {
    pub fn count_for(&self, kind: SidebarType) -> usize {
        match kind {
            SidebarType::Index => self.index,
            SidebarType::Craftables => self.craftables,
            SidebarType::Favorites => self.favorites,
            SidebarType::LookupHistory => self.lookup_history,
            SidebarType::CraftHistory => self.craft_history,
            SidebarType::Chess => 64,
            SidebarType::Empty | SidebarType::None => 0,
        }
    }
}

/// One laid-out item slot inside a sidebar panel or subpanel.
#[derive(Clone, Debug, PartialEq)]
pub struct SidebarSlotLayout {
    pub index: usize,
    pub rect: [f32; 4],
    pub item_pos: [f32; 2],
}

/// One laid-out subpanel below the main panel space.
#[derive(Clone, Debug, PartialEq)]
pub struct SubpanelLayout {
    pub subpanel_index: usize,
    pub kind: SidebarType,
    pub separator_y: f32,
    pub rect: [f32; 4],
    pub rows: usize,
    pub page: usize,
    pub page_count: usize,
    pub slots: Vec<SidebarSlotLayout>,
}

/// Complete layout for one active sidebar (`Left`, `Right`, `Top`, or `Bottom`).
#[derive(Clone, Debug, PartialEq)]
pub struct SidebarPanelLayout {
    pub side: SidebarSide,
    pub kind: SidebarType,
    pub theme: SidebarTheme,
    pub has_multiple_types: bool,
    /// Outer exclusion bounding box including theme padding and header (`SidebarPanel.getBounds()`).
    pub panel: [f32; 4],
    /// Exact item grid area `[tx, ty, tw * 18, th * 18]` (used by Modern `grid.png` and Vanilla 9-patch).
    pub grid_rect: [f32; 4],
    /// Header area `[tx, ty - 18, tw * 18, 18]` when visible.
    pub header: Option<[f32; 4]>,
    /// 16x16 `<` page button at `[tx, ty - 18, 16, 16]`.
    pub prev_btn: Option<[f32; 4]>,
    /// 16x16 `>` page button at `[tx + tw * 18 - 16, ty - 18, 16, 16]`.
    pub next_btn: Option<[f32; 4]>,
    /// 16x16 sidebar type icon button (`SidebarButtonWidget`) at `[tx + 18, ty - 19, 16, 16]`.
    pub cycle_btn: Option<[f32; 4]>,
    /// 2px scroll track `[tx + 18, ty - 4, tw * 18 - 36, 2]` when `page_count > 1 && columns > 2`.
    pub scroll_track: Option<[f32; 4]>,
    /// 2px white scroll thumb inside `scroll_track`.
    pub scroll_bar: Option<[f32; 4]>,
    pub page: usize,
    pub page_count: usize,
    pub columns: usize,
    pub rows: usize,
    pub slots: Vec<SidebarSlotLayout>,
    pub subpanels: Vec<SubpanelLayout>,
}

/// Complete frame layout for the entire EMI sidebar & toolbar overlay.
#[derive(Clone, Debug, PartialEq)]
pub struct SidebarManagerLayout {
    pub panels: Vec<SidebarPanelLayout>,
    pub search_box: Option<[f32; 4]>,
    pub config_btn: Option<[f32; 4]>,
    pub tree_btn: Option<[f32; 4]>,
    /// Left edge of the right-hand sidebar.
    pub right_panel_left: Option<f32>,
}

impl SidebarManagerLayout {
    /// All rectangles EMI occupies, reported in `screen_exclusion_areas`.
    pub fn exclusion_areas(&self) -> Vec<[f32; 4]> {
        let mut out = Vec::with_capacity(self.panels.len() + 3);
        for p in &self.panels {
            if p.kind != SidebarType::Empty || p.header.is_some() {
                out.push(p.panel);
            }
        }
        if let Some(sb) = self.search_box {
            out.push(sb);
        }
        if let Some(b) = self.config_btn {
            out.push(b);
        }
        if let Some(b) = self.tree_btn {
            out.push(b);
        }
        out
    }

    pub fn panel(&self, side: SidebarSide) -> Option<&SidebarPanelLayout> {
        self.panels.iter().find(|p| p.side == side)
    }
}

/// Hit-test target inside `SidebarManagerLayout`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarHit {
    ConfigButton,
    TreeButton,
    SearchBox,
    PrevPage(SidebarSide),
    NextPage(SidebarSide),
    CycleType(SidebarSide),
    Slot { side: SidebarSide, kind: SidebarType, subpanel: Option<usize>, index: usize },
    PanelBody(SidebarSide),
    Outside,
}

fn rects_overlap_y(y0: f32, y1: f32, r: [f32; 4]) -> bool {
    r[2] > 0.0 && r[3] > 0.0 && y0 < r[1] + r[3] && y1 > r[1]
}

fn rects_overlap_x(x0: f32, x1: f32, r: [f32; 4]) -> bool {
    r[2] > 0.0 && r[3] > 0.0 && x0 < r[0] + r[2] && x1 > r[0]
}

/// Exact `SidebarTheme.horizontalPadding` / `verticalPadding` (`SidebarTheme.java`).
pub fn theme_pad(theme: SidebarTheme) -> f32 {
    match theme {
        SidebarTheme::Vanilla => 9.0,
        SidebarTheme::Modern | SidebarTheme::Transparent => 0.0,
    }
}

/// Compute layout for all configured EMI sidebars, the search box, and bottom corner buttons.
pub fn compute_sidebar_manager_layout(
    cfg: &EmiConfig,
    runtime: &SidebarManagerState,
    counts: SidebarCounts,
    _has_active_tree: bool,
    screen_w: f32,
    screen_h: f32,
    container_rect: [f32; 4],
    exclusions: &[[f32; 4]],
) -> SidebarManagerLayout {
    if !cfg.enabled || screen_w < 160.0 || screen_h < 90.0 {
        return SidebarManagerLayout {
            panels: Vec::new(),
            search_box: None,
            config_btn: None,
            tree_btn: None,
            right_panel_left: None,
        };
    }

    // Exact `EmiScreenManager.positionEmiButtons`: both `emi` and `tree` are visible whenever EMI
    // is enabled (`ButtonVisibility.AUTO.resolve(!isDisabled()) == true`).
    let show_config = cfg.emi_config_button_visibility.visible(true);
    let show_tree = cfg.recipe_tree_button_visibility.visible(true);
    let corner_reserved_h = if (show_config || show_tree) && cfg.emi_buttons_anchor == EmiButtonAnchor::BottomLeft {
        CORNER_BTN + 4.0
    } else {
        0.0
    };
    let search_centered = cfg.center_search_bar && cfg.search_sidebar != SidebarSide::None;

    let mut panels = Vec::new();
    let mut right_panel_left = None;

    for side in [SidebarSide::Left, SidebarSide::Right, SidebarSide::Top, SidebarSide::Bottom] {
        let sb_cfg = cfg.sidebar(side);
        let sb_state = runtime.side(side);
        let Some(kind) = sb_state.active_type(sb_cfg) else {
            continue;
        };
        let search_attached_here = !search_centered && cfg.search_sidebar == side;
        let extra_bottom = if side == SidebarSide::Left {
            corner_reserved_h + if search_attached_here { SEARCH_H + 3.0 } else { 0.0 }
        } else if search_attached_here {
            SEARCH_H + 5.0
        } else {
            0.0
        };

        if let Some(panel_layout) = compute_one_sidebar(
            side,
            kind,
            sb_cfg,
            sb_state,
            counts,
            screen_w,
            screen_h,
            container_rect,
            exclusions,
            extra_bottom,
            search_centered,
        ) {
            if side == SidebarSide::Right {
                right_panel_left = Some(panel_layout.panel[0]);
            }
            panels.push(panel_layout);
        }
    }

    // Exact `EmiScreenManager.addWidgets` search box placement (`160x18` centered at `height - 21`,
    // or matching the search sidebar width/x).
    let min_center_x = if cfg.emi_buttons_anchor == EmiButtonAnchor::BottomLeft {
        if show_config && show_tree {
            46.0
        } else if show_config || show_tree {
            24.0
        } else {
            2.0
        }
    } else {
        2.0
    };
    let search_box = if cfg.search_sidebar == SidebarSide::None {
        None
    } else if search_centered {
        let sw = 160.0_f32.min((screen_w - 100.0).max(80.0));
        let sx = ((screen_w - sw) / 2.0).floor().max(min_center_x);
        let sy = (screen_h - 21.0).floor();
        Some([sx, sy, sw, SEARCH_H])
    } else if let Some(target) = panels.iter().find(|p| p.side == cfg.search_sidebar) {
        let sw = target.grid_rect[2].max(72.0);
        let sx = target.grid_rect[0].clamp(2.0, (screen_w - sw - 2.0).max(2.0));
        let sy = if cfg.search_sidebar == SidebarSide::Left && corner_reserved_h > 0.0 {
            (screen_h - 42.0).floor()
        } else {
            (screen_h - 21.0).floor()
        };
        Some([sx, sy, sw, SEARCH_H])
    } else {
        let sw = 160.0_f32.min((screen_w - 100.0).max(80.0));
        Some([((screen_w - sw) / 2.0).floor(), (screen_h - 21.0).floor(), sw, SEARCH_H])
    };

    // Exact `EmiScreenManager.positionEmiButtons` (`EmiScreenManager.java:960-995`).
    let total_w = (if show_config { CORNER_BTN } else { 0.0 })
        + (if show_tree { CORNER_BTN } else { 0.0 })
        + (if show_config && show_tree { 2.0 } else { 0.0 });
    let (mut bx, mut by) = match cfg.emi_buttons_anchor {
        EmiButtonAnchor::SearchLeft => {
            if let Some(sb) = search_box {
                (sb[0] - total_w - 2.0, sb[1])
            } else {
                (2.0, screen_h - CORNER_BTN - 2.0)
            }
        }
        EmiButtonAnchor::SearchRight => {
            if let Some(sb) = search_box {
                (sb[0] + sb[2] + 2.0, sb[1])
            } else {
                (2.0, screen_h - CORNER_BTN - 2.0)
            }
        }
        EmiButtonAnchor::TopLeft => {
            let x = panels
                .iter()
                .find(|p| p.side == SidebarSide::Left)
                .map_or(2.0, |p| p.grid_rect[0] + p.grid_rect[2] + 2.0);
            (x, 2.0)
        }
        EmiButtonAnchor::TopRight => {
            let x = panels
                .iter()
                .find(|p| p.side == SidebarSide::Right)
                .map_or(screen_w - total_w - 2.0, |p| p.grid_rect[0] - total_w - 2.0);
            (x, 2.0)
        }
        EmiButtonAnchor::BottomLeft => (2.0, screen_h - CORNER_BTN - 2.0),
        EmiButtonAnchor::BottomRight => (screen_w - total_w - 2.0, screen_h - CORNER_BTN - 2.0),
    };
    bx += cfg.emi_buttons_offset[0].clamp(-2048, 2048) as f32;
    by += cfg.emi_buttons_offset[1].clamp(-2048, 2048) as f32;
    bx = bx.clamp(0.0, (screen_w - total_w.max(CORNER_BTN)).max(0.0)).floor();
    by = by.clamp(0.0, (screen_h - CORNER_BTN).max(0.0)).floor();
    let config_btn = show_config.then_some([bx, by, CORNER_BTN, CORNER_BTN]);
    let tree_x = bx + if show_config { CORNER_BTN + 2.0 } else { 0.0 };
    let tree_btn = show_tree.then_some([tree_x, by, CORNER_BTN, CORNER_BTN]);

    SidebarManagerLayout { panels, search_box, config_btn, tree_btn, right_panel_left }
}

#[allow(clippy::too_many_arguments)]
fn compute_one_sidebar(
    side: SidebarSide,
    kind: SidebarType,
    cfg: &SidebarConfig,
    state: &SidebarSideState,
    counts: SidebarCounts,
    screen_w: f32,
    screen_h: f32,
    container_rect: [f32; 4],
    exclusions: &[[f32; 4]],
    extra_bottom: f32,
    search_centered: bool,
) -> Option<SidebarPanelLayout> {
    let theme = if kind == SidebarType::Chess { SidebarTheme::Modern } else { cfg.theme };
    let pad = theme_pad(theme);
    let [m_top, m_right, m_bottom, m_left] =
        [cfg.margins[0] as f32, cfg.margins[1] as f32, cfg.margins[2] as f32, cfg.margins[3] as f32];

    // Exact `EmiScreenManager.recalculate` bounds (`left = max(36, bounds.left)`, `right = min(w-36, bounds.right)`).
    let left_edge = container_rect[0].max(SLOT_SIZE * 2.0);
    let right_edge = (container_rect[0] + container_rect[2]).min(screen_w - SLOT_SIZE * 2.0);

    let (mut x0, mut y0, mut x1, mut y1) = match side {
        SidebarSide::Left => (m_left, m_top, left_edge - m_right, screen_h - m_bottom - extra_bottom),
        SidebarSide::Right => (right_edge + m_left, m_top, screen_w - m_right, screen_h - m_bottom - extra_bottom),
        SidebarSide::Top => (m_left, m_top, screen_w - m_right, container_rect[1] - m_bottom),
        SidebarSide::Bottom => (
            m_left,
            container_rect[1] + container_rect[3] + m_top,
            screen_w - m_right,
            screen_h - m_bottom - if search_centered { SEARCH_H + 5.0 } else { 0.0 },
        ),
        SidebarSide::None => return None,
    };

    // Respect exclusion areas (vanilla Recipe Book, active potion effects, Creative tabs, etc.).
    for &ex in exclusions {
        match side {
            SidebarSide::Left => {
                if rects_overlap_y(y0, y1, ex) && ex[0] < container_rect[0] && ex[0] + ex[2] > x0 {
                    if ex[0] <= x0 + 4.0 {
                        x0 = (ex[0] + ex[2] + 2.0).max(x0);
                    } else {
                        x1 = x1.min(ex[0] - 2.0);
                    }
                }
            }
            SidebarSide::Right => {
                if rects_overlap_y(y0, y1, ex) && ex[0] + ex[2] > container_rect[0] + container_rect[2] && ex[0] < x1 {
                    if ex[0] + ex[2] >= x1 - 4.0 {
                        x1 = x1.min(ex[0] - 2.0);
                    } else {
                        x0 = x0.max(ex[0] + ex[2] + 2.0);
                    }
                }
            }
            SidebarSide::Top => {
                if rects_overlap_x(x0, x1, ex) && ex[1] < container_rect[1] && ex[1] + ex[3] > y0 {
                    y1 = y1.min(ex[1] - 2.0);
                }
            }
            SidebarSide::Bottom => {
                if rects_overlap_x(x0, x1, ex) && ex[1] + ex[3] > container_rect[1] + container_rect[3] && ex[1] < y1 {
                    y0 = y0.max(ex[1] + ex[3] + 2.0);
                }
            }
            SidebarSide::None => {}
        }
    }

    let x_min = x0 + pad;
    let x_max = x1 - pad;
    let y_min = y0 + pad;
    let y_max = y1 - pad;
    let x_span = x_max - x_min;
    let y_span = y_max - y_min;

    let min_cols = if kind == SidebarType::Chess { 8 } else { 2 };
    let desired_max_cols = if kind == SidebarType::Chess { 8 } else { (cfg.columns as usize).max(1) };
    let max_cols = ((x_span / SLOT_SIZE).floor().max(0.0) as usize).min(desired_max_cols);
    if max_cols < min_cols {
        return None;
    }

    let show_header = cfg.header == HeaderType::Visible;
    let header_offset = if show_header { HEADER_H } else { 0.0 };

    // Reserve rows for subpanels (`EmiScreenManager.java:290-294`).
    let mut sub_specs: Vec<(usize, SidebarType, usize)> = Vec::new();
    let mut sub_reserved_h = 0.0_f32;
    let mut avail_rows_budget = cfg.rows as usize;
    if kind != SidebarType::Chess {
        let total_fit_rows = ((y_span - header_offset) / SLOT_SIZE).floor().max(0.0) as usize;
        let mut remaining_fit = total_fit_rows;
        for (si, sub) in cfg.subpanels.iter().enumerate() {
            let need_rows = (sub.rows as usize).clamp(1, 12);
            let sub_h = need_rows as f32 * SLOT_SIZE + SUBPANEL_SEPARATOR_SIZE;
            if remaining_fit > need_rows && y_span - header_offset - sub_reserved_h - sub_h >= SLOT_SIZE {
                sub_specs.push((si, sub.kind, need_rows));
                sub_reserved_h += sub_h;
                remaining_fit = remaining_fit.saturating_sub(need_rows);
                avail_rows_budget = avail_rows_budget.saturating_sub(need_rows);
            }
        }
    }

    let max_main_rows = (((y_span - header_offset - sub_reserved_h) / SLOT_SIZE).floor().max(0.0) as usize)
        .min(if kind == SidebarType::Chess { 8 } else { avail_rows_budget.max(1) });
    if max_main_rows == 0 || (kind == SidebarType::Chess && max_main_rows < 8) {
        return None;
    }

    let columns = if kind == SidebarType::Chess { 8 } else { max_cols };
    let used_rows = if kind == SidebarType::Chess { 8 } else { max_main_rows };
    let item_count = counts.count_for(kind);
    let per_page = (columns * used_rows).max(1);
    let page_count =
        if kind == SidebarType::Empty || kind == SidebarType::Chess { 1 } else { item_count.div_ceil(per_page).max(1) };
    let page = wrap_index(state.page as isize, page_count);
    let start = page * per_page;
    let end = if kind == SidebarType::Empty { 0 } else { (start + per_page).min(item_count) };

    let grid_w = columns as f32 * SLOT_SIZE;
    let main_grid_h = used_rows as f32 * SLOT_SIZE;

    // Exact `EmiScreenManager.java:340-354` alignment for `tx` and `ty`.
    let hl = x_min;
    let hr = (x_max - grid_w).max(hl);
    let cx = (x0 + x1) / 2.0;
    let tx = match cfg.align_h {
        HorizontalAlign::Left => hl,
        HorizontalAlign::Center => (cx - grid_w / 2.0).clamp(hl, hr),
        HorizontalAlign::Right => hr,
    }
    .floor();

    let vt = y_min + header_offset;
    let vb = (y_max - main_grid_h - sub_reserved_h).max(vt);
    let cy = (y0 + y1) / 2.0;
    let ty = match cfg.align_v {
        VerticalAlign::Top => vt,
        VerticalAlign::Center => (cy - (main_grid_h + sub_reserved_h) / 2.0 + header_offset / 2.0).clamp(vt, vb),
        VerticalAlign::Bottom => vb,
    }
    .floor();

    let total_grid_h = main_grid_h + sub_reserved_h;
    let panel = [tx - pad, ty - pad - header_offset, grid_w + pad * 2.0, total_grid_h + pad * 2.0 + header_offset];
    let grid_rect = [tx, ty, grid_w, main_grid_h];

    // Exact `SidebarPanel.updateWidgetPosition` & `drawHeader` (`EmiScreenManager.java:1654-1700`).
    let (header, prev_btn, next_btn, cycle_btn, scroll_track, scroll_bar) = if show_header {
        let h_rect = [tx, ty - HEADER_H, grid_w, HEADER_H];
        let prev = [tx, ty - HEADER_H, 16.0, 16.0];
        let next = [tx + grid_w - 16.0, ty - HEADER_H, 16.0, 16.0];
        let cycle = (columns >= 3).then_some([tx + 18.0, ty - HEADER_H - 1.0, 16.0, 16.0]);
        let (track, bar) = if page_count > 1 && columns > 2 {
            let sl = tx + 18.0;
            let sw = (grid_w - 36.0).max(4.0);
            let sy = ty - 4.0;
            let seg_w = (sw / page_count as f32).floor().max(1.0);
            let seg_x = if page == page_count - 1 {
                sl + sw - seg_w
            } else {
                sl + (sw * page as f32 / page_count as f32).floor()
            };
            (Some([sl, sy, sw, 2.0]), Some([seg_x, sy, seg_w, 2.0]))
        } else {
            (None, None)
        };
        (Some(h_rect), Some(prev), Some(next), cycle, track, bar)
    } else {
        (None, None, None, None, None, None)
    };

    let mut slots = Vec::with_capacity(end.saturating_sub(start));
    if kind == SidebarType::Chess {
        for sq in 0..64 {
            let sx = tx + (sq % 8) as f32 * SLOT_SIZE;
            let sy = ty + (sq / 8) as f32 * SLOT_SIZE;
            slots.push(SidebarSlotLayout {
                index: sq,
                rect: [sx, sy, SLOT_SIZE, SLOT_SIZE],
                item_pos: [sx + 1.0, sy + 1.0],
            });
        }
    } else {
        for (local, idx) in (start..end).enumerate() {
            let col = local % columns;
            let row = local / columns;
            let sx = tx + col as f32 * SLOT_SIZE;
            let sy = ty + row as f32 * SLOT_SIZE;
            slots.push(SidebarSlotLayout {
                index: idx,
                rect: [sx, sy, SLOT_SIZE, SLOT_SIZE],
                item_pos: [sx + 1.0, sy + 1.0],
            });
        }
    }

    // Lay out subpanels below main grid (`EmiScreenManager.java:1624-1628`).
    let mut subpanels = Vec::with_capacity(sub_specs.len());
    let mut sub_y = ty + main_grid_h;
    for (si, sub_kind, sub_rows) in sub_specs {
        let sg_y = sub_y + SUBPANEL_SEPARATOR_SIZE;
        let sep_y = sg_y - 2.0;
        let sub_count = counts.count_for(sub_kind);
        let sub_per_page = (columns * sub_rows).max(1);
        let sub_page_count = sub_count.div_ceil(sub_per_page).max(1);
        let raw_sub_page = state.subpanel_pages.get(si).copied().unwrap_or(0);
        let sub_page = wrap_index(raw_sub_page as isize, sub_page_count);
        let sub_start = sub_page * sub_per_page;
        let sub_end = (sub_start + sub_per_page).min(sub_count);
        let mut sub_slots = Vec::with_capacity(sub_end.saturating_sub(sub_start));
        for (local, idx) in (sub_start..sub_end).enumerate() {
            let col = local % columns;
            let row = local / columns;
            let sx = tx + col as f32 * SLOT_SIZE;
            let sy = sg_y + row as f32 * SLOT_SIZE;
            sub_slots.push(SidebarSlotLayout {
                index: idx,
                rect: [sx, sy, SLOT_SIZE, SLOT_SIZE],
                item_pos: [sx + 1.0, sy + 1.0],
            });
        }
        let sub_h = sub_rows as f32 * SLOT_SIZE;
        subpanels.push(SubpanelLayout {
            subpanel_index: si,
            kind: sub_kind,
            separator_y: sep_y,
            rect: [tx, sg_y, grid_w, sub_h],
            rows: sub_rows,
            page: sub_page,
            page_count: sub_page_count,
            slots: sub_slots,
        });
        sub_y = sg_y + sub_h;
    }

    Some(SidebarPanelLayout {
        side,
        kind,
        theme,
        has_multiple_types: cfg.pages.len() > 1,
        panel,
        grid_rect,
        header,
        prev_btn,
        next_btn,
        cycle_btn,
        scroll_track,
        scroll_bar,
        page,
        page_count,
        columns,
        rows: used_rows,
        slots,
        subpanels,
    })
}

/// Hit-test `(mx, my)` against all sidebars, search bar, and bottom corner buttons.
pub fn hit_test_sidebar_manager(layout: &SidebarManagerLayout, mx: f32, my: f32) -> SidebarHit {
    if layout.config_btn.is_some_and(|r| rect_contains(r, mx, my)) {
        return SidebarHit::ConfigButton;
    }
    if layout.tree_btn.is_some_and(|r| rect_contains(r, mx, my)) {
        return SidebarHit::TreeButton;
    }
    if layout.search_box.is_some_and(|r| rect_contains(r, mx, my)) {
        return SidebarHit::SearchBox;
    }
    for panel in &layout.panels {
        if panel.cycle_btn.is_some_and(|r| rect_contains(r, mx, my)) {
            return SidebarHit::CycleType(panel.side);
        }
        if panel.prev_btn.is_some_and(|r| rect_contains(r, mx, my)) {
            return SidebarHit::PrevPage(panel.side);
        }
        if panel.next_btn.is_some_and(|r| rect_contains(r, mx, my)) {
            return SidebarHit::NextPage(panel.side);
        }
        if !rect_contains(panel.panel, mx, my) {
            continue;
        }
        for slot in &panel.slots {
            if rect_contains(slot.rect, mx, my) {
                return SidebarHit::Slot { side: panel.side, kind: panel.kind, subpanel: None, index: slot.index };
            }
        }
        for sub in &panel.subpanels {
            for slot in &sub.slots {
                if rect_contains(slot.rect, mx, my) {
                    return SidebarHit::Slot {
                        side: panel.side,
                        kind: sub.kind,
                        subpanel: Some(sub.subpanel_index),
                        index: slot.index,
                    };
                }
            }
        }
        return SidebarHit::PanelBody(panel.side);
    }
    SidebarHit::Outside
}

/// Exact GUI bounds (`[x, y, 20, 18]`) of the vanilla green recipe book toggle button in Horizon's
/// Survival Inventory, Crafting Table, Furnace, Blast Furnace, and Smoker screens.
pub fn recipe_book_button_rect(
    screen_id: &str,
    menu_id: Option<&str>,
    container_left: f32,
    screen_h: f32,
) -> Option<[f32; 4]> {
    let mid = (screen_h / 2.0).floor();
    match (screen_id, menu_id) {
        ("inventory", None | Some("inventory")) => Some([container_left + 104.0, mid - 22.0, 20.0, 18.0]),
        (_, Some("minecraft:crafting")) => Some([container_left + 5.0, mid - 49.0, 20.0, 18.0]),
        (_, Some("minecraft:furnace" | "minecraft:blast_furnace" | "minecraft:smoker")) => {
            Some([container_left + 20.0, mid - 49.0, 20.0, 18.0])
        }
        _ => None,
    }
}
