//! Unified four-side EMI SidebarManager, search bar, and bottom corner buttons
//! (ported from `EmiScreenManager.java` & `ScreenSpace.java`, https://github.com/emilyploszaj/emi, MIT).
//!
//! Renders identically on Survival, Container, Workstation, and Creative screens:
//! - Left, Right, Top, Bottom sidebars with exclusion avoidance, margins, alignment, header, theme
//! - Multiple cyclable pages per sidebar (`Index`, `Craftables`, `Favorites`, `LookupHistory`,
//!   `CraftHistory`, `Empty`, `Chess`) + stacked subpanels
//! - Bottom-center or sidebar-attached Search Bar with inventory-highlight indicator
//! - Bottom-left `Config` (gear) and `Recipe Tree` buttons

use crate::config::{
    EmiConfig, HeaderType, HorizontalAlign, SidebarConfig, SidebarSide, SidebarTheme, SidebarType, VerticalAlign,
};
use crate::layout::{SLOT_SIZE, rect_contains, wrap_index};

const HEADER_H: f32 = 18.0;
const SEARCH_H: f32 = 18.0;
const CORNER_BTN: f32 = 20.0;
const SUBPANEL_GAP: f32 = 5.0;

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
    /// Outer exclusion bounding box including theme padding and header.
    pub panel: [f32; 4],
    pub header: Option<[f32; 4]>,
    pub prev_btn: Option<[f32; 4]>,
    pub next_btn: Option<[f32; 4]>,
    pub cycle_btn: Option<[f32; 4]>,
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
    /// Left edge of the right-hand sidebar (used to keep the right panel bright behind RecipeScreen).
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

fn theme_pad(theme: SidebarTheme) -> f32 {
    match theme {
        SidebarTheme::Vanilla => 7.0,
        SidebarTheme::Modern => 3.0,
        SidebarTheme::Transparent => 2.0,
    }
}

