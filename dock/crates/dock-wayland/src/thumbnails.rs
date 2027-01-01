use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use dock_ipc::HyprClientInfo;
use dock_xdg::decode_png_bytes;

/// Directory used to store transient minimized window PNG thumbnails.
pub fn thumbs_dir() -> PathBuf {
    if let Some(dir) = env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir).join("hyprlithic-dock").join("thumbs");
    }
    // SAFETY: `geteuid` has no preconditions and never fails.
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/tmp/hyprlithic-dock-{uid}/thumbs"))
}

/// Sanitize a Hyprland window address into a safe single-segment filename stem.
fn sanitize_addr_stem(addr: &str) -> String {
    let trimmed = addr.trim().strip_prefix("0x").or_else(|| addr.trim().strip_prefix("0X")).unwrap_or(addr.trim());
    let cleaned: String = trimmed
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if cleaned.is_empty() {
        "unknown".to_string()
    } else {
        cleaned
    }
}

/// Path for a cached window thumbnail PNG under [`thumbs_dir`].
pub fn thumb_path_for(addr: &str) -> PathBuf {
    thumbs_dir().join(format!("{}.png", sanitize_addr_stem(addr)))
}

/// Capture a screenshot of `client`'s window region via `grim -g` into [`thumb_path_for`].
///
/// Returns `None` gracefully if geometry is unavailable, `grim` is missing, or capture fails.
pub fn capture_window_thumbnail(client: &HyprClientInfo) -> Option<PathBuf> {
    let (x, y, w, h) = client.capture_geometry()?;
    let dir = thumbs_dir();
    if fs::create_dir_all(&dir).is_err() {
        return None;
    }
    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));

    let dest = thumb_path_for(&client.address);
    let tmp = dir.join(format!(
        ".{}.{}.tmp.png",
        sanitize_addr_stem(&client.address),
        std::process::id()
    ));
    let geom = format!("{x},{y} {w}x{h}");

    let status = Command::new("grim")
        .args(["-g", &geom, "-t", "png"])
        .arg(&tmp)
        .status()
        .ok()?;
    if !status.success() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    if fs::rename(&tmp, &dest).is_err() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    Some(dest)
}

/// Remove a cached thumbnail PNG if it exists.
pub fn remove_thumbnail(addr: &str) {
    let path = thumb_path_for(addr);
    let _ = fs::remove_file(path);
}

/// Load a cached thumbnail PNG from disk into straight RGBA8 pixels.
pub fn load_thumbnail_rgba8(addr: &str) -> Option<(Vec<u8>, u32, u32)> {
    let path = thumb_path_for(addr);
    load_thumbnail_from_path(&path)
}

fn load_thumbnail_from_path(path: &Path) -> Option<(Vec<u8>, u32, u32)> {
    let bytes = fs::read(path).ok()?;
    let decoded = decode_png_bytes(&bytes, Some(path.to_path_buf())).ok()?;
    Some((decoded.pixels, decoded.width, decoded.height))
}

