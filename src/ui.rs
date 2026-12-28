//! Unified EMI Renderer: SidebarManager (4 sides, 7 types, 3 themes, subpanels, search bar,
//! corner buttons), Inventory Search Highlight / Craft-from-Tree slot overlays, and centered
//! Recipe Screen & BoM Tree renderer (ported from `EmiScreenManager.java` & `RecipeScreen.java`, MIT).

use std::collections::{HashMap, HashSet};

use emi_core::bom::{
    BomReport, CraftState, DefaultRecipes, SyntheticFavorite, can_craft_recipe, compute_cost_per_batch, missing_slots,
};
use emi_core::chess::ChessBoard;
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

// Authentic Minecraft / EMI nine-patch GUI panel colors.
const PANEL_BG: u32 = 0xFFC6C6C6;
const PANEL_LIGHT: u32 = 0xFFFFFFFF;
const PANEL_DARK: u32 = 0xFF555555;
const PANEL_BORDER: u32 = 0xFF000000;
const TAB_UNSELECTED_BG: u32 = 0xFFB0B0B0;
const TAB_UNSELECTED_LIGHT: u32 = 0xFFDDDDDD;
const BAR_BG: u32 = 0xFF555555;
const BAR_BORDER_TOP: u32 = 0xFF373737;
const BAR_BORDER_BOTTOM: u32 = 0xFF8B8B8B;
const SLOT_BG: u32 = 0xFF8B8B8B;
const SLOT_SHADOW: u32 = 0xFF373737;
const SLOT_HIGHLIGHT: u32 = 0xFFFFFFFF;
const HOVER_TINT: u32 = 0x78FFFFFF;
const MISSING_TINT: u32 = 0x68FF2A2A;
const BACKDROP_TOP: u32 = 0xB8101010;
const BACKDROP_BOTTOM: u32 = 0xC8101010;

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

/// Draw an authentic Minecraft / EMI beveled panel frame.
pub(crate) fn draw_bevel_panel(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4]) {
    draw.fill([x + 1.0, y, w - 2.0, 1.0], PANEL_BORDER);
    draw.fill([x + 1.0, y + h - 1.0, w - 2.0, 1.0], PANEL_BORDER);
    draw.fill([x, y + 1.0, 1.0, h - 2.0], PANEL_BORDER);
    draw.fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], PANEL_BORDER);
    draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], PANEL_BG);
    draw.fill([x + 1.0, y + 1.0, w - 3.0, 2.0], PANEL_LIGHT);
    draw.fill([x + 1.0, y + 1.0, 2.0, h - 3.0], PANEL_LIGHT);
    draw.fill([x + 2.0, y + h - 3.0, w - 3.0, 2.0], PANEL_DARK);
    draw.fill([x + w - 3.0, y + 2.0, 2.0, h - 3.0], PANEL_DARK);
    draw.fill([x + w - 3.0, y + 1.0, 2.0, 2.0], PANEL_BG);
    draw.fill([x + 1.0, y + h - 3.0, 2.0, 2.0], PANEL_BG);
}

fn draw_tab(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], selected: bool) {
    let bg = if selected { PANEL_BG } else { TAB_UNSELECTED_BG };
    let light = if selected { PANEL_LIGHT } else { TAB_UNSELECTED_LIGHT };
    let visible_h = if selected { h } else { h - 3.0 };

    draw.fill([x + 1.0, y, w - 2.0, 1.0], PANEL_BORDER);
    draw.fill([x, y + 1.0, 1.0, visible_h - 1.0], PANEL_BORDER);
    draw.fill([x + w - 1.0, y + 1.0, 1.0, visible_h - 1.0], PANEL_BORDER);
    draw.fill([x + 1.0, y + 1.0, w - 2.0, visible_h - 1.0], bg);
    draw.fill([x + 1.0, y + 1.0, w - 3.0, 2.0], light);
    draw.fill([x + 1.0, y + 1.0, 2.0, visible_h - 2.0], light);
    draw.fill([x + w - 3.0, y + 2.0, 2.0, visible_h - 2.0], PANEL_DARK);

    if selected {
        draw.fill([x + 1.0, y + h - 3.0, w - 2.0, 3.0], PANEL_BG);
        draw.fill([x + 1.0, y + h - 3.0, 2.0, 3.0], PANEL_LIGHT);
        draw.fill([x + w - 3.0, y + h - 3.0, 2.0, 3.0], PANEL_DARK);
    }
}

