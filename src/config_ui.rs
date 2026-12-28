//! In-game EMI Config Screen renderer and tooltip drawer (`ConfigScreen.java`, MIT).
//!
//! Rendered as an in-place overlay over inventory, container, and creative screens with blurred backdrop,
//! live search box, category tabs, clipped scrollable option rows, interactive toggles/enums/steppers/
//! page editors/keybind capture/presets, per-row reset buttons, and hover tooltips.

use emi_core::config::EmiConfig;
use emi_core::config_screen::{
    ConfigControlKind, ConfigHit, ConfigScreenLayout, ConfigScreenState, hit_test_config_screen,
};
use emi_core::layout::rect_contains;
use mod_api::{ClientHost, DrawContext, Text};

use crate::tr;
use crate::ui::{draw_bevel_panel, draw_centered_clipped, draw_left_clipped, draw_small_button};

pub fn draw_config_screen(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    _cfg: &EmiConfig,
    state: &ConfigScreenState,
    layout: &ConfigScreenLayout,
    mouse: [f32; 2],
) {
    let [sw, sh] = draw.size();
    let [mx, my] = mouse;

    draw.blur_behind();
    draw.fill_gradient([0.0, 0.0, sw, sh], 0xAA101010, 0xCC101010);

    // Main beveled panel
    draw_bevel_panel(draw, layout.panel);

    // Title
    let title = tr(host, "config.title", "EMI Configuration");
    draw_centered_clipped(
        draw,
        &title,
        layout.panel[0] + layout.panel[2] / 2.0,
        layout.panel[1] + 7.0,
        layout.panel[2] - 20.0,
        0xFFFFFFFF,
    );

    // Search box
    let sb = layout.search_box;
    let sb_border = if state.search_focused { 0xFFFFFFFF } else { 0xFFA0A0A0 };
    draw.fill([sb[0], sb[1], sb[2], 1.0], sb_border);
    draw.fill([sb[0], sb[1] + sb[3] - 1.0, sb[2], 1.0], sb_border);
    draw.fill([sb[0], sb[1], 1.0, sb[3]], sb_border);
    draw.fill([sb[0] + sb[2] - 1.0, sb[1], 1.0, sb[3]], sb_border);
    draw.fill([sb[0] + 1.0, sb[1] + 1.0, sb[2] - 2.0, sb[3] - 2.0], 0xFF000000);
    let (search_text, search_color) = if state.search.is_empty() && !state.search_focused {
        (tr(host, "config.search", "Search config..."), 0xFF808080)
    } else if state.search_focused {
        (format!("{}_", state.search), 0xFFFFFFFF)
    } else {
        (state.search.clone(), 0xFFE0E0E0)
    };
    draw_left_clipped(draw, &search_text, [sb[0] + 4.0, sb[1] + 4.0], sb[2] - 8.0, search_color, false);

    // Category tabs
    for &(tab, rect) in &layout.tabs {
        let active = state.active_tab == tab;
        let hovered = rect_contains(rect, mx, my);
        let (k, fb) = tab.label_key();
        let label = tr(host, k, fb);
        draw_small_button(draw, rect, &label, !active, hovered);
        if active {
            draw.fill([rect[0] + 1.0, rect[1] + rect[3] - 2.0, rect[2] - 2.0, 2.0], 0xFFFFD84D);
        }
    }

    // List container background
    let clip = layout.list_clip;
    draw.fill([clip[0], clip[1], clip[2], clip[3]], 0xFF282828);
    draw.fill([clip[0], clip[1], clip[2], 1.0], 0xFF181818);
    draw.fill([clip[0], clip[1] + clip[3] - 1.0, clip[2], 1.0], 0xFF606060);

    // Clipped scrollable rows
    let clipped = draw.push_clip(clip).is_ok();
    for group in &layout.groups {
        if group.rect[1] + group.rect[3] < clip[1] || group.rect[1] > clip[1] + clip[3] {
            continue;
        }
        draw.fill(group.rect, 0xFF383838);
        let gtitle = tr(host, group.title_key, group.title_fallback);
        draw_left_clipped(
            draw,
            &gtitle,
            [group.rect[0] + 5.0, group.rect[1] + 4.0],
            group.rect[2] - 10.0,
            0xFFFFE066,
            true,
        );
    }

    for row in &layout.rows {
        if row.rect[1] + row.rect[3] < clip[1] || row.rect[1] > clip[1] + clip[3] {
            continue;
        }
        let row_hovered = rect_contains(clip, mx, my) && rect_contains(row.rect, mx, my);
        let bg = if row_hovered { 0xFF3C3C3C } else { 0xFF2E2E2E };
        draw.fill(row.rect, bg);

        let label = tr(host, row.label_key, row.label_fallback);
        let label_max_w = (row.minus_btn.unwrap_or(row.primary_btn)[0] - row.label_pos[0] - 6.0).max(40.0);
        draw_left_clipped(draw, &label, row.label_pos, label_max_w, 0xFFF0F0F0, true);

        match &row.control {
            ConfigControlKind::Toggle(val) => {
                let text = if *val { tr(host, "config.on", "ON") } else { tr(host, "config.off", "OFF") };
                let hov = rect_contains(clip, mx, my) && rect_contains(row.primary_btn, mx, my);
                draw_small_button(draw, row.primary_btn, &text, true, hov);
                let accent = if *val { 0xFF44DD44 } else { 0xFFDD4444 };
                draw.fill([row.primary_btn[0] + 2.0, row.primary_btn[1] + 2.0, 2.0, row.primary_btn[3] - 4.0], accent);
            }
            ConfigControlKind::Cycle(val) => {
                let hov = rect_contains(clip, mx, my) && rect_contains(row.primary_btn, mx, my);
                draw_small_button(draw, row.primary_btn, val, true, hov);
            }
            ConfigControlKind::IntStepper { value, .. } => {
                if let Some(m) = row.minus_btn {
                    let hov = rect_contains(clip, mx, my) && rect_contains(m, mx, my);
                    draw_small_button(draw, m, "-", true, hov);
                }
                draw.fill(row.primary_btn, 0xFF1A1A1A);
                draw_centered_clipped(
                    draw,
                    &value.to_string(),
                    row.primary_btn[0] + row.primary_btn[2] / 2.0,
                    row.primary_btn[1] + 4.0,
                    row.primary_btn[2] - 4.0,
                    0xFFFFFFFF,
                );
                if let Some(p) = row.plus_btn {
                    let hov = rect_contains(clip, mx, my) && rect_contains(p, mx, my);
                    draw_small_button(draw, p, "+", true, hov);
                }
            }
            ConfigControlKind::Pages(pages) => {
                let label = if pages.is_empty() {
                    tr(host, "config.none", "(empty)")
                } else {
                    pages.iter().map(|p| p.fallback_label()).collect::<Vec<_>>().join(", ")
                };
                let hov = rect_contains(clip, mx, my) && rect_contains(row.primary_btn, mx, my);
                draw_small_button(draw, row.primary_btn, &label, true, hov);
            }
            ConfigControlKind::Subpanels(subs) => {
                let label = if subs.is_empty() {
                    tr(host, "config.none", "(none)")
                } else {
                    subs.iter()
                        .map(|s| format!("{}({})", s.kind.fallback_label(), s.rows))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let hov = rect_contains(clip, mx, my) && rect_contains(row.primary_btn, mx, my);
                draw_small_button(draw, row.primary_btn, &label, true, hov);
            }
            ConfigControlKind::KeyBind { label, listening } => {
                let hov = rect_contains(clip, mx, my) && rect_contains(row.primary_btn, mx, my);
                draw_small_button(draw, row.primary_btn, label, true, hov || *listening);
                if *listening {
                    draw.fill(
                        [
                            row.primary_btn[0] + 1.0,
                            row.primary_btn[1] + row.primary_btn[3] - 2.0,
                            row.primary_btn[2] - 2.0,
                            2.0,
                        ],
                        0xFFFFD84D,
                    );
                }
            }
            ConfigControlKind::Action(lbl) => {
                let text = tr(host, "config.apply", lbl);
                let hov = rect_contains(clip, mx, my) && rect_contains(row.primary_btn, mx, my);
                draw_small_button(draw, row.primary_btn, &text, true, hov);
            }
        }

        if let Some(rb) = row.reset_btn {
            let hov = rect_contains(clip, mx, my) && rect_contains(rb, mx, my);
            draw_small_button(draw, rb, "R", true, hov);
        }
    }
    if clipped {
        let _ = draw.pop_clip();
    }

    // Scrollbar
    if let (Some(track), Some(thumb)) = (layout.scrollbar_track, layout.scrollbar_thumb) {
        draw.fill(track, 0xFF181818);
        draw.fill(thumb, 0xFF888888);
    }

    // Footer buttons
    let revert_lbl = tr(host, "config.revert", "Revert");
    let defaults_lbl = tr(host, "config.defaults", "Reset Defaults");
    let done_lbl = tr(host, "config.done", "Done");
    draw_small_button(draw, layout.revert_btn, &revert_lbl, true, rect_contains(layout.revert_btn, mx, my));
    draw_small_button(draw, layout.defaults_btn, &defaults_lbl, true, rect_contains(layout.defaults_btn, mx, my));
    draw_small_button(draw, layout.done_btn, &done_lbl, true, rect_contains(layout.done_btn, mx, my));
}

pub fn draw_config_tooltip(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    layout: &ConfigScreenLayout,
    mouse: [f32; 2],
) {
    let [mx, my] = mouse;
    let field = match hit_test_config_screen(layout, mx, my) {
        ConfigHit::Primary(f) | ConfigHit::Minus(f) | ConfigHit::Plus(f) | ConfigHit::Reset(f) | ConfigHit::Row(f) => f,
        _ => return,
    };
    let Some(row) = layout.rows.iter().find(|r| r.field == field) else {
        return;
    };
    let title = tr(host, row.label_key, row.label_fallback);
    let desc = tr(host, row.tooltip_key, row.tooltip_fallback);
    let mut lines = vec![Text::literal(title)];
    crate::ui::push_wrapped_text(&mut lines, &desc, 40, "gray", false);
    let _ = draw.gui_tooltip(&lines, mouse);
}
