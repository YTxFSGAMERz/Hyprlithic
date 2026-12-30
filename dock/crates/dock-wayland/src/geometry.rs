/// Anchored screen edge for the dock layer surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockEdge {
    Bottom,
    Left,
    Right,
    Top,
}

impl DockEdge {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bottom" => Some(Self::Bottom),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "top" => Some(Self::Top),
            _ => None,
        }
    }

    pub fn is_horizontal(self) -> bool {
        matches!(self, Self::Bottom | Self::Top)
    }
}

/// Logical-pixel integer rectangle used for Wayland input/blur regions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectI32 {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl RectI32 {
    pub const EMPTY: Self = Self {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    };

    pub fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    pub fn contains(self, px: f64, py: f64) -> bool {
        !self.is_empty()
            && px >= self.x as f64
            && py >= self.y as f64
            && px <= (self.x + self.w) as f64
            && py <= (self.y + self.h) as f64
    }
}

/// Floating-point logical rectangle for shader uniforms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF32 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Round half away from zero from logical pixels and fractional scale denominator 120.
pub fn round_scaled_px(logical_px: i32, scale_120: u32) -> i32 {
    if logical_px <= 0 || scale_120 == 0 {
        return 0;
    }
    let num = (logical_px as u64) * (scale_120 as u64) + 60;
    (num / 120) as i32
}

/// Static pre-allocated geometry for the layer-shell surface.
///
/// Includes `(M - 1) * R` magnification slack along the main axis plus bounce/tooltip
/// headroom along the cross axis so the Wayland EGL buffer never resizes on hover.
#[derive(Debug, Clone, Copy)]
pub struct SurfaceLayout {
    pub edge: DockEdge,
    pub logical_w: i32,
    pub logical_h: i32,
    pub resting_capsule_len: f32,
    pub resting_capsule_thick: f32,
    pub capsule_radius: f32,
    pub edge_margin: f32,
    pub pill_len: f32,
    pub pill_thick: f32,
    pub pill_margin: f32,
}

impl SurfaceLayout {
    /// Geometry parameterized by layout & physics settings (supports dynamic tile
    /// counts, live config reload, and generous pre-allocated magnification slack).
    #[allow(clippy::too_many_arguments)]
    pub fn from_params(
        edge: DockEdge,
        tile_count: usize,
        tile_size: f32,
        large_size: f32,
        gap: f32,
        pad_main: f32,
        pad_cross: f32,
        influence_radius_tiles: f32,
        magnification_enabled: bool,
    ) -> Self {
        let dot_band = 6.0_f32;
        let capsule_thick = tile_size + pad_cross * 2.0 + dot_band;
        let capsule_radius = tile_size * 0.225 + pad_cross;

        let count = tile_count.max(4) as f32;
        let resting_capsule_len = count * tile_size + (count - 1.0) * gap + pad_main * 2.0;

        let max_scale = if magnification_enabled && tile_size > 0.0 {
            (large_size / tile_size).max(1.0)
        } else {
            1.0
        };
        let influence_radius = influence_radius_tiles.max(0.5) * tile_size.max(1.0);
        let mag_slack = (max_scale - 1.0) * influence_radius;
        let cross_headroom = (large_size - tile_size).max(0.0) + 42.0; // magnification + bounce arc + badge/shadow headroom
        let edge_margin = 8.0_f32;

        let total_main = (resting_capsule_len + mag_slack + 72.0).ceil() as i32;
        let total_cross = (capsule_thick + edge_margin + cross_headroom).ceil() as i32;

        let (logical_w, logical_h) = if edge.is_horizontal() {
            (total_main, total_cross)
        } else {
            (total_cross, total_main)
        };

        Self {
            edge,
            logical_w,
            logical_h,
            resting_capsule_len,
            resting_capsule_thick: capsule_thick,
            capsule_radius,
            edge_margin,
            pill_len: 140.0,
            pill_thick: 5.0,
            pill_margin: 6.0,
        }
    }

    /// Default geometry calibrated for macOS 26 Tahoe 48 pt tiles:
    /// - capsule height: 66 pt, concentric outer radius: 10.8 + 6 = 16.8 pt
    /// - magnification slack: (1.625 - 1) * (3 * 48) = 90 pt
    /// - bold white home-indicator pill: 140 x 5 pt, 6 pt from screen edge
    pub fn new_default(edge: DockEdge, tile_count: usize) -> Self {
        Self::from_params(edge, tile_count, 48.0, 78.0, 6.0, 8.0, 6.0, 3.0, true)
    }

