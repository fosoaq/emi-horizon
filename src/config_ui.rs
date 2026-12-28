//! Full-screen EMI Config Screen & Presets Screen renderer, ported 1:1 from
//! `ConfigScreen.java`, `ConfigPresetScreen.java`, `ListWidget.java`, `EmiNameWidget.java`,
//! `ConfigEntryWidget.java`, `GroupNameWidget.java`, and `ConfigJumpButton.java`
//! (https://github.com/emilyploszaj/emi, MIT).

use emi_core::config::EmiConfig;
use emi_core::config_screen::{
    ConfigControlKind, ConfigHit, ConfigScreenLayout, ConfigScreenState, hit_test_config_screen,
};
use emi_core::layout::rect_contains;
use mod_api::{ClientHost, DrawContext, Text};

use crate::tr;
use crate::ui::{TEX_CONFIG, draw_edit_box, draw_left_clipped, draw_sized_button, push_wrapped_text, styled_text};

const EMI_BACKRONYMS: &[(&str, &str, &str)] = &[
    ("Exhaustively", "Many", "Ingredients"),
    ("Even", "More", "Items"),
    ("Endless", "Material", "Information"),
    ("Evolving", "Manufacturing", "Index"),
    ("Explore", "My", "Inventory"),
    ("Efficiently", "Managed", "Inventory"),
    ("Exciting", "Minecraft", "Information"),
    ("Emi's", "Magic", "Inventory"),
    ("E", "M", "I"),
];

/// Exact port of `EmiNameWidget` (`EmiNameWidget.java:101-132`): 3-color rotating EMI backronym title.
fn draw_emi_name_widget(draw: &mut dyn DrawContext, [cx, y]: [f32; 2], tick: u64) {
    let idx = ((tick / 100) as usize) % EMI_BACKRONYMS.len();
    let (p0, p1, p2) = EMI_BACKRONYMS[idx];
    let gap = draw.text_width("  ");
    let w0 = draw.text_width(p0);
    let w1 = draw.text_width(p1);
    let w2 = draw.text_width(p2);
    let total = w0 + gap + w1 + gap + w2;
    let mut x = (cx - total / 2.0).floor();
    draw.text(p0, [x, y], 0xFFEB7BFC, true);
    x += w0 + gap;
    draw.text(p1, [x, y], 0xFF7BFCA2, true);
    x += w1 + gap;
    draw.text(p2, [x, y], 0xFF7BEBFC, true);
}

fn draw_vanilla_btn(draw: &mut dyn DrawContext, rect: [f32; 4], label: Text, active: bool, hovered: bool) {
    let _ = draw.widget_button(rect, &label, active, hovered);
}

