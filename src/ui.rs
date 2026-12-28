//! Pixel-accurate EMI Renderer using upstream MIT EMI texture sheets (`background.png`,
//! `buttons.png`, `widgets.png`, `dash.png`, `grid.png`, `pieces.png`), ported 1:1 from
//! `EmiRenderHelper.java`, `EmiScreenManager.java`, `RecipeScreen.java`, and `BoMScreen.java`
//! (https://github.com/emilyploszaj/emi, MIT).

use std::collections::{HashMap, HashSet};

use emi_core::bom::{
    BomReport, CraftState, DefaultRecipes, SyntheticFavorite, can_craft_recipe, compute_cost_per_batch, missing_slots,
};
use emi_core::chess::{ChessBoard, PieceKind, Side};
use emi_core::config::{EmiConfig, FluidUnit, HelpLevel, SidebarTheme, SidebarType};
use emi_core::layout::{
    BomLayout, DecorationLayout, HitTarget, RecipeBlockLayout, RecipeScreenState, ScreenLayout, SlotLayout,
    TreeNodeLayout, hit_test, rect_contains,
};
use emi_core::model::{FluidEntry, ItemEntry, StackKey, format_mod_name};
use emi_core::recipes::RecipeIndex;
use emi_core::sidebar::{SidebarHit, SidebarManagerLayout, SidebarPanelLayout, hit_test_sidebar_manager};
use mod_api::{ClientHost, DrawContext, ItemKey, ItemStack, Text};

use crate::recipes::{display_name, resolve_item_stack};
use crate::tr;

pub(crate) const TEX_BACKGROUND: &str = "emi:gui/background";
pub(crate) const TEX_BUTTONS: &str = "emi:gui/buttons";
pub(crate) const TEX_WIDGETS: &str = "emi:gui/widgets";
pub(crate) const TEX_CONFIG: &str = "emi:gui/config";
pub(crate) const TEX_DASH: &str = "emi:gui/dash";
pub(crate) const TEX_GRID: &str = "emi:gui/grid";
pub(crate) const TEX_PIECES: &str = "emi:gui/pieces";

const HOVER_TINT: u32 = 0x80FFFFFF;
const MISSING_TINT: u32 = 0x68FF2A2A;
const BACKDROP_TOP: u32 = 0xC0101010;
const BACKDROP_BOTTOM: u32 = 0xD0101010;

/// Data slices backing each `SidebarType` for rendering and tooltips.
pub struct SidebarData<'a> {
    pub index: &'a [ItemEntry],
    pub craftables: &'a [(ItemEntry, String)],
    pub favorites: &'a [StackKey],
    pub synthetic: &'a [SyntheticFavorite],
    pub lookup_history: &'a [StackKey],
    pub craft_history: &'a [StackKey],
    pub hidden: &'a HashSet<StackKey>,
    pub defaults: &'a DefaultRecipes,
    pub chess: &'a ChessBoard,
    pub query: &'a str,
    pub search_focused: bool,
    pub search_highlight: bool,
    pub drag_fav_from: Option<usize>,
    pub tick: u64,
}

impl<'a> SidebarData<'a> {
    /// Resolve the `ItemEntry` at `index` in a sidebar of `kind`.
    pub fn entry_at(&self, kind: SidebarType, index: usize) -> Option<ItemEntry> {
        match kind {
            SidebarType::Index => self.index.get(index).cloned(),
            SidebarType::Craftables => self.craftables.get(index).map(|(e, _)| e.clone()),
            SidebarType::Favorites => {
                if index < self.favorites.len() {
                    let k = &self.favorites[index];
                    Some(ItemEntry::with_components(&k.id, 1, &k.components))
                } else {
                    self.synthetic.get(index - self.favorites.len()).map(|s| s.item.clone())
                }
            }
            SidebarType::LookupHistory => {
                self.lookup_history.get(index).map(|k| ItemEntry::with_components(&k.id, 1, &k.components))
            }
            SidebarType::CraftHistory => {
                self.craft_history.get(index).map(|k| ItemEntry::with_components(&k.id, 1, &k.components))
            }
            SidebarType::Chess => {
                self.chess.squares.get(index).copied().flatten().map(|p| ItemEntry::plain(p.item_id()))
            }
            SidebarType::Empty | SidebarType::None => None,
        }
    }

    pub fn synthetic_at(&self, index: usize) -> Option<&SyntheticFavorite> {
        index.checked_sub(self.favorites.len()).and_then(|i| self.synthetic.get(i))
    }
}

/// Exact port of `EmiRenderHelper.drawNinePatch` (`EmiRenderHelper.java:52-69`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_nine_patch(
    draw: &mut dyn DrawContext,
    tex: &str,
    [x, y, w, h]: [f32; 4],
    u: f32,
    v: f32,
    corner: f32,
    center: f32,
) -> bool {
    let cor = corner;
    let cen = center;
    let corcen = cor + cen;
    let iw = (w - cor * 2.0).max(0.0);
    let ih = (h - cor * 2.0).max(0.0);
    let coriw = cor + iw;
    let corih = cor + ih;

    let ok = draw.sprite(tex, [u, v, cor, cor], [x, y, cor, cor], None);
    if !ok {
        return false;
    }
    if iw > 0.0 {
        draw.sprite(tex, [u + cor, v, cen, cor], [x + cor, y, iw, cor], None);
        draw.sprite(tex, [u + cor, v + corcen, cen, cor], [x + cor, y + corih, iw, cor], None);
    }
    draw.sprite(tex, [u + corcen, v, cor, cor], [x + coriw, y, cor, cor], None);
    if ih > 0.0 {
        draw.sprite(tex, [u, v + cor, cor, cen], [x, y + cor, cor, ih], None);
        draw.sprite(tex, [u + corcen, v + cor, cor, cen], [x + coriw, y + cor, cor, ih], None);
    }
    if iw > 0.0 && ih > 0.0 {
        draw.sprite(tex, [u + cor, v + cor, cen, cen], [x + cor, y + cor, iw, ih], None);
    }
    draw.sprite(tex, [u, v + corcen, cor, cor], [x, y + corih, cor, cor], None);
    draw.sprite(tex, [u + corcen, v + corcen, cor, cor], [x + coriw, y + corih, cor, cor], None);
    true
}

/// Draw a `SizedButtonWidget` sprite from `emi:gui/buttons` (`SizedButtonWidget.java:53-70`).
pub(crate) fn draw_sized_button(
    draw: &mut dyn DrawContext,
    rect: [f32; 4],
    u: f32,
    base_v: f32,
    active: bool,
    hovered: bool,
) -> bool {
    let h = rect[3];
    let v = if !active {
        base_v + h * 2.0
    } else if hovered {
        base_v + h
    } else {
        base_v
    };
    draw.sprite(TEX_BUTTONS, [u, v, rect[2], h], rect, None)
}

/// Exact `SidebarType.u` / `v` in `widgets.png` (`SidebarType.java:8-15`).
fn sidebar_type_uv(kind: SidebarType) -> (f32, f32) {
    match kind {
        SidebarType::Index => (0.0, 146.0),
        SidebarType::Craftables => (16.0, 146.0),
        SidebarType::Favorites => (32.0, 146.0),
        SidebarType::Chess => (48.0, 146.0),
        SidebarType::CraftHistory => (64.0, 146.0),
        SidebarType::LookupHistory => (80.0, 146.0),
        SidebarType::Empty => (96.0, 146.0),
        SidebarType::None => (0.0, 0.0),
    }
}

