//! `quickshell:screenframe` — 4-edge monitor border frame strips.
//!
//! Mirrors `modules/ii/frame/ScreenFrame.qml`:
//! - Layer-shell namespace `quickshell:screenframe`, `WlrLayer::Top`, keyboard focus `None`,
//!   exclusion mode `Normal`.
//! - Default `bar.frameThickness = 10`, `bar.frameColor = "black"`, `bar.showFrame = false`.
//! - Edge visibility suppresses the bar's own edge when `cornerStyle == 0` unless
//!   `centerOnly` (both left and right layouts empty) or `!showBackground`.
//! - Input mask is empty unless the edge needs hover tracking for dock reveal or bar auto-hide.

pub mod adapter;

/// Monitor edge side for a screen frame strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameSide {
    Top,
    Bottom,
    Left,
    Right,
}

impl FrameSide {
    pub const ALL: [Self; 4] = [Self::Top, Self::Bottom, Self::Left, Self::Right];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "top" => Some(Self::Top),
            "bottom" => Some(Self::Bottom),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    /// `wlr-layer-shell` anchor bitmask (`1=top, 2=bottom, 4=left, 8=right`).
    pub const fn layer_anchor(self) -> u32 {
        match self {
            Self::Top => 1 | 4 | 8,
            Self::Bottom => 2 | 4 | 8,
            Self::Left => 4 | 1 | 2,
            Self::Right => 8 | 1 | 2,
        }
    }
}

/// Layer-shell layer value matching `hyprlithic_render.h`.
pub const LAYER_TOP: u32 = 2;
/// Layer-shell namespace matching QML `ScreenFrame.qml`.
pub const NAMESPACE: &str = "quickshell:screenframe";
/// Default frame thickness from `config.json`.
pub const DEFAULT_FRAME_THICKNESS: i32 = 10;

/// Subset of config fields read by `ScreenFrame`.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenFrameConfig {
    pub show_frame: bool,
    pub frame_thickness: i32,
    pub frame_color_rgba: [f32; 4],
    pub bar_corner_style: u8,
    pub bar_position: FrameSide,
    pub bar_center_only: bool,
    pub bar_show_background: bool,
    pub bar_auto_hide: bool,
    pub dock_enable: bool,
    pub dock_hover_to_reveal: bool,
    pub dock_position: FrameSide,
}

impl Default for ScreenFrameConfig {
    fn default() -> Self {
        Self {
            show_frame: false,
            frame_thickness: DEFAULT_FRAME_THICKNESS,
            frame_color_rgba: [0.0, 0.0, 0.0, 1.0],
            bar_corner_style: 6,
            bar_position: FrameSide::Top,
            bar_center_only: false,
            bar_show_background: true,
            bar_auto_hide: false,
            dock_enable: false,
            dock_hover_to_reveal: false,
            dock_position: FrameSide::Bottom,
        }
    }
}

/// Resolved layer-shell strip descriptor for a single monitor edge.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameStripDescriptor {
    pub screen_name: String,
    pub side: FrameSide,
    pub namespace: &'static str,
    pub layer: u32,
    pub anchor: u32,
    pub width: u32,
    pub height: u32,
    pub exclusive_zone: i32,
    pub visible: bool,
    pub needs_input: bool,
    pub color_rgba: [f32; 4],
}

/// Computes whether a frame strip is visible on `side`.
pub fn frame_visible_for(cfg: &ScreenFrameConfig, side: FrameSide) -> bool {
    if !cfg.show_frame || cfg.frame_thickness <= 0 {
        return false;
    }
    if cfg.bar_corner_style == 0 && side == cfg.bar_position {
        return cfg.bar_center_only || !cfg.bar_show_background;
    }
    true
}

/// Computes whether `side` needs a hover-only pointer input region.
pub fn edge_needs_input(cfg: &ScreenFrameConfig, side: FrameSide) -> bool {
    if !frame_visible_for(cfg, side) {
        return false;
    }
    let dock_edge = cfg.dock_enable && cfg.dock_hover_to_reveal && cfg.dock_position == side;
    let bar_edge = cfg.bar_auto_hide && cfg.bar_position == side;
    dock_edge || bar_edge
}

/// Tracks hover state across `(screen_name, side)` pairs.
#[derive(Debug, Default, Clone)]
pub struct ScreenFrameState {
    hovered: Vec<(String, FrameSide)>,
}