    pub fn buffer_size(&self, scale_120: u32) -> (i32, i32) {
        (
            round_scaled_px(self.logical_w, scale_120).max(1),
            round_scaled_px(self.logical_h, scale_120).max(1),
        )
    }

    pub fn pill_rect(&self) -> RectF32 {
        match self.edge {
            DockEdge::Bottom => RectF32 {
                x: (self.logical_w as f32 - self.pill_len) * 0.5,
                y: self.logical_h as f32 - self.pill_margin - self.pill_thick,
                w: self.pill_len,
                h: self.pill_thick,
            },
            DockEdge::Top => RectF32 {
                x: (self.logical_w as f32 - self.pill_len) * 0.5,
                y: self.pill_margin,
                w: self.pill_len,
                h: self.pill_thick,
            },
            DockEdge::Left => RectF32 {
                x: self.pill_margin,
                y: (self.logical_h as f32 - self.pill_len) * 0.5,
                w: self.pill_thick,
                h: self.pill_len,
            },
            DockEdge::Right => RectF32 {
                x: self.logical_w as f32 - self.pill_margin - self.pill_thick,
                y: (self.logical_h as f32 - self.pill_len) * 0.5,
                w: self.pill_thick,
                h: self.pill_len,
            },
        }
    }

    /// Slim hover trigger strip centered on the white indicator pill.
    pub fn trigger_input_region(&self) -> RectI32 {
        let strip_len = (self.pill_len + 40.0).ceil() as i32;
        let strip_thick = 14;
        match self.edge {
            DockEdge::Bottom => RectI32 {
                x: (self.logical_w - strip_len) / 2,
                y: self.logical_h - strip_thick,
                w: strip_len,
                h: strip_thick,
            },
            DockEdge::Top => RectI32 {
                x: (self.logical_w - strip_len) / 2,
                y: 0,
                w: strip_len,
                h: strip_thick,
            },
            DockEdge::Left => RectI32 {
                x: 0,
                y: (self.logical_h - strip_len) / 2,
                w: strip_thick,
                h: strip_len,
            },
            DockEdge::Right => RectI32 {
                x: self.logical_w - strip_thick,
                y: (self.logical_h - strip_len) / 2,
                w: strip_thick,
                h: strip_len,
            },
        }
    }

    /// Animated capsule rect sliding cleanly from off-edge into resting position.
    pub fn capsule_rect(&self, reveal: f32) -> RectF32 {
        let r = reveal.clamp(0.0, 1.0);
        let travel = self.resting_capsule_thick + self.edge_margin + 6.0;
        let offset = (1.0 - r) * travel;
        match self.edge {
            DockEdge::Bottom => RectF32 {
                x: (self.logical_w as f32 - self.resting_capsule_len) * 0.5,
                y: self.logical_h as f32 - self.edge_margin - self.resting_capsule_thick + offset,
                w: self.resting_capsule_len,
                h: self.resting_capsule_thick,
            },
            DockEdge::Top => RectF32 {
                x: (self.logical_w as f32 - self.resting_capsule_len) * 0.5,
                y: self.edge_margin - offset,
                w: self.resting_capsule_len,
                h: self.resting_capsule_thick,
            },
            DockEdge::Left => RectF32 {
                x: self.edge_margin - offset,
                y: (self.logical_h as f32 - self.resting_capsule_len) * 0.5,
                w: self.resting_capsule_thick,
                h: self.resting_capsule_len,
            },
            DockEdge::Right => RectF32 {
                x: self.logical_w as f32 - self.edge_margin - self.resting_capsule_thick + offset,
                y: (self.logical_h as f32 - self.resting_capsule_len) * 0.5,
                w: self.resting_capsule_thick,
                h: self.resting_capsule_len,
            },
        }
    }

    /// Exact integer rectangle for `ext-background-effect-v1` (clipped strictly
    /// to the visible capsule inside the surface, excluding exterior drop shadow).
    pub fn capsule_region(&self, reveal: f32) -> RectI32 {
        let c = self.capsule_rect(reveal);
        let x0 = c.x.round().max(0.0) as i32;
        let y0 = c.y.round().max(0.0) as i32;
        let x1 = (c.x + c.w).round().min(self.logical_w as f32) as i32;
        let y1 = (c.y + c.h).round().min(self.logical_h as f32) as i32;
        if x1 <= x0 || y1 <= y0 {
            RectI32::EMPTY
        } else {
            RectI32 {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
            }
        }
    }

