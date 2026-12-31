//! RGBA/HSL color primitives matching `modules/common/functions/ColorUtils.qml`.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsl {
    pub h: f64,
    pub s: f64,
    pub l: f64,
}

impl Rgba {
    pub const BLACK: Rgba = Rgba::rgb(0.0, 0.0, 0.0);
    pub const WHITE: Rgba = Rgba::rgb(1.0, 1.0, 1.0);
    pub const TRANSPARENT: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

    pub const fn rgba(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: f64, g: f64, b: f64) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    /// Parses `#RGB`, `#RRGGBB`, or `#AARRGGBB` (Qt style) hex strings.
    pub fn from_hex(input: &str) -> Option<Self> {
        let hex = input.trim().strip_prefix('#').unwrap_or(input.trim());
        match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                Some(Self::rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0))
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                Some(Self::rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0))
            }
            8 => {
                let a = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let r = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let g = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let b = u8::from_str_radix(&hex[6..8], 16).ok()?;
                Some(Self::rgba(
                    r as f64 / 255.0,
                    g as f64 / 255.0,
                    b as f64 / 255.0,
                    a as f64 / 255.0,
                ))
            }
            _ => None,
        }
    }

    pub fn to_rgba_u8(self) -> [u8; 4] {
        [
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    }

    pub fn to_hex(self) -> String {
        let [r, g, b, _] = self.to_rgba_u8();
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    pub fn to_argb_hex(self) -> String {
        let [r, g, b, a] = self.to_rgba_u8();
        format!("#{a:02x}{r:02x}{g:02x}{b:02x}")
    }

    pub fn to_hsl(self) -> Hsl {
        let r = self.r.clamp(0.0, 1.0);
        let g = self.g.clamp(0.0, 1.0);
        let b = self.b.clamp(0.0, 1.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let d = max - min;
        if d <= 1e-12 {
            return Hsl { h: 0.0, s: 0.0, l };
        }
        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let h = if (max - r).abs() <= 1e-12 {
            ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
        } else if (max - g).abs() <= 1e-12 {
            ((b - r) / d + 2.0) / 6.0
        } else {
            ((r - g) / d + 4.0) / 6.0
        };
        Hsl { h, s, l }
    }

    pub fn hsl_saturation(self) -> f64 {
        self.to_hsl().s
    }

    pub fn hsl_lightness(self) -> f64 {
        self.to_hsl().l
    }

    pub fn luminance_bt709(self) -> f64 {
        0.2126 * self.r.clamp(0.0, 1.0)
            + 0.7152 * self.g.clamp(0.0, 1.0)
            + 0.0722 * self.b.clamp(0.0, 1.0)
    }

    pub fn clamped(self) -> Self {
        Self::rgba(
            self.r.clamp(0.0, 1.0),
            self.g.clamp(0.0, 1.0),
            self.b.clamp(0.0, 1.0),
            self.a.clamp(0.0, 1.0),
        )
    }
}

/// Exact `ColorUtils.mix(c1, c2, pct)`: `pct` weight on `c1`, `(1 - pct)` on `c2`.
pub fn mix(c1: Rgba, c2: Rgba, pct: f64) -> Rgba {
    let p = pct;
    let q = 1.0 - pct;
    Rgba::rgba(
        p * c1.r + q * c2.r,
        p * c1.g + q * c2.g,
        p * c1.b + q * c2.b,
        p * c1.a + q * c2.a,
    )
    .clamped()
}

/// Exact `ColorUtils.transparentize(c, pct)`: `alpha = c.a * (1 - pct)`, clamped to `[0, 1]`.
pub fn transparentize(c: Rgba, pct: f64) -> Rgba {
    Rgba::rgba(c.r, c.g, c.b, (c.a * (1.0 - pct)).clamp(0.0, 1.0))
}

/// Exact `ColorUtils.solveOverlayColor(base, target, overlayOpacity)`.
pub fn solve_overlay_color(base: Rgba, target: Rgba, overlay_opacity: f64) -> Rgba {
    let a = overlay_opacity.clamp(1e-4, 1.0);
    let inv = 1.0 - a;
    Rgba::rgba(
        ((target.r - base.r * inv) / a).clamp(0.0, 1.0),
        ((target.g - base.g * inv) / a).clamp(0.0, 1.0),
        ((target.b - base.b * inv) / a).clamp(0.0, 1.0),
        a,
    )
}

/// Exact `Appearance.softenForOled(c)`.
pub fn soften_for_oled(c: Rgba, is_oled: bool) -> Rgba {
    if is_oled {
        transparentize(mix(c, Rgba::BLACK, 0.85), 0.2)
    } else {
        c
    }
}