fn draw_inset_bar(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4]) {
    draw.fill([x, y, w, 1.0], BAR_BORDER_TOP);
    draw.fill([x, y, 1.0, h], BAR_BORDER_TOP);
    draw.fill([x, y + h - 1.0, w, 1.0], BAR_BORDER_BOTTOM);
    draw.fill([x + w - 1.0, y, 1.0, h], BAR_BORDER_BOTTOM);
    draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], BAR_BG);
}

fn draw_slot_frame(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], large: bool) {
    if !large && draw.sprite("gui/sprites/container/slot", [0.0, 0.0, 18.0, 18.0], [x, y, w, h], None) {
        return;
    }
    draw.fill([x, y, w, 1.0], SLOT_SHADOW);
    draw.fill([x, y, 1.0, h], SLOT_SHADOW);
    draw.fill([x + 1.0, y + h - 1.0, w - 1.0, 1.0], SLOT_HIGHLIGHT);
    draw.fill([x + w - 1.0, y + 1.0, 1.0, h - 1.0], SLOT_HIGHLIGHT);
    draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], SLOT_BG);
}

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

fn draw_check_button(draw: &mut dyn DrawContext, rect: [f32; 4], hovered: bool) {
    let sprite = if hovered { "gui/sprites/widget/button_highlighted" } else { "gui/sprites/widget/button" };
    draw.gui_nine_slice(sprite, rect, u32::MAX);
    let color = if hovered { 0xFF66FF66 } else { 0xFF28CC28 };
    let x = rect[0] + 3.0;
    let y = rect[1] + 3.0;
    draw.fill([x, y + 3.0, 1.0, 2.0], color);
    draw.fill([x + 1.0, y + 4.0, 2.0, 1.0], color);
    draw.fill([x + 2.0, y + 3.0, 1.0, 1.0], color);
    draw.fill([x + 3.0, y + 2.0, 1.0, 1.0], color);
    draw.fill([x + 4.0, y + 1.0, 1.0, 1.0], color);
    draw.fill([x + 5.0, y, 1.0, 1.0], color);
}

/// Draw a pixel gear icon inside the bottom-left 20x20 EMI Config button.
fn draw_gear_button(draw: &mut dyn DrawContext, rect: [f32; 4], hovered: bool) {
    let sprite = if hovered { "gui/sprites/widget/button_highlighted" } else { "gui/sprites/widget/button" };
    draw.gui_nine_slice(sprite, rect, u32::MAX);
    let c = if hovered { 0xFFFFFFA0 } else { 0xFFE8E8E8 };
    let cx = rect[0] + (rect[2] / 2.0).floor();
    let cy = rect[1] + (rect[3] / 2.0).floor();
    // Outer ring + 8 teeth + hollow center
    draw.fill([cx - 3.0, cy - 3.0, 7.0, 7.0], c);
    draw.fill([cx - 1.0, cy - 5.0, 3.0, 2.0], c);
    draw.fill([cx - 1.0, cy + 4.0, 3.0, 2.0], c);
    draw.fill([cx - 5.0, cy - 1.0, 2.0, 3.0], c);
    draw.fill([cx + 4.0, cy - 1.0, 2.0, 3.0], c);
    draw.fill([cx - 4.0, cy - 4.0, 2.0, 2.0], c);
    draw.fill([cx + 3.0, cy - 4.0, 2.0, 2.0], c);
    draw.fill([cx - 4.0, cy + 3.0, 2.0, 2.0], c);
    draw.fill([cx + 3.0, cy + 3.0, 2.0, 2.0], c);
    draw.fill([cx - 1.0, cy - 1.0, 3.0, 3.0], 0xFF404040);
}

/// Draw the 12x12 Default Recipe star/tree button (`RecipeDefaultButtonWidget`).
fn draw_default_button(draw: &mut dyn DrawContext, rect: [f32; 4], is_default: bool, hovered: bool) {
    let sprite = if hovered { "gui/sprites/widget/button_highlighted" } else { "gui/sprites/widget/button" };
    draw.gui_nine_slice(sprite, rect, u32::MAX);
    let c = if is_default {
        0xFFFFD84D
    } else if hovered {
        0xFFFFFFFF
    } else {
        0xFFA8A8A8
    };
    let cx = rect[0] + 5.0;
    let cy = rect[1] + 2.0;
    // Crisp pixel star / diamond badge (6x7)
    draw.fill([cx, cy, 2.0, 8.0], c);
    draw.fill([cx - 3.0, cy + 3.0, 8.0, 2.0], c);
    draw.fill([cx - 1.0, cy + 2.0, 4.0, 4.0], c);
}

