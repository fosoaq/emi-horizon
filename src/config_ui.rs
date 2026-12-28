//! Full-screen EMI Config Screen, ConfigEnumScreen & ConfigPresetScreen renderer,
//! ported 1:1 from `ConfigScreen.java`, `ConfigEnumScreen.java`, `ConfigPresetScreen.java`,
//! `ListWidget.java`, `EmiNameWidget.java`, `ConfigEntryWidget.java`, `GroupNameWidget.java`,
//! `IntEdit.java`, `IntGroupWidget.java`, `ScreenAlignWidget.java`, `SidebarPagesWidget.java`,
//! `SidebarSubpanelsWidget.java`, `EmiBindWidget.java`, and `ConfigJumpButton.java`
//! (https://github.com/emilyploszaj/emi, MIT).

use emi_core::config::EmiConfig;
use emi_core::config_screen::{
    ConfigControlKind, ConfigHit, ConfigScreenLayout, ConfigScreenState, IntEditLayout, hit_test_config_screen,
};
use emi_core::layout::rect_contains;
use mod_api::{ClientHost, DrawContext, Text};

use crate::tr;
use crate::ui::{TEX_CONFIG, draw_edit_box, draw_left_clipped, draw_sized_button, push_wrapped_text, styled_text};

/// Exact 21 backronyms from `EmiNameWidget.java:21-43`.
const EMI_BACKRONYMS: &[(&str, &str, &str)] = &[
    ("Emi", "Memy", "Imi"),
    ("Exhaustively", "Many", "Ingredients"),
    ("Explicitly", "Mandated", "Items"),
    ("Endless", "Material", "Information"),
    ("Evolving", "Manufacturing", "Index"),
    ("Evidently,", "Many", "Ingredients"),
    ("Earnestly", "Made", "Imitation"),
    ("Even", "More", "Items"),
    ("Eminence,", "My", "Inception"),
    ("Explore", "My", "Inventory"),
    ("Expounded", "Minutia", "Introspection"),
    ("Exciting", "Minecraft", "Information"),
    ("Expropriated", "Matter", "Insights"),
    ("Efficiently", "Managed", "Inventory"),
    ("Eerily", "Many", "Ingredients"),
    ("Eventually", "Made", "Impressive"),
    ("Exceptionally", "Motionless", "Interface"),
    ("Emi's", "Magic", "Inventory"),
    ("Egad,", "My", "Items!"),
    ("Exploring", "Modified:", "Iridescent"),
    ("E", "M", "I"),
];

const GLITCH_CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789#$%&?!";

struct SimpleRng(u64);

impl SimpleRng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407))
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0
    }
    fn next_usize(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        ((self.next_u64() >> 16) as usize) % bound
    }
}

fn morph_word(seed: u64, tick: u64, first: &str, second: &str, progress: f32, glitch: f32) -> String {
    let target_len =
        (first.len() as f32 + (second.len() as f32 - first.len() as f32) * progress).round().max(1.0) as usize;
    let src = if progress >= 1.0 {
        second
    } else if progress <= 0.0 {
        first
    } else {
        ""
    };
    let mut rng = SimpleRng::new(seed ^ tick.wrapping_mul(2654435761));
    if src.is_empty() {
        let mut out = String::with_capacity(target_len);
        for _ in 0..target_len {
            let idx = rng.next_usize(GLITCH_CHARS.len());
            out.push(GLITCH_CHARS[idx] as char);
        }
        return out;
    }
    if glitch <= 0.01 {
        return src.to_owned();
    }
    let chars: Vec<char> = src.chars().collect();
    let glitch_count = ((chars.len() as f32) * glitch).round() as usize;
    let mut order: Vec<usize> = (0..chars.len()).collect();
    let mut sel_rng = SimpleRng::new(seed ^ 0x9E3779B97F4A7C15);
    for i in (1..order.len()).rev() {
        let j = sel_rng.next_usize(i + 1);
        order.swap(i, j);
    }
    let mut glitched = vec![false; chars.len()];
    for &idx in order.iter().take(glitch_count) {
        glitched[idx] = true;
    }
    let mut out = String::with_capacity(src.len());
    for (i, ch) in chars.into_iter().enumerate() {
        if glitched[i] {
            let gi = rng.next_usize(GLITCH_CHARS.len());
            out.push(GLITCH_CHARS[gi] as char);
        } else {
            out.push(ch);
        }
    }
    out
}

