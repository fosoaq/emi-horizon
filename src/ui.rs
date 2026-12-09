//! Centered EMI Recipe Screen & BoM renderer (ported from `RecipeScreen.java`, MIT).
//!
//! Draws in `screen_render_foreground` (so the right-side item panel and its tooltips stay crisp
//! and unobstructed) and draws hover tooltips in `screen_render_post`.

use std::collections::HashMap;

use emi_core::bom::{can_craft_recipe, missing_slots, BomReport};
use emi_core::creative_panel::{
    hit_test_creative_panel, CreativePanelHit, CreativePanelLayout,
};
use emi_core::favorites::{hit_test_favorites, FavoritesHit, FavoritesLayout};
use emi_core::layout::{
    hit_test, rect_contains, BomLayout, DecorationLayout, HitTarget, RecipeBlockLayout,
    RecipeScreenState, ScreenLayout, SlotLayout, TreeNodeLayout,
};
use emi_core::model::{format_mod_name, FluidEntry, ItemEntry, StackKey};
use mod_api::{ClientHost, DrawContext, ItemKey, Stack, Text};

use crate::recipes::{display_name, resolve_item_stack};
use crate::{tr, CHEAT, MOD_NAME};

// Authentic Minecraft / EMI nine-patch GUI panel colors (matches EMI `background.png`).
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

/// Draw an authentic Minecraft / EMI beveled panel frame (matches `EmiRenderHelper.drawNinePatch`).
fn draw_bevel_panel(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4]) {
    // Outer 1px black border (with rounded 1px corners like vanilla MC GUIs)
    draw.fill([x + 1.0, y, w - 2.0, 1.0], PANEL_BORDER);
    draw.fill([x + 1.0, y + h - 1.0, w - 2.0, 1.0], PANEL_BORDER);
    draw.fill([x, y + 1.0, 1.0, h - 2.0], PANEL_BORDER);
    draw.fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], PANEL_BORDER);

    // Main grey face
    draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], PANEL_BG);

    // Inner bevel highlights (top + left = 2px white) and shadows (bottom + right = 2px dark grey)
    draw.fill([x + 1.0, y + 1.0, w - 3.0, 2.0], PANEL_LIGHT);
    draw.fill([x + 1.0, y + 1.0, 2.0, h - 3.0], PANEL_LIGHT);
    draw.fill([x + 2.0, y + h - 3.0, w - 3.0, 2.0], PANEL_DARK);
    draw.fill([x + w - 3.0, y + 2.0, 2.0, h - 3.0], PANEL_DARK);
    // Corner blend pixels
    draw.fill([x + w - 3.0, y + 1.0, 2.0, 2.0], PANEL_BG);
    draw.fill([x + 1.0, y + h - 3.0, 2.0, 2.0], PANEL_BG);
}

/// Draw a top category tab (selected tab merges seamlessly into the panel top edge).
fn draw_tab(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], selected: bool) {
    let bg = if selected { PANEL_BG } else { TAB_UNSELECTED_BG };
    let light = if selected { PANEL_LIGHT } else { TAB_UNSELECTED_LIGHT };
    let visible_h = if selected { h } else { h - 3.0 };

    // Top & side black borders
    draw.fill([x + 1.0, y, w - 2.0, 1.0], PANEL_BORDER);
    draw.fill([x, y + 1.0, 1.0, visible_h - 1.0], PANEL_BORDER);
    draw.fill([x + w - 1.0, y + 1.0, 1.0, visible_h - 1.0], PANEL_BORDER);

    // Fill body
    draw.fill([x + 1.0, y + 1.0, w - 2.0, visible_h - 1.0], bg);

    // Bevels
    draw.fill([x + 1.0, y + 1.0, w - 3.0, 2.0], light);
    draw.fill([x + 1.0, y + 1.0, 2.0, visible_h - 2.0], light);
    draw.fill([x + w - 3.0, y + 2.0, 2.0, visible_h - 2.0], PANEL_DARK);

    if selected {
        // Cover the main panel's top black border so the selected tab merges seamlessly
        draw.fill([x + 1.0, y + h - 3.0, w - 2.0, 3.0], PANEL_BG);
        draw.fill([x + 1.0, y + h - 3.0, 2.0, 3.0], PANEL_LIGHT);
        draw.fill([x + w - 3.0, y + h - 3.0, 2.0, 3.0], PANEL_DARK);
    }
}