/// Draw an EMI `widgets.png` slot (18x18 normal or 26x26 large output slot).
fn draw_emi_slot(draw: &mut dyn DrawContext, rect: [f32; 4], large: bool) {
    let src = if large { [18.0, 0.0, 26.0, 26.0] } else { [0.0, 0.0, 18.0, 18.0] };
    if draw.sprite(TEX_WIDGETS, src, rect, None) {
        return;
    }
    if !large && draw.sprite("gui/sprites/container/slot", [0.0, 0.0, 18.0, 18.0], rect, None) {
        return;
    }
    let [x, y, w, h] = rect;
    draw.fill([x, y, w, 1.0], 0xFF373737);
    draw.fill([x, y, 1.0, h], 0xFF373737);
    draw.fill([x + 1.0, y + h - 1.0, w - 1.0, 1.0], 0xFFFFFFFF);
    draw.fill([x + w - 1.0, y + 1.0, 1.0, h - 1.0], 0xFFFFFFFF);
    draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 0xFF8B8B8B);
}

/// Draw an authentic vanilla Minecraft EditBox (`EmiSearchWidget.java` & `ConfigSearch.java`).
pub(crate) fn draw_edit_box(
    draw: &mut dyn DrawContext,
    rect: [f32; 4],
    text: &str,
    placeholder: &str,
    focused: bool,
    highlight_yellow: bool,
    tick: u64,
) {
    let sprite = if focused { "gui/sprites/widget/text_field_highlighted" } else { "gui/sprites/widget/text_field" };
    draw.gui_nine_slice(sprite, rect, u32::MAX);
    if highlight_yellow {
        // Exact EMI double-click inventory-highlight yellow border.
        draw_rect_outline(draw, [rect[0] - 1.0, rect[1] - 1.0, rect[2] + 2.0, rect[3] + 2.0], 0xFFFFFF00);
        draw_rect_outline(draw, rect, 0xFFFFE040);
    }
    let text_y = rect[1] + ((rect[3] - 8.0) / 2.0).floor();
    let max_w = (rect[2] - 8.0).max(12.0);
    if text.is_empty() && !focused {
        draw_left_clipped(draw, placeholder, [rect[0] + 4.0, text_y], max_w, 0xFF808080, true);
    } else {
        let caret = if focused && (tick / 10) % 2 == 0 { "_" } else { "" };
        let shown = format!("{text}{caret}");
        draw_left_clipped(draw, &shown, [rect[0] + 4.0, text_y], max_w, 0xFFE0E0E0, true);
    }
}

/// Draw a fallback small vanilla button when a sprite is unavailable (e.g., `Raw` button).
pub(crate) fn draw_small_button(draw: &mut dyn DrawContext, rect: [f32; 4], label: &str, enabled: bool, hovered: bool) {
    let sprite = match (enabled, hovered) {
        (false, _) => "gui/sprites/widget/button_disabled",
        (true, true) => "gui/sprites/widget/button_highlighted",
        (true, false) => "gui/sprites/widget/button",
    };
    draw.gui_nine_slice(sprite, rect, u32::MAX);
    let tw = draw.text_width(label);
    let tx = rect[0] + ((rect[2] - tw) / 2.0).floor();
    let ty = rect[1] + ((rect[3] - 8.0) / 2.0).floor();
    let color = if !enabled {
        0xFFA0A0A0
    } else if hovered {
        0xFFFFFFA0
    } else {
        0xFFFFFFFF
    };
    draw.text(label, [tx, ty], color, true);
}

pub(crate) fn draw_left_clipped(
    draw: &mut dyn DrawContext,
    text: &str,
    pos: [f32; 2],
    max_w: f32,
    color: u32,
    shadow: bool,
) {
    let shown = if draw.text_width(text) <= max_w {
        text.to_owned()
    } else {
        let mut s = String::new();
        let ellipsis_w = draw.text_width("...");
        for ch in text.chars() {
            let mut next = s.clone();
            next.push(ch);
            if draw.text_width(&next) + ellipsis_w > max_w {
                break;
            }
            s = next;
        }
        format!("{}...", s.trim_end())
    };
    draw.text(&shown, pos, color, shadow);
}

pub(crate) fn draw_centered_clipped(
    draw: &mut dyn DrawContext,
    text: &str,
    center_x: f32,
    y: f32,
    max_w: f32,
    color: u32,
) {
    let shown = if draw.text_width(text) <= max_w {
        text.to_owned()
    } else {
        let mut s = String::new();
        let ellipsis_w = draw.text_width("...");
        for ch in text.chars() {
            let mut next = s.clone();
            next.push(ch);
            if draw.text_width(&next) + ellipsis_w > max_w {
                break;
            }
            s = next;
        }
        format!("{}...", s.trim_end())
    };
    let w = draw.text_width(&shown);
    draw.text(&shown, [(center_x - w / 2.0).floor(), y], color, true);
}

fn format_count(count: u32) -> Option<String> {
    if count <= 1 {
        None
    } else if count < 1000 {
        Some(count.to_string())
    } else {
        Some(format!("{}k", count / 1000))
    }
}

fn draw_item_entry(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    entry: &ItemEntry,
    pos: [f32; 2],
) {
    let Some(stack) = resolve_item_stack(host, id_to_key, cache, entry) else {
        return;
    };
    let label = format_count(entry.count);
    draw.gui_draw_item_with(&stack, pos, label.as_deref());
}

fn draw_item_with_label(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    entry: &ItemEntry,
    pos: [f32; 2],
    label: Option<&str>,
) {
    let Some(stack) = resolve_item_stack(host, id_to_key, cache, entry) else {
        return;
    };
    draw.gui_draw_item_with(&stack, pos, label);
}

pub fn cycling_stack(stacks: &[ItemEntry], cycle_tick: usize) -> Option<&ItemEntry> {
    if stacks.is_empty() {
        return None;
    }
    Some(&stacks[cycle_tick % stacks.len()])
}

pub(crate) fn styled_text(content: impl Into<String>, color: &str, italic: bool) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(color.into());
    if italic {
        style.italic = Some(true);
    }
    Text::literal(content.into()).with_style(style)
}

pub fn push_wrapped_text(out: &mut Vec<Text>, text: &str, max_chars: usize, color: &str, italic: bool) {
    let limit = max_chars.max(12);
    let mut line = String::new();
    let mut line_chars = 0usize;
    for word in text.split_whitespace() {
        let wlen = word.chars().count();
        if line_chars > 0 && line_chars + 1 + wlen > limit {
            out.push(styled_text(std::mem::take(&mut line), color, italic));
            line_chars = 0;
        }
        if line_chars > 0 {
            line.push(' ');
            line_chars += 1;
        }
        line.push_str(word);
        line_chars += wlen;
    }
    if !line.is_empty() {
        out.push(styled_text(line, color, italic));
    }
}

pub(crate) fn draw_rect_outline(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], color: u32) {
    draw.fill([x, y, w, 1.0], color);
    draw.fill([x, y + h - 1.0, w, 1.0], color);
    draw.fill([x, y, 1.0, h], color);
    draw.fill([x + w - 1.0, y, 1.0, h], color);
}

/// Exact EMI page text formatting (`EmiRenderHelper.getPageText`):
/// tries `"Page X / Y"`, falls back to `"X / Y"`, then `"X"`, then `""`.
fn page_text_for_width(draw: &dyn DrawContext, page: usize, total: usize, max_w: f32) -> String {
    let full = format!("Page {page} / {total}");
    if draw.text_width(&full) <= max_w {
        return full;
    }
    let short = format!("{page} / {total}");
    if draw.text_width(&short) <= max_w {
        return short;
    }
    let num = format!("{page}");
    if draw.text_width(&num) <= max_w {
        return num;
    }
    String::new()
}