/// Exact port of `EmiNameWidget` (`EmiNameWidget.java:101-132`): 5000ms (100-tick) obfuscated morph
/// across all 21 backronyms in `#EB7BFC`, `#7BFCA2`, `#7BEBFC`.
fn draw_emi_name_widget(draw: &mut dyn DrawContext, [cx, y]: [f32; 2], tick: u64) {
    let slot = tick / 100;
    let phase = tick % 100; // 100 ticks = 5000ms (50ms/tick)
    let mut rng_cur = SimpleRng::new(slot);
    let mut rng_prev = SimpleRng::new(slot.saturating_sub(1));
    let cur = EMI_BACKRONYMS[rng_cur.next_usize(EMI_BACKRONYMS.len())];
    let prev = EMI_BACKRONYMS[rng_prev.next_usize(EMI_BACKRONYMS.len())];

    let (p0, p1, p2) = if phase < 10 {
        let p = phase as f32 / 10.0;
        (
            morph_word(slot ^ 1, tick, prev.0, cur.0, p, 1.0),
            morph_word(slot ^ 2, tick, prev.1, cur.1, p, 1.0),
            morph_word(slot ^ 3, tick, prev.2, cur.2, p, 1.0),
        )
    } else if phase < 20 {
        let g = 1.0 - (phase - 10) as f32 / 10.0;
        (
            morph_word(slot ^ 1, tick, cur.0, cur.0, 1.0, g),
            morph_word(slot ^ 2, tick, cur.1, cur.1, 1.0, g),
            morph_word(slot ^ 3, tick, cur.2, cur.2, 1.0, g),
        )
    } else if phase >= 90 {
        let g = (phase - 90) as f32 / 10.0;
        (
            morph_word(slot ^ 1, tick, cur.0, cur.0, 0.0, g),
            morph_word(slot ^ 2, tick, cur.1, cur.1, 0.0, g),
            morph_word(slot ^ 3, tick, cur.2, cur.2, 0.0, g),
        )
    } else {
        (cur.0.to_owned(), cur.1.to_owned(), cur.2.to_owned())
    };

    let gap = draw.text_width("  ");
    let w0 = draw.text_width(&p0);
    let w1 = draw.text_width(&p1);
    let w2 = draw.text_width(&p2);
    let total = w0 + gap + w1 + gap + w2;
    let mut x = (cx - total / 2.0).floor();
    draw.text(&p0, [x, y], 0xFFEB7BFC, true);
    x += w0 + gap;
    draw.text(&p1, [x, y], 0xFF7BFCA2, true);
    x += w1 + gap;
    draw.text(&p2, [x, y], 0xFF7BEBFC, true);
}

fn draw_vanilla_btn(draw: &mut dyn DrawContext, rect: [f32; 4], label: Text, active: bool, hovered: bool) {
    let _ = draw.widget_button(rect, &label, active, hovered);
}

fn draw_scrollbar(
    draw: &mut dyn DrawContext,
    track: Option<[f32; 4]>,
    thumb: Option<[f32; 4]>,
    dragging: bool,
    mouse: [f32; 2],
) {
    let (Some(track), Some(thumb)) = (track, thumb) else {
        return;
    };
    draw.fill(track, 0xFF000000);
    let active = dragging || rect_contains(thumb, mouse[0], mouse[1]);
    draw.fill(thumb, if active { 0xFF989898 } else { 0xFF808080 });
    draw.fill(
        [thumb[0], thumb[1], (thumb[2] - 1.0).max(1.0), (thumb[3] - 1.0).max(1.0)],
        if active { 0xFFE0E0E0 } else { 0xFFC0C0C0 },
    );
}