fn draw_shapeless_icon(draw: &mut dyn DrawContext, [x, y, _, _]: [f32; 4]) {
    let c = 0xFF4C4C4C;
    draw.fill([x + 1.0, y + 2.0, 3.0, 1.0], c);
    draw.fill([x + 4.0, y + 3.0, 1.0, 1.0], c);
    draw.fill([x + 5.0, y + 4.0, 1.0, 1.0], c);
    draw.fill([x + 6.0, y + 5.0, 3.0, 1.0], c);
    draw.fill([x + 7.0, y + 4.0, 1.0, 3.0], c);
    draw.fill([x + 1.0, y + 5.0, 3.0, 1.0], c);
    draw.fill([x + 4.0, y + 4.0, 1.0, 1.0], c);
    draw.fill([x + 5.0, y + 3.0, 1.0, 1.0], c);
    draw.fill([x + 6.0, y + 2.0, 3.0, 1.0], c);
    draw.fill([x + 7.0, y + 1.0, 1.0, 3.0], c);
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

fn draw_rect_outline(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], color: u32) {
    draw.fill([x, y, w, 1.0], color);
    draw.fill([x, y + h - 1.0, w, 1.0], color);
    draw.fill([x, y, 1.0, h], color);
    draw.fill([x + w - 1.0, y, 1.0, h], color);
}

/// Draw inventory slot overlays:
/// - Search highlight (`EmiSearchWidget.highlight`): dims slots that don't match the query.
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