/// Draw inventory slot overlays (`EmiScreenManager.renderSlotOverlays`):
/// - Search highlight (`EmiSearchWidget.highlight`): dims non-matching slots.
/// - Craft-from-Tree container highlight (`BoM.craftingMode`): highlights needed items in open chests.
pub fn draw_inventory_overlays(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ids: &HashMap<ItemKey, String>,
    search_highlight: bool,
    matched_keys: &HashSet<StackKey>,
    crafting_mode_needs: &HashSet<StackKey>,
    screen_id: &str,
) {
    if !search_highlight && crafting_mode_needs.is_empty() {
        return;
    }
    let Some(menu) = host.screen_menu() else {
        return;
    };
    let is_container = host.current_screen().and_then(|s| s.menu).is_some();

    if screen_id == "creative" {
        if search_highlight {
            if let Some(cells) = menu.creative_catalog(host) {
                for (rect, stack) in cells {
                    let matches = stack.as_ref().is_some_and(|st| {
                        crate::recipes::stack_to_item_entry(host, ids, st)
                            .is_some_and(|e| matched_keys.contains(&e.identity()))
                    });
                    if !matches {
                        draw.fill(rect, 0x77000000);
                    }
                }
            }
        }
        return;
    }

    let Some(boxes) = menu.slot_boxes(host) else {
        return;
    };
    for (idx, maybe_box) in boxes.into_iter().enumerate() {
        let Some(rect) = maybe_box else { continue };
        let entry = menu.slot(host, idx).flatten().and_then(|st| crate::recipes::stack_to_item_entry(host, ids, &st));

        if search_highlight {
            let hit = entry.as_ref().is_some_and(|e| matched_keys.contains(&e.identity()));
            if !hit {
                draw.fill(rect, 0x77000000);
            }
        }
        if is_container && !crafting_mode_needs.is_empty() {
            if let Some(e) = &entry {
                if crafting_mode_needs.contains(&e.identity()) {
                    draw.fill(rect, 0x7700BBFF);
                }
            }
        }
    }
}