/// Draw an inset dark header bar (category title bar / page bar, matching EMI's `y+5` / `y+19` bars).
fn draw_inset_bar(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4]) {
    draw.fill([x, y, w, 1.0], BAR_BORDER_TOP);
    draw.fill([x, y, 1.0, h], BAR_BORDER_TOP);
    draw.fill([x, y + h - 1.0, w, 1.0], BAR_BORDER_BOTTOM);
    draw.fill([x + w - 1.0, y, 1.0, h], BAR_BORDER_BOTTOM);
    draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], BAR_BG);
}

/// Draw an 18x18 or 26x26 beveled item slot.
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

/// Draw a small 12x12 EMI button (`<`, `>`, `+`, `T`, `-`).
fn draw_small_button(draw: &mut dyn DrawContext, rect: [f32; 4], label: &str, enabled: bool, hovered: bool) {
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

/// Draw a crisp pixel checkmark inside a 12x12 resolution-select button (no font glyph dependency).
fn draw_check_button(draw: &mut dyn DrawContext, rect: [f32; 4], hovered: bool) {
    let sprite = if hovered {
        "gui/sprites/widget/button_highlighted"
    } else {
        "gui/sprites/widget/button"
    };
    draw.gui_nine_slice(sprite, rect, u32::MAX);
    let color = if hovered { 0xFF66FF66 } else { 0xFF28CC28 };
    let x = rect[0] + 3.0;
    let y = rect[1] + 3.0;
    // Pixel checkmark (6x5)
    draw.fill([x, y + 3.0, 1.0, 2.0], color);
    draw.fill([x + 1.0, y + 4.0, 2.0, 1.0], color);
    draw.fill([x + 2.0, y + 3.0, 1.0, 1.0], color);
    draw.fill([x + 3.0, y + 2.0, 1.0, 1.0], color);
    draw.fill([x + 4.0, y + 1.0, 1.0, 1.0], color);
    draw.fill([x + 5.0, y, 1.0, 1.0], color);
}

/// Draw the miniature shapeless crossed-arrows icon (exact EMI indicator for shapeless recipes).
fn draw_shapeless_icon(draw: &mut dyn DrawContext, [x, y, _, _]: [f32; 4]) {
    let c = 0xFF4C4C4C;
    // Two crossing diagonal bars + arrowheads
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

/// Draw left-aligned text truncated with `...` to fit within `max_w`.
fn draw_left_clipped(draw: &mut dyn DrawContext, text: &str, pos: [f32; 2], max_w: f32, color: u32, shadow: bool) {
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

/// Draw centered text truncated with `...` to fit within `max_w`.
fn draw_centered_clipped(draw: &mut dyn DrawContext, text: &str, center_x: f32, y: f32, max_w: f32, color: u32) {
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

/// Format an item count for overlay text (compact for large BoM counts like `128`).
fn format_count(count: u32) -> Option<String> {
    if count <= 1 {
        None
    } else if count < 1000 {
        Some(count.to_string())
    } else {
        Some(format!("{}k", count / 1000))
    }
}

/// Draw an `ItemEntry` at `pos` with its count decoration.
fn draw_item_entry(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    id_to_key: &HashMap<String, ItemKey>,
    entry: &ItemEntry,
    pos: [f32; 2],
) {
    let Some(stack) = resolve_item_stack(host, id_to_key, entry) else {
        return;
    };
    let label = format_count(entry.count);
    draw.gui_draw_item_with(&stack, pos, label.as_deref());
}

/// Pick the cycling stack for a slot (`cycle_tick` advances once per second).
pub fn cycling_stack(stacks: &[ItemEntry], cycle_tick: usize) -> Option<&ItemEntry> {
    if stacks.is_empty() {
        return None;
    }
    Some(&stacks[cycle_tick % stacks.len()])
}

/// Render the centered EMI Recipe Screen (or BoM view) during `screen_render_foreground`.
pub fn draw_recipe_screen(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    state: &RecipeScreenState,
    layout: &ScreenLayout,
    id_to_key: &HashMap<String, ItemKey>,
    inventory: &HashMap<StackKey, u32>,
    right_panel_left: Option<f32>,
    mouse: [f32; 2],
    cycle_tick: usize,
) {
    let [screen_w, screen_h] = draw.size();
    let [mx, my] = mouse;

    // Dim everything left of the right-side item panel so the container window recedes
    // while the right-side item list stays 100% bright and interactive.
    let dim_w = right_panel_left.unwrap_or(screen_w).clamp(0.0, screen_w);
    if dim_w > 0.0 {
        draw.fill_gradient([0.0, 0.0, dim_w, screen_h], BACKDROP_TOP, BACKDROP_BOTTOM);
    }

    // 1. Unselected top tabs (drawn BEFORE the main panel so the panel's top border sits over them)
    for tab in layout.tabs.iter().filter(|t| !t.selected) {
        draw_tab(draw, tab.rect, false);
        draw_item_entry(host, draw, id_to_key, &ItemEntry::plain(&tab.icon_id), tab.icon_pos);
    }

    // 2. Main centered EMI panel body
    draw_bevel_panel(draw, layout.panel);

    // 3. Selected top tab (drawn AFTER the main panel so it merges seamlessly into the top edge!)
    for tab in layout.tabs.iter().filter(|t| t.selected) {
        draw_tab(draw, tab.rect, true);
        draw_item_entry(host, draw, id_to_key, &ItemEntry::plain(&tab.icon_id), tab.icon_pos);
    }

    // Tab pagination arrows
    if let Some(r) = layout.tab_prev {
        draw_small_button(draw, r, "<", true, rect_contains(r, mx, my));
    }
    if let Some(r) = layout.tab_next {
        draw_small_button(draw, r, ">", true, rect_contains(r, mx, my));
    }

    // 4. Category / Title bar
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
    let display_title = if layout.resolving {
        format!("{}: {}", tr(host, "bom.resolve.prefix", "Pick"), cat_title)
    } else {
        cat_title
    };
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

    // 5. BoM mode OR Recipes mode body
    if let Some(bom) = &layout.bom {
        draw_bom_body(host, draw, bom, id_to_key, mouse);
        return;
    }

    // Page bar (`1 / N`)
    if let Some(pb) = layout.page_bar {
        draw_inset_bar(draw, pb);
        if let Some(r) = layout.page_prev {
            draw_small_button(draw, r, "<", true, rect_contains(r, mx, my));
        }
        if let Some(r) = layout.page_next {
            draw_small_button(draw, r, ">", true, rect_contains(r, mx, my));
        }
        let page_text = format!("{} / {}", layout.page_index + 1, layout.page_count);
        draw_centered_clipped(
            draw,
            &page_text,
            pb[0] + pb[2] / 2.0,
            pb[1] + 2.0,
            pb[2] - 4.0,
            0xFFFFFFFF,
        );
    }

    // Active tab recipes
    let active_recipes = state.active_tab().map(|t| t.recipes.as_slice()).unwrap_or(&[]);
    let panel_right = layout.panel[0] + layout.panel[2] - 6.0;
    for block in &layout.recipes {
        draw_recipe_block(
            host,
            draw,
            block,
            active_recipes.get(block.recipe_index),
            id_to_key,
            inventory,
            panel_right,
            mouse,
            cycle_tick,
        );
    }

    // Bottom workstation strip (matching `EmiConfig.workstationLocation = BOTTOM`)
    if let Some(strip) = layout.workstation_strip {
        // Subtle separator line above workstation strip
        draw.fill(
            [layout.panel[0] + 6.0, strip[1] - 3.0, layout.panel[2] - 12.0, 1.0],
            0xFF9A9A9A,
        );
        for ws in &layout.workstations {
            draw_slot_frame(draw, ws.rect, false);
            draw_item_entry(host, draw, id_to_key, &ItemEntry::plain(&ws.item_id), ws.item_pos);
            if rect_contains(ws.rect, mx, my) {
                draw.fill([ws.rect[0] + 1.0, ws.rect[1] + 1.0, 16.0, 16.0], HOVER_TINT);
            }
        }
    }

    // Optional "Raw" button in resolution-picker mode so the player can mark a node as base material
    if let Some(r) = layout.resolve_raw_button {
        let raw_lbl = tr(host, "bom.resolve.raw", "Raw");
        draw_small_button(draw, r, &raw_lbl, true, rect_contains(r, mx, my));
    }
}

fn draw_recipe_block(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    block: &RecipeBlockLayout,
    recipe: Option<&emi_core::model::RecipeEntry>,
    id_to_key: &HashMap<String, ItemKey>,
    inventory: &HashMap<StackKey, u32>,
    panel_right: f32,
    mouse: [f32; 2],
    cycle_tick: usize,
) {
    let [mx, my] = mouse;
    let fill_hovered = block.fill_button.is_some_and(|r| rect_contains(r, mx, my));
    let missing_mask: Vec<bool> = if fill_hovered {
        recipe.map(|r| missing_slots(r, inventory)).unwrap_or_default()
    } else {
        Vec::new()
    };

    // Decorations (arrows, flame, shapeless icon, XP / notes)
    for dec in &block.decorations {
        match dec {
            DecorationLayout::Arrow { rect, .. } | DecorationLayout::BrewingArrow { rect } => {
                if !draw.sprite(
                    "gui/sprites/container/furnace/burn_progress",
                    [0.0, 0.0, 24.0, 16.0],
                    *rect,
                    None,
                ) {
                    draw.text("->", [rect[0] + 4.0, rect[1] + 4.0], 0xFF404040, false);
                }
            }
            DecorationLayout::Flame { rect, .. } => {
                if !draw.sprite(
                    "gui/sprites/container/furnace/lit_progress",
                    [0.0, 0.0, 14.0, 14.0],
                    *rect,
                    None,
                ) {
                    draw.fill([rect[0] + 2.0, rect[1] + 2.0, 10.0, 10.0], 0xFFFF8800);
                }
            }
            DecorationLayout::Shapeless { rect } => {
                draw_shapeless_icon(draw, *rect);
            }
            DecorationLayout::Text { pos, text, color } => {
                let max_w = (panel_right - pos[0]).max(24.0);
                draw_left_clipped(draw, text, *pos, max_w, *color, false);
            }
        }
    }

    // Slots (inputs + outputs)
    for slot in &block.slots {
        draw_slot(host, draw, slot, id_to_key, &missing_mask, mouse, cycle_tick);
    }

    // `+` Fill button, `T` Tree button, or `✓` Resolve button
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
}

fn draw_fluid_entry(draw: &mut dyn DrawContext, fluid: &FluidEntry, pos: [f32; 2]) {
    draw.fluid(&fluid.id, pos, 16.0);
    let label = fluid.format_amount();
    if !label.is_empty() {
        let tw = draw.text_width(&label);
        let lx = (pos[0] + 16.0 - tw).max(pos[0]);
        draw.text(&label, [lx, pos[1] + 9.0], 0xFFFFFFFF, true);
    }
}

fn draw_slot(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    slot: &SlotLayout,
    id_to_key: &HashMap<String, ItemKey>,
    missing_mask: &[bool],
    mouse: [f32; 2],
    cycle_tick: usize,
) {
    let [mx, my] = mouse;
    draw_slot_frame(draw, slot.rect, slot.is_large);

    if let Some(fluid) = &slot.fluid {
        draw_fluid_entry(draw, fluid, slot.item_pos);
        if rect_contains(slot.rect, mx, my) {
            draw.fill(
                [slot.rect[0] + 1.0, slot.rect[1] + 1.0, slot.rect[2] - 2.0, slot.rect[3] - 2.0],
                HOVER_TINT,
            );
        }
        return;
    }

    if let Some(entry) = cycling_stack(&slot.stacks, cycle_tick) {
        draw_item_entry(host, draw, id_to_key, entry, slot.item_pos);
    }

    // Missing ingredient highlight when hovering `+` (`StandardRecipeHandler.renderMissing`)
    if let Some(idx) = slot.input_index {
        if missing_mask.get(idx).copied().unwrap_or(false) {
            draw.fill(
                [slot.rect[0] + 1.0, slot.rect[1] + 1.0, slot.rect[2] - 2.0, slot.rect[3] - 2.0],
                MISSING_TINT,
            );
        }
    }

    if !slot.stacks.is_empty() && rect_contains(slot.rect, mx, my) {
        draw.fill(
            [slot.rect[0] + 1.0, slot.rect[1] + 1.0, slot.rect[2] - 2.0, slot.rect[3] - 2.0],
            HOVER_TINT,
        );
    }
}

fn draw_tree_node(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    node: &TreeNodeLayout,
    id_to_key: &HashMap<String, ItemKey>,
    mouse: [f32; 2],
) {
    let [mx, my] = mouse;
    let [x, y, w, h] = node.rect;
    draw_slot_frame(draw, node.rect, false);

    // Subtle colored border accent: green if satisfied by inventory, amber if custom recipe override.
    if node.satisfied {
        draw.fill([x + 1.0, y + h - 2.0, w - 2.0, 1.0], 0xFF2EA82E);
    }
    if node.custom_resolved {
        draw.fill([x, y, w, 1.0], 0xFFD99418);
        draw.fill([x, y, 1.0, h], 0xFFD99418);
    }

    draw_item_entry(host, draw, id_to_key, &node.item, node.item_pos);

    // Small corner badge: cyan dot if alternative recipes exist, gold `+` bar if folded/collapsed.
    if node.collapsed {
        draw.fill([x + w - 5.0, y + 1.0, 4.0, 4.0], 0xFF202020);
        draw.fill([x + w - 4.0, y + 2.0, 2.0, 2.0], 0xFFFFD84D);
    } else if node.alternative_count > 1 || (!node.is_root && node.recipe_id.is_none() && node.alternative_count > 0) {
        let dot = if node.custom_resolved { 0xFFFFAA00 } else { 0xFF33B5E5 };
        draw.fill([x + 1.0, y + 1.0, 3.0, 3.0], dot);
    }

    if rect_contains(node.rect, mx, my) {
        draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], HOVER_TINT);
    }
}

fn draw_bom_body(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    bom: &BomLayout,
    id_to_key: &HashMap<String, ItemKey>,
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

    // Interactive tree edges (orthogonal connectors matching EMI's `BoMScreen`)
    for &edge in &bom.tree_edges {
        draw.fill(edge, 0xFF555555);
    }
    // Interactive tree nodes
    for node in &bom.tree_nodes {
        draw_tree_node(host, draw, node, id_to_key, mouse);
    }

    // Divider line between tree graph and totals footer
    let div_x = bom.raw_header_pos[0];
    let div_w = (bom.batch_plus[0] - div_x).max(160.0);
    draw.fill([div_x, bom.divider_y, div_w, 1.0], 0xFF9A9A9A);

    // Raw Materials section
    let raw_label = tr(host, "materials", "Raw materials");
    draw.text(&raw_label, bom.raw_header_pos, 0xFF303030, false);
    for (rect, item) in &bom.raw_slots {
        draw_slot_frame(draw, *rect, false);
        draw_item_entry(host, draw, id_to_key, item, [rect[0] + 1.0, rect[1] + 1.0]);
        if rect_contains(*rect, mx, my) {
            draw.fill([rect[0] + 1.0, rect[1] + 1.0, 16.0, 16.0], HOVER_TINT);
        }
    }

    // Missing section
    let miss_label = tr(host, "materials.missing", "Missing (inventory counted)");
    draw.text(&miss_label, bom.missing_header_pos, 0xFF303030, false);
    if let Some(pos) = bom.missing_complete_pos {
        let done_label = tr(host, "materials.complete", "You have everything!");
        draw.text(&done_label, pos, 0xFF1A7A1A, false);
    } else {
        for (rect, item) in &bom.missing_slots {
            draw_slot_frame(draw, *rect, false);
            draw_item_entry(host, draw, id_to_key, item, [rect[0] + 1.0, rect[1] + 1.0]);
            if rect_contains(*rect, mx, my) {
                draw.fill([rect[0] + 1.0, rect[1] + 1.0, 16.0, 16.0], HOVER_TINT);
            }
        }
    }

    // Leftovers section
    if let Some(pos) = bom.leftover_header_pos {
        let left_label = tr(host, "materials.leftovers", "Leftovers");
        draw.text(&left_label, pos, 0xFF303030, false);
        for (rect, item) in &bom.leftover_slots {
            draw_slot_frame(draw, *rect, false);
            draw_item_entry(host, draw, id_to_key, item, [rect[0] + 1.0, rect[1] + 1.0]);
            if rect_contains(*rect, mx, my) {
                draw.fill([rect[0] + 1.0, rect[1] + 1.0, 16.0, 16.0], HOVER_TINT);
            }
        }
    }
}

/// Render EMI's dedicated left-hand Favourites Sidebar (`screen_render_foreground`).
pub fn draw_favorites_sidebar(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    layout: &FavoritesLayout,
    favorites: &[StackKey],
    id_to_key: &HashMap<String, ItemKey>,
    mouse: [f32; 2],
) {
    let [mx, my] = mouse;
    draw_bevel_panel(draw, layout.panel);
    draw_inset_bar(draw, layout.header);

    if let Some(r) = layout.prev_btn {
        draw_small_button(draw, r, "<", true, rect_contains(r, mx, my));
    }
    if let Some(r) = layout.next_btn {
        draw_small_button(draw, r, ">", true, rect_contains(r, mx, my));
    }

    let header_text = if layout.page_count > 1 {
        format!("{}/{}", layout.page + 1, layout.page_count)
    } else {
        tr(host, "favorites.title", "Favorites")
    };
    let text_max_w = if layout.page_count > 1 {
        (layout.header[2] - 28.0).max(12.0)
    } else {
        (layout.header[2] - 4.0).max(12.0)
    };
    draw_centered_clipped(
        draw,
        &header_text,
        layout.header[0] + layout.header[2] / 2.0,
        layout.header[1] + 3.0,
        text_max_w,
        0xFFFFE066,
    );

    for slot in &layout.slots {
        draw_slot_frame(draw, slot.rect, false);
        if let Some(key) = favorites.get(slot.index) {
            let entry = ItemEntry::with_components(&key.id, 1, &key.components);
            draw_item_entry(host, draw, id_to_key, &entry, slot.item_pos);
            if rect_contains(slot.rect, mx, my) {
                draw.fill(
                    [slot.rect[0] + 1.0, slot.rect[1] + 1.0, slot.rect[2] - 2.0, slot.rect[3] - 2.0],
                    HOVER_TINT,
                );
            }
        }
    }
}

/// Render hover tooltips for the left-hand Favourites Sidebar (`screen_render_post`).
pub fn draw_favorites_tooltip(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    layout: &FavoritesLayout,
    favorites: &[StackKey],
    id_to_key: &HashMap<String, ItemKey>,
    mouse: [f32; 2],
) -> bool {
    let [mx, my] = mouse;
    let FavoritesHit::Slot(idx) = hit_test_favorites(layout, mx, my) else {
        return false;
    };
    let Some(key) = favorites.get(idx) else {
        return false;
    };
    let entry = ItemEntry::with_components(&key.id, 1, &key.components);
    let hint = if host.setting_bool(CHEAT) == Some(true) {
        tr(host, "favorites.cheat_hint", "L: Give stack | R: Give 1 | Favorite key: Remove")
    } else {
        tr(host, "favorites.hint", "L: Recipes | R: Uses | Favorite key: Remove")
    };
    let lines = item_tooltip_lines(host, id_to_key, &entry, Some(hint));
    if !lines.is_empty() {
        let _ = draw.gui_tooltip(&lines, mouse);
        return true;
    }
    false
}

/// Render EMI's right-hand searchable item panel on `Screen::Creative`.
pub fn draw_creative_panel(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    layout: &CreativePanelLayout,
    shown: &[Stack],
    ids: &HashMap<ItemKey, String>,
    id_to_key: &HashMap<String, ItemKey>,
    query: &str,
    search_focused: bool,
    mouse: [f32; 2],
) {
    let [mx, my] = mouse;
    draw_bevel_panel(draw, layout.panel);
    draw_inset_bar(draw, layout.header);
    draw_small_button(draw, layout.prev_btn, "<", true, rect_contains(layout.prev_btn, mx, my));
    draw_small_button(draw, layout.next_btn, ">", true, rect_contains(layout.next_btn, mx, my));

    let page_text = format!("{}/{}", layout.page + 1, layout.page_count);
    draw_centered_clipped(
        draw,
        &page_text,
        layout.header[0] + layout.header[2] / 2.0,
        layout.header[1] + 3.0,
        (layout.header[2] - 28.0).max(12.0),
        0xFFFFFFFF,
    );

    for slot in &layout.slots {
        draw_slot_frame(draw, slot.rect, false);
        if let Some(stack) = shown.get(slot.index) {
            if let Some(id) = ids.get(&stack.item) {
                let entry = ItemEntry::with_components(id, 1, &stack.components);
                draw_item_entry(host, draw, id_to_key, &entry, slot.item_pos);
                if rect_contains(slot.rect, mx, my) {
                    draw.fill(
                        [slot.rect[0] + 1.0, slot.rect[1] + 1.0, slot.rect[2] - 2.0, slot.rect[3] - 2.0],
                        HOVER_TINT,
                    );
                }
            }
        }
    }

    // Search box at bottom of panel
    let sb = layout.search_box;
    let border = if search_focused { 0xFFFFFFFF } else { 0xFFA0A0A0 };
    draw.fill([sb[0], sb[1], sb[2], 1.0], border);
    draw.fill([sb[0], sb[1] + sb[3] - 1.0, sb[2], 1.0], border);
    draw.fill([sb[0], sb[1], 1.0, sb[3]], border);
    draw.fill([sb[0] + sb[2] - 1.0, sb[1], 1.0, sb[3]], border);
    draw.fill([sb[0] + 1.0, sb[1] + 1.0, sb[2] - 2.0, sb[3] - 2.0], 0xFF000000);

    let (text, color) = if query.is_empty() && !search_focused {
        (tr(host, "search.placeholder", "Search..."), 0xFF808080)
    } else if search_focused {
        (format!("{query}_"), 0xFFFFFFFF)
    } else {
        (query.to_owned(), 0xFFE0E0E0)
    };
    draw_left_clipped(draw, &text, [sb[0] + 4.0, sb[1] + 4.0], sb[2] - 8.0, color, false);
}

/// Render hover tooltip for EMI's right-hand item panel on `Screen::Creative`.
pub fn draw_creative_panel_tooltip(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    layout: &CreativePanelLayout,
    shown: &[Stack],
    ids: &HashMap<ItemKey, String>,
    id_to_key: &HashMap<String, ItemKey>,
    mouse: [f32; 2],
) -> bool {
    let [mx, my] = mouse;
    let CreativePanelHit::Slot(idx) = hit_test_creative_panel(layout, mx, my) else {
        return false;
    };
    let Some(stack) = shown.get(idx) else { return false };
    let Some(id) = ids.get(&stack.item) else { return false };
    let entry = ItemEntry::with_components(id, 1, &stack.components);
    let lines = item_tooltip_lines(host, id_to_key, &entry, None);
    if !lines.is_empty() {
        let _ = draw.gui_tooltip(&lines, mouse);
        return true;
    }
    false
}

fn styled_text(content: impl Into<String>, color: &str, italic: bool) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(color.into());
    if italic {
        style.italic = Some(true);
    }
    Text::literal(content.into()).with_style(style)
}

fn item_tooltip_lines(
    host: &dyn ClientHost,
    id_to_key: &HashMap<String, ItemKey>,
    entry: &ItemEntry,
    extra_hint: Option<String>,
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
    if let Some(hint) = extra_hint {
        lines.push(styled_text(hint, "gray", false));
    }
    if host.setting_bool(MOD_NAME) != Some(false) {
        lines.push(styled_text(format_mod_name(entry.namespace()), "blue", true));
    }
    lines
}

/// Draw hover tooltips for the centered EMI Recipe Screen during `screen_render_post`.
pub fn draw_recipe_tooltip(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    state: &RecipeScreenState,
    layout: &ScreenLayout,
    id_to_key: &HashMap<String, ItemKey>,
    inventory: &HashMap<StackKey, u32>,
    _bom_report: Option<&BomReport>,
    mouse: [f32; 2],
    cycle_tick: usize,
) {
    let [mx, my] = mouse;
    let lines: Vec<Text> = match hit_test(layout, mx, my) {
        HitTarget::Tab(idx) => {
            if let Some(tab) = layout.tabs.iter().find(|t| t.index == idx) {
                let title = if tab.title_key.is_empty() {
                    tab.title_fallback.clone()
                } else {
                    tr(
                        host,
                        tab.title_key.strip_prefix("emi.").unwrap_or(&tab.title_key),
                        &tab.title_fallback,
                    )
                };
                vec![Text::literal(title)]
            } else {
                Vec::new()
            }
        }
        HitTarget::CategoryHeader => {
            let title = if layout.category_title_key.is_empty() {
                layout.category_title_fallback.clone()
            } else {
                tr(
                    host,
                    layout.category_title_key.strip_prefix("emi.").unwrap_or(&layout.category_title_key),
                    &layout.category_title_fallback,
                )
            };
            vec![
                Text::literal(title),
                styled_text(tr(host, "view_all_recipes", "Click to view all recipes"), "gray", false),
            ]
        }
        HitTarget::Workstation(id) => {
            let entry = ItemEntry::plain(id);
            item_tooltip_lines(
                host,
                id_to_key,
                &entry,
                Some(tr(host, "workstation.hint", "Click to view station recipes")),
            )
        }
        HitTarget::RecipeSlot { stacks, chance, .. } => {
            if let Some(entry) = cycling_stack(&stacks, cycle_tick) {
                let hint = if stacks.len() > 1 {
                    Some(format!("{} ({})", tr(host, "slot.hint", "L-Click: Recipes | R-Click: Uses"), stacks.len()))
                } else {
                    None
                };
                let mut lines = item_tooltip_lines(host, id_to_key, entry, hint);
                if let Some(c) = chance {
                    let pct = format!("{}%", (c * 100.0).round() as i32);
                    lines.insert(1, styled_text(format!("{}: {pct}", tr(host, "loot.chance", "Chance")), "gold", false));
                }
                lines
            } else {
                Vec::new()
            }
        }
        HitTarget::FluidSlot(fluid) => {
            let mut lines = Vec::new();
            let name = host.fluid_name(&fluid.id);
            let title = if fluid.amount_mb > 0 {
                format!("{} ({} mB)", if name.is_empty() { &fluid.id } else { &name }, fluid.amount_mb)
            } else if name.is_empty() {
                fluid.id.clone()
            } else {
                name
            };
            lines.push(Text::literal(title));
            lines.push(styled_text(
                tr(host, "slot.hint", "L-Click: Recipes | R-Click: Uses"),
                "gray",
                false,
            ));
            if host.setting_bool(MOD_NAME) != Some(false) {
                lines.push(styled_text(format_mod_name(fluid.namespace()), "blue", true));
            }
            lines
        }
        HitTarget::FillButton { recipe_index, .. } => {
            let can_craft = state
                .active_tab()
                .and_then(|t| t.recipes.get(recipe_index))
                .is_some_and(|r| can_craft_recipe(r, inventory));
            if can_craft {
                vec![
                    Text::literal(tr(host, "fill.title", "Fill recipe")),
                    styled_text(tr(host, "fill.shift", "Shift-click to fill max"), "gray", false),
                ]
            } else {
                vec![
                    Text::literal(tr(host, "fill.title", "Fill recipe")),
                    styled_text(tr(host, "fill.missing", "Missing some ingredients"), "red", false),
                ]
            }
        }
        HitTarget::TreeButton { .. } => {
            vec![Text::literal(tr(host, "bom.open", "View Recipe Tree"))]
        }
        HitTarget::ResolveButton { .. } => {
            vec![Text::literal(tr(host, "bom.resolve.use", "Use this recipe in Recipe Tree"))]
        }
        HitTarget::ResolveRawButton => {
            vec![Text::literal(tr(
                host,
                "bom.resolve.raw.tooltip",
                "Treat as raw / base material (stop expanding)",
            ))]
        }
        HitTarget::DecorationTooltip(tip) => vec![Text::literal(tip)],
        HitTarget::BomBack => vec![Text::literal(tr(host, "back", "Back"))],
        HitTarget::BomResetResolutions => {
            vec![Text::literal(tr(host, "bom.reset", "Reset recipe choices"))]
        }
        HitTarget::BomIdealBatch => {
            if let Some(bom) = &layout.bom {
                vec![
                    Text::literal(format!("{} (x{})", tr(host, "bom.ideal_batch", "Click for ideal batch (zero leftovers)"), bom.ideal_batch)),
                ]
            } else {
                Vec::new()
            }
        }
        HitTarget::BomTreeNode(idx) => {
            if let Some(node) = layout.bom.as_ref().and_then(|b| b.tree_nodes.get(idx)) {
                let mut lines = item_tooltip_lines(host, id_to_key, &node.item, None);
                if node.collapsed {
                    lines.push(styled_text(
                        tr(host, "bom.node.collapsed", "Collapsed (R-Click to expand)"),
                        "yellow",
                        false,
                    ));
                } else if node.recipe_id.is_none() {
                    lines.push(styled_text(
                        tr(host, "bom.node.base", "Base / Raw material"),
                        "gray",
                        false,
                    ));
                } else if node.custom_resolved {
                    lines.push(styled_text(
                        tr(host, "bom.node.custom", "Custom recipe selected"),
                        "gold",
                        false,
                    ));
                }
                if node.is_root {
                    if node.alternative_count > 1 {
                        lines.push(styled_text(
                            tr(host, "bom.node.root_hint", "L-Click: Switch root recipe"),
                            "aqua",
                            false,
                        ));
                    }
                } else if node.alternative_count > 0 {
                    lines.push(styled_text(
                        tr(host, "bom.node.hint", "L: Pick recipe | R: Fold | Shift+R: Base"),
                        "aqua",
                        false,
                    ));
                }
                lines
            } else {
                Vec::new()
            }
        }
        HitTarget::BomItem(entry) => item_tooltip_lines(host, id_to_key, &entry, None),
        _ => Vec::new(),
    };

    if !lines.is_empty() {
        let _ = draw.gui_tooltip(&lines, mouse);
    }
}