/// Render all active EMI sidebars, subpanels, search bar, corner buttons, and optional exclusion debug outlines.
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

    // Search bar (`EmiSearchWidget`)
    if let Some(sb) = layout.search_box {
        let border = if data.search_highlight {
            0xFFFFE040
        } else if data.search_focused {
            0xFFFFFFFF
        } else {
            0xFFA0A0A0
        };
        draw_rect_outline(draw, sb, border);
        draw.fill([sb[0] + 1.0, sb[1] + 1.0, sb[2] - 2.0, sb[3] - 2.0], 0xDD000000);
        let (text, color) = if data.query.is_empty() && !data.search_focused {
            (tr(host, "search.placeholder", "Search..."), 0xFF888888)
        } else if data.search_focused {
            (format!("{}_", data.query), 0xFFFFFFFF)
        } else {
            (data.query.to_owned(), 0xFFE0E0E0)
        };
        draw_left_clipped(draw, &text, [sb[0] + 4.0, sb[1] + 5.0], sb[2] - 8.0, color, false);
    }

    // Bottom-left Config (`⚙`) and Recipe Tree (`T`) buttons
    if let Some(r) = layout.config_btn {
        draw_gear_button(draw, r, rect_contains(r, mx, my));
    }
    if let Some(r) = layout.tree_btn {
        draw_small_button(draw, r, "T", true, rect_contains(r, mx, my));
    }

    // Dev exclusion areas highlight
    if cfg.highlight_exclusion_areas {
        for &ex in exclusions {
            draw.fill(ex, 0x33FF00FF);
            draw_rect_outline(draw, ex, 0xCCFF00FF);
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
    let is_empty_kind = panel.kind == SidebarType::Empty && panel.subpanels.is_empty();

    // Panel backdrop by SidebarTheme
    if !is_empty_kind {
        match panel.theme {
            SidebarTheme::Vanilla => draw_bevel_panel(draw, panel.panel),
            SidebarTheme::Modern => {
                draw.fill(panel.panel, 0x90181818);
                draw_rect_outline(draw, panel.panel, 0x80555555);
            }
            SidebarTheme::Transparent => {}
        }
    }

    // Header
    if let Some(h) = panel.header {
        if panel.theme == SidebarTheme::Vanilla {
            draw_inset_bar(draw, h);
        }
        if let Some(r) = panel.prev_btn {
            draw_small_button(draw, r, "<", panel.page_count > 1, rect_contains(r, mx, my));
        }
        if let Some(r) = panel.next_btn {
            draw_small_button(draw, r, ">", panel.page_count > 1, rect_contains(r, mx, my));
        }
        let type_name = tr(host, panel.kind.translation_key(), panel.kind.fallback_label());
        let header_text =
            if panel.page_count > 1 { format!("{}/{}", panel.page + 1, panel.page_count) } else { type_name };
        let header_color = if panel.cycle_btn.is_some_and(|r| rect_contains(r, mx, my)) {
            0xFFFFFF88
        } else if panel.kind == SidebarType::Favorites {
            0xFFFFE066
        } else {
            0xFFFFFFFF
        };
        draw_centered_clipped(draw, &header_text, h[0] + h[2] / 2.0, h[1] + 3.0, (h[2] - 28.0).max(12.0), header_color);
        if let Some(bar) = panel.scroll_bar {
            draw.fill([h[0], bar[1], h[2], 2.0], 0x55000000);
            draw.fill(bar, 0xDDFFFFFF);
        }
    }

    // Main slots
    draw_sidebar_slot_list(host, draw, cfg, panel.kind, panel.theme, &panel.slots, data, id_to_key, cache, mouse);

    // Subpanels with dashed separator
    for sub in &panel.subpanels {
        let mut sx = sub.rect[0];
        let end_x = sub.rect[0] + sub.rect[2];
        while sx < end_x {
            let dash_w = 4.0_f32.min(end_x - sx);
            draw.fill([sx, sub.separator_y, dash_w, 1.0], 0xAAFFFFFF);
            sx += 7.0;
        }
        draw_sidebar_slot_list(host, draw, cfg, sub.kind, panel.theme, &sub.slots, data, id_to_key, cache, mouse);
    }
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
        } else {
            match theme {
                SidebarTheme::Vanilla => draw_slot_frame(draw, slot.rect, false),
                SidebarTheme::Modern => {
                    let dark = ((slot.index) % 2) == 0;
                    draw.fill(slot.rect, if dark { 0x44000000 } else { 0x28000000 });
                }
                SidebarTheme::Transparent => {}
            }
        }

        if let Some(entry) = data.entry_at(kind, slot.index) {
            let key = entry.identity();

            // Index edit mode hidden tint (red) & highlight defaulted (green)
            if kind == SidebarType::Index {
                if cfg.edit_mode && data.hidden.contains(&key) {
                    draw.fill(slot.rect, 0x66FF2222);
                } else if cfg.highlight_defaulted && data.defaults.has_default_for(&key) {
                    draw.fill(slot.rect, 0x5522DD22);
                }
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
                    draw.fill([slot.rect[0], slot.rect[1], 2.0, slot.rect[3]], 0xFF00E5FF);
                }
            }

            draw_item_entry(host, draw, id_to_key, cache, &entry, slot.item_pos);

            if cfg.show_hover_overlay && rect_contains(slot.rect, mx, my) {
                draw.fill([slot.rect[0] + 1.0, slot.rect[1] + 1.0, 16.0, 16.0], HOVER_TINT);
            }
        }
    }
}

