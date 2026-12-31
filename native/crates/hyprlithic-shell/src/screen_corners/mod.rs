//! `quickshell:screenCorners` — concave screen rounding masks & hot-corner triggers.
//!
//! Mirrors `modules/ii/screenCorners/ScreenCorners.qml`:
//! - 4 `CornerPanelWindow`s per monitor (`TopLeft`, `TopRight`, `BottomLeft`, `BottomRight`).
//! - Layer-shell namespace `quickshell:screenCorners`, `WlrLayer::Overlay`, exclusion `Ignore`.
//! - `fakeScreenRounding`: `0` = off, `1` = always on, `2` = on except fullscreen (unless
//!   a special workspace is open). Disabled when `bar.cornerStyle == 5`.
//! - Frame corner inset radius: `max(0, screenRounding - frameThickness)`.
//! - Dead-pixel 1px offset on right and bottom corners.
//! - Hot-corner clickless enter, 2px edge trigger, click trigger, and scroll brightness/volume.

pub mod adapter;

/// Corner identity on a monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScreenCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl ScreenCorner {
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    /// `wlr-layer-shell` anchor bitmask (`1=top, 2=bottom, 4=left, 8=right`).
    pub const fn layer_anchor(self) -> u32 {
        match self {
            Self::TopLeft => 1 | 4,
            Self::TopRight => 1 | 8,
            Self::BottomLeft => 2 | 4,
            Self::BottomRight => 2 | 8,
        }
    }

    pub const fn is_top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight)
    }

    pub const fn is_left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft)
    }

    /// Dead-pixel workaround offset from `ScreenCorners.qml`.
    pub const fn visual_offset_px(self) -> (i32, i32) {
        match self {
            Self::TopLeft => (0, 0),
            Self::TopRight => (1, 0),
            Self::BottomLeft => (0, 1),
            Self::BottomRight => (1, 1),
        }
    }

    /// Window margin matching `-1px` on right/bottom edges.
    pub const fn window_margin_px(self) -> (i32, i32, i32, i32) {
        match self {
            Self::TopLeft => (0, 0, 0, 0),
            Self::TopRight => (0, -1, 0, 0),
            Self::BottomLeft => (0, 0, -1, 0),
            Self::BottomRight => (0, -1, -1, 0),
        }
    }
}

pub const LAYER_OVERLAY: u32 = 3;
pub const NAMESPACE: &str = "quickshell:screenCorners";
pub const DEFAULT_SCREEN_ROUNDING: i32 = 23;
pub const DEFAULT_CORNER_REGION_WIDTH: i32 = 250;
pub const DEFAULT_CORNER_REGION_HEIGHT: i32 = 5;
pub const DEFAULT_CLICKLESS_VERTICAL_OFFSET: f64 = 1.0;

/// Hot-corner toggle or scroll action emitted to the shell dispatcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CornerAction {
    ToggleState(String),
    BrightnessIncrease,
    BrightnessDecrease,
    VolumeIncrease,
    VolumeDecrease,
    ClearBrightnessOsd,
    ClearVolumeOsd,
}

/// Configuration fields controlling screen corners and hot-corner input.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenCornersConfig {
    pub screen_rounding: i32,
    pub fake_screen_rounding: u8,
    pub bar_corner_style: u8,
    pub show_frame: bool,
    pub frame_thickness: i32,
    pub frame_color_rgba: [f32; 4],
    pub corner_open_enable: bool,
    pub corner_region_width: i32,
    pub corner_region_height: i32,
    pub clickless: bool,
    pub clickless_corner_end: bool,
    pub clickless_vertical_offset: f64,
    pub value_scroll: bool,
    pub visualize: bool,
    pub bottom_left_action: String,
    pub bottom_right_action: String,
}

impl Default for ScreenCornersConfig {
    fn default() -> Self {
        Self {
            screen_rounding: DEFAULT_SCREEN_ROUNDING,
            fake_screen_rounding: 1,
            bar_corner_style: 6,
            show_frame: false,
            frame_thickness: 10,
            frame_color_rgba: [0.0, 0.0, 0.0, 1.0],
            corner_open_enable: false,
            corner_region_width: DEFAULT_CORNER_REGION_WIDTH,
            corner_region_height: DEFAULT_CORNER_REGION_HEIGHT,
            clickless: true,
            clickless_corner_end: true,
            clickless_vertical_offset: DEFAULT_CLICKLESS_VERTICAL_OFFSET,
            value_scroll: true,
            visualize: false,
            bottom_left_action: "sidebarLeftOpen".to_string(),
            bottom_right_action: "sidebarRightOpen".to_string(),
        }
    }
}