#[inline]
fn rounded_rect_sdf(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - hw + r;
    let qy = (py - cy).abs() - hh + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn blend_over(dst: &mut [u8], sr: f32, sg: f32, sb: f32, sa: f32) {
    if sa <= 0.0005 {
        return;
    }
    let dr = dst[0] as f32 / 255.0;
    let dg = dst[1] as f32 / 255.0;
    let db = dst[2] as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;

    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0005 {
        dst[0] = 0;
        dst[1] = 0;
        dst[2] = 0;
        dst[3] = 0;
        return;
    }
    let out_r = (sr * sa + dr * da * (1.0 - sa)) / out_a;
    let out_g = (sg * sa + dg * da * (1.0 - sa)) / out_a;
    let out_b = (sb * sa + db * da * (1.0 - sa)) / out_a;

    dst[0] = (out_r.clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[1] = (out_g.clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[2] = (out_b.clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
}

/// Bilinearly sample straight RGBA8 pixels at normalized UV coordinates `[0, 1]`.
fn sample_bilinear(src: &[u8], w: u32, h: u32, u: f32, v: f32) -> [f32; 4] {
    if w == 0 || h == 0 || src.len() < (w as usize * h as usize * 4) {
        return [0.0; 4];
    }
    let fx = (u.clamp(0.0, 1.0) * (w.saturating_sub(1)) as f32).clamp(0.0, (w - 1) as f32);
    let fy = (v.clamp(0.0, 1.0) * (h.saturating_sub(1)) as f32).clamp(0.0, (h - 1) as f32);
    let x0 = fx.floor() as u32;
    let y0 = fy.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let idx = |x: u32, y: u32| ((y * w + x) * 4) as usize;
    let c00 = &src[idx(x0, y0)..idx(x0, y0) + 4];
    let c10 = &src[idx(x1, y0)..idx(x1, y0) + 4];
    let c01 = &src[idx(x0, y1)..idx(x0, y1) + 4];
    let c11 = &src[idx(x1, y1)..idx(x1, y1) + 4];

    let mut out = [0.0f32; 4];
    for ch in 0..4 {
        let top = c00[ch] as f32 * (1.0 - tx) + c10[ch] as f32 * tx;
        let bot = c01[ch] as f32 * (1.0 - tx) + c11[ch] as f32 * tx;
        out[ch] = (top * (1.0 - ty) + bot * ty) / 255.0;
    }
    out
}

/// Composite a macOS-style minimized window tile into a `size x size` straight RGBA8 buffer.
///
/// - When `screenshot` is `Some`, draws the window capture inside an aspect-ratio-preserving
///   rounded rectangle with a subtle 1px translucent hairline border.
/// - When `screenshot` is `None`, draws a clean frosted window card with `app_icon` centered.
/// - In both cases, composites `app_icon` as a crisp badge in the bottom-right corner.
pub fn composite_minimized_tile_rgba8(
    size: i32,
    screenshot: Option<(&[u8], u32, u32)>,
    app_icon: &[u8],
    icon_w: u32,
    icon_h: u32,
) -> Vec<u8> {
    let s = size.max(16) as u32;
    let sf = s as f32;
    let mut buf = vec![0u8; (s * s * 4) as usize];

    // Compute aspect-fit window card rectangle inside the tile with clean margins.
    let max_w = sf * 0.90;
    let max_h = sf * 0.78;
    let aspect = match screenshot {
        Some((_, sw, sh)) if sw > 0 && sh > 0 => (sw as f32 / sh as f32).clamp(0.55, 2.0),
        _ => 1.38,
    };
    let (card_w, card_h) = if aspect >= max_w / max_h {
        (max_w, max_w / aspect)
    } else {
        (max_h * aspect, max_h)
    };
    let card_cx = sf * 0.5;
    let card_cy = sf * 0.48;
    let card_hw = card_w * 0.5;
    let card_hh = card_h * 0.5;
    let card_r = (card_h.min(card_w) * 0.14).clamp(4.0, sf * 0.12);
    let border_w = (sf / 64.0).clamp(1.0, 2.0);

    // 1. Draw subtle drop shadow + rounded window card + screenshot or fallback gradient.
    for y in 0..s {
        let py = y as f32 + 0.5;
        for x in 0..s {
            let px = x as f32 + 0.5;
            let idx = ((y * s + x) * 4) as usize;

            // Soft drop shadow slightly below the card.
            let sd_shadow = rounded_rect_sdf(px, py - sf * 0.025, card_cx, card_cy, card_hw, card_hh, card_r);
            if sd_shadow < 4.5 {
                let sh_a = (1.0 - ((sd_shadow + 1.0) / 5.5).clamp(0.0, 1.0)).powf(2.0) * 0.36;
                blend_over(&mut buf[idx..idx + 4], 0.0, 0.0, 0.0, sh_a);
            }

            let sd = rounded_rect_sdf(px, py, card_cx, card_cy, card_hw, card_hh, card_r);
            if sd <= 1.0 {
                let coverage = (0.5 - sd).clamp(0.0, 1.0);
                if let Some((shot, sw, sh)) = screenshot {
                    let u = ((px - (card_cx - card_hw)) / card_w).clamp(0.0, 1.0);
                    let v = ((py - (card_cy - card_hh)) / card_h).clamp(0.0, 1.0);
                    let c = sample_bilinear(shot, sw, sh, u, v);
                    blend_over(&mut buf[idx..idx + 4], c[0], c[1], c[2], c[3].max(0.95) * coverage);
                } else {
                    // Clean frosted window card fallback (macOS dark/translucent glass vibe).
                    let t = ((py - (card_cy - card_hh)) / card_h).clamp(0.0, 1.0);
                    let base_r = 0.20 + (0.12 - 0.20) * t;
                    let base_g = 0.22 + (0.14 - 0.22) * t;
                    let base_b = 0.26 + (0.18 - 0.26) * t;
                    blend_over(&mut buf[idx..idx + 4], base_r, base_g, base_b, 0.94 * coverage);

                    // Subtle top titlebar sheen band.
                    if t < 0.16 {
                        let bar_a = (1.0 - t / 0.16) * 0.16 * coverage;
                        blend_over(&mut buf[idx..idx + 4], 1.0, 1.0, 1.0, bar_a);
                    }
                }

                // Crisp translucent inner hairline border.
                if sd > -border_w {
                    let edge_t = ((sd + border_w) / border_w).clamp(0.0, 1.0);
                    blend_over(&mut buf[idx..idx + 4], 1.0, 1.0, 1.0, 0.30 * edge_t * coverage);
                }
            }
        }
    }

    // 2. When no screenshot is available, draw the parent app icon centered inside the card.
    if screenshot.is_none() && icon_w > 0 && icon_h > 0 {
        let center_sz = (card_h.min(card_w) * 0.56).max(8.0);
        let x0 = card_cx - center_sz * 0.5;
        let y0 = card_cy - center_sz * 0.5 + sf * 0.02;
        let x_start = x0.floor().max(0.0) as u32;
        let y_start = y0.floor().max(0.0) as u32;
        let x_end = (x0 + center_sz).ceil().min(sf) as u32;
        let y_end = (y0 + center_sz).ceil().min(sf) as u32;
        for y in y_start..y_end {
            let v = (y as f32 + 0.5 - y0) / center_sz;
            for x in x_start..x_end {
                let u = (x as f32 + 0.5 - x0) / center_sz;
                let c = sample_bilinear(app_icon, icon_w, icon_h, u, v);
                let idx = ((y * s + x) * 4) as usize;
                blend_over(&mut buf[idx..idx + 4], c[0], c[1], c[2], c[3]);
            }
        }
    }

    // 3. Composite small parent app icon badge in the bottom-right corner of the card.
    if icon_w > 0 && icon_h > 0 {
        let badge_sz = (sf * 0.34).clamp(10.0, sf * 0.40);
        let badge_r = badge_sz * 0.24;
        let bx1 = (card_cx + card_hw + sf * 0.02).min(sf - 1.0);
        let by1 = (card_cy + card_hh + sf * 0.06).min(sf - 1.0);
        let bx0 = (bx1 - badge_sz).max(0.0);
        let by0 = (by1 - badge_sz).max(0.0);
        let bcx = (bx0 + bx1) * 0.5;
        let bcy = (by0 + by1) * 0.5;
        let bhw = (bx1 - bx0) * 0.5;
        let bhh = (by1 - by0) * 0.5;

        let xs = (bx0 - 3.0).floor().max(0.0) as u32;
        let ys = (by0 - 3.0).floor().max(0.0) as u32;
        let xe = (bx1 + 3.0).ceil().min(sf) as u32;
        let ye = (by1 + 3.0).ceil().min(sf) as u32;

        for y in ys..ye {
            let py = y as f32 + 0.5;
            for x in xs..xe {
                let px = x as f32 + 0.5;
                let idx = ((y * s + x) * 4) as usize;
                let sd = rounded_rect_sdf(px, py, bcx, bcy, bhw, bhh, badge_r);
                if sd < 3.0 {
                    let sh_a = (1.0 - ((sd + 0.5) / 3.5).clamp(0.0, 1.0)).powf(2.0) * 0.45;
                    blend_over(&mut buf[idx..idx + 4], 0.0, 0.0, 0.0, sh_a);
                }
                if sd <= 1.0 {
                    let u = ((px - bx0) / (bx1 - bx0).max(1.0)).clamp(0.0, 1.0);
                    let v = ((py - by0) / (by1 - by0).max(1.0)).clamp(0.0, 1.0);
                    let c = sample_bilinear(app_icon, icon_w, icon_h, u, v);
                    let cov = (0.5 - sd).clamp(0.0, 1.0);
                    blend_over(&mut buf[idx..idx + 4], c[0], c[1], c[2], c[3] * cov);
                }
            }
        }
    }

    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_window_address_for_thumbnail_path() {
        assert_eq!(sanitize_addr_stem("0x5ECD16432B80"), "5ecd16432b80");
        assert_eq!(sanitize_addr_stem("../../etc/passwd"), "ecad");
        assert_eq!(sanitize_addr_stem("   "), "unknown");
    }

    #[test]
    fn composites_fallback_card_with_rounded_corners_and_badge() {
        let icon = vec![255u8; 32 * 32 * 4];
        let tile = composite_minimized_tile_rgba8(64, None, &icon, 32, 32);
        assert_eq!(tile.len(), 64 * 64 * 4);
        // Outer top-left corner should stay transparent.
        assert_eq!(tile[3], 0);
        // Center of the card should be opaque.
        let center_idx = ((32 * 64 + 32) * 4) as usize;
        assert!(tile[center_idx + 3] > 200);
        // Bottom-right badge region should be opaque white (from app_icon).
        let badge_idx = ((50 * 64 + 50) * 4) as usize;
        assert!(tile[badge_idx + 3] > 200);
        assert!(tile[badge_idx] > 200);
    }

    #[test]
    fn composites_screenshot_with_aspect_preservation_and_badge() {
        let mut shot = vec![0u8; 80 * 40 * 4];
        for px in shot.chunks_exact_mut(4) {
            px[0] = 30;
            px[1] = 140;
            px[2] = 240;
            px[3] = 255;
        }
        let mut icon = vec![0u8; 16 * 16 * 4];
        for px in icon.chunks_exact_mut(4) {
            px[0] = 255;
            px[1] = 80;
            px[2] = 60;
            px[3] = 255;
        }
        let tile = composite_minimized_tile_rgba8(64, Some((&shot, 80, 40)), &icon, 16, 16);
        // Screenshot center pixel should be blue-ish.
        let mid_idx = ((28 * 64 + 32) * 4) as usize;
        assert!(tile[mid_idx + 2] > tile[mid_idx]);
        // Bottom-right badge pixel should be red-ish from app_icon.
        let badge_idx = ((46 * 64 + 46) * 4) as usize;
        assert!(tile[badge_idx] > tile[badge_idx + 2]);
    }
}