/// Render hover tooltips for the unified SidebarManager (items, buttons, header cycle).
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
            let mut lines = vec![Text::literal(tr(host, "config.button", "EMI Configuration"))];
            push_wrapped_text(
                &mut lines,
                &tr(host, "config.button.hint", "Click to configure sidebars, search, binds and presets"),
                38,
                "gray",
                false,
            );
            let _ = draw.gui_tooltip(&lines, mouse);
            true
        }
        SidebarHit::TreeButton => {
            let mut lines = vec![Text::literal(tr(host, "bom.title", "Recipe Tree"))];
            push_wrapped_text(
                &mut lines,
                &tr(host, "bom.button.hint", "Open the active Recipe Tree (BoM)"),
                38,
                "gray",
                false,
            );
            let _ = draw.gui_tooltip(&lines, mouse);
            true
        }
        SidebarHit::CycleType(side) => {
            if let Some(p) = layout.panel(side) {
                let name = tr(host, p.kind.translation_key(), p.kind.fallback_label());
                let lines = vec![
                    Text::literal(name),
                    styled_text(tr(host, "sidebar.cycle.hint", "Click to cycle sidebar page"), "gray", false),
                ];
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
                    extra.push(styled_text(status, "aqua", false));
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

/// Render the centered EMI Recipe Screen (or BoM view) during `screen_render_foreground`.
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
    right_panel_left: Option<f32>,
    mouse: [f32; 2],
    cycle_tick: usize,
) {
    let [screen_w, screen_h] = draw.size();
    let [mx, my] = mouse;

    let dim_w = right_panel_left.unwrap_or(screen_w).clamp(0.0, screen_w);
    if dim_w > 0.0 {
        draw.fill_gradient([0.0, 0.0, dim_w, screen_h], BACKDROP_TOP, BACKDROP_BOTTOM);
    }

    for tab in layout.tabs.iter().filter(|t| !t.selected) {
        draw_tab(draw, tab.rect, false);
        draw_item_entry(host, draw, id_to_key, cache, &ItemEntry::plain(&tab.icon_id), tab.icon_pos);
    }

    draw_bevel_panel(draw, layout.panel);

    for tab in layout.tabs.iter().filter(|t| t.selected) {
        draw_tab(draw, tab.rect, true);
        draw_item_entry(host, draw, id_to_key, cache, &ItemEntry::plain(&tab.icon_id), tab.icon_pos);
    }

    if let Some(r) = layout.tab_prev {
        draw_small_button(draw, r, "<", true, rect_contains(r, mx, my));
    }
    if let Some(r) = layout.tab_next {
        draw_small_button(draw, r, ">", true, rect_contains(r, mx, my));
    }

    draw_inset_bar(draw, layout.category_bar);
    if let Some(r) = layout.category_prev {
        draw_small_button(draw, r, "<", true, rect_contains(r, mx, my));
    }
    if let Some(r) = layout.category_next {
        draw_small_button(draw, r, ">", true, rect_contains(r, mx, my));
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
    let cat_hovered = layout.bom.is_none() && !layout.resolving && rect_contains(layout.category_bar, mx, my);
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

    if let Some(bom) = &layout.bom {
        draw_bom_body(host, draw, cfg, bom, id_to_key, cache, mouse);
        return;
    }

    if let Some(pb) = layout.page_bar {
        draw_inset_bar(draw, pb);
        if let Some(r) = layout.page_prev {
            draw_small_button(draw, r, "<", true, rect_contains(r, mx, my));
        }
        if let Some(r) = layout.page_next {
            draw_small_button(draw, r, ">", true, rect_contains(r, mx, my));
        }
        let page_text = format!("{} / {}", layout.page_index + 1, layout.page_count);
        draw_centered_clipped(draw, &page_text, pb[0] + pb[2] / 2.0, pb[1] + 2.0, pb[2] - 4.0, 0xFFFFFFFF);
    }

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
        );
    }

    // Workstations (Bottom strip or Left/Right floating tab)
    if let Some(strip) = layout.workstation_strip {
        if strip[0] < layout.panel[0] || strip[0] >= layout.panel[0] + layout.panel[2] {
            draw_bevel_panel(draw, strip);
        } else {
            draw.fill([layout.panel[0] + 6.0, strip[1] - 3.0, layout.panel[2] - 12.0, 1.0], 0xFF9A9A9A);
        }
        for ws in &layout.workstations {
            draw_slot_frame(draw, ws.rect, false);
            draw_item_entry(host, draw, id_to_key, cache, &ItemEntry::plain(&ws.item_id), ws.item_pos);
            if cfg.show_hover_overlay && rect_contains(ws.rect, mx, my) {
                draw.fill([ws.rect[0] + 1.0, ws.rect[1] + 1.0, 16.0, 16.0], HOVER_TINT);
            }
        }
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
) {
    let [mx, my] = mouse;
    let fill_hovered = block.fill_button.is_some_and(|r| rect_contains(r, mx, my));
    let missing_mask: Vec<bool> =
        if fill_hovered { recipe.map(|r| missing_slots(r, inventory)).unwrap_or_default() } else { Vec::new() };

    for dec in &block.decorations {
        match dec {
            DecorationLayout::Arrow { rect, .. } | DecorationLayout::BrewingArrow { rect } => {
                if !draw.sprite("gui/sprites/container/furnace/burn_progress", [0.0, 0.0, 24.0, 16.0], *rect, None) {
                    draw.text("->", [rect[0] + 4.0, rect[1] + 4.0], 0xFF404040, false);
                }
            }
            DecorationLayout::Flame { rect, .. } => {
                if !draw.sprite("gui/sprites/container/furnace/lit_progress", [0.0, 0.0, 14.0, 14.0], *rect, None) {
                    draw.fill([rect[0] + 2.0, rect[1] + 2.0, 10.0, 10.0], 0xFFFF8800);
                }
            }
            DecorationLayout::Shapeless { rect } => draw_shapeless_icon(draw, *rect),
            DecorationLayout::Text { pos, text, color } => {
                let max_w = (panel_right - pos[0]).max(24.0);
                draw_left_clipped(draw, text, *pos, max_w, *color, false);
            }
        }
    }

    for slot in &block.slots {
        draw_slot(host, draw, cfg, slot, id_to_key, cache, &missing_mask, mouse, cycle_tick);
    }

    if let Some(r) = block.resolve_button {
        draw_check_button(draw, r, rect_contains(r, mx, my));
    }
    if let Some(r) = block.fill_button {
        let can_craft = recipe.is_some_and(|rec| can_craft_recipe(rec, inventory));
        draw_small_button(draw, r, "+", can_craft || host.screen_menu().is_some(), fill_hovered);
    }
    if let Some(r) = block.tree_button {
        draw_small_button(draw, r, "T", true, rect_contains(r, mx, my));
    }
    if let Some(r) = block.default_button {
        draw_default_button(draw, r, block.is_default, rect_contains(r, mx, my));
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
    draw_slot_frame(draw, slot.rect, slot.is_large);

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

    if let Some(idx) = slot.input_index {
        if missing_mask.get(idx).copied().unwrap_or(false) {
            draw.fill([slot.rect[0] + 1.0, slot.rect[1] + 1.0, slot.rect[2] - 2.0, slot.rect[3] - 2.0], MISSING_TINT);
        }
    }

    if cfg.show_hover_overlay && !slot.stacks.is_empty() && rect_contains(slot.rect, mx, my) {
        draw.fill([slot.rect[0] + 1.0, slot.rect[1] + 1.0, slot.rect[2] - 2.0, slot.rect[3] - 2.0], HOVER_TINT);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tree_node(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    cfg: &EmiConfig,
    node: &TreeNodeLayout,
    crafting_mode: bool,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    mouse: [f32; 2],
) {
    let [mx, my] = mouse;
    let [x, y, w, h] = node.rect;
    draw_slot_frame(draw, node.rect, false);

    if node.satisfied {
        draw.fill([x + 1.0, y + h - 2.0, w - 2.0, 1.0], 0xFF2EA82E);
        if crafting_mode {
            draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 0x4422DD22);
        }
    } else if crafting_mode && node.recipe_id.is_some() {
        draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 0x33BB44FF);
    }
    if node.custom_resolved {
        draw.fill([x, y, w, 1.0], 0xFFD99418);
        draw.fill([x, y, 1.0, h], 0xFFD99418);
    }

    draw_item_entry(host, draw, id_to_key, cache, &node.item, node.item_pos);

    if node.collapsed {
        draw.fill([x + w - 5.0, y + 1.0, 4.0, 4.0], 0xFF202020);
        draw.fill([x + w - 4.0, y + 2.0, 2.0, 2.0], 0xFFFFD84D);
    } else if node.alternative_count > 1 || (!node.is_root && node.recipe_id.is_none() && node.alternative_count > 0) {
        let dot = if node.custom_resolved { 0xFFFFAA00 } else { 0xFF33B5E5 };
        draw.fill([x + 1.0, y + 1.0, 3.0, 3.0], dot);
    }

    if cfg.show_hover_overlay && rect_contains(node.rect, mx, my) {
        draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], HOVER_TINT);
    }
}

