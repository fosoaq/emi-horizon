//! Dedicated left-hand Favourites Sidebar layout and hit testing.
//!
//! Mirrors EMI's left-hand `SidebarType.FAVORITES` panel (`EmiScreenManager.java`, MIT):
//! - Anchored on the left side of container and creative screens (`[4 .. container_left - 8]`).
//! - Automatically avoids screen exclusion areas (vanilla Recipe Book, active potion effects,
//!   mod overlays) so it never overlaps them.
//! - Paginates cleanly (`< 1 / N >`) when more favourites exist than fit vertically.

use crate::layout::{rect_contains, wrap_index, SLOT_SIZE};

const MARGIN_LEFT: f32 = 4.0;
const MARGIN_TOP: f32 = 6.0;
const MARGIN_BOTTOM: f32 = 6.0;
const GAP_TO_WINDOW: f32 = 8.0;
const PANEL_PAD: f32 = 4.0;
const HEADER_H: f32 = 16.0;
const MIN_COLS: usize = 2;
const MAX_COLS: usize = 6;

/// One item slot in the left-hand favourites sidebar.
#[derive(Clone, Debug, PartialEq)]
pub struct FavoriteSlotLayout {
    /// Index into `State::favorites`.
    pub index: usize,
    pub rect: [f32; 4],
    pub item_pos: [f32; 2],
}

/// Complete computed geometry for one frame of the left-hand favourites sidebar.
#[derive(Clone, Debug, PartialEq)]
pub struct FavoritesLayout {
    pub panel: [f32; 4],
    pub header: [f32; 4],
    pub prev_btn: Option<[f32; 4]>,
    pub next_btn: Option<[f32; 4]>,
    pub page: usize,
    pub page_count: usize,
    pub columns: usize,
    pub rows: usize,
    pub slots: Vec<FavoriteSlotLayout>,
}

/// Result of hit-testing a cursor point against `FavoritesLayout`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FavoritesHit {
    PrevPage,
    NextPage,
    Slot(usize),
    Body,
    Outside,
}

fn rects_overlap_y(y0: f32, y1: f32, r: [f32; 4]) -> bool {
    r[2] > 0.0 && r[3] > 0.0 && y0 < r[1] + r[3] && y1 > r[1]
}

/// Compute the left-hand Favourites Sidebar layout, returning `None` if there are no favourites
/// or not enough clear space to the left of `container_rect` (and `exclusions`).
pub fn compute_favorites_layout(
    favorites_count: usize,
    active_page: usize,
    screen_w: f32,
    screen_h: f32,
    container_rect: [f32; 4],
    exclusions: &[[f32; 4]],
) -> Option<FavoritesLayout> {
    if favorites_count == 0 || screen_w < 120.0 || screen_h < 64.0 {
        return None;
    }

    let top = MARGIN_TOP;
    let bottom = (screen_h - MARGIN_BOTTOM).max(top + HEADER_H + SLOT_SIZE + PANEL_PAD * 2.0);
    let mut right_bound = (container_rect[0] - GAP_TO_WINDOW).min(screen_w * 0.42);

    // Shrink right_bound around any left-side exclusion rects (e.g. vanilla Recipe Book).
    for &ex in exclusions {
        if !rects_overlap_y(top, bottom, ex) {
            continue;
        }
        // Only respect exclusions occupying space left of the container window.
        if ex[0] < container_rect[0] && ex[0] + ex[2] > MARGIN_LEFT {
            if ex[0] <= MARGIN_LEFT + 2.0 {
                // Exclusion hugs the far left edge; skip space behind it only if it's wide.
                let after = ex[0] + ex[2] + 4.0;
                if right_bound - after < (MIN_COLS as f32 * SLOT_SIZE + PANEL_PAD * 2.0) {
                    return None;
                }
            } else {
                right_bound = right_bound.min(ex[0] - 4.0);
            }
        }
    }

    let avail_w = right_bound - MARGIN_LEFT;
    let max_fit_cols = (((avail_w - PANEL_PAD * 2.0) / SLOT_SIZE).floor().max(0.0) as usize).min(MAX_COLS);
    if max_fit_cols < MIN_COLS {
        return None;
    }

    // Don't make the panel unnecessarily wide if the player only has 2-4 favourites,
    // while keeping at least `MIN_COLS` (2, or 3 when paginated so `< 1/N >` fits cleanly).
    let avail_h = bottom - top;
    let max_rows = (((avail_h - PANEL_PAD * 2.0 - HEADER_H - 2.0) / SLOT_SIZE).floor().max(0.0) as usize).max(1);

    let desired_cols = if favorites_count <= max_rows * MIN_COLS {
        favorites_count.clamp(MIN_COLS, max_fit_cols)
    } else {
        max_fit_cols
    };
    let columns = desired_cols.clamp(MIN_COLS, max_fit_cols);

    let per_page = (columns * max_rows).max(1);
    let page_count = favorites_count.div_ceil(per_page).max(1);
    let page = wrap_index(active_page as isize, page_count);
    let start = page * per_page;
    let end = (start + per_page).min(favorites_count);
    let shown_count = end - start;

    let used_rows = if page_count > 1 {
        max_rows
    } else {
        shown_count.div_ceil(columns).clamp(1, max_rows)
    };

    let grid_w = columns as f32 * SLOT_SIZE;
    let panel_w = (grid_w + PANEL_PAD * 2.0).max(avail_w.min(76.0));
    let panel_h = PANEL_PAD * 2.0 + HEADER_H + 2.0 + used_rows as f32 * SLOT_SIZE;
    let panel = [MARGIN_LEFT, top, panel_w, panel_h];

    let header = [panel[0] + PANEL_PAD, panel[1] + PANEL_PAD, panel_w - PANEL_PAD * 2.0, HEADER_H - 2.0];
    let (prev_btn, next_btn) = if page_count > 1 {
        (
            Some([header[0], header[1], 12.0, 12.0]),
            Some([header[0] + header[2] - 12.0, header[1], 12.0, 12.0]),
        )
    } else {
        (None, None)
    };

    let grid_x = panel[0] + ((panel_w - grid_w) / 2.0).floor();
    let grid_y = panel[1] + PANEL_PAD + HEADER_H + 2.0;

    let mut slots = Vec::with_capacity(shown_count);
    for (local, idx) in (start..end).enumerate() {
        let sx = grid_x + (local % columns) as f32 * SLOT_SIZE;
        let sy = grid_y + (local / columns) as f32 * SLOT_SIZE;
        slots.push(FavoriteSlotLayout {
            index: idx,
            rect: [sx, sy, SLOT_SIZE, SLOT_SIZE],
            item_pos: [sx + 1.0, sy + 1.0],
        });
    }

    Some(FavoritesLayout {
        panel,
        header,
        prev_btn,
        next_btn,
        page,
        page_count,
        columns,
        rows: used_rows,
        slots,
    })
}

/// Hit-test a cursor position `(mx, my)` against the left-hand favourites sidebar.
pub fn hit_test_favorites(layout: &FavoritesLayout, mx: f32, my: f32) -> FavoritesHit {
    if !rect_contains(layout.panel, mx, my) {
        return FavoritesHit::Outside;
    }
    if layout.prev_btn.is_some_and(|r| rect_contains(r, mx, my)) {
        return FavoritesHit::PrevPage;
    }
    if layout.next_btn.is_some_and(|r| rect_contains(r, mx, my)) {
        return FavoritesHit::NextPage;
    }
    for slot in &layout.slots {
        if rect_contains(slot.rect, mx, my) {
            return FavoritesHit::Slot(slot.index);
        }
    }
    FavoritesHit::Body
}
