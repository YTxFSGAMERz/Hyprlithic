/// Procedural 128x128 RGBA8 icon set uploaded once through the C++23
/// Lanczos-3 icon atlas during Phase 2 (replaced by Ubuntu Snap/Flatpak/XDG
/// SVG/PNG icons in Phase 3).
#[derive(Debug, Clone, Copy)]
pub struct PlaceholderIconSpec {
    pub top_rgb: [u8; 3],
    pub bot_rgb: [u8; 3],
    pub glyph_rgb: [u8; 3],
    pub kind: u8,
    pub running: bool,
}

pub const DEFAULT_ICONS: [PlaceholderIconSpec; 7] = [
    // Finder-like blue
    PlaceholderIconSpec {
        top_rgb: [48, 178, 255],
        bot_rgb: [12, 98, 240],
        glyph_rgb: [255, 255, 255],
        kind: 0,
        running: true,
    },
    // Browser-like cyan-indigo
    PlaceholderIconSpec {
        top_rgb: [64, 214, 255],
        bot_rgb: [36, 126, 252],
        glyph_rgb: [255, 255, 255],
        kind: 1,
        running: true,
    },
    // Terminal-like dark slate
    PlaceholderIconSpec {
        top_rgb: [56, 60, 68],
        bot_rgb: [24, 26, 30],
        glyph_rgb: [110, 245, 160],
        kind: 2,
        running: true,
    },
    // Files-like crisp white plate (great for testing Dark icon style remap!)
    PlaceholderIconSpec {
        top_rgb: [252, 252, 255],
        bot_rgb: [232, 236, 244],
        glyph_rgb: [52, 120, 246],
        kind: 3,
        running: false,
    },
    // Music-like coral
    PlaceholderIconSpec {
        top_rgb: [255, 96, 122],
        bot_rgb: [232, 42, 74],
        glyph_rgb: [255, 255, 255],
        kind: 4,
        running: false,
    },
    // Notes-like warm amber & white
    PlaceholderIconSpec {
        top_rgb: [255, 214, 64],
        bot_rgb: [245, 166, 35],
        glyph_rgb: [255, 255, 255],
        kind: 5,
        running: false,
    },
    // Settings-like graphite
    PlaceholderIconSpec {
        top_rgb: [152, 158, 168],
        bot_rgb: [88, 92, 102],
        glyph_rgb: [245, 247, 250],
        kind: 6,
        running: false,
    },
];

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).clamp(0.0, 255.0).round() as u8
}