/// Render all active EMI sidebars, subpanels, search bar, 20x20 corner buttons (`EMI` & `Tree`),
/// and optional exclusion debug outlines (`EmiScreenManager.drawBackground` + `render`).
#[allow(clippy::too_many_arguments)]
pub fn draw_sidebar_manager(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    cfg: &EmiConfig,
    layout: &SidebarManagerLayout,
    data: &SidebarData<'_>,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    exclusions: &[[f32; 4]],
    mouse: [f32; 2],
) {
    let [mx, my] = mouse;

    for panel in &layout.panels {
        draw_one_sidebar(host, draw, cfg, panel, data, id_to_key, cache, mouse);
    }

    // Search bar (`EmiSearchWidget`, exact vanilla EditBox sprite + yellow highlight border)
    if let Some(sb) = layout.search_box {
        let placeholder = tr(host, "search.placeholder", "Search EMI...");
        draw_edit_box(draw, sb, data.query, &placeholder, data.search_focused, data.search_highlight, data.tick);
    }

    // Exact 20x20 bottom-left `EMI` Config button (`buttons.png` u=204) & Recipe Tree button (`buttons.png` u=184)
    if let Some(r) = layout.config_btn {
        let hov = rect_contains(r, mx, my);
        if !draw_sized_button(draw, r, 204.0, 0.0, true, hov) {
            draw_small_button(draw, r, "EMI", true, hov);
        }
    }
    if let Some(r) = layout.tree_btn {
        let hov = rect_contains(r, mx, my);
        if !draw_sized_button(draw, r, 184.0, 0.0, true, hov) {
            draw_small_button(draw, r, "T", true, hov);
        }
    }

    // Dev exclusion areas highlight (`EmiScreenManager.renderExclusionAreas`)
    if cfg.highlight_exclusion_areas {
        for p in &layout.panels {
            draw.fill(p.panel, 0x440000FF);
        }
        for (i, &ex) in exclusions.iter().enumerate() {
            draw.fill(ex, if i == 0 { 0x4400FF00 } else { 0x44FF0000 });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_one_sidebar(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    cfg: &EmiConfig,
    panel: &SidebarPanelLayout,
    data: &SidebarData<'_>,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    mouse: [f32; 2],
) {
    let [mx, my] = mouse;

    // 1. Theme backdrop (`EmiScreenManager.SidebarPanel.drawBackground`, lines 1605-1628)
    match panel.theme {
        SidebarTheme::Vanilla => {
            draw_nine_patch(draw, TEX_BACKGROUND, panel.panel, 0.0, 32.0, 8.0, 1.0);
        }
        SidebarTheme::Modern => {
            if !draw.tiled_sprite(TEX_GRID, panel.grid_rect, 36.0, u32::MAX) {
                draw_modern_checkerboard(draw, panel.grid_rect, panel.columns, panel.rows);
            }
            for sub in &panel.subpanels {
                if !draw.tiled_sprite(TEX_GRID, sub.rect, 36.0, u32::MAX) {
                    draw_modern_checkerboard(draw, sub.rect, panel.columns, sub.rows);
                }
            }
        }
        SidebarTheme::Transparent => {}
    }

    // Subpanel dashed dividers (`dash.png`, `EmiScreenManager.java:1626`)
    for sub in &panel.subpanels {
        let dash_rect = [sub.rect[0] + 1.0, sub.separator_y, sub.rect[2], 1.0];
        if !draw.tiled_sprite(TEX_DASH, dash_rect, 6.0, u32::MAX) {
            let mut sx = sub.rect[0];
            let end_x = sub.rect[0] + sub.rect[2];
            while sx < end_x {
                draw.fill([sx, sub.separator_y, 3.0_f32.min(end_x - sx), 1.0], 0xAAFFFFFF);
                sx += 6.0;
            }
        }
    }

    // 2. Header: 16x16 `<`, 16x16 type icon (`widgets.png`), `Page X / Y`, 16x16 `>`, 2px scrollbar
    if let Some(h) = panel.header {
        let multi = panel.page_count > 1;
        if let Some(r) = panel.prev_btn {
            let hov = rect_contains(r, mx, my);
            if !draw_sized_button(draw, r, 224.0, 0.0, multi, hov) {
                draw_small_button(draw, r, "<", multi, hov);
            }
        }
        if let Some(r) = panel.cycle_btn {
            let hov = rect_contains(r, mx, my);
            let (u, base_v) = sidebar_type_uv(panel.kind);
            let v = if hov { base_v + 16.0 } else { base_v };
            draw.sprite(TEX_WIDGETS, [u, v, 16.0, 16.0], r, None);
        }
        if let Some(r) = panel.next_btn {
            let hov = rect_contains(r, mx, my);
            if !draw_sized_button(draw, r, 240.0, 0.0, multi, hov) {
                draw_small_button(draw, r, ">", multi, hov);
            }
        }

        // Exact `SidebarPanel.drawHeader` text centering with left-nudge away from `cycle_btn`
        let max_text_w = ((panel.columns.saturating_sub(3)) as f32 * 18.0).max(16.0);
        let text = page_text_for_width(draw, panel.page + 1, panel.page_count, max_text_w);
        if !text.is_empty() {
            let mut cx = h[0] + h[2] / 2.0;
            let max_left = ((panel.columns as f32 - 2.0) * 18.0) / 2.0 - 18.0;
            let half_w = draw.text_width(&text) / 2.0;
            if half_w > max_left {
                cx += half_w - max_left;
            }
            draw.text(&text, [(cx - half_w).floor(), panel.grid_rect[1] - 15.0], 0xFFFFFFFF, true);
        }

        if let (Some(track), Some(bar)) = (panel.scroll_track, panel.scroll_bar) {
            draw.fill(track, 0x55555555);
            draw.fill(bar, 0xFFFFFFFF);
        }
    }

    // 3. Main grid slots
    draw_sidebar_slot_list(host, draw, cfg, panel.kind, panel.theme, &panel.slots, data, id_to_key, cache, mouse);

    // 4. Subpanel slots
    for sub in &panel.subpanels {
        draw_sidebar_slot_list(host, draw, cfg, sub.kind, panel.theme, &sub.slots, data, id_to_key, cache, mouse);
    }
}

fn draw_modern_checkerboard(draw: &mut dyn DrawContext, [gx, gy, _, _]: [f32; 4], cols: usize, rows: usize) {
    for r in 0..rows {
        for c in 0..cols {
            let dark = (r + c) % 2 == 0;
            draw.fill(
                [gx + c as f32 * 18.0, gy + r as f32 * 18.0, 18.0, 18.0],
                if dark { 0x38000000 } else { 0x20000000 },
            );
        }
    }
}

fn chess_piece_uv(kind: PieceKind, side: Side) -> (f32, f32) {
    let col = match kind {
        PieceKind::Pawn => 0.0,
        PieceKind::Rook => 1.0,
        PieceKind::Knight => 2.0,
        PieceKind::Bishop => 3.0,
        PieceKind::Queen => 4.0,
        PieceKind::King => 5.0,
    };
    let row = match side {
        Side::Black => 0.0,
        Side::White => 1.0,
    };
    (col * 16.0, row * 16.0)
}

#[allow(clippy::too_many_arguments)]
fn draw_sidebar_slot_list(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    cfg: &EmiConfig,
    kind: SidebarType,
    theme: SidebarTheme,
    slots: &[emi_core::sidebar::SidebarSlotLayout],
    data: &SidebarData<'_>,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    mouse: [f32; 2],
) {
    let [mx, my] = mouse;
    let legal_moves: Vec<usize> = if kind == SidebarType::Chess {
        data.chess.selected.map(|sq| data.chess.legal_moves_from(sq)).unwrap_or_default()
    } else {
        Vec::new()
    };

    for slot in slots {
        if kind == SidebarType::Chess {
            let light_sq = ((slot.index / 8) + (slot.index % 8)) % 2 == 0;
            let sq_color = if data.chess.selected == Some(slot.index) {
                0xCCFFE040
            } else if legal_moves.contains(&slot.index) {
                0xAA44CC66
            } else if data.chess.last_move.is_some_and(|(a, b)| a == slot.index || b == slot.index) {
                0x88CCCC44
            } else if light_sq {
                0xA0D8C8A8
            } else {
                0xA0705840
            };
            draw.fill(slot.rect, sq_color);
            if let Some(piece) = data.chess.squares.get(slot.index).copied().flatten() {
                let (u, v) = chess_piece_uv(piece.kind, piece.side);
                if !draw.sprite(TEX_PIECES, [u, v, 16.0, 16.0], [slot.item_pos[0], slot.item_pos[1], 16.0, 16.0], None)
                {
                    draw_item_entry(host, draw, id_to_key, cache, &ItemEntry::plain(piece.item_id()), slot.item_pos);
                }
            }
            continue;
        }

        if theme == SidebarTheme::Vanilla {
            draw_emi_slot(draw, slot.rect, false);
        }

        if let Some(entry) = data.entry_at(kind, slot.index) {
            let key = entry.identity();

            // Exact `EmiScreenManager.ScreenSpace.render`: hover highlight UNDER stack
            if cfg.show_hover_overlay && rect_contains(slot.rect, mx, my) {
                draw.fill(slot.rect, HOVER_TINT);
            }

            // Synthetic BoM crafting step status borders inside Favorites sidebar
            if kind == SidebarType::Favorites {
                if let Some(syn) = data.synthetic_at(slot.index) {
                    let tint = match syn.state {
                        CraftState::RawMissing => 0x55FF2222,
                        CraftState::Uncraftable => 0x55FF8800,
                        CraftState::Partial => 0x55DD44FF,
                        CraftState::Craftable => 0x6622AAFF,
                    };
                    draw.fill(slot.rect, tint);
                    draw_rect_outline(draw, slot.rect, tint | 0xFF000000);
                }
                if data.drag_fav_from.is_some() && rect_contains(slot.rect, mx, my) {
                    draw.fill([slot.rect[0] - 1.0, slot.rect[1], 2.0, slot.rect[3]], 0xFF00FFFF);
                }
            }

            draw_item_entry(host, draw, id_to_key, cache, &entry, slot.item_pos);

            // Index edit mode hidden tint (red) & highlight defaulted (green)
            if kind == SidebarType::Index {
                if cfg.edit_mode && data.hidden.contains(&key) {
                    draw.fill(slot.rect, 0x33FF0000);
                } else if cfg.highlight_defaulted && data.defaults.has_default_for(&key) {
                    draw.fill(slot.rect, 0x3300FF00);
                }
            }
        }
    }
}

/// Render hover tooltips for the unified SidebarManager (items, corner buttons, header type icon).
#[allow(clippy::too_many_arguments)]
pub fn draw_sidebar_tooltip(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    cfg: &EmiConfig,
    layout: &SidebarManagerLayout,
    data: &SidebarData<'_>,
    id_to_key: &HashMap<String, ItemKey>,
    is_creative: bool,
    mouse: [f32; 2],
) -> bool {
    let [mx, my] = mouse;
    match hit_test_sidebar_manager(layout, mx, my) {
        SidebarHit::ConfigButton => {
            let mut lines = vec![Text::literal(tr(host, "config.button", "EMI Config"))];
            if cfg.help_level != HelpLevel::None {
                push_wrapped_text(
                    &mut lines,
                    &tr(host, "config.button.hint", "Click to configure sidebars, search, binds and presets"),
                    38,
                    "gray",
                    false,
                );
            }
            let _ = draw.gui_tooltip(&lines, mouse);
            true
        }
        SidebarHit::TreeButton => {
            let lines = vec![Text::literal(tr(host, "bom.title", "Recipe Tree"))];
            let _ = draw.gui_tooltip(&lines, mouse);
            true
        }
        SidebarHit::CycleType(side) => {
            if let Some(p) = layout.panel(side) {
                let name = tr(host, p.kind.translation_key(), p.kind.fallback_label());
                let mut lines = vec![Text::literal(name)];
                if p.has_multiple_types {
                    push_wrapped_text(
                        &mut lines,
                        &tr(host, "sidebar.cycle.hint", "Left click to cycle sidebar"),
                        38,
                        "gray",
                        false,
                    );
                }
                let _ = draw.gui_tooltip(&lines, mouse);
                return true;
            }
            false
        }
        SidebarHit::Slot { kind, index, .. } => {
            if kind == SidebarType::Chess {
                return false;
            }
            let Some(entry) = data.entry_at(kind, index) else {
                return false;
            };
            let cheat_on = cfg.cheat_mode.is_active(is_creative);
            let mut extra = Vec::new();
            if kind == SidebarType::Favorites {
                if let Some(syn) = data.synthetic_at(index) {
                    let status = match syn.state {
                        CraftState::RawMissing => tr(host, "bom.step.raw", "Missing raw material for Recipe Tree"),
                        CraftState::Uncraftable => tr(host, "bom.step.uncraftable", "Tree step (ingredients missing)"),
                        CraftState::Partial => {
                            tr(host, "bom.step.partial", "Tree step (partially craftable, click to fill)")
                        }
                        CraftState::Craftable => {
                            tr(host, "bom.step.ready", "Tree step (ready to craft, click to fill)")
                        }
                    };
                    push_wrapped_text(&mut extra, &status, 38, "aqua", false);
                } else if cfg.help_level != HelpLevel::None {
                    let hint = if cheat_on {
                        tr(host, "favorites.cheat_hint", "L: Give stack | R: Give 1 | Favorite key: Remove")
                    } else {
                        tr(host, "favorites.hint", "L: Recipes | R: Uses | Favorite key: Remove")
                    };
                    extra.push(styled_text(hint, "gray", false));
                }
            } else if kind == SidebarType::Craftables && cfg.help_level != HelpLevel::None {
                extra.push(styled_text(tr(host, "craftables.hint", "L: Fill/Craft | R: Recipes"), "gray", false));
            } else if cfg.help_level == HelpLevel::Verbose {
                let hint = if cheat_on {
                    tr(host, "index.cheat_hint", "L: Give stack | R: Give 1")
                } else {
                    tr(host, "slot.hint", "L-Click: Recipes | R-Click: Uses")
                };
                extra.push(styled_text(hint, "gray", false));
            }
            if cfg.edit_mode && kind == SidebarType::Index {
                let hidden_msg = if data.hidden.contains(&entry.identity()) {
                    tr(host, "edit.hidden", "Hidden (Ctrl+Click to unhide)")
                } else {
                    tr(host, "edit.visible", "Edit mode: Ctrl+Click to hide")
                };
                extra.push(styled_text(hidden_msg, "red", false));
            }
            let lines = item_tooltip_lines(host, cfg, id_to_key, &entry, extra);
            if !lines.is_empty() {
                let _ = draw.gui_tooltip(&lines, mouse);
                return true;
            }
            false
        }
        _ => false,
    }
}

/// Render the centered EMI Recipe Screen or full-screen BoM Screen on `Screen::Mod`.
#[allow(clippy::too_many_arguments)]
pub fn draw_recipe_screen(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    cfg: &EmiConfig,
    state: &RecipeScreenState,
    layout: &ScreenLayout,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    inventory: &HashMap<StackKey, u32>,
    mouse: [f32; 2],
    cycle_tick: usize,
    raw_tick: u64,
    active_tree_recipe_id: Option<&str>,
) {
    let [screen_w, screen_h] = draw.size();
    let [mx, my] = mouse;

    // Full-screen `BoMScreen.java`
    if let Some(bom) = &layout.bom {
        draw_bom_screen(host, draw, bom, id_to_key, cache, mouse);
        return;
    }

    // Exact `RecipeScreen.extractRenderState` transparent background over live world (NO inventory behind!)
    draw.blur_behind();
    draw.fill_gradient([0.0, 0.0, screen_w, screen_h], BACKDROP_TOP, BACKDROP_BOTTOM);

    // 1. Unselected top category tabs (`background.png` 9-patch u=18, v=0, corner=4, center=1)
    for tab in layout.tabs.iter().filter(|t| !t.selected) {
        draw_nine_patch(draw, TEX_BACKGROUND, tab.rect, 18.0, 0.0, 4.0, 1.0);
        draw_item_entry(host, draw, id_to_key, cache, &ItemEntry::plain(&tab.icon_id), tab.icon_pos);
    }

    // 2. Main Recipe Screen panel (`background.png` 9-patch u=0, v=0, corner=4, center=1)
    draw_nine_patch(draw, TEX_BACKGROUND, layout.panel, 0.0, 0.0, 4.0, 1.0);

    // 3. Selected top category tab (`background.png` 9-patch u=9, v=0, corner=4, center=1)
    for tab in layout.tabs.iter().filter(|t| t.selected) {
        draw_nine_patch(draw, TEX_BACKGROUND, tab.rect, 9.0, 0.0, 4.0, 1.0);
        draw_item_entry(host, draw, id_to_key, cache, &ItemEntry::plain(&tab.icon_id), tab.icon_pos);
    }

    // 4. Tab page arrows (`buttons.png` 12x12 u=0 / u=12)
    if let Some(r) = layout.tab_prev {
        draw_sized_button(draw, r, 0.0, 0.0, true, rect_contains(r, mx, my));
    }
    if let Some(r) = layout.tab_next {
        draw_sized_button(draw, r, 12.0, 0.0, true, rect_contains(r, mx, my));
    }

    // 5. Category title inset bar (`background.png` 9-patch u=0, v=16, corner=3, center=6) + `<` / `>` arrows
    draw_nine_patch(draw, TEX_BACKGROUND, layout.category_bar, 0.0, 16.0, 3.0, 6.0);
    if let Some(r) = layout.category_prev {
        draw_sized_button(draw, r, 0.0, 0.0, true, rect_contains(r, mx, my));
    }
    if let Some(r) = layout.category_next {
        draw_sized_button(draw, r, 12.0, 0.0, true, rect_contains(r, mx, my));
    }
    let cat_title = if layout.category_title_key.is_empty() {
        layout.category_title_fallback.clone()
    } else {
        tr(
            host,
            layout.category_title_key.strip_prefix("emi.").unwrap_or(&layout.category_title_key),
            &layout.category_title_fallback,
        )
    };
    let display_title =
        if layout.resolving { format!("{}: {}", tr(host, "bom.resolve.prefix", "Pick"), cat_title) } else { cat_title };
    let cat_hovered = !layout.resolving && rect_contains(layout.category_bar, mx, my);
    let cat_color = if layout.resolving {
        0xFFFFFF66
    } else if cat_hovered {
        0xFF22FFFF
    } else {
        0xFFFFFFFF
    };
    draw_centered_clipped(
        draw,
        &display_title,
        layout.category_bar[0] + layout.category_bar[2] / 2.0,
        layout.category_bar[1] + 2.0,
        layout.category_bar[2] - 4.0,
        cat_color,
    );

    // 6. Page inset bar (`background.png` 9-patch u=0, v=16, corner=3, center=6) + `<` / `>` arrows
    if let Some(pb) = layout.page_bar {
        draw_nine_patch(draw, TEX_BACKGROUND, pb, 0.0, 16.0, 3.0, 6.0);
        if let Some(r) = layout.page_prev {
            draw_sized_button(draw, r, 0.0, 0.0, true, rect_contains(r, mx, my));
        }
        if let Some(r) = layout.page_next {
            draw_sized_button(draw, r, 12.0, 0.0, true, rect_contains(r, mx, my));
        }
        let page_text = page_text_for_width(draw, layout.page_index + 1, layout.page_count, pb[2] - 4.0);
        draw_centered_clipped(draw, &page_text, pb[0] + pb[2] / 2.0, pb[1] + 2.0, pb[2] - 4.0, 0xFFFFFFFF);
    }

    // 7. Workstation strip (`RecipeScreen.java:218-224` exact 9-patch u=36/47/58, corner=5, center=1)
    if let Some(strip) = layout.workstation_strip {
        let ws_u = if strip[0] + strip[2] <= layout.panel[0] + 6.0 {
            36.0 // LEFT
        } else if strip[0] >= layout.panel[0] + layout.panel[2] - 6.0 {
            47.0 // RIGHT
        } else {
            58.0 // BOTTOM
        };
        draw_nine_patch(draw, TEX_BACKGROUND, strip, ws_u, 0.0, 5.0, 1.0);
        for ws in &layout.workstations {
            draw_emi_slot(draw, ws.rect, false);
            draw_item_entry(host, draw, id_to_key, cache, &ItemEntry::plain(&ws.item_id), ws.item_pos);
            if cfg.show_hover_overlay && rect_contains(ws.rect, mx, my) {
                draw.fill([ws.rect[0] + 1.0, ws.rect[1] + 1.0, 16.0, 16.0], HOVER_TINT);
            }
        }
    }

    // 8. Recipes on current page
    let active_recipes = state.active_tab().map(|t| t.recipes.as_slice()).unwrap_or(&[]);
    let panel_right = layout.panel[0] + layout.panel[2] - 6.0;
    for block in &layout.recipes {
        draw_recipe_block(
            host,
            draw,
            cfg,
            block,
            active_recipes.get(block.recipe_index),
            id_to_key,
            cache,
            inventory,
            panel_right,
            mouse,
            cycle_tick,
            raw_tick,
            active_tree_recipe_id,
        );
    }

    if let Some(r) = layout.resolve_raw_button {
        let raw_lbl = tr(host, "bom.resolve.raw", "Raw");
        draw_small_button(draw, r, &raw_lbl, true, rect_contains(r, mx, my));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_recipe_block(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    cfg: &EmiConfig,
    block: &RecipeBlockLayout,
    recipe: Option<&emi_core::model::RecipeEntry>,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    inventory: &HashMap<StackKey, u32>,
    panel_right: f32,
    mouse: [f32; 2],
    cycle_tick: usize,
    raw_tick: u64,
    active_tree_recipe_id: Option<&str>,
) {
    let [mx, my] = mouse;
    let fill_hovered = block.fill_button.is_some_and(|r| rect_contains(r, mx, my));
    let missing_mask: Vec<bool> =
        if fill_hovered { recipe.map(|r| missing_slots(r, inventory)).unwrap_or_default() } else { Vec::new() };

    for dec in &block.decorations {
        match dec {
            DecorationLayout::Arrow { rect, animated, .. } => {
                draw.sprite(TEX_WIDGETS, [44.0, 0.0, 24.0, 17.0], *rect, None);
                if *animated {
                    let prog = ((raw_tick % 60) as f32 / 60.0) * 24.0;
                    let w = prog.floor().clamp(0.0, 24.0);
                    if w > 0.0 {
                        draw.sprite(TEX_WIDGETS, [44.0, 17.0, w, 17.0], [rect[0], rect[1], w, 17.0], None);
                    }
                }
            }
            DecorationLayout::BrewingArrow { rect } => {
                draw.sprite(TEX_WIDGETS, [44.0, 0.0, 24.0, 17.0], *rect, None);
            }
            DecorationLayout::Flame { rect, infini_burn } => {
                draw.sprite(TEX_WIDGETS, [68.0, 0.0, 14.0, 14.0], *rect, None);
                let fh = if *infini_burn { 14.0 } else { 14.0 - (((raw_tick % 40) as f32 / 40.0) * 14.0).floor() };
                if fh > 0.0 {
                    let dy = 14.0 - fh;
                    draw.sprite(TEX_WIDGETS, [68.0, 14.0 + dy, 14.0, fh], [rect[0], rect[1] + dy, 14.0, fh], None);
                }
            }
            DecorationLayout::Plus { rect } => {
                draw.sprite(TEX_WIDGETS, [82.0, 0.0, 13.0, 13.0], *rect, None);
            }
            DecorationLayout::Shapeless { rect } => {
                draw.sprite(TEX_WIDGETS, [95.0, 0.0, 16.0, 13.0], *rect, None);
            }
            DecorationLayout::Text { pos, text, color } => {
                let max_w = (panel_right - pos[0]).max(24.0);
                draw_left_clipped(draw, text, *pos, max_w, *color, false);
            }
        }
    }

    for slot in &block.slots {
        draw_slot(host, draw, cfg, slot, id_to_key, cache, &missing_mask, mouse, cycle_tick);
    }

    // Exact 12x12 recipe action sprites from `buttons.png`:
    // Resolve (u=36 green), Fill `+` (u=24), Tree (u=36, green v=36 if active), Default Heart (u=48, green v=36 if default)
    if let Some(r) = block.resolve_button {
        draw_sized_button(draw, r, 36.0, 36.0, true, rect_contains(r, mx, my));
    }
    if let Some(r) = block.fill_button {
        let can_craft = recipe.is_some_and(|rec| can_craft_recipe(rec, inventory));
        let active = can_craft || host.screen_menu().is_some();
        draw_sized_button(draw, r, 24.0, 0.0, active, fill_hovered);
    }
    if let Some(r) = block.tree_button {
        let is_active_tree = active_tree_recipe_id.is_some_and(|id| id == block.recipe_id);
        let base_v = if is_active_tree { 36.0 } else { 0.0 };
        draw_sized_button(draw, r, 36.0, base_v, true, rect_contains(r, mx, my));
    }
    if let Some(r) = block.default_button {
        let base_v = if block.is_default { 36.0 } else { 0.0 };
        draw_sized_button(draw, r, 48.0, base_v, true, rect_contains(r, mx, my));
    }
}

fn draw_fluid_entry(draw: &mut dyn DrawContext, fluid: &FluidEntry, unit: FluidUnit, pos: [f32; 2]) {
    draw.fluid(&fluid.id, pos, 16.0);
    let label = fluid.format_amount_with(unit);
    if !label.is_empty() {
        let tw = draw.text_width(&label);
        let lx = (pos[0] + 16.0 - tw).max(pos[0]);
        draw.text(&label, [lx, pos[1] + 9.0], 0xFFFFFFFF, true);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_slot(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    cfg: &EmiConfig,
    slot: &SlotLayout,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    missing_mask: &[bool],
    mouse: [f32; 2],
    cycle_tick: usize,
) {
    let [mx, my] = mouse;
    draw_emi_slot(draw, slot.rect, slot.is_large);

    if let Some(fluid) = &slot.fluid {
        draw_fluid_entry(draw, fluid, cfg.fluid_unit, slot.item_pos);
        if cfg.show_hover_overlay && rect_contains(slot.rect, mx, my) {
            draw.fill([slot.rect[0] + 1.0, slot.rect[1] + 1.0, slot.rect[2] - 2.0, slot.rect[3] - 2.0], HOVER_TINT);
        }
        return;
    }

    if let Some(entry) = cycling_stack(&slot.stacks, cycle_tick) {
        draw_item_entry(host, draw, id_to_key, cache, entry, slot.item_pos);
    }

    // Exact EMI 4x4 tag indicator (`EmiRenderHelper.renderTag`, `widgets.png` (0, 252))
    if slot.stacks.len() > 1 {
        draw.sprite(TEX_WIDGETS, [0.0, 252.0, 4.0, 4.0], [slot.item_pos[0], slot.item_pos[1] + 12.0, 4.0, 4.0], None);
    }

    if let Some(idx) = slot.input_index {
        if missing_mask.get(idx).copied().unwrap_or(false) {
            draw.fill([slot.rect[0] + 1.0, slot.rect[1] + 1.0, slot.rect[2] - 2.0, slot.rect[3] - 2.0], MISSING_TINT);
        }
    }

    if cfg.show_hover_overlay && !slot.stacks.is_empty() && rect_contains(slot.rect, mx, my) {
        draw.fill([slot.rect[0] + 1.0, slot.rect[1] + 1.0, slot.rect[2] - 2.0, slot.rect[3] - 2.0], HOVER_TINT);
    }
}

/// Exact full-screen `BoMScreen.extractRenderState` (`BoMScreen.java:190-275`).
fn draw_bom_screen(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    bom: &BomLayout,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    mouse: [f32; 2],
) {
    let [sw, sh] = draw.size();
    let [mx, my] = mouse;

    // Exact `BoMScreen.java:195-196`: blurred world + dark full-screen backdrop + Minecraft menu background
    draw.blur_behind();
    draw.fill([0.0, 0.0, sw, sh], 0xDD000000);
    draw.draw_menu_background([0.0, 0.0, sw, sh], true);

    if bom.is_empty {
        let cx = bom.center[0];
        let cy = bom.center[1];
        draw_centered_clipped(
            draw,
            &tr(host, "bom.welcome", "Welcome to EMI's Recipe Tree"),
            cx,
            cy - 56.0,
            sw - 24.0,
            0xFFFFFFFF,
        );
        draw_centered_clipped(
            draw,
            &tr(host, "bom.no_tree", "No recipe tree is currently set. Click the tree button on any recipe."),
            cx,
            cy - 32.0,
            sw - 24.0,
            0xFFCCCCCC,
        );
        draw_centered_clipped(
            draw,
            &tr(host, "bom.random_hint", "Or press Ctrl+R to generate a random recipe tree!"),
            cx,
            cy - 8.0,
            sw - 24.0,
            0xFFAAAAAA,
        );
    } else {
        // 1. Orthogonal connector edges
        for edge in &bom.tree_edges {
            draw.fill(edge.rect, edge.color);
        }

        // 2. Tree nodes (`BoMScreen.Node.render`: 42x22 boxed recipe nodes + 16x16 bare leaf nodes)
        for node in &bom.tree_nodes {
            draw_bom_node(host, draw, node, bom.crafting_mode, id_to_key, cache, mouse);
        }

        // 3. `xN` batch count right beside root node (`BoMScreen.java:231-236`)
        let batch_color = if rect_contains(bom.batch_label_rect, mx, my) { 0xFF8099FF } else { 0xFFFFFFFF };
        draw.text(&bom.batch_text, bom.batch_label_pos, batch_color, true);

        // 4. Centered `Total Cost` label + 16x16 Mode toggle sprite (`widgets.png` (0/16, 146))
        let total_lbl = tr(host, "bom.total_cost", "Total Cost");
        let tw = draw.text_width(&total_lbl);
        draw.text(&total_lbl, [(bom.raw_header_pos[0] - tw / 2.0).floor(), bom.raw_header_pos[1]], 0xFFFFFFFF, true);

        let mode_u = if bom.crafting_mode { 16.0 } else { 0.0 };
        let mode_tint = if rect_contains(bom.crafting_mode_button, mx, my) { Some(0xFF8099FF) } else { None };
        draw.sprite(TEX_WIDGETS, [mode_u, 146.0, 16.0, 16.0], bom.crafting_mode_button, mode_tint);

        for (i, (rect, item)) in bom.raw_slots.iter().enumerate() {
            let done = bom.raw_done.get(i).copied().unwrap_or(0);
            let label = if bom.crafting_mode && done < item.count {
                Some(format!("{done}/{}", item.count))
            } else {
                format_count(item.count)
            };
            draw_item_with_label(host, draw, id_to_key, cache, item, [rect[0], rect[1]], label.as_deref());
        }

        // 5. Centered `Leftovers` row below Total Cost
        if let Some(pos) = bom.leftover_header_pos {
            let left_lbl = tr(host, "materials.leftovers", "Leftovers");
            let lw = draw.text_width(&left_lbl);
            draw.text(&left_lbl, [(pos[0] - lw / 2.0).floor(), pos[1]], 0xFFFFFFFF, true);
            for (rect, item) in &bom.leftover_slots {
                draw_item_entry(host, draw, id_to_key, cache, item, [rect[0], rect[1]]);
            }
        }
    }

    // 6. Bottom-right `?` help icon (`BoMScreen.java:253-257`, `widgets.png` (0, 200))
    let help_tint = if rect_contains(bom.help_button, mx, my) { Some(0xFF8099FF) } else { None };
    draw.sprite(TEX_WIDGETS, [0.0, 200.0, 16.0, 16.0], bom.help_button, help_tint);
}

fn draw_bom_node(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    node: &TreeNodeLayout,
    crafting_mode: bool,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    mouse: [f32; 2],
) {
    let [mx, my] = mouse;
    let hovered = rect_contains(node.rect, mx, my);

    if node.has_box {
        let color = if hovered {
            0xFF8099FF
        } else if crafting_mode && node.satisfied {
            0xFF1ACC80
        } else if node.custom_resolved {
            0xFFFFCC44
        } else {
            0xFFFFFFFF
        };
        draw_rect_outline(draw, node.rect, color);
        if let (Some(pos), Some(icon_id)) = (node.category_icon_pos, &node.recipe_icon) {
            draw_item_entry(host, draw, id_to_key, cache, &ItemEntry::plain(icon_id), pos);
        }
    } else if hovered {
        draw_rect_outline(
            draw,
            [node.rect[0] - 2.0, node.rect[1] - 2.0, node.rect[2] + 4.0, node.rect[3] + 4.0],
            0xFF8099FF,
        );
    }

    let lbl = format_count(node.needed);
    draw_item_with_label(host, draw, id_to_key, cache, &node.item, node.item_pos, lbl.as_deref());
}

fn item_tooltip_lines(
    host: &dyn ClientHost,
    cfg: &EmiConfig,
    id_to_key: &HashMap<String, ItemKey>,
    entry: &ItemEntry,
    extra: Vec<Text>,
) -> Vec<Text> {
    let mut lines = Vec::new();
    let name = display_name(host, id_to_key, &entry.id, &entry.components);
    let title = if entry.count > 1 {
        format!("{} x{}", if name.is_empty() { &entry.id } else { &name }, entry.count)
    } else if name.is_empty() {
        entry.id.clone()
    } else {
        name
    };
    lines.push(Text::literal(title));
    lines.extend(extra);
    if cfg.dev_mode {
        lines.push(styled_text(entry.id.clone(), "dark_gray", false));
    }
    if cfg.append_mod_id {
        lines.push(styled_text(format_mod_name(entry.namespace()), "blue", true));
    }
    lines
}

/// Draw hover tooltips for the centered EMI Recipe Screen / full-screen BoM Screen during `screen_render_post`.
#[allow(clippy::too_many_arguments)]
pub fn draw_recipe_tooltip(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    cfg: &EmiConfig,
    index: &RecipeIndex,
    defaults: &DefaultRecipes,
    state: &RecipeScreenState,
    layout: &ScreenLayout,
    id_to_key: &HashMap<String, ItemKey>,
    inventory: &HashMap<StackKey, u32>,
    bom_report: Option<&BomReport>,
    mouse: [f32; 2],
    cycle_tick: usize,
) {
    let [mx, my] = mouse;
    let target = hit_test(layout, mx, my);
    let lines: Vec<Text> = match target {
        HitTarget::Tab(idx) => layout
            .tabs
            .iter()
            .find(|t| t.index == idx)
            .map(|t| {
                let title = if t.title_key.is_empty() {
                    t.title_fallback.clone()
                } else {
                    tr(host, t.title_key.strip_prefix("emi.").unwrap_or(&t.title_key), &t.title_fallback)
                };
                vec![Text::literal(title)]
            })
            .unwrap_or_default(),
        HitTarget::CategoryHeader if !layout.resolving => {
            vec![Text::literal(tr(host, "view_all_recipes", "Click to view all recipes"))]
        }
        HitTarget::Workstation(id) => item_tooltip_lines(
            host,
            cfg,
            id_to_key,
            &ItemEntry::plain(id),
            if cfg.help_level != HelpLevel::None {
                vec![styled_text(tr(host, "workstation.hint", "Click to view station recipes"), "gray", false)]
            } else {
                Vec::new()
            },
        ),
        HitTarget::FluidSlot(fluid) => {
            let name = host.fluid_name(&fluid.id);
            let title = if name.is_empty() { fluid.id.clone() } else { name };
            let mut out = vec![Text::literal(format!("{title} ({})", fluid.format_amount_with(cfg.fluid_unit)))];
            if cfg.help_level != HelpLevel::None {
                out.push(styled_text(tr(host, "slot.hint", "L-Click: Recipes | R-Click: Uses"), "gray", false));
            }
            if cfg.append_mod_id {
                out.push(styled_text(format_mod_name(fluid.namespace()), "blue", true));
            }
            out
        }
        HitTarget::RecipeSlot { recipe_index, is_output, stacks, chance, .. } => {
            let Some(entry) = cycling_stack(&stacks, cycle_tick) else { return };
            let mut extra = Vec::new();
            if let Some(p) = chance {
                extra.push(styled_text(
                    format!("{}: {:.1}%", tr(host, "loot.chance", "Chance"), p * 100.0),
                    "gold",
                    false,
                ));
            }
            if is_output && cfg.show_cost_per_batch {
                if let Some(rec) = state.active_tab().and_then(|t| t.recipes.get(recipe_index)) {
                    if rec.supports_tree {
                        let costs = compute_cost_per_batch(index, rec, defaults);
                        if !costs.is_empty() {
                            let summary: Vec<String> = costs
                                .iter()
                                .take(4)
                                .map(|(it, cnt)| {
                                    let n = display_name(host, id_to_key, &it.id, &it.components);
                                    format!("{cnt}x {}", if n.is_empty() { &it.id } else { &n })
                                })
                                .collect();
                            push_wrapped_text(
                                &mut extra,
                                &format!("{}: {}", tr(host, "cost_per_batch", "Cost"), summary.join(", ")),
                                38,
                                "gray",
                                false,
                            );
                        }
                    }
                    if cfg.show_recipe_ids && !rec.id.is_empty() {
                        extra.push(styled_text(rec.id.clone(), "dark_gray", false));
                    }
                }
            }
            if cfg.help_level != HelpLevel::None {
                extra.push(styled_text(tr(host, "slot.hint", "L-Click: Recipes | R-Click: Uses"), "gray", false));
            }
            item_tooltip_lines(host, cfg, id_to_key, entry, extra)
        }
        HitTarget::FillButton { recipe_index, .. } => {
            let mut out = vec![Text::literal(tr(host, "fill.title", "Fill recipe"))];
            if let Some(rec) = state.active_tab().and_then(|t| t.recipes.get(recipe_index)) {
                let can_craft = can_craft_recipe(rec, inventory);
                if can_craft {
                    out.push(styled_text(tr(host, "fill.shift", "Shift-click to fill max"), "gray", false));
                } else {
                    out.push(styled_text(tr(host, "fill.missing", "Missing some ingredients"), "red", false));
                }
            }
            out
        }
        HitTarget::TreeButton { .. } => vec![Text::literal(tr(host, "bom.open", "View Recipe Tree"))],
        HitTarget::DefaultButton { recipe_index, .. } => {
            let is_def = layout.recipes.iter().find(|b| b.recipe_index == recipe_index).is_some_and(|b| b.is_default);
            let mut out = vec![Text::literal(if is_def {
                tr(host, "default.unset", "Default recipe (click to unset)")
            } else {
                tr(host, "default.set", "Set as default recipe")
            })];
            push_wrapped_text(
                &mut out,
                &tr(host, "default.hint", "Used automatically by Recipe Tree and batch costs"),
                38,
                "gray",
                false,
            );
            out
        }
        HitTarget::ResolveButton { .. } => {
            vec![Text::literal(tr(host, "bom.resolve.use", "Use this recipe in Recipe Tree"))]
        }
        HitTarget::ResolveRawButton => {
            vec![Text::literal(tr(host, "bom.resolve.raw.tooltip", "Treat as raw / base material (stop expanding)"))]
        }
        HitTarget::BomCraftingMode => {
            let is_craft = layout.bom.as_ref().is_some_and(|b| b.crafting_mode);
            let mut out = vec![Text::literal(if is_craft {
                tr(host, "bom.mode.crafting", "Crafting Mode")
            } else {
                tr(host, "bom.mode.view", "View Mode")
            })];
            push_wrapped_text(
                &mut out,
                &tr(
                    host,
                    "bom.mode.hint",
                    "Shows step-by-step craft progress in Favorites and highlights needed items in chests",
                ),
                38,
                "gray",
                false,
            );
            out
        }
        HitTarget::BomHelp => {
            let mut out = vec![Text::literal(tr(host, "bom.title", "Recipe Tree"))];
            push_wrapped_text(
                &mut out,
                "Drag to pan, scroll to zoom. Click nodes to pick recipes, Shift-click to auto-resolve, right-click to fold, Shift+right-click for base material. Ctrl+R random tree, Ctrl+C clear.",
                40,
                "gray",
                false,
            );
            out
        }
        HitTarget::BomIdealBatch => {
            let ideal = bom_report.map_or(1, |r| r.ideal_batch);
            let mut out = vec![Text::literal(format!(
                "{} (x{ideal})",
                tr(host, "bom.ideal_batch", "Click for ideal batch (zero leftovers)")
            ))];
            push_wrapped_text(
                &mut out,
                &tr(host, "bom.batch.hint", "Scroll to adjust; Shift +/-16; Ctrl x2 / /2"),
                38,
                "gray",
                false,
            );
            out
        }
        HitTarget::BomTreeNode(idx) => {
            let Some(node) = layout.bom.as_ref().and_then(|b| b.tree_nodes.get(idx)) else {
                return;
            };
            let mut extra = Vec::new();
            if node.collapsed {
                extra.push(styled_text(
                    tr(host, "bom.node.collapsed", "Collapsed (R-Click to expand)"),
                    "yellow",
                    false,
                ));
            } else if node.custom_resolved {
                extra.push(styled_text(tr(host, "bom.node.custom", "Custom recipe selected"), "gold", false));
            } else if node.recipe_id.is_none() {
                extra.push(styled_text(tr(host, "bom.node.base", "Base / Raw material"), "gray", false));
            }
            if cfg.help_level != HelpLevel::None {
                let hint = if node.is_root {
                    tr(host, "bom.node.root_hint", "L-Click: Switch root recipe")
                } else {
                    tr(host, "bom.node.hint", "L: Pick recipe | Shift+L: Auto | R: Fold | Shift+R: Base")
                };
                extra.push(styled_text(hint, "aqua", false));
            }
            item_tooltip_lines(host, cfg, id_to_key, &node.item, extra)
        }
        HitTarget::BomItem(entry) => item_tooltip_lines(
            host,
            cfg,
            id_to_key,
            &entry,
            if cfg.help_level != HelpLevel::None {
                vec![styled_text(tr(host, "slot.hint", "L-Click: Recipes | R-Click: Uses"), "gray", false)]
            } else {
                Vec::new()
            },
        ),
        HitTarget::DecorationTooltip(text) => vec![Text::literal(text)],
        _ => Vec::new(),
    };
    if !lines.is_empty() {
        let _ = draw.gui_tooltip(&lines, mouse);
    }
}