/// Compute layout for all configured EMI sidebars, the search box, and bottom corner buttons.
pub fn compute_sidebar_manager_layout(
    cfg: &EmiConfig,
    runtime: &SidebarManagerState,
    counts: SidebarCounts,
    has_active_tree: bool,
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

    // Bottom-left corner buttons (`EmiScreenManager`: config at x=2, tree at x=24).
    let show_config = cfg.emi_config_button_visibility.visible(true);
    let show_tree = cfg.recipe_tree_button_visibility.visible(has_active_tree);
    let config_btn = show_config.then_some([2.0, (screen_h - CORNER_BTN - 2.0).max(2.0), CORNER_BTN, CORNER_BTN]);
    let tree_x = if show_config { 2.0 + CORNER_BTN + 2.0 } else { 2.0 };
    let tree_btn = show_tree.then_some([tree_x, (screen_h - CORNER_BTN - 2.0).max(2.0), CORNER_BTN, CORNER_BTN]);

    // Reserve bottom strip for corner buttons and centered search bar.
    let corner_reserved_h = if show_config || show_tree { CORNER_BTN + 4.0 } else { 0.0 };
    let search_centered = cfg.center_search_bar
        && cfg.search_sidebar != SidebarSide::None
        && container_rect[1] + container_rect[3] + SEARCH_H + 6.0 <= screen_h;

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
            corner_reserved_h.max(if search_attached_here { SEARCH_H + 4.0 } else { 0.0 })
        } else if search_attached_here {
            SEARCH_H + 4.0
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

    // Place search box: centered under container window, or under the chosen search sidebar.
    let search_box = if cfg.search_sidebar == SidebarSide::None {
        None
    } else if search_centered {
        let sw = container_rect[2].clamp(120.0, 200.0);
        let sx = ((screen_w - sw) / 2.0).floor().max(if show_tree { tree_x + CORNER_BTN + 4.0 } else { 4.0 });
        let sy = (screen_h - SEARCH_H - 3.0).floor();
        Some([sx, sy, sw, SEARCH_H])
    } else if let Some(target) = panels.iter().find(|p| p.side == cfg.search_sidebar) {
        let sw = target.panel[2].max(80.0);
        let sx = target.panel[0].clamp(2.0, (screen_w - sw - 2.0).max(2.0));
        let sy = (screen_h - SEARCH_H - 3.0).floor();
        Some([sx, sy, sw, SEARCH_H])
    } else {
        // Fallback: bottom-right compact search bar so search never disappears.
        let sw = 120.0_f32.min(screen_w - 60.0);
        Some([(screen_w - sw - 4.0).max(2.0), (screen_h - SEARCH_H - 3.0).floor(), sw, SEARCH_H])
    };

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
    let pad = theme_pad(cfg.theme);
    let [m_top, m_right, m_bottom, m_left] =
        [cfg.margins[0] as f32, cfg.margins[1] as f32, cfg.margins[2] as f32, cfg.margins[3] as f32];

    // Available bounding rectangle for this side.
    let (mut x0, mut y0, mut x1, mut y1) = match side {
        SidebarSide::Left => (
            m_left.max(2.0),
            m_top.max(2.0),
            (container_rect[0] - 6.0 - m_right).min(screen_w * 0.45),
            screen_h - m_bottom.max(2.0) - extra_bottom,
        ),
        SidebarSide::Right => (
            (container_rect[0] + container_rect[2] + 6.0 + m_left).max(screen_w * 0.55),
            m_top.max(2.0),
            screen_w - m_right.max(2.0),
            screen_h - m_bottom.max(2.0) - extra_bottom,
        ),
        SidebarSide::Top => (
            container_rect[0].max(m_left),
            m_top.max(2.0),
            (container_rect[0] + container_rect[2]).min(screen_w - m_right),
            container_rect[1] - 4.0 - m_bottom,
        ),
        SidebarSide::Bottom => (
            container_rect[0].max(m_left),
            container_rect[1] + container_rect[3] + 4.0 + m_top,
            (container_rect[0] + container_rect[2]).min(screen_w - m_right),
            screen_h - m_bottom - if search_centered { SEARCH_H + 6.0 } else { 2.0 },
        ),
        SidebarSide::None => return None,
    };

    // Respect exclusion areas (vanilla Recipe Book, active potion effects, Creative tabs, etc.).
    for &ex in exclusions {
        match side {
            SidebarSide::Left => {
                if rects_overlap_y(y0, y1, ex) && ex[0] < container_rect[0] && ex[0] + ex[2] > x0 {
                    if ex[0] <= x0 + 4.0 {
                        x0 = (ex[0] + ex[2] + 4.0).max(x0);
                    } else {
                        x1 = x1.min(ex[0] - 4.0);
                    }
                }
            }
            SidebarSide::Right => {
                if rects_overlap_y(y0, y1, ex) && ex[0] + ex[2] > container_rect[0] + container_rect[2] && ex[0] < x1 {
                    if ex[0] + ex[2] >= x1 - 4.0 {
                        x1 = x1.min(ex[0] - 4.0);
                    } else {
                        x0 = x0.max(ex[0] + ex[2] + 4.0);
                    }
                }
            }
            SidebarSide::Top => {
                if rects_overlap_x(x0, x1, ex) && ex[1] < container_rect[1] && ex[1] + ex[3] > y0 {
                    y1 = y1.min(ex[1] - 4.0);
                }
            }
            SidebarSide::Bottom => {
                if rects_overlap_x(x0, x1, ex) && ex[1] + ex[3] > container_rect[1] + container_rect[3] && ex[1] < y1 {
                    y0 = y0.max(ex[1] + ex[3] + 4.0);
                }
            }
            SidebarSide::None => {}
        }
    }

    let avail_w = x1 - x0;
    let avail_h = y1 - y0;
    let max_fit_cols = ((avail_w - pad * 2.0) / SLOT_SIZE).floor().max(0.0) as usize;
    let min_cols = if kind == SidebarType::Chess { 8 } else { 2 };
    let desired_max_cols = if kind == SidebarType::Chess { 8 } else { (cfg.columns as usize).max(1) };
    let max_cols = max_fit_cols.min(desired_max_cols);
    if max_cols < min_cols {
        return None;
    }

    let show_header = cfg.header == HeaderType::Visible && (kind != SidebarType::Empty || cfg.pages.len() > 1);
    let header_space = if show_header { HEADER_H + 2.0 } else { 0.0 };
    let max_fit_rows = ((avail_h - pad * 2.0 - header_space) / SLOT_SIZE).floor().max(0.0) as usize;
    if max_fit_rows == 0 {
        return None;
    }

    // Reserve rows for subpanels if space allows.
    let mut sub_specs: Vec<(usize, SidebarType, usize)> = Vec::new();
    let mut sub_reserved_h = 0.0_f32;
    let mut remaining_rows = max_fit_rows;
    if kind != SidebarType::Chess {
        for (si, sub) in cfg.subpanels.iter().enumerate() {
            let need_rows = (sub.rows as usize).clamp(1, 12);
            let sub_h = SUBPANEL_GAP + need_rows as f32 * SLOT_SIZE;
            if remaining_rows > need_rows + 1
                && avail_h - pad * 2.0 - header_space - sub_reserved_h - sub_h >= SLOT_SIZE
            {
                sub_specs.push((si, sub.kind, need_rows));
                sub_reserved_h += sub_h;
                remaining_rows = remaining_rows.saturating_sub(need_rows + 1);
            }
        }
    }

    let item_count = counts.count_for(kind);
    let max_main_rows = (((avail_h - pad * 2.0 - header_space - sub_reserved_h) / SLOT_SIZE).floor().max(0.0) as usize)
        .min(if kind == SidebarType::Chess { 8 } else { (cfg.rows as usize).max(1) });
    if max_main_rows == 0 || (kind == SidebarType::Chess && max_main_rows < 8) {
        return None;
    }

    // For empty Favorites (with no other pages and no subpanels), hide cleanly so survival inventory stays uncluttered.
    if kind == SidebarType::Favorites && item_count == 0 && cfg.pages.len() == 1 && sub_specs.is_empty() {
        return None;
    }

    // Determine actual columns & rows (shrink-wrap small panels like Favorites, fill full width for Index/Craftables).
    let (columns, used_rows) = if kind == SidebarType::Chess {
        (8, 8)
    } else if kind == SidebarType::Empty {
        (max_cols.min(4).max(2), 0)
    } else if kind == SidebarType::Favorites && sub_specs.is_empty() && item_count < max_cols * max_main_rows {
        let cols = if cfg.pages.len() > 1 {
            item_count.clamp(3.min(max_cols), max_cols)
        } else {
            item_count.clamp(min_cols.min(max_cols), max_cols)
        };
        let rows = item_count.div_ceil(cols).clamp(1, max_main_rows);
        (cols, rows)
    } else {
        (max_cols, max_main_rows)
    };

    let per_page = (columns * used_rows.max(1)).max(1);
    let page_count =
        if kind == SidebarType::Empty || kind == SidebarType::Chess { 1 } else { item_count.div_ceil(per_page).max(1) };
    let page = wrap_index(state.page as isize, page_count);
    let start = page * per_page;
    let end = if kind == SidebarType::Empty { 0 } else { (start + per_page).min(item_count) };

    let grid_w = columns as f32 * SLOT_SIZE;
    let main_grid_h = used_rows as f32 * SLOT_SIZE;
    let panel_w = (grid_w + pad * 2.0).max(if show_header { 68.0 } else { 0.0 }).min(avail_w);
    let panel_h = (pad * 2.0 + header_space + main_grid_h + sub_reserved_h).min(avail_h).max(header_space + pad * 2.0);

    let panel_x = match cfg.align_h {
        HorizontalAlign::Left => x0,
        HorizontalAlign::Center => x0 + ((avail_w - panel_w) / 2.0).floor().max(0.0),
        HorizontalAlign::Right => (x1 - panel_w).max(x0),
    }
    .floor();
    let panel_y = match cfg.align_v {
        VerticalAlign::Top => y0,
        VerticalAlign::Center => y0 + ((avail_h - panel_h) / 2.0).floor().max(0.0),
        VerticalAlign::Bottom => (y1 - panel_h).max(y0),
    }
    .floor();
    let panel = [panel_x, panel_y, panel_w, panel_h];

    let (header, prev_btn, next_btn, cycle_btn, scroll_bar) = if show_header {
        let hx = panel_x + pad;
        let hy = panel_y + pad;
        let hw = (panel_w - pad * 2.0).max(36.0);
        let h_rect = [hx, hy, hw, HEADER_H - 2.0];
        let prev = [hx, hy + 1.0, 12.0, 12.0];
        let next = [hx + hw - 12.0, hy + 1.0, 12.0, 12.0];
        // Center header area cycles sidebar page types when multiple pages are configured.
        let cycle = (cfg.pages.len() > 1).then_some([hx + 14.0, hy + 1.0, (hw - 28.0).max(12.0), 12.0]);
        let bar = if page_count > 1 {
            let seg_w = (hw / page_count as f32).max(6.0);
            let seg_x = hx + (page as f32 / page_count as f32) * (hw - seg_w);
            Some([seg_x, hy + HEADER_H - 3.0, seg_w, 2.0])
        } else {
            None
        };
        (Some(h_rect), Some(prev), Some(next), cycle, bar)
    } else {
        (None, None, None, None, None)
    };

    let grid_x = panel_x + ((panel_w - grid_w) / 2.0).floor();
    let grid_y = panel_y + pad + header_space;

    let mut slots = Vec::with_capacity(end.saturating_sub(start));
    if kind == SidebarType::Chess {
        for sq in 0..64 {
            let sx = grid_x + (sq % 8) as f32 * SLOT_SIZE;
            let sy = grid_y + (sq / 8) as f32 * SLOT_SIZE;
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
            let sx = grid_x + col as f32 * SLOT_SIZE;
            let sy = grid_y + row as f32 * SLOT_SIZE;
            slots.push(SidebarSlotLayout {
                index: idx,
                rect: [sx, sy, SLOT_SIZE, SLOT_SIZE],
                item_pos: [sx + 1.0, sy + 1.0],
            });
        }
    }

    // Lay out subpanels below main grid.
    let mut subpanels = Vec::with_capacity(sub_specs.len());
    let mut sub_y = grid_y + main_grid_h;
    for (si, sub_kind, sub_rows) in sub_specs {
        let sep_y = sub_y + 2.0;
        let sg_y = sub_y + SUBPANEL_GAP;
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
            let sx = grid_x + col as f32 * SLOT_SIZE;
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
            rect: [grid_x, sg_y, grid_w, sub_h],
            page: sub_page,
            page_count: sub_page_count,
            slots: sub_slots,
        });
        sub_y = sg_y + sub_h;
    }

    Some(SidebarPanelLayout {
        side,
        kind,
        theme: cfg.theme,
        panel,
        header,
        prev_btn,
        next_btn,
        cycle_btn,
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
        if !rect_contains(panel.panel, mx, my) {
            continue;
        }
        if panel.prev_btn.is_some_and(|r| rect_contains(r, mx, my)) {
            return SidebarHit::PrevPage(panel.side);
        }
        if panel.next_btn.is_some_and(|r| rect_contains(r, mx, my)) {
            return SidebarHit::NextPage(panel.side);
        }
        if panel.cycle_btn.is_some_and(|r| rect_contains(r, mx, my)) {
            return SidebarHit::CycleType(panel.side);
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