/// Generate a crisp 128x128 straight RGBA8 icon plate with a geometric glyph.
pub fn generate_icon_rgba8(spec: PlaceholderIconSpec, size: i32) -> Vec<u8> {
    let mut buf = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / (size.max(2) - 1) as f32;

    for y in 0..size {
        let fy = y as f32 * inv;
        let bg_r = lerp_u8(spec.top_rgb[0], spec.bot_rgb[0], fy);
        let bg_g = lerp_u8(spec.top_rgb[1], spec.bot_rgb[1], fy);
        let bg_b = lerp_u8(spec.top_rgb[2], spec.bot_rgb[2], fy);

        for x in 0..size {
            let fx = x as f32 * inv;
            let cx = fx - 0.5;
            let cy = fy - 0.5;
            let dist = (cx * cx + cy * cy).sqrt();

            let glyph_hit = match spec.kind {
                0 => {
                    // Minimal geometric smile / split frame
                    let ring = (dist - 0.25).abs() < 0.032 && cy > -0.02;
                    let eye_l = ((cx + 0.12).powi(2) + (cy + 0.11).powi(2)).sqrt() < 0.042;
                    let eye_r = ((cx - 0.12).powi(2) + (cy + 0.11).powi(2)).sqrt() < 0.042;
                    ring || eye_l || eye_r
                }
                1 => {
                    // Compass ring + needle
                    let ring = (dist - 0.27).abs() < 0.032;
                    let needle = (cx * 0.7 + cy * 0.7).abs() < 0.04 && dist < 0.24;
                    ring || needle
                }
                2 => {
                    // Prompt chevron + cursor bar
                    let chev_top = (cx + 0.15 - (cy + 0.04)).abs() < 0.036
                        && cx > -0.24
                        && cx < -0.02
                        && cy > -0.18
                        && cy < 0.02;
                    let chev_bot = (cx + 0.15 + (cy - 0.04)).abs() < 0.036
                        && cx > -0.24
                        && cx < -0.02
                        && cy >= 0.0
                        && cy < 0.18;
                    let bar = cy > 0.08 && cy < 0.15 && cx > 0.01 && cx < 0.24;
                    chev_top || chev_bot || bar
                }
                3 => {
                    // Minimal folder glyph
                    let body = cx.abs() < 0.28 && cy > -0.10 && cy < 0.22;
                    let tab = cx > -0.28 && cx < -0.02 && cy > -0.20 && cy <= -0.10;
                    body || tab
                }
                4 => {
                    // Music note stems + heads
                    let head_l = ((cx + 0.11).powi(2) + (cy - 0.14).powi(2)).sqrt() < 0.075;
                    let head_r = ((cx - 0.12).powi(2) + (cy - 0.09).powi(2)).sqrt() < 0.075;
                    let stem_l = cx > -0.06 && cx < -0.01 && cy > -0.20 && cy < 0.14;
                    let stem_r = cx > 0.17 && cx < 0.22 && cy > -0.24 && cy < 0.09;
                    let beam = cx > -0.06 && cx < 0.22 && (cy + 0.19 - (cx - 0.08) * 0.18).abs() < 0.04;
                    head_l || head_r || stem_l || stem_r || beam
                }
                5 => {
                    // Notepad ruled lines
                    let line1 = cx.abs() < 0.26 && (cy + 0.12).abs() < 0.03;
                    let line2 = cx.abs() < 0.26 && cy.abs() < 0.03;
                    let line3 = cx > -0.26 && cx < 0.10 && (cy - 0.12).abs() < 0.03;
                    line1 || line2 || line3
                }
                _ => {
                    // Gear ring + center dot
                    let angle = cy.atan2(cx);
                    let teeth = 0.24 + 0.045 * (angle * 8.0).cos();
                    (dist < teeth && dist > 0.11) || dist < 0.055
                }
            };

            let idx = ((y * size + x) * 4) as usize;
            if glyph_hit {
                buf[idx] = spec.glyph_rgb[0];
                buf[idx + 1] = spec.glyph_rgb[1];
                buf[idx + 2] = spec.glyph_rgb[2];
                buf[idx + 3] = 255;
            } else {
                buf[idx] = bg_r;
                buf[idx + 1] = bg_g;
                buf[idx + 2] = bg_b;
                buf[idx + 3] = 255;
            }
        }
    }
    buf
}

