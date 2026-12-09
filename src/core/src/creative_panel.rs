//! Creative Mode Right-Hand Searchable Item Panel layout and hit testing.
//!
//! Because Horizon's built-in `native_panel` hides on `Screen::Creative` for third-party mods,
//! EMI draws its own full-featured right-hand searchable item list beside the creative inventory
//! using only public screen render & input hooks.

use crate::layout::{rect_contains, wrap_index, SLOT_SIZE};

const MARGIN_RIGHT: f32 = 4.0;
const MARGIN_TOP: f32 = 6.0;
const MARGIN_BOTTOM: f32 = 6.0;
const GAP_TO_WINDOW: f32 = 8.0;
const PANEL_PAD: f32 = 4.0;
const HEADER_H: f32 = 16.0;
const SEARCH_H: f32 = 16.0;
const MIN_COLS: usize = 2;
const MAX_COLS: usize = 10;

/// One item slot inside the creative right-hand item panel.
#[derive(Clone, Debug, PartialEq)]
pub struct CreativeSlotLayout {
    /// Index into `State::shown`.
    pub index: usize,
    pub rect: [f32; 4],
    pub item_pos: [f32; 2],
}

/// Complete computed geometry for one frame of the creative right-hand item panel.
#[derive(Clone, Debug, PartialEq)]
pub struct CreativePanelLayout {
    pub panel: [f32; 4],
    pub header: [f32; 4],
    pub prev_btn: [f32; 4],
    pub next_btn: [f32; 4],
    pub search_box: [f32; 4],
    pub page: usize,
    pub page_count: usize,
    pub columns: usize,
    pub rows: usize,
    pub slots: Vec<CreativeSlotLayout>,
}

/// Hit target under the cursor inside `CreativePanelLayout`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CreativePanelHit {
    PrevPage,
    NextPage,
    SearchBox,
    Slot(usize),
    Body,
    Outside,
}

/// Compute the right-hand searchable item panel beside Horizon's Creative Inventory screen.
///
/// `creative_right` is the right edge of the Creative Inventory window (`rect[0] + rect[2]`).
pub fn compute_creative_panel_layout(
    item_count: usize,
    active_page: usize,
    screen_w: f32,
    screen_h: f32,
    creative_rect: [f32; 4],
) -> Option<CreativePanelLayout> {
    if screen_w < 200.0 || screen_h < 90.0 {
        return None;
    }
    // Creative window is 198px wide in Horizon (`native_panel.rs:428`), centered on screen.
    let win_right = (creative_rect[0] + creative_rect[2].max(198.0)).max(screen_w / 2.0 + 99.0);
    let left_bound = win_right + GAP_TO_WINDOW;
    let right_bound = screen_w - MARGIN_RIGHT;
    let avail_w = right_bound - left_bound;
    let columns = (((avail_w - PANEL_PAD * 2.0) / SLOT_SIZE).floor().max(0.0) as usize).min(MAX_COLS);
    if columns < MIN_COLS {
        return None;
    }

    let top = MARGIN_TOP;
    let bottom = screen_h - MARGIN_BOTTOM;
    let avail_h = bottom - top;
    let grid_h_avail = avail_h - PANEL_PAD * 2.0 - HEADER_H - SEARCH_H - 6.0;
    let rows = (grid_h_avail / SLOT_SIZE).floor().max(0.0) as usize;
    if rows == 0 {
        return None;
    }

    let grid_w = columns as f32 * SLOT_SIZE;
    let panel_w = grid_w + PANEL_PAD * 2.0;
    let panel_x = (right_bound - panel_w).max(left_bound).floor();
    let panel_h = (bottom - top).floor();
    let panel = [panel_x, top, panel_w, panel_h];

    let header = [panel_x + PANEL_PAD, top + PANEL_PAD, grid_w, HEADER_H - 2.0];
    let prev_btn = [header[0], header[1], 12.0, 12.0];
    let next_btn = [header[0] + header[2] - 12.0, header[1], 12.0, 12.0];
    let search_box = [
        panel_x + PANEL_PAD,
        top + panel_h - PANEL_PAD - SEARCH_H,
        grid_w,
        SEARCH_H,
    ];

    let per_page = (columns * rows).max(1);
    let page_count = item_count.div_ceil(per_page).max(1);
    let page = wrap_index(active_page as isize, page_count);
    let start = page * per_page;
    let end = (start + per_page).min(item_count);

    let grid_x = panel_x + PANEL_PAD;
    let grid_y = top + PANEL_PAD + HEADER_H + 2.0;
    let mut slots = Vec::with_capacity(end - start);
    for (local, idx) in (start..end).enumerate() {
        let sx = grid_x + (local % columns) as f32 * SLOT_SIZE;
        let sy = grid_y + (local / columns) as f32 * SLOT_SIZE;
        slots.push(CreativeSlotLayout {
            index: idx,
            rect: [sx, sy, SLOT_SIZE, SLOT_SIZE],
            item_pos: [sx + 1.0, sy + 1.0],
        });
    }

    Some(CreativePanelLayout {
        panel,
        header,
        prev_btn,
        next_btn,
        search_box,
        page,
        page_count,
        columns,
        rows,
        slots,
    })
}

/// Hit-test `(mx, my)` against the creative right-hand item panel.
pub fn hit_test_creative_panel(layout: &CreativePanelLayout, mx: f32, my: f32) -> CreativePanelHit {
    if !rect_contains(layout.panel, mx, my) {
        return CreativePanelHit::Outside;
    }
    if rect_contains(layout.prev_btn, mx, my) {
        return CreativePanelHit::PrevPage;
    }
    if rect_contains(layout.next_btn, mx, my) {
        return CreativePanelHit::NextPage;
    }
    if rect_contains(layout.search_box, mx, my) {
        return CreativePanelHit::SearchBox;
    }
    for slot in &layout.slots {
        if rect_contains(slot.rect, mx, my) {
            return CreativePanelHit::Slot(slot.index);
        }
    }
    CreativePanelHit::Body
}