impl ScreenFrameState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Updates frame hover state; returns `true` if state changed.
    pub fn set_frame_hover(&mut self, screen_name: &str, side: FrameSide, hovered: bool) -> bool {
        let pos = self
            .hovered
            .iter()
            .position(|(s, e)| s == screen_name && *e == side);
        match (hovered, pos) {
            (true, None) => {
                self.hovered.push((screen_name.to_string(), side));
                true
            }
            (false, Some(idx)) => {
                self.hovered.swap_remove(idx);
                true
            }
            _ => false,
        }
    }

    pub fn is_hovered(&self, screen_name: &str, side: FrameSide) -> bool {
        self.hovered
            .iter()
            .any(|(s, e)| s == screen_name && *e == side)
    }

    pub fn clear_screen(&mut self, screen_name: &str) {
        self.hovered.retain(|(s, _)| s != screen_name);
    }

    /// Builds the 4 layer-shell descriptors for a monitor of size `screen_w x screen_h`.
    pub fn build_strips(
        &self,
        screen_name: &str,
        screen_w: u32,
        screen_h: u32,
        cfg: &ScreenFrameConfig,
    ) -> [FrameStripDescriptor; 4] {
        let t = cfg.frame_thickness.max(0) as u32;
        FrameSide::ALL.map(|side| {
            let visible = frame_visible_for(cfg, side);
            let needs_input = edge_needs_input(cfg, side);
            let (width, height) = match side {
                FrameSide::Top | FrameSide::Bottom => (screen_w, t),
                FrameSide::Left | FrameSide::Right => (t, screen_h),
            };
            FrameStripDescriptor {
                screen_name: screen_name.to_string(),
                side,
                namespace: NAMESPACE,
                layer: LAYER_TOP,
                anchor: side.layer_anchor(),
                width,
                height,
                exclusive_zone: if visible { cfg.frame_thickness } else { 0 },
                visible,
                needs_input,
                color_rgba: cfg.frame_color_rgba,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_and_exclusive_zone_match_spec() {
        let mut cfg = ScreenFrameConfig::default();
        assert!(!frame_visible_for(&cfg, FrameSide::Top));

        cfg.show_frame = true;
        cfg.bar_corner_style = 0;
        cfg.bar_position = FrameSide::Top;
        cfg.bar_center_only = false;
        cfg.bar_show_background = true;
        assert!(!frame_visible_for(&cfg, FrameSide::Top));
        assert!(frame_visible_for(&cfg, FrameSide::Bottom));
        assert!(frame_visible_for(&cfg, FrameSide::Left));
        assert!(frame_visible_for(&cfg, FrameSide::Right));

        cfg.bar_center_only = true;
        assert!(frame_visible_for(&cfg, FrameSide::Top));

        let state = ScreenFrameState::new();
        let strips = state.build_strips("eDP-1", 1920, 1080, &cfg);
        assert_eq!(strips[0].width, 1920);
        assert_eq!(strips[0].height, 10);
        assert_eq!(strips[0].exclusive_zone, 10);
        assert_eq!(strips[2].width, 10);
        assert_eq!(strips[2].height, 1080);
    }

    #[test]
    fn input_mask_enabled_only_for_reveal_edges() {
        let cfg = ScreenFrameConfig {
            show_frame: true,
            bar_auto_hide: true,
            bar_position: FrameSide::Top,
            dock_enable: true,
            dock_hover_to_reveal: true,
            dock_position: FrameSide::Bottom,
            ..ScreenFrameConfig::default()
        };
        assert!(edge_needs_input(&cfg, FrameSide::Top));
        assert!(edge_needs_input(&cfg, FrameSide::Bottom));
        assert!(!edge_needs_input(&cfg, FrameSide::Left));
        assert!(!edge_needs_input(&cfg, FrameSide::Right));
    }

    #[test]
    fn hover_tracking_deduplicates_and_clears() {
        let mut st = ScreenFrameState::new();
        assert!(st.set_frame_hover("eDP-1", FrameSide::Top, true));
        assert!(!st.set_frame_hover("eDP-1", FrameSide::Top, true));
        assert!(st.is_hovered("eDP-1", FrameSide::Top));
        assert!(st.set_frame_hover("eDP-1", FrameSide::Bottom, true));
        st.clear_screen("eDP-1");
        assert!(!st.is_hovered("eDP-1", FrameSide::Top));
        assert!(!st.is_hovered("eDP-1", FrameSide::Bottom));
    }
}