    /// Pointer hit-test region while revealed (covers capsule + bridge to edge
    /// so moving down slightly doesn't accidentally collapse the dock).
    pub fn revealed_input_region(&self, reveal: f32) -> RectI32 {
        let c = self.capsule_region(reveal);
        if c.is_empty() {
            return self.trigger_input_region();
        }
        match self.edge {
            DockEdge::Bottom => RectI32 {
                x: c.x - 10,
                y: c.y - 8,
                w: c.w + 20,
                h: self.logical_h - (c.y - 8),
            },
            DockEdge::Top => RectI32 {
                x: c.x - 10,
                y: 0,
                w: c.w + 20,
                h: c.y + c.h + 8,
            },
            DockEdge::Left => RectI32 {
                x: 0,
                y: c.y - 10,
                w: c.x + c.w + 8,
                h: c.h + 20,
            },
            DockEdge::Right => RectI32 {
                x: c.x - 8,
                y: c.y - 10,
                w: self.logical_w - (c.x - 8),
                h: c.h + 20,
            },
        }
    }

    /// Compute active input region for the current visibility state.
    pub fn active_input_region(&self, fullscreen: bool, reveal: f32, target_revealed: bool) -> RectI32 {
        if fullscreen {
            RectI32::EMPTY
        } else if target_revealed || reveal > 0.05 {
            self.revealed_input_region(reveal)
        } else {
            self.trigger_input_region()
        }
    }

    /// Crossfade opacities between bold white home indicator pill and dock capsule.
    pub fn opacities(fullscreen: bool, reveal: f32) -> (f32, f32) {
        if fullscreen {
            return (0.0, 0.0);
        }
        let r = reveal.clamp(0.0, 1.0);
        let pill_opacity = (1.0 - r * 2.2).clamp(0.0, 1.0);
        let capsule_opacity = ((r - 0.08) / 0.72).clamp(0.0, 1.0);
        (pill_opacity, capsule_opacity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_scale_rounding_matches_hidpi_targets() {
        assert_eq!(round_scaled_px(100, 120), 100);
        assert_eq!(round_scaled_px(100, 150), 125);
        assert_eq!(round_scaled_px(100, 180), 150);
        assert_eq!(round_scaled_px(100, 210), 175);
        assert_eq!(round_scaled_px(1, 180), 2);
        assert_eq!(round_scaled_px(51, 150), 64);
    }

    #[test]
    fn fullscreen_hides_both_dock_and_pill_and_disables_input() {
        let layout = SurfaceLayout::new_default(DockEdge::Bottom, 7);
        assert_eq!(layout.active_input_region(true, 0.0, false), RectI32::EMPTY);
        assert_eq!(layout.active_input_region(true, 1.0, true), RectI32::EMPTY);
        assert_eq!(SurfaceLayout::opacities(true, 0.0), (0.0, 0.0));
        assert_eq!(SurfaceLayout::opacities(true, 1.0), (0.0, 0.0));
    }

    #[test]
    fn idle_hidden_state_shows_only_bold_white_pill_with_slim_clickthrough_strip() {
        let layout = SurfaceLayout::new_default(DockEdge::Bottom, 7);
        let (pill_a, cap_a) = SurfaceLayout::opacities(false, 0.0);
        assert_eq!(pill_a, 1.0);
        assert_eq!(cap_a, 0.0);

        let trigger = layout.active_input_region(false, 0.0, false);
        assert!(!trigger.is_empty());
        assert!(trigger.w < layout.logical_w);
        assert!(trigger.h <= 14);
    }

    #[test]
    fn revealed_capsule_stays_inside_preallocated_surface() {
        for edge in [DockEdge::Bottom, DockEdge::Top, DockEdge::Left, DockEdge::Right] {
            let layout = SurfaceLayout::new_default(edge, 8);
            let cap = layout.capsule_region(1.0);
            assert!(cap.x >= 0 && cap.y >= 0);
            assert!(cap.x + cap.w <= layout.logical_w);
            assert!(cap.y + cap.h <= layout.logical_h);
        }
    }
}
