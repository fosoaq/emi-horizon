//! Pure RGBA8 recipe screenshot cropping, nearest-neighbor scaling, and filename generation.
//!
//! Ported from `EmiScreenshotRecorder.java` (https://github.com/emilyploszaj/emi, MIT).

/// Crop `gui_rect` (`[x, y, w, h]` in GUI pixels) out of a full-frame RGBA8 screenshot
/// (`src_w × src_h` pixels covering `screen_size` GUI pixels), and nearest-neighbor scale it
/// according to `scale`:
/// - `scale <= 0`: keep native framebuffer resolution of the cropped region.
/// - `scale >= 1`: scale to `gui_w * scale × gui_h * scale` (clamped `1..=8`) for crisp pixel art.
pub fn crop_and_scale_rgba(
    src_w: u32,
    src_h: u32,
    src_rgba: &[u8],
    gui_rect: [f32; 4],
    screen_size: [f32; 2],
    scale: i32,
) -> Option<(u32, u32, Vec<u8>)> {
    let expected_len = (src_w as usize).checked_mul(src_h as usize)?.checked_mul(4)?;
    if src_w == 0 || src_h == 0 || src_rgba.len() != expected_len {
        return None;
    }
    if screen_size[0] <= 0.0 || screen_size[1] <= 0.0 || gui_rect[2] <= 0.0 || gui_rect[3] <= 0.0 {
        return None;
    }

    let fx = src_w as f32 / screen_size[0];
    let fy = src_h as f32 / screen_size[1];

    let x0 = (gui_rect[0] * fx).floor().clamp(0.0, src_w as f32) as u32;
    let y0 = (gui_rect[1] * fy).floor().clamp(0.0, src_h as f32) as u32;
    let x1 = ((gui_rect[0] + gui_rect[2]) * fx).ceil().clamp(0.0, src_w as f32) as u32;
    let y1 = ((gui_rect[1] + gui_rect[3]) * fy).ceil().clamp(0.0, src_h as f32) as u32;

    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let crop_w = x1 - x0;
    let crop_h = y1 - y0;

    let (dst_w, dst_h) = if scale <= 0 {
        (crop_w, crop_h)
    } else {
        let s = (scale as u32).clamp(1, 8);
        let gw = (gui_rect[2].round().max(1.0) as u32).saturating_mul(s).min(4096);
        let gh = (gui_rect[3].round().max(1.0) as u32).saturating_mul(s).min(4096);
        (gw.max(1), gh.max(1))
    };

    let mut out = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    for dy in 0..dst_h {
        let sy = y0 + (((dy as u64) * (crop_h as u64)) / (dst_h as u64)).min((crop_h - 1) as u64) as u32;
        for dx in 0..dst_w {
            let sx = x0 + (((dx as u64) * (crop_w as u64)) / (dst_w as u64)).min((crop_w - 1) as u64) as u32;
            let src_idx = ((sy as usize) * (src_w as usize) + (sx as usize)) * 4;
            let dst_idx = ((dy as usize) * (dst_w as usize) + (dx as usize)) * 4;
            out[dst_idx..dst_idx + 4].copy_from_slice(&src_rgba[src_idx..src_idx + 4]);
        }
    }
    Some((dst_w, dst_h, out))
}

/// Build a safe relative path inside the player's `screenshots/` directory (`emi/<recipe>.png`),
/// matching `EmiScreenshotRecorder.java`.
pub fn recipe_screenshot_filename(recipe_id: &str, counter: u32) -> String {
    let mut clean = String::with_capacity(recipe_id.len());
    for ch in recipe_id.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            clean.push(ch);
        } else if ch == ':' || ch == '/' || ch == '.' {
            clean.push('_');
        }
    }
    let clean = clean.trim_matches('_');
    let stem = if clean.is_empty() { "recipe" } else { clean };
    if counter == 0 { format!("emi/{stem}.png") } else { format!("emi/{stem}_{counter}.png") }
}