fn draw_bom_body(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    cfg: &EmiConfig,
    bom: &BomLayout,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    mouse: [f32; 2],
) {
    let [mx, my] = mouse;

    draw_small_button(draw, bom.back_button, "<", true, rect_contains(bom.back_button, mx, my));
    if let Some(r) = bom.reset_button {
        draw_small_button(draw, r, "R", true, rect_contains(r, mx, my));
    }

    draw_small_button(draw, bom.batch_minus, "-", true, rect_contains(bom.batch_minus, mx, my));
    draw_small_button(draw, bom.batch_plus, "+", true, rect_contains(bom.batch_plus, mx, my));
    let batch_hovered = rect_contains(bom.batch_label_rect, mx, my);
    let batch_color = if batch_hovered {
        0xFF0055AA
    } else if bom.ideal_batch != bom.root_item.count && bom.ideal_batch > 1 {
        0xFF304060
    } else {
        0xFF303030
    };
    draw.text(&bom.batch_text, bom.batch_label_pos, batch_color, false);

    // Craft-from-Tree mode toggle button
    let mode_lbl = if bom.crafting_mode {
        tr(host, "bom.mode.crafting", "Craft: ON")
    } else {
        tr(host, "bom.mode.view", "Craft: OFF")
    };
    draw_small_button(draw, bom.crafting_mode_button, &mode_lbl, true, rect_contains(bom.crafting_mode_button, mx, my));
    if bom.crafting_mode {
        let r = bom.crafting_mode_button;
        draw.fill([r[0] + 1.0, r[1] + r[3] - 2.0, r[2] - 2.0, 2.0], 0xFF44DD44);
    }

    // Clipped pannable/zoomable tree graph viewport
    let clipped = draw.push_clip(bom.tree_clip).is_ok();
    for &edge in &bom.tree_edges {
        draw.fill(edge, 0xFF555555);
    }
    for node in &bom.tree_nodes {
        draw_tree_node(host, draw, cfg, node, bom.crafting_mode, id_to_key, cache, mouse);
    }
    if clipped {
        let _ = draw.pop_clip();
    }

    let div_x = bom.raw_header_pos[0];
    let div_w = (bom.crafting_mode_button[0] + bom.crafting_mode_button[2] - div_x).max(120.0);
    draw.fill([div_x, bom.divider_y, div_w, 1.0], 0xFF9A9A9A);

    let raw_label = tr(host, "materials", "Raw materials");
    draw.text(&raw_label, bom.raw_header_pos, 0xFF303030, false);
    for (rect, item) in &bom.raw_slots {
        draw_slot_frame(draw, *rect, false);
        draw_item_entry(host, draw, id_to_key, cache, item, [rect[0] + 1.0, rect[1] + 1.0]);
        if cfg.show_hover_overlay && rect_contains(*rect, mx, my) {
            draw.fill([rect[0] + 1.0, rect[1] + 1.0, 16.0, 16.0], HOVER_TINT);
        }
    }

    let miss_label = tr(host, "materials.missing", "Missing (inventory counted)");
    draw.text(&miss_label, bom.missing_header_pos, 0xFF303030, false);
    if let Some(pos) = bom.missing_complete_pos {
        let done_label = tr(host, "materials.complete", "You have everything!");
        draw.text(&done_label, pos, 0xFF1A7A1A, false);
    } else {
        for (rect, item) in &bom.missing_slots {
            draw_slot_frame(draw, *rect, false);
            draw_item_entry(host, draw, id_to_key, cache, item, [rect[0] + 1.0, rect[1] + 1.0]);
            if cfg.show_hover_overlay && rect_contains(*rect, mx, my) {
                draw.fill([rect[0] + 1.0, rect[1] + 1.0, 16.0, 16.0], HOVER_TINT);
            }
        }
    }

    if let Some(pos) = bom.leftover_header_pos {
        let left_label = tr(host, "materials.leftovers", "Leftovers");
        draw.text(&left_label, pos, 0xFF303030, false);
        for (rect, item) in &bom.leftover_slots {
            draw_slot_frame(draw, *rect, false);
            draw_item_entry(host, draw, id_to_key, cache, item, [rect[0] + 1.0, rect[1] + 1.0]);
            if cfg.show_hover_overlay && rect_contains(*rect, mx, my) {
                draw.fill([rect[0] + 1.0, rect[1] + 1.0, 16.0, 16.0], HOVER_TINT);
            }
        }
    }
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

/// Draw hover tooltips for the centered EMI Recipe Screen / BoM Screen during `screen_render_post`.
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
            // Cost per batch (`EmiConfig.showCostPerBatch`) on output slots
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
                            extra.push(styled_text(
                                format!("{}: {}", tr(host, "cost_per_batch", "Cost"), summary.join(", ")),
                                "gray",
                                false,
                            ));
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
        HitTarget::BomBack => vec![Text::literal(tr(host, "back", "Back"))],
        HitTarget::BomResetResolutions => vec![Text::literal(tr(host, "bom.reset", "Reset recipe choices"))],
        HitTarget::BomCraftingMode => {
            let mut out = vec![Text::literal(tr(host, "bom.mode.title", "Craft-from-Tree mode"))];
            push_wrapped_text(
                &mut out,
                &tr(
                    host,
                    "bom.mode.hint",
                    "Shows step-by-step craft progress in the Favorites sidebar and highlights needed items in chests",
                ),
                38,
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