fn draw_int_edit(
    draw: &mut dyn DrawContext,
    edit: &IntEditLayout,
    focused: bool,
    focused_text: &str,
    in_list: bool,
    mouse: [f32; 2],
    tick: u64,
) {
    let val_str;
    let display = if focused {
        focused_text
    } else {
        val_str = edit.value.to_string();
        &val_str
    };
    draw_edit_box(draw, edit.text_rect, display, "", focused, false, tick);
    // Exact `IntEdit.java:37-44`: 12x10 Up (`buttons.png u=232, v=48`) & Down (`u=244, v=48`).
    let up_hov = in_list && rect_contains(edit.up_rect, mouse[0], mouse[1]);
    let down_hov = in_list && rect_contains(edit.down_rect, mouse[0], mouse[1]);
    draw_sized_button(draw, edit.up_rect, 232.0, 48.0, true, up_hov);
    draw_sized_button(draw, edit.down_rect, 244.0, 48.0, true, down_hov);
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

    // 1. Exact full-screen Minecraft menu background (`ConfigScreen.java` / `ConfigEnumScreen.java`)
    draw.blur_behind();
    draw.draw_menu_background([0.0, 0.0, sw, sh], true);

    // ── ConfigEnumScreen (`ConfigEnumScreen.java:51-68`) ─────────────────────
    if let Some(ep) = &layout.enum_picker {
        let lc = ep.list_clip;
        if !draw.tiled_sprite("gui/inworld_menu_list_background", lc, 32.0, u32::MAX) {
            draw.fill(lc, 0x77000000);
        }
        let clipped = draw.push_clip(lc).is_ok();
        let in_list = rect_contains(lc, mx, my);
        for c in &ep.choices {
            if c.rect[1] + c.rect[3] < lc[1] - 4.0 || c.rect[1] > lc[1] + lc[3] + 4.0 {
                continue;
            }
            let hov = in_list && rect_contains(c.rect, mx, my);
            let txt = if c.selected { styled_text(c.label, "yellow", false) } else { Text::literal(c.label) };
            draw_vanilla_btn(draw, c.rect, txt, true, hov);
        }
        if clipped {
            let _ = draw.pop_clip();
        }
        if !draw.tiled_sprite("gui/inworld_header_separator", [0.0, lc[1] - 2.0, sw, 2.0], 32.0, u32::MAX) {
            draw.fill([0.0, lc[1] - 1.0, sw, 1.0], 0xCC000000);
        }
        if !draw.tiled_sprite("gui/inworld_footer_separator", [0.0, lc[1] + lc[3], sw, 2.0], 32.0, u32::MAX) {
            draw.fill([0.0, lc[1] + lc[3], sw, 1.0], 0xCC000000);
        }
        draw_scrollbar(draw, ep.scrollbar_track, ep.scrollbar_thumb, state.scrollbar_dragging, mouse);
        draw_emi_name_widget(draw, layout.title_pos, tick);
        let done_lbl = tr(host, "config.done", "Done");
        draw_vanilla_btn(draw, ep.done_btn, Text::literal(done_lbl), true, rect_contains(ep.done_btn, mx, my));
        return;
    }

    // 2. Scrollable list band (`ListWidget.java:163-193`)
    let lc = layout.list_clip;
    if !draw.tiled_sprite("gui/inworld_menu_list_background", lc, 32.0, u32::MAX) {
        draw.fill(lc, 0x77000000);
    }

    let clipped = draw.push_clip(lc).is_ok();
    let in_list = rect_contains(lc, mx, my);

    // Group & subgroup headers (`GroupNameWidget.java` & `SubGroupNameWidget.java`)
    for g in &layout.groups {
        if g.rect[1] + g.rect[3] < lc[1] - 4.0 || g.rect[1] > lc[1] + lc[3] + 4.0 {
            continue;
        }
        let title = tr(host, g.title_key, g.title_fallback);
        let hovered = in_list && rect_contains(g.rect, mx, my);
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

    // Config rows (`ConfigEntryWidget.java` + per-type widgets)
    for row in &layout.rows {
        if row.rect[1] + row.rect[3] < lc[1] - 4.0 || row.rect[1] > lc[1] + lc[3] + 4.0 {
            continue;
        }

        if row.is_preset {
            let label = tr(host, row.label_key, row.label_fallback);
            let hov = in_list && rect_contains(row.primary_btn, mx, my);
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
        let ctrl_left = row.primary_btn[0];
        let max_label_w = (ctrl_left - row.label_pos[0] - 6.0).max(40.0);
        draw_left_clipped(draw, &label, row.label_pos, max_label_w, 0xFFFFFFFF, true);

        let prim_hov = in_list && rect_contains(row.primary_btn, mx, my);
        match &row.control {
            ConfigControlKind::Toggle(val) => {
                // Exact `BooleanWidget.java:27-33`: literal green "true" / red "false"
                let txt = if *val { styled_text("true", "green", false) } else { styled_text("false", "red", false) };
                draw_vanilla_btn(draw, row.primary_btn, txt, true, prim_hov);
            }
            ConfigControlKind::Enum { label, .. } => {
                draw_vanilla_btn(draw, row.primary_btn, Text::literal(label.clone()), true, prim_hov);
            }
            ConfigControlKind::IntGroup(_) => {
                for edit in &row.int_edits {
                    let focused = state.focused_int == Some((row.field, edit.sub));
                    draw_int_edit(draw, edit, focused, &state.focused_int_text, in_list, mouse, tick);
                }
            }
            ConfigControlKind::ScreenAlign { .. } | ConfigControlKind::Pages { .. } => {
                for sb in &row.sub_buttons {
                    let hov = in_list && rect_contains(sb.rect, mx, my);
                    draw_vanilla_btn(draw, sb.rect, Text::literal(sb.label.clone()), true, hov);
                }
            }
            ConfigControlKind::Subpanels { .. } => {
                for edit in &row.int_edits {
                    let focused = state.focused_int == Some((row.field, edit.sub));
                    draw_int_edit(draw, edit, focused, &state.focused_int_text, in_list, mouse, tick);
                }
                for sb in &row.sub_buttons {
                    let hov = in_list && rect_contains(sb.rect, mx, my);
                    draw_vanilla_btn(draw, sb.rect, Text::literal(sb.label.clone()), true, hov);
                }
            }
            ConfigControlKind::KeyBind { label, listening } => {
                let txt = if *listening { styled_text("...", "yellow", false) } else { Text::literal(label.clone()) };
                draw_vanilla_btn(draw, row.primary_btn, txt, true, prim_hov);
                for sb in &row.sub_buttons {
                    let hov = in_list && rect_contains(sb.rect, mx, my);
                    let lbl =
                        if sb.aqua { styled_text(&sb.label, "aqua", false) } else { Text::literal(sb.label.clone()) };
                    draw_vanilla_btn(draw, sb.rect, lbl, true, hov);
                }
            }
            ConfigControlKind::Action(_) => {
                let txt = tr(host, "config.apply", "Apply");
                draw_vanilla_btn(draw, row.primary_btn, Text::literal(txt), true, prim_hov);
            }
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

    // 4. Exact Minecraft 6px draggable scrollbar (`ListWidget.java:182-192`)
    draw_scrollbar(draw, layout.scrollbar_track, layout.scrollbar_thumb, state.scrollbar_dragging, mouse);

    // 5. Left-edge vertical `config.png` jump buttons (`ConfigJumpButton.java`)
    for jb in &layout.jump_buttons {
        let hov = rect_contains(jb.rect, mx, my);
        let tint = if hov { Some(0xFF8099FF) } else { None };
        draw.sprite(TEX_CONFIG, [jb.u, jb.v, 16.0, 16.0], jb.rect, tint);
    }

    // 6. Top animated 3-color morphing EMI Name title (`EmiNameWidget.java`)
    draw_emi_name_widget(draw, layout.title_pos, tick);

    // 7. Bottom footer controls (`ConfigScreen.java:141-165` & `ConfigPresetScreen.java:41-52`)
    if !layout.presets_open {
        let placeholder = tr(host, "config.search", "Search...");
        draw_edit_box(draw, layout.search_box, &state.search, &placeholder, state.search_focused, false, tick);
    }
    if let Some(pb) = layout.presets_btn {
        let lbl = tr(host, "config.presets", "Config Presets");
        draw_vanilla_btn(draw, pb, Text::literal(lbl), true, rect_contains(pb, mx, my));
    }
    if let Some(gb) = layout.global_btn {
        let hov = rect_contains(gb, mx, my);
        draw_sized_button(draw, gb, 164.0, 0.0, true, hov);
    }

    let reset_lbl = format!("{} {} {}", tr(host, "config.revert", "Revert"), layout.change_count, "change(s)");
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
    if let Some(ep) = &layout.enum_picker {
        if let ConfigHit::EnumChoice(idx) = hit_test_config_screen(layout, mx, my) {
            if let Some(c) = ep.choices.get(idx) {
                let mut lines = vec![Text::literal(c.label)];
                push_wrapped_text(&mut lines, c.tooltip, 40, "gray", false);
                let _ = draw.gui_tooltip(&lines, mouse);
            }
        }
        return;
    }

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
        ConfigHit::IntText(f, sub) | ConfigHit::IntUp(f, sub) | ConfigHit::IntDown(f, sub) => {
            if let Some(row) = layout.rows.iter().find(|r| r.field == f) {
                if let Some(edit) = row.int_edits.iter().find(|e| e.sub == sub) {
                    let mut lines = vec![Text::literal(edit.label)];
                    push_wrapped_text(&mut lines, "Click arrows: ±1, Ctrl: ±5, Shift: ±10", 40, "gray", false);
                    let _ = draw.gui_tooltip(&lines, mouse);
                }
            }
        }
        ConfigHit::BindClear(_) => {
            let _ = draw.gui_tooltip(&[Text::literal("Unbind key")], mouse);
        }
        ConfigHit::Primary(f) | ConfigHit::Row(f) => {
            let Some(row) = layout.rows.iter().find(|r| r.field == f) else {
                return;
            };
            let title = tr(host, row.label_key, row.label_fallback);
            let desc = tr(host, row.tooltip_key, row.tooltip_fallback);
            let mut lines = vec![Text::literal(title)];
            push_wrapped_text(&mut lines, &desc, 40, "gray", false);
            let _ = draw.gui_tooltip(&lines, mouse);
        }
        ConfigHit::OpenEnum(_) => {
            // Find the row under cursor and show its description.
            for row in &layout.rows {
                if rect_contains(row.rect, mx, my) {
                    let title = tr(host, row.label_key, row.label_fallback);
                    let desc = tr(host, row.tooltip_key, row.tooltip_fallback);
                    let mut lines = vec![Text::literal(title)];
                    push_wrapped_text(&mut lines, &desc, 40, "gray", false);
                    let _ = draw.gui_tooltip(&lines, mouse);
                    break;
                }
            }
        }
        _ => {}
    }
}