/// Resolved concave corner layer-shell descriptor for rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct CornerWindowDescriptor {
    pub corner: ScreenCorner,
    pub namespace: &'static str,
    pub layer: u32,
    pub anchor: u32,
    pub visible: bool,
    pub show_fake_rounding: bool,
    pub show_frame_corner: bool,
    pub outer_radius_px: i32,
    pub inner_frame_radius_px: i32,
    pub inner_frame_inset_px: i32,
    pub frame_color_rgba: [f32; 4],
    pub mask_color_rgba: [f32; 4],
    pub surface_width: u32,
    pub surface_height: u32,
    pub input_region_width: u32,
    pub input_region_height: u32,
    pub input_enabled: bool,
    pub visual_offset: (i32, i32),
    pub margins: (i32, i32, i32, i32),
    pub debug_visualize: bool,
}

/// Returns whether a monitor should be treated as fullscreen for corners.
pub const fn effective_fullscreen(has_fullscreen_toplevel: bool, special_workspace_open: bool) -> bool {
    has_fullscreen_toplevel && !special_workspace_open
}

/// Resolves the action key for a given corner.
pub fn action_for_corner(cfg: &ScreenCornersConfig, corner: ScreenCorner) -> String {
    match corner {
        ScreenCorner::TopLeft => "sidebarLeftOpen".to_string(),
        ScreenCorner::TopRight => "sidebarRightOpen".to_string(),
        ScreenCorner::BottomLeft => cfg.bottom_left_action.clone(),
        ScreenCorner::BottomRight => cfg.bottom_right_action.clone(),
    }
}

/// Builds the 4 corner descriptors for a monitor.
pub fn build_corners(
    cfg: &ScreenCornersConfig,
    has_fullscreen_toplevel: bool,
    special_workspace_open: bool,
) -> [CornerWindowDescriptor; 4] {
    let fullscreen = effective_fullscreen(has_fullscreen_toplevel, special_workspace_open);
    let show_fake_rounding = cfg.bar_corner_style != 5
        && (cfg.fake_screen_rounding == 1 || (cfg.fake_screen_rounding == 2 && !fullscreen));
    let show_frame_corner = cfg.show_frame && !fullscreen;
    let visible = show_fake_rounding || cfg.corner_open_enable || show_frame_corner;
    let outer_radius = if show_frame_corner {
        cfg.screen_rounding.max(cfg.frame_thickness).max(0)
    } else {
        cfg.screen_rounding.max(0)
    };
    let inner_frame_radius = (cfg.screen_rounding - cfg.frame_thickness).max(0);
    let input_enabled = cfg.corner_open_enable && !fullscreen;
    let region_w = cfg.corner_region_width.max(1) as u32;
    let region_h = cfg.corner_region_height.max(1) as u32;
    let surf_w = if input_enabled {
        (outer_radius as u32).max(region_w)
    } else {
        outer_radius as u32
    };
    let surf_h = if input_enabled {
        (outer_radius as u32).max(region_h)
    } else {
        outer_radius as u32
    };

    ScreenCorner::ALL.map(|corner| CornerWindowDescriptor {
        corner,
        namespace: NAMESPACE,
        layer: LAYER_OVERLAY,
        anchor: corner.layer_anchor(),
        visible,
        show_fake_rounding,
        show_frame_corner,
        outer_radius_px: outer_radius,
        inner_frame_radius_px: inner_frame_radius,
        inner_frame_inset_px: if show_frame_corner {
            cfg.frame_thickness.max(0)
        } else {
            0
        },
        frame_color_rgba: cfg.frame_color_rgba,
        mask_color_rgba: [0.0, 0.0, 0.0, 1.0],
        surface_width: surf_w,
        surface_height: surf_h,
        input_region_width: if input_enabled { region_w } else { 0 },
        input_region_height: if input_enabled { region_h } else { 0 },
        input_enabled,
        visual_offset: corner.visual_offset_px(),
        margins: corner.window_margin_px(),
        debug_visualize: cfg.visualize && input_enabled,
    })
}

/// Evaluates pointer entry inside a hot-corner region.
pub fn handle_corner_enter(
    cfg: &ScreenCornersConfig,
    corner: ScreenCorner,
    fullscreen: bool,
) -> Option<CornerAction> {
    if !cfg.corner_open_enable || fullscreen || !corner.is_top() || !cfg.clickless {
        return None;
    }
    Some(CornerAction::ToggleState(action_for_corner(cfg, corner)))
}

/// Evaluates pointer motion inside a hot-corner region for `clicklessCornerEnd`.
pub fn handle_corner_motion(
    cfg: &ScreenCornersConfig,
    corner: ScreenCorner,
    fullscreen: bool,
    mouse_x: f64,
    mouse_y: f64,
    region_width: f64,
) -> Option<CornerAction> {
    if !cfg.corner_open_enable
        || fullscreen
        || !corner.is_top()
        || !cfg.clickless_corner_end
        || mouse_y <= cfg.clickless_vertical_offset
    {
        return None;
    }
    let at_edge = if corner.is_left() {
        mouse_x <= 2.0
    } else {
        mouse_x >= (region_width - 2.0)
    };
    if at_edge {
        Some(CornerAction::ToggleState(action_for_corner(cfg, corner)))
    } else {
        None
    }
}

