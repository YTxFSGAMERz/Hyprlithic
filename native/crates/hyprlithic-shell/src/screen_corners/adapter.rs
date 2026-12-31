//! Adapter mapping `hyprlithic_config::Config` and `hyprlithic_theme` colors onto `ScreenCornersConfig`.

use super::ScreenCornersConfig;
use hyprlithic_theme::Rgba;

/// Builds `ScreenCornersConfig` from live config structs and resolved frame color.
pub fn config_from_app(
    appearance: &hyprlithic_config::AppearanceConfig,
    bar: &hyprlithic_config::BarConfig,
    corner_open: &hyprlithic_config::SidebarCornerOpenConfig,
    screen_rounding: i32,
    frame_color: Rgba,
) -> ScreenCornersConfig {
    ScreenCornersConfig {
        screen_rounding,
        fake_screen_rounding: appearance.fake_screen_rounding as u8,
        bar_corner_style: bar.corner_style as u8,
        show_frame: bar.show_frame,
        frame_thickness: bar.frame_thickness as i32,
        frame_color_rgba: [frame_color.r as f32, frame_color.g as f32, frame_color.b as f32, frame_color.a as f32],
        corner_open_enable: corner_open.enable,
        corner_region_width: corner_open.corner_region_width as i32,
        corner_region_height: corner_open.corner_region_height as i32,
        clickless: corner_open.clickless,
        clickless_corner_end: corner_open.clickless_corner_end,
        clickless_vertical_offset: corner_open.clickless_corner_vertical_offset as f64,
        value_scroll: corner_open.value_scroll,
        visualize: corner_open.visualize,
        bottom_left_action: corner_open.bottom_left_action.clone(),
        bottom_right_action: corner_open.bottom_right_action.clone(),
    }
}