/// Format enum config identifiers (`"creative"`, `"lookup_history"`, `"creative_and_registry"`) into
/// clean Title Case matching upstream `EnumWidget.java`.
fn format_enum_label(raw: &str) -> String {
    match raw {
        "creative_and_registry" => "Creative & Registry".into(),
        "millibuckets" => "Millibuckets (mB)".into(),
        "liters" => "Liters (L)".into(),
        "droplets" => "Droplets".into(),
        _ => raw
            .split('_')
            .filter(|w| !w.is_empty())
            .map(|w| {
                let mut chs = w.chars();
                match chs.next() {
                    Some(c) => format!("{}{}", c.to_uppercase(), chs.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

pub fn draw_config_screen(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    _cfg: &EmiConfig,
    state: &ConfigScreenState,
    layout: &ConfigScreenLayout,
    mouse: [f32; 2],
    tick: u64,
) {
    let [sw, sh] = draw.size();
    let [mx, my] = mouse;

    // 1. Exact full-screen Minecraft menu background (`ConfigScreen.java` / `ConfigPresetScreen.java`)
    draw.blur_behind();
    draw.draw_menu_background([0.0, 0.0, sw, sh], true);

    // 2. Scrollable list band (`ListWidget.java:163-193`)
    let lc = layout.list_clip;
    if !draw.tiled_sprite("gui/inworld_menu_list_background", lc, 32.0, u32::MAX) {
        draw.fill(lc, 0x77000000);
    }

    let clipped = draw.push_clip(lc).is_ok();

    // Group & subgroup headers (`GroupNameWidget.java` & `SubGroupNameWidget.java`)
    for g in &layout.groups {
        if g.rect[1] + g.rect[3] < lc[1] - 4.0 || g.rect[1] > lc[1] + lc[3] + 4.0 {
            continue;
        }
        let title = tr(host, g.title_key, g.title_fallback);
        let hovered = rect_contains(g.rect, mx, my) && rect_contains(lc, mx, my);
        let collapse_str = if g.collapsed { "[+]" } else { "[-]" };
        if g.is_subgroup {
            draw.text(&title, [g.rect[0] + 20.0, g.rect[1] + 3.0], 0xFFFFFFFF, true);
            if hovered || g.collapsed {
                draw.text(collapse_str, [g.rect[0], g.rect[1] + 3.0], 0xFFFFFFFF, true);
            }
        } else {
            let tw = draw.text_width(&title);
            let tx = (g.rect[0] + g.rect[2] / 2.0 - tw / 2.0).floor();
            draw.text(&title, [tx, g.rect[1] + 3.0], 0xFFFFFFFF, true);
            if !layout.presets_open && (hovered || g.collapsed) {
                draw.text(collapse_str, [tx - 20.0, g.rect[1] + 3.0], 0xFFFFFFFF, true);
            }
        }
    }

    // Config rows (`ConfigEntryWidget.java:41-62`, `BooleanWidget.java`, `PresetWidget.java`)
    for row in &layout.rows {
        if row.rect[1] + row.rect[3] < lc[1] - 4.0 || row.rect[1] > lc[1] + lc[3] + 4.0 {
            continue;
        }

        if row.is_preset {
            let label = tr(host, row.label_key, row.label_fallback);
            let hov = rect_contains(row.primary_btn, mx, my) && rect_contains(lc, mx, my);
            draw_vanilla_btn(draw, row.primary_btn, Text::literal(label), true, hov);
            continue;
        }

        // Exact white L-shaped tree branch lines for subgroup rows (`ConfigEntryWidget.java:44-53`)
        if row.in_subgroup {
            let bx = row.rect[0] - 10.0;
            let by = row.rect[1];
            let bh = row.rect[3];
            draw.fill([bx + 4.0, by + (bh / 2.0).floor() - 1.0, 6.0, 2.0], 0xFFFFFFFF);
            let stem_h = if row.end_subgroup { (bh / 2.0).floor() + 5.0 } else { bh + 4.0 };
            draw.fill([bx + 2.0, by - 4.0, 2.0, stem_h], 0xFFFFFFFF);
        }

        // Exact `0x66000000` row background strip
        draw.fill(row.rect, 0x66000000);

        let label = tr(host, row.label_key, row.label_fallback);
        let max_label_w = (row.minus_btn.unwrap_or(row.primary_btn)[0] - row.label_pos[0] - 6.0).max(40.0);
        draw_left_clipped(draw, &label, row.label_pos, max_label_w, 0xFFFFFFFF, true);

        let in_list = rect_contains(lc, mx, my);
        let prim_hov = in_list && rect_contains(row.primary_btn, mx, my);
        match &row.control {
            ConfigControlKind::Toggle(val) => {
                // Exact `BooleanWidget.java:27-33`: literal green "true" / red "false" on vanilla button!
                let txt = if *val { styled_text("true", "green", false) } else { styled_text("false", "red", false) };
                draw_vanilla_btn(draw, row.primary_btn, txt, true, prim_hov);
            }
            ConfigControlKind::Cycle(val) => {
                draw_vanilla_btn(draw, row.primary_btn, Text::literal(format_enum_label(val)), true, prim_hov);
            }
            ConfigControlKind::IntStepper { value, .. } => {
                if let Some(m) = row.minus_btn {
                    draw_vanilla_btn(draw, m, Text::literal("-"), true, in_list && rect_contains(m, mx, my));
                }
                draw_vanilla_btn(draw, row.primary_btn, Text::literal(value.to_string()), false, false);
                if let Some(p) = row.plus_btn {
                    draw_vanilla_btn(draw, p, Text::literal("+"), true, in_list && rect_contains(p, mx, my));
                }
            }
            ConfigControlKind::Pages(pages) => {
                let text = if pages.is_empty() {
                    tr(host, "config.none", "(none)")
                } else {
                    pages.iter().map(|t| t.fallback_label()).collect::<Vec<_>>().join(", ")
                };
                draw_vanilla_btn(draw, row.primary_btn, Text::literal(text), true, prim_hov);
            }
            ConfigControlKind::Subpanels(subs) => {
                let text = if subs.is_empty() {
                    tr(host, "config.none", "(none)")
                } else {
                    subs.iter()
                        .map(|s| format!("{}({})", s.kind.fallback_label(), s.rows))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                draw_vanilla_btn(draw, row.primary_btn, Text::literal(text), true, prim_hov);
            }
            ConfigControlKind::KeyBind { label, listening } => {
                let txt = if *listening {
                    styled_text(format!("> {label} <"), "yellow", false)
                } else {
                    Text::literal(label.clone())
                };
                draw_vanilla_btn(draw, row.primary_btn, txt, true, prim_hov);
            }
            ConfigControlKind::Action(_) => {
                let txt = tr(host, "config.apply", "Apply");
                draw_vanilla_btn(draw, row.primary_btn, Text::literal(txt), true, prim_hov);
            }
        }

        if let Some(rb) = row.reset_btn {
            draw_vanilla_btn(draw, rb, Text::literal("R"), true, in_list && rect_contains(rb, mx, my));
        }
    }

    if clipped {
        let _ = draw.pop_clip();
    }

    // 3. Header & footer 2px separator lines (`ListWidget.java:175-180`)
    if !draw.tiled_sprite("gui/inworld_header_separator", [0.0, lc[1] - 2.0, sw, 2.0], 32.0, u32::MAX) {
        draw.fill([0.0, lc[1] - 1.0, sw, 1.0], 0xCC000000);
    }
    if !draw.tiled_sprite("gui/inworld_footer_separator", [0.0, lc[1] + lc[3], sw, 2.0], 32.0, u32::MAX) {
        draw.fill([0.0, lc[1] + lc[3], sw, 1.0], 0xCC000000);
    }

    // 4. Exact Minecraft 6px scrollbar (`ListWidget.java:182-192`)
    if let (Some(track), Some(thumb)) = (layout.scrollbar_track, layout.scrollbar_thumb) {
        draw.fill(track, 0xFF000000);
        draw.fill(thumb, 0xFF808080);
        draw.fill([thumb[0], thumb[1], (thumb[2] - 1.0).max(1.0), (thumb[3] - 1.0).max(1.0)], 0xFFC0C0C0);
    }

    // 5. Left-edge vertical `config.png` jump buttons (`ConfigJumpButton.java`)
    for jb in &layout.jump_buttons {
        let hov = rect_contains(jb.rect, mx, my);
        let tint = if hov { Some(0xFF8099FF) } else { None };
        draw.sprite(TEX_CONFIG, [jb.u, jb.v, 16.0, 16.0], jb.rect, tint);
    }

    // 6. Top animated 3-color EMI Name title (`EmiNameWidget.java`)
    draw_emi_name_widget(draw, layout.title_pos, tick);

    // 7. Bottom footer controls (`ConfigScreen.java:141-165` & `ConfigPresetScreen.java:41-52`)
    if !layout.presets_open {
        let placeholder = tr(host, "config.search", "Search...");
        draw_edit_box(draw, layout.search_box, &state.search, &placeholder, state.search_focused, false, tick);
    }
    if let Some(pb) = layout.presets_btn {
        let lbl = tr(host, "config.tab.presets", "Presets");
        draw_vanilla_btn(draw, pb, Text::literal(lbl), true, rect_contains(pb, mx, my));
    }
    if let Some(gb) = layout.global_btn {
        let hov = rect_contains(gb, mx, my);
        draw_sized_button(draw, gb, 164.0, 0.0, true, hov);
    }

    let reset_lbl = if layout.change_count > 0 {
        format!("{} ({})", tr(host, "config.reset", "Reset"), layout.change_count)
    } else {
        tr(host, "config.reset", "Reset")
    };
    draw_vanilla_btn(
        draw,
        layout.revert_btn,
        Text::literal(reset_lbl),
        layout.change_count > 0,
        layout.change_count > 0 && rect_contains(layout.revert_btn, mx, my),
    );
    let done_lbl = tr(host, "config.done", "Done");
    draw_vanilla_btn(draw, layout.done_btn, Text::literal(done_lbl), true, rect_contains(layout.done_btn, mx, my));
}

pub fn draw_config_tooltip(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    layout: &ConfigScreenLayout,
    mouse: [f32; 2],
) {
    let [mx, my] = mouse;
    match hit_test_config_screen(layout, mx, my) {
        ConfigHit::Jump(id) => {
            if let Some(jb) = layout.jump_buttons.iter().find(|j| j.id == id) {
                let title = tr(host, jb.title_key, jb.title_fallback);
                let _ = draw.gui_tooltip(&[Text::literal(title)], mouse);
            }
        }
        ConfigHit::GlobalToggle => {
            let mut lines = vec![Text::literal("Global Config")];
            push_wrapped_text(
                &mut lines,
                "EMI saves configuration in emi-client.toml for your Horizon profile.",
                38,
                "gray",
                false,
            );
            let _ = draw.gui_tooltip(&lines, mouse);
        }
        ConfigHit::Primary(f) | ConfigHit::Minus(f) | ConfigHit::Plus(f) | ConfigHit::Reset(f) | ConfigHit::Row(f) => {
            let Some(row) = layout.rows.iter().find(|r| r.field == f) else {
                return;
            };
            let title = tr(host, row.label_key, row.label_fallback);
            let desc = tr(host, row.tooltip_key, row.tooltip_fallback);
            let mut lines = vec![Text::literal(title)];
            push_wrapped_text(&mut lines, &desc, 40, "gray", false);
            let _ = draw.gui_tooltip(&lines, mouse);
        }
        _ => {}
    }
}