/// Evaluates pointer press on a hot corner.
pub fn handle_corner_press(
    cfg: &ScreenCornersConfig,
    corner: ScreenCorner,
    fullscreen: bool,
) -> Option<CornerAction> {
    if !cfg.corner_open_enable || fullscreen {
        return None;
    }
    Some(CornerAction::ToggleState(action_for_corner(cfg, corner)))
}

/// Evaluates vertical wheel scroll (`delta_y > 0` = scroll up) on a corner.
pub fn handle_corner_scroll(
    cfg: &ScreenCornersConfig,
    corner: ScreenCorner,
    fullscreen: bool,
    delta_y: f64,
) -> Option<CornerAction> {
    if !cfg.corner_open_enable || !cfg.value_scroll || fullscreen || delta_y == 0.0 {
        return None;
    }
    match (corner.is_left(), delta_y > 0.0) {
        (true, true) => Some(CornerAction::BrightnessIncrease),
        (true, false) => Some(CornerAction::BrightnessDecrease),
        (false, true) => Some(CornerAction::VolumeIncrease),
        (false, false) => Some(CornerAction::VolumeDecrease),
    }
}

/// Action emitted when pointer leaves a hot corner after scrolling.
pub const fn handle_corner_leave(corner: ScreenCorner) -> CornerAction {
    if corner.is_left() {
        CornerAction::ClearBrightnessOsd
    } else {
        CornerAction::ClearVolumeOsd
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_and_fullscreen_modes() {
        let mut cfg = ScreenCornersConfig::default();
        let corners = build_corners(&cfg, true, false);
        assert!(corners.iter().all(|c| c.show_fake_rounding && c.visible));
        assert_eq!(corners[0].outer_radius_px, 23);

        cfg.fake_screen_rounding = 2;
        cfg.show_frame = true;
        let fs = build_corners(&cfg, true, false);
        assert!(fs.iter().all(|c| !c.show_fake_rounding && !c.show_frame_corner));
        let special = build_corners(&cfg, true, true);
        assert!(special.iter().all(|c| c.show_fake_rounding && c.show_frame_corner));
        assert_eq!(special[0].inner_frame_radius_px, 13);

        cfg.bar_corner_style = 5;
        let style5 = build_corners(&cfg, false, false);
        assert!(style5.iter().all(|c| !c.show_fake_rounding));
    }

    #[test]
    fn dead_pixel_offsets_and_margins() {
        assert_eq!(ScreenCorner::TopLeft.visual_offset_px(), (0, 0));
        assert_eq!(ScreenCorner::TopRight.visual_offset_px(), (1, 0));
        assert_eq!(ScreenCorner::BottomLeft.visual_offset_px(), (0, 1));
        assert_eq!(ScreenCorner::BottomRight.visual_offset_px(), (1, 1));
        assert_eq!(ScreenCorner::BottomRight.window_margin_px(), (0, -1, -1, 0));
    }

    #[test]
    fn hot_corner_triggers_and_scroll() {
        let cfg = ScreenCornersConfig {
            corner_open_enable: true,
            ..ScreenCornersConfig::default()
        };
        assert_eq!(
            handle_corner_enter(&cfg, ScreenCorner::TopLeft, false),
            Some(CornerAction::ToggleState("sidebarLeftOpen".to_string()))
        );
        assert_eq!(handle_corner_enter(&cfg, ScreenCorner::BottomLeft, false), None);
        assert_eq!(
            handle_corner_motion(&cfg, ScreenCorner::TopRight, false, 249.0, 2.0, 250.0),
            Some(CornerAction::ToggleState("sidebarRightOpen".to_string()))
        );
        assert_eq!(
            handle_corner_motion(&cfg, ScreenCorner::TopRight, false, 249.0, 0.5, 250.0),
            None
        );
        assert_eq!(
            handle_corner_scroll(&cfg, ScreenCorner::TopLeft, false, 1.0),
            Some(CornerAction::BrightnessIncrease)
        );
        assert_eq!(
            handle_corner_scroll(&cfg, ScreenCorner::BottomRight, false, -1.0),
            Some(CornerAction::VolumeDecrease)
        );
        assert_eq!(handle_corner_leave(ScreenCorner::TopLeft), CornerAction::ClearBrightnessOsd);
        assert_eq!(handle_corner_leave(ScreenCorner::TopRight), CornerAction::ClearVolumeOsd);
    }
}
