//! Compact pixel-art quantity & fluid volume formatter and glyph layout,
//! ported from `MicroTextRenderer.java` (https://github.com/emilyploszaj/emi, MIT).
//!
//! Uses EMI's `microfont.png` sprite sheet (`emi:gui/microfont`): each glyph has a
//! solid 5×7 outline layer at `(u, v)` tinted by the badge color, and crisp white
//! 3×5 digits at `(u, v + 7)` drawn on top.

use crate::config::FluidUnit;

/// Height in pixels of every glyph cell in `microfont.png`.
pub const MICRO_GLYPH_HEIGHT: i32 = 7;

/// Sprite sheet coordinates for one glyph in `microfont.png`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MicroGlyph {
    pub ch: char,
    pub width: i32,
    pub u: i32,
    pub v: i32,
}

/// One placed glyph in a laid-out micro-text string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedMicroGlyph {
    pub glyph: MicroGlyph,
    pub x_offset: i32,
}

#[derive(Clone, Copy)]
struct UnitScale {
    unit: &'static str,
    shift: usize,
}

const QUANTITY_SCALES: &[UnitScale] = &[
    UnitScale { unit: "", shift: 0 },
    UnitScale { unit: "k", shift: 3 },
    UnitScale { unit: "M", shift: 6 },
    UnitScale { unit: "B", shift: 9 },
    UnitScale { unit: "T", shift: 12 },
    UnitScale { unit: "Q", shift: 15 },
];

const BUCKET_VOLUME_SCALES: &[UnitScale] = &[
    UnitScale { unit: "mB", shift: 0 },
    UnitScale { unit: "B", shift: 3 },
    UnitScale { unit: "kB", shift: 6 },
    UnitScale { unit: "MB", shift: 9 },
    UnitScale { unit: "GB", shift: 12 },
    UnitScale { unit: "TB", shift: 15 },
    UnitScale { unit: "PB", shift: 18 },
];

const LITER_VOLUME_SCALES: &[UnitScale] = &[
    UnitScale { unit: "mL", shift: 0 },
    UnitScale { unit: "L", shift: 3 },
    UnitScale { unit: "kL", shift: 6 },
    UnitScale { unit: "ML", shift: 9 },
    UnitScale { unit: "GL", shift: 12 },
    UnitScale { unit: "TL", shift: 15 },
    UnitScale { unit: "PL", shift: 18 },
];

const DROPLET_VOLUME_SCALES: &[UnitScale] = &[
    UnitScale { unit: "d", shift: 0 },
    UnitScale { unit: "kd", shift: 3 },
    UnitScale { unit: "Md", shift: 6 },
    UnitScale { unit: "Gd", shift: 9 },
    UnitScale { unit: "Td", shift: 12 },
    UnitScale { unit: "Pd", shift: 15 },
];

/// Look up a glyph's sprite sheet coordinates in `microfont.png` (`MicroTextRenderer.java:53-69`).
pub fn micro_char(ch: char) -> Option<MicroGlyph> {
    match ch {
        '0'..='9' => {
            let d = (ch as u8 - b'0') as i32;
            Some(MicroGlyph { ch, width: 5, u: d * 5, v: 0 })
        }
        '.' => Some(MicroGlyph { ch, width: 3, u: 0, v: 14 }),
        'k' => Some(MicroGlyph { ch, width: 5, u: 3, v: 14 }),
        'M' => Some(MicroGlyph { ch, width: 5, u: 8, v: 14 }),
        'B' => Some(MicroGlyph { ch, width: 5, u: 13, v: 14 }),
        'T' => Some(MicroGlyph { ch, width: 5, u: 18, v: 14 }),
        'Q' => Some(MicroGlyph { ch, width: 5, u: 23, v: 14 }),
        'L' => Some(MicroGlyph { ch, width: 5, u: 0, v: 28 }),
        'd' => Some(MicroGlyph { ch, width: 5, u: 5, v: 28 }),
        'm' => Some(MicroGlyph { ch, width: 5, u: 10, v: 28 }),
        'G' => Some(MicroGlyph { ch, width: 5, u: 15, v: 28 }),
        'P' => Some(MicroGlyph { ch, width: 5, u: 20, v: 28 }),
        _ => None,
    }
}

/// Measure pixel width of `text` in `microfont.png` (`MicroTextRenderer.measure`).
/// Adjacent glyphs share their 1px outline border (`refund = 1`).
pub fn measure(text: &str) -> i32 {
    let mut total = 0;
    let mut refund = 0;
    for ch in text.chars() {
        let w = micro_char(ch).map_or(1, |g| g.width);
        total += w - refund;
        refund = 1;
    }
    total
}

/// Compute placed glyph positions (relative to the left edge of the text) and total width.
pub fn layout_micro_text(text: &str) -> (i32, Vec<PlacedMicroGlyph>) {
    let mut x = 0;
    let mut glyphs = Vec::with_capacity(text.len());
    for ch in text.chars() {
        if let Some(glyph) = micro_char(ch) {
            glyphs.push(PlacedMicroGlyph { glyph, x_offset: x });
            x += glyph.width - 1;
        } else {
            x += 1;
        }
    }
    let width = measure(text);
    (width, glyphs)
}

/// Format an item quantity constrained to `constraint` microfont pixels (`MicroTextRenderer.render`).
pub fn format_quantity(amount: u64, constraint: i32) -> String {
    get_constrained_amount(amount, constraint, QUANTITY_SCALES)
}

/// Format a fluid volume (given in millibuckets, where 1000 mB = 1 B = 1 L = 81000 droplets)
/// constrained to `constraint` microfont pixels (`MicroTextRenderer.render`).
pub fn format_volume(amount_mb: u64, unit: FluidUnit, constraint: i32) -> String {
    let (scaled_amount, scales) = match unit {
        FluidUnit::Millibuckets => (amount_mb, BUCKET_VOLUME_SCALES),
        FluidUnit::Liters => (amount_mb, LITER_VOLUME_SCALES),
        FluidUnit::Droplets => (amount_mb.saturating_mul(81), DROPLET_VOLUME_SCALES),
    };
    get_constrained_amount(scaled_amount, constraint, scales)
}

/// Format either an item quantity or a fluid volume (in mB) for `MicroTextRenderer`.
pub fn format_amount(amount: u64, volume: bool, unit: FluidUnit, constraint: i32) -> String {
    if volume { format_volume(amount, unit, constraint) } else { format_quantity(amount, constraint) }
}

fn get_constrained_amount(amount: u64, constraint: i32, scales: &[UnitScale]) -> String {
    let astring = amount.to_string();
    for scale in scales {
        if astring.len() <= scale.shift + 3 {
            for after_decimal in (0..=2).rev() {
                let candidate = construct(&astring, scale.shift, after_decimal, scale.unit);
                if measure(&candidate) <= constraint {
                    return candidate;
                }
            }
            if astring.len() <= scale.shift + 2 {
                return "+".to_owned();
            }
        }
    }
    "+".to_owned()
}

fn construct(amount: &str, shift: usize, after_decimal: usize, unit: &str) -> String {
    let padded = if amount.len() < shift {
        format!("{}{}", "0".repeat(shift - amount.len()), amount)
    } else {
        amount.to_owned()
    };
    let start = padded.len() - shift;
    let before = &padded[..start];
    if after_decimal == 0 {
        return format!("{before}{unit}");
    }
    let end = (start + after_decimal).min(padded.len());
    let after = padded[start..end].trim_end_matches('0');
    if after.is_empty() { format!("{before}{unit}") } else { format!("{before}.{after}{unit}") }
}
