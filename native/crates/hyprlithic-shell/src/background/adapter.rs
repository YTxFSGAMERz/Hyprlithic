//! Adapters connecting background surface, LiveWallpaper, and widgets to
//! `hyprlithic_services::{live_wallpaper,battery,cava,weather}` and `hyprlithic_config`.

use super::widgets::visualizer::VisualizerWidgetState;
use super::{BackgroundState, LiveWallpaperPolicy};
use hyprlithic_services::battery::BatteryState;
use hyprlithic_services::cava::{DEFAULT_ASCII_MAX, VisualizerEnvelope};
use hyprlithic_services::live_wallpaper::{self, LiveWallpaperState};
use hyprlithic_services::weather::WeatherData;
use std::path::Path;

/// Applies `hyprlithic_config::BackgroundConfig` defaults onto `BackgroundState`.
pub fn apply_background_config(
    state: &mut BackgroundState,
    cfg: &hyprlithic_config::BackgroundConfig,
) {
    state.wallpaper_path = cfg.wallpaper_path.clone();
    state.thumbnail_path = cfg.thumbnail_path.clone();
    state.lock_wall = cfg.lock_wall.clone();
    state.hide_when_fullscreen = cfg.hide_when_fullscreen;
    state.wallpaper_animation = cfg.wallpaper_animation.clone();
    state.blur_radius = cfg.blur_radius as f32;
    state.widgets_locked = cfg.widgets_locked;
    state.collage.enabled = cfg.collage.enable;
    state.collage.gap = cfg.collage.gap as f32;
    state.collage.margin = cfg.collage.margin as f32;
    state.collage.radius = cfg.collage.radius as f32;
    state.collage.next_id = (cfg.collage.next_id.max(1)) as u32;
    state.collage.primary_id = (cfg.collage.primary_id.max(1)) as u32;
    state.collage.fallback_wallpaper = cfg.wallpaper_path.clone();
    if let Ok(tree) = super::collage::CollageNode::from_json(&cfg.collage.tree) {
        state.collage.tree = tree;
    }
    state.centered.enabled = cfg.centered_wallpaper;
    state.centered.only_when_locked = cfg.centered_wallpaper_only_when_locked;
    state.centered.size_px = cfg.centered_wallpaper_size as f32;
    state.centered.override_image = cfg.centered_wallpaper_image.clone();
}

/// Evaluates `LiveWallpaperPolicy` using `hyprlithic_services::battery::BatteryState`.
pub fn live_wallpaper_policy_from_services(
    live: &LiveWallpaperState,
    battery: &BatteryState,
    cfg: &hyprlithic_config::LiveWallpaperConfig,
) -> LiveWallpaperPolicy {
    LiveWallpaperPolicy {
        available: live.available,
        battery_available: battery.available,
        is_plugged_in: battery.is_plugged_in,
        battery_pct: battery.percentage as f32,
        pause_on_battery: cfg.pause_on_battery,
        pause_below_percent: cfg.pause_below_percent as f32,
    }
}

/// Reconciles all `mpvpaper-*.sock` instances in `runtime_dir` with battery pause policy.
pub fn reconcile_live_wallpaper_in(
    runtime_dir: &Path,
    battery: &BatteryState,
    cfg: &hyprlithic_config::LiveWallpaperConfig,
) -> Option<bool> {
    let live = live_wallpaper::poll_state_in(runtime_dir);
    let desired = live_wallpaper_policy_from_services(&live, battery, cfg).desired_paused_state()?;
    if desired != live.paused {
        let _ = live_wallpaper::set_all_paused_in(runtime_dir, desired);
        return Some(desired);
    }
    None
}

/// Updates desktop `WeatherWidget` from `hyprlithic_services::weather::WeatherData`.
pub fn sync_weather_widget(state: &mut BackgroundState, data: &WeatherData) {
    let w = &mut state.widgets.weather;
    w.temp = data.temp.clone();
    w.feels_like = data.temp_feels_like.clone();
    w.description = data.description.clone();
    w.city = data.city.clone();
    w.w_code = data.w_code as u16;
    w.humidity = data.humidity.clone();
    w.wind = data.wind.clone();
    w.visibility = data.visib.clone();
    w.sunrise = data.sunrise.clone();
    w.sunset = data.sunset.clone();
}

/// Feeds normalized `[0.0, 1.0]` samples from `hyprlithic_services::cava::VisualizerEnvelope`
/// into `VisualizerWidgetState`'s shader engine.
pub fn feed_cava_envelope(vis: &mut VisualizerWidgetState, env: &VisualizerEnvelope, dt: f32) -> bool {
    let mut scaled = [0.0f32; 52];
    let n = env.bands.len().min(52);
    for (dst, src) in scaled.iter_mut().zip(env.bands.iter()).take(n) {
        *dst = (*src * DEFAULT_ASCII_MAX).clamp(0.0, DEFAULT_ASCII_MAX);
    }
    vis.engine.on_raw_samples(&scaled[..n]);
    vis.engine.step(dt, &scaled[..n])
}
