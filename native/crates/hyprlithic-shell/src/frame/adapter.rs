//! Adapter mapping `hyprlithic_config::Config` and `hyprlithic_theme` colors onto `ScreenFrameConfig`.

use super::{FrameSide, ScreenFrameConfig};
use hyprlithic_theme::Rgba;

/// Builds `ScreenFrameConfig` from live `hyprlithic_config::BarConfig` and resolved frame color.
pub fn config_from_app(
    bar: &hyprlithic_config::BarConfig,
    frame_color: Rgba,
    dock_enable: bool,
    dock_hover_to_reveal: bool,
    dock_position: FrameSide,
) -> ScreenFrameConfig {
    let bar_position = if bar.vertical {
        if bar.bottom {
            FrameSide::Right
        } else {
            FrameSide::Left
        }
    } else if bar.bottom {
        FrameSide::Bottom
    } else {
        FrameSide::Top
    };
    let bar_center_only = bar.layouts.left_layout.is_empty() && bar.layouts.right_layout.is_empty();
    ScreenFrameConfig {
        show_frame: bar.show_frame,
        frame_thickness: bar.frame_thickness as i32,
        frame_color_rgba: [frame_color.r as f32, frame_color.g as f32, frame_color.b as f32, frame_color.a as f32],
        bar_corner_style: bar.corner_style as u8,
        bar_position,
        bar_center_only,
        bar_show_background: bar.show_background,
        bar_auto_hide: bar.auto_hide.enable,
        dock_enable,
        dock_hover_to_reveal,
        dock_position,
    }
}