/// Generate a crisp macOS-style procedural trash bin icon (empty or full).
pub fn generate_trash_icon_rgba8(full: bool, size: i32) -> Vec<u8> {
    let mut buf = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / (size.max(2) - 1) as f32;

    for y in 0..size {
        let fy = y as f32 * inv;
        for x in 0..size {
            let fx = x as f32 * inv;
            let cx = fx - 0.5;
            let idx = ((y * size + x) * 4) as usize;

            // Tapered translucent brushed-metal bin silhouette.
            let half_w = 0.23 + (0.80 - fy).clamp(0.0, 0.58) * 0.11;
            let in_body = fy >= 0.24 && fy <= 0.86 && cx.abs() <= half_w;
            let rim = fy >= 0.20 && fy <= 0.26 && cx.abs() <= 0.31;
            let is_paper = full
                && fy >= 0.12
                && fy <= 0.30
                && ((((cx + 0.08).powi(2) + (fy - 0.20).powi(2)).sqrt() < 0.11)
                    || (((cx - 0.10).powi(2) + (fy - 0.22).powi(2)).sqrt() < 0.10)
                    || (((cx + 0.01).powi(2) + (fy - 0.16).powi(2)).sqrt() < 0.09));

            if is_paper {
                let shade = lerp_u8(248, 206, (fy - 0.12) / 0.18);
                buf[idx] = shade;
                buf[idx + 1] = shade;
                buf[idx + 2] = lerp_u8(255, 214, (fy - 0.12) / 0.18);
                buf[idx + 3] = 255;
            } else if rim {
                let sheen = 1.0 - (cx.abs() / 0.31);
                let base = lerp_u8(168, 240, sheen);
                buf[idx] = base;
                buf[idx + 1] = lerp_u8(176, 244, sheen);
                buf[idx + 2] = lerp_u8(188, 250, sheen);
                buf[idx + 3] = 248;
            } else if in_body {
                let nx = (cx / half_w).clamp(-1.0, 1.0);
                let spec = (1.0 - nx * nx).powf(0.65);
                let rib = if ((nx * 4.5).sin().abs()) < 0.16 && fy > 0.30 && fy < 0.80 {
                    -22.0
                } else {
                    0.0
                };
                let r = (145.0 + spec * 78.0 + rib).clamp(0.0, 255.0) as u8;
                let g = (154.0 + spec * 80.0 + rib).clamp(0.0, 255.0) as u8;
                let b = (168.0 + spec * 82.0 + rib).clamp(0.0, 255.0) as u8;
                buf[idx] = r;
                buf[idx + 1] = g;
                buf[idx + 2] = b;
                buf[idx + 3] = 242;
            }
        }
    }
    buf
}

/// Generate a crisp macOS Tahoe-style layered folder stack icon.
pub fn generate_stack_icon_rgba8(size: i32) -> Vec<u8> {
    let mut buf = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / (size.max(2) - 1) as f32;

    for y in 0..size {
        let fy = y as f32 * inv;
        for x in 0..size {
            let fx = x as f32 * inv;
            let idx = ((y * size + x) * 4) as usize;

            let back_tab = fx >= 0.14 && fx <= 0.44 && fy >= 0.22 && fy <= 0.36;
            let back_body = fx >= 0.14 && fx <= 0.86 && fy >= 0.28 && fy <= 0.78;
            let paper = fx >= 0.20 && fx <= 0.80 && fy >= 0.24 && fy <= 0.44;
            let front = fx >= 0.10 && fx <= 0.90 && fy >= 0.36 && fy <= 0.84;

            if front {
                let t = (fy - 0.36) / 0.48;
                buf[idx] = lerp_u8(98, 28, t);
                buf[idx + 1] = lerp_u8(190, 128, t);
                buf[idx + 2] = lerp_u8(255, 246, t);
                buf[idx + 3] = 255;
            } else if paper {
                let t = (fy - 0.24) / 0.20;
                let s = lerp_u8(252, 224, t);
                buf[idx] = s;
                buf[idx + 1] = s;
                buf[idx + 2] = 255;
                buf[idx + 3] = 255;
            } else if back_tab || back_body {
                buf[idx] = 44;
                buf[idx + 1] = 140;
                buf[idx + 2] = 232;
                buf[idx + 3] = 255;
            }
        }
    }
    buf
}

/// Generate a crisp minimized window thumbnail placeholder plate.
pub fn generate_minimized_icon_rgba8(size: i32) -> Vec<u8> {
    let mut buf = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / (size.max(2) - 1) as f32;

    for y in 0..size {
        let fy = y as f32 * inv;
        for x in 0..size {
            let fx = x as f32 * inv;
            let idx = ((y * size + x) * 4) as usize;
            let in_win = fx >= 0.10 && fx <= 0.90 && fy >= 0.18 && fy <= 0.82;
            if in_win {
                let titlebar = fy <= 0.29;
                if titlebar {
                    buf[idx] = 74;
                    buf[idx + 1] = 82;
                    buf[idx + 2] = 96;
                    buf[idx + 3] = 255;
                } else {
                    let t = (fy - 0.29) / 0.53;
                    buf[idx] = lerp_u8(236, 204, t);
                    buf[idx + 1] = lerp_u8(242, 214, t);
                    buf[idx + 2] = lerp_u8(252, 232, t);
                    buf[idx + 3] = 255;
                }
            }
        }
    }
    buf
}
