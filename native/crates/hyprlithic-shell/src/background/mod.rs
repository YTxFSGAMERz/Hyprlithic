//! `quickshell:background` — wallpaper surface, live wallpaper policy, centered shape,
//! blur layers, work safety, drop routing, collage, and all 16 desktop widgets.
//!
//! Mirrors `modules/ii/background/Background.qml`, `CenteredWallpaper.qml`,
//! `WallpaperDropArea.qml`, `services/LiveWallpaper.qml`.

pub mod adapter;

pub mod collage;
pub mod transitions;
pub mod widgets;

use std::time::{Duration, Instant};

pub const NAMESPACE: &str = "quickshell:background";
pub const GLASS_NAMESPACE: &str = "hyprlithic-bg-widget";
pub const LAYER_BOTTOM: u32 = 1;
pub const LAYER_OVERLAY: u32 = 3;
pub const FULLSCREEN_FADE_MS: f32 = 150.0;
pub const CENTERED_OPEN_MS: f32 = 800.0;
pub const CENTERED_CLOSE_MS: f32 = 650.0;
pub const CENTERED_SHAPE_CYCLE_COOLDOWN_MS: u64 = 400;
pub const DEFAULT_AUTO_CYCLE_MS: u64 = 300_000;
pub const SPLIT_FADE_WIDTH_PX: f32 = 140.0;
pub const SPLIT_ANIM_MS: f32 = 250.0;

/// 31 centered wallpaper shapes matching `GlobalStates.centeredShapeOptions`.
pub const CENTERED_SHAPES: &[&str] = &[
    "Circle", "Square", "Slanted", "Arch", "Fan", "Arrow", "SemiCircle", "Oval", "Pill",
    "Triangle", "Diamond", "ClamShell", "Pentagon", "Gem", "Sunny", "VerySunny", "Cookie4Sided",
    "Cookie6Sided", "Cookie7Sided", "Cookie9Sided", "Cookie12Sided", "Ghostish", "Clover4Leaf",
    "Clover8Leaf", "Burst", "SoftBurst", "Boom", "SoftBoom", "Flower", "Puffy", "PuffyDiamond",
];

/// Split-blur horizontal width ratios matching `Background.qml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitBlurRatio {
    Full,
    Ratio25,
    Ratio50,
}

impl SplitBlurRatio {
    pub const fn factor(self) -> f32 {
        match self {
            Self::Ratio25 => 0.28,
            Self::Ratio50 => 0.54,
            Self::Full => 1.0,
        }
    }
}

/// Side of screen where split blur stays solid before fading over 140px.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitBlurSide {
    Left,
    Right,
}

/// Outcome of dropping URIs onto `WallpaperDropArea`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WallpaperDropResult {
    SelectWallpaper(String),
    ShowDropShelf(Vec<String>),
}

/// Detects whether a wallpaper path points to a video (used with `LiveWallpaper`).
pub fn is_video_wallpaper(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".mp4", ".webm", ".mkv", ".avi", ".mov"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// Detects whether a dropped path is a static wallpaper image.
pub fn is_wallpaper_image(path: &str) -> bool {
    collage::CollageEngine::is_supported_image_path(path)
}

/// Trims `file://` prefix for URI drops.
pub fn trim_file_uri(uri: &str) -> String {
    uri.trim()
        .strip_prefix("file://")
        .unwrap_or(uri.trim())
        .to_string()
}

/// Routes a `text/uri-list` drop according to `WallpaperDropArea.qml`.
pub fn route_wallpaper_drop(uris: &[String]) -> Option<WallpaperDropResult> {
    if uris.is_empty() {
        return None;
    }
    if uris.len() == 1 {
        let p = trim_file_uri(&uris[0]);
        if is_wallpaper_image(&p) {
            return Some(WallpaperDropResult::SelectWallpaper(p));
        }
    }
    Some(WallpaperDropResult::ShowDropShelf(
        uris.iter().map(|u| trim_file_uri(u)).collect(),
    ))
}

/// Resolves active wallpaper source path and whether video thumbnail fallback is used.
pub fn resolve_wallpaper_source<'a>(
    screen_locked: bool,
    lock_wall: &'a str,
    preview_path: &'a str,
    confirmed_path: &'a str,
    config_wallpaper: &'a str,
    thumbnail_path: &'a str,
) -> (&'a str, bool) {
    let chosen = if screen_locked && !lock_wall.is_empty() {
        lock_wall
    } else if !preview_path.is_empty() {
        preview_path
    } else if !confirmed_path.is_empty() {
        confirmed_path
    } else {
        config_wallpaper
    };
    let is_video = is_video_wallpaper(chosen);
    if is_video && !thumbnail_path.is_empty() {
        (thumbnail_path, true)
    } else {
        (chosen, is_video)
    }
}

/// `LiveWallpaper` (mpvpaper IPC) battery pause policy matching `services/LiveWallpaper.qml`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveWallpaperPolicy {
    pub available: bool,
    pub battery_available: bool,
    pub is_plugged_in: bool,
    pub battery_pct: f32,
    pub pause_on_battery: bool,
    pub pause_below_percent: f32,
}

impl LiveWallpaperPolicy {
    /// Returns `Some(true)` to auto-pause, `Some(false)` to auto-resume, or `None` for no-op.
    pub fn desired_paused_state(&self) -> Option<bool> {
        if !self.available || !self.battery_available {
            return None;
        }
        if self.is_plugged_in {
            return Some(false);
        }
        let low_battery =
            self.pause_below_percent > 0.0 && (self.battery_pct * 100.0) <= self.pause_below_percent;
        if self.pause_on_battery || low_battery {
            Some(true)
        } else {
            Some(false)
        }
    }
}

/// Work-safety check matching `Background.qml`.
pub fn work_safety_triggered(
    enabled: bool,
    wallpaper_path: &str,
    file_keywords: &[String],
    network_name: &str,
    network_keywords: &[String],
) -> bool {
    if !enabled {
        return false;
    }
    let wp_lower = wallpaper_path.to_ascii_lowercase();
    let net_lower = network_name.to_ascii_lowercase();
    let file_hit = file_keywords
        .iter()
        .any(|k| !k.is_empty() && wp_lower.contains(&k.to_ascii_lowercase()));
    let net_hit = network_keywords
        .iter()
        .any(|k| !k.is_empty() && net_lower.contains(&k.to_ascii_lowercase()));
    file_hit && net_hit
}

/// `CenteredWallpaper` single-driver state (`0` = centered/locked, `1` = fullscreen/unlocked).
#[derive(Debug, Clone)]
pub struct CenteredWallpaperState {
    pub enabled: bool,
    pub only_when_locked: bool,
    pub shape_index: usize,
    pub size_px: f32,
    pub override_image: String,
    pub progress: f32,
    pub shape_zoom: f32,
    pub image_zoom: f32,
    last_cycle_at: Option<Instant>,
    thump_started_at: Option<Instant>,
}

impl Default for CenteredWallpaperState {
    fn default() -> Self {
        let idx = CENTERED_SHAPES
            .iter()
            .position(|s| *s == "Cookie7Sided")
            .unwrap_or(0);
        Self {
            enabled: false,
            only_when_locked: true,
            shape_index: idx,
            size_px: 400.0,
            override_image: String::new(),
            progress: 1.0,
            shape_zoom: 1.0,
            image_zoom: 1.0,
            last_cycle_at: None,
            thump_started_at: None,
        }
    }
}

impl CenteredWallpaperState {
    pub fn target_progress(&self, screen_locked: bool) -> f32 {
        if !self.enabled {
            1.0
        } else if screen_locked || !self.only_when_locked {
            0.0
        } else {
            1.0
        }
    }

    pub fn shape_name(&self) -> &'static str {
        CENTERED_SHAPES[self.shape_index % CENTERED_SHAPES.len()]
    }

    /// Wheel shape cycle with 400ms cooldown matching `CenteredWallpaper.qml`.
    pub fn cycle_shape(&mut self, delta: i32, now: Instant) -> bool {
        if delta == 0 {
            return false;
        }
        if let Some(last) = self.last_cycle_at
            && now.saturating_duration_since(last)
                < Duration::from_millis(CENTERED_SHAPE_CYCLE_COOLDOWN_MS)
        {
            return false;
        }
        let len = CENTERED_SHAPES.len() as i32;
        let next = (self.shape_index as i32 + if delta > 0 { 1 } else { -1 }).rem_euclid(len);
        self.shape_index = next as usize;
        self.last_cycle_at = Some(now);
        true
    }

    /// Triggers heartbeat thump (`shapeZoom 1->1.06->1`, `imageZoom` delayed 200ms `1->1.08->1`).
    pub fn trigger_thump(&mut self, now: Instant) {
        if self.thump_started_at.is_none() {
            self.thump_started_at = Some(now);
        }
    }

    /// Advances thump zooms; returns `true` while animating.
    pub fn tick_thump(&mut self, now: Instant) -> bool {
        let Some(start) = self.thump_started_at else {
            self.shape_zoom = 1.0;
            self.image_zoom = 1.0;
            return false;
        };
        let ms = now.saturating_duration_since(start).as_secs_f32() * 1000.0;
        if ms >= 800.0 {
            self.shape_zoom = 1.0;
            self.image_zoom = 1.0;
            self.thump_started_at = None;
            return false;
        }
        self.shape_zoom = if ms < 300.0 {
            1.0 + 0.06 * (ms / 300.0)
        } else {
            1.06 - 0.06 * ((ms - 300.0) / 500.0)
        };
        self.image_zoom = if ms < 200.0 {
            1.0
        } else if ms < 450.0 {
            1.0 + 0.08 * ((ms - 200.0) / 250.0)
        } else {
            1.08 - 0.08 * ((ms - 450.0) / 350.0)
        };
        true
    }

    pub fn layer_for_background(screen_locked: bool, scale_anim_running: bool) -> u32 {
        if screen_locked && !scale_anim_running {
            LAYER_OVERLAY
        } else {
            LAYER_BOTTOM
        }
    }

    pub fn glass_capture_scale(screen_w: f32, screen_h: f32) -> f32 {
        let sx = 960.0 / screen_w.max(1.0);
        let sy = 540.0 / screen_h.max(1.0);
        0.5f32.min(sx).min(sy)
    }

    /// Exact shape size from `CenteredWallpaper.qml` (`progress`: `0` centered .. `1` fullscreen).
    pub fn shape_size(&self, screen_w: f32, screen_h: f32, min_boundary_radius: f32) -> f32 {
        if !self.enabled {
            return 1.0;
        }
        let max_shape = ((screen_w * 0.5).hypot(screen_h * 0.5)
            / min_boundary_radius.max(0.1)
            * 1.02)
            .ceil()
            .max(1.0);
        self.size_px + self.progress.clamp(0.0, 1.0) * (max_shape - self.size_px)
    }

    /// Exact fullscreen wallpaper crossfade opacity (`centeredFade = 0.05`).
    pub fn full_wallpaper_opacity(&self) -> f32 {
        if !self.enabled {
            return 1.0;
        }
        let fade = 0.05f32;
        ((self.progress - (1.0 - fade)) / fade).clamp(0.0, 1.0)
    }

    /// Formats newline-delimited JSON command for `mpvpaper` IPC sockets.
    pub fn mpvpaper_set_pause_json(paused: bool) -> String {
        format!(r#"{{"command":["set_property","pause",{paused}]}}"#)
    }

    /// Parses `mpvpaper` `get_property pause` JSON response.
    pub fn mpvpaper_parse_pause_response(line: &str) -> Option<bool> {
        if !line.contains(r#""error":"success""#) {
            return None;
        }
        if line.contains(r#""data":true"#) {
            Some(true)
        } else if line.contains(r#""data":false"#) {
            Some(false)
        } else {
            None
        }
    }
}

/// Top-level background surface state combining transitions, collage, centered wallpaper, and widgets.
#[derive(Debug, Clone)]
pub struct BackgroundState {
    pub screen_name: String,
    pub wallpaper_path: String,
    pub thumbnail_path: String,
    pub lock_wall: String,
    pub hide_when_fullscreen: bool,
    pub wallpaper_animation: String,
    pub blur_radius: f32,
    pub show_blur: bool,
    pub split_ratio: SplitBlurRatio,
    pub split_side: SplitBlurSide,
    pub widgets_locked: bool,
    pub auto_cycle_ms: u64,
    pub transition: transitions::TransitionDriver,
    pub collage: collage::CollageEngine,
    pub centered: CenteredWallpaperState,
    pub widgets: widgets::DesktopWidgetsState,
}

impl Default for BackgroundState {
    fn default() -> Self {
        Self {
            screen_name: String::new(),
            wallpaper_path: String::new(),
            thumbnail_path: String::new(),
            lock_wall: String::new(),
            hide_when_fullscreen: true,
            wallpaper_animation: "magic".to_string(),
            blur_radius: 1.0,
            show_blur: false,
            split_ratio: SplitBlurRatio::Full,
            split_side: SplitBlurSide::Left,
            widgets_locked: false,
            auto_cycle_ms: DEFAULT_AUTO_CYCLE_MS,
            transition: transitions::TransitionDriver::default(),
            collage: collage::CollageEngine::default(),
            centered: CenteredWallpaperState::default(),
            widgets: widgets::DesktopWidgetsState::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_detection_drop_routing_and_live_policy() {
        assert!(is_video_wallpaper("/walls/loop.mp4"));
        assert!(!is_video_wallpaper("/walls/art.png"));
        assert_eq!(
            resolve_wallpaper_source(false, "", "", "/walls/loop.mp4", "", "/tmp/thumb.jpg"),
            ("/tmp/thumb.jpg", true)
        );
        assert_eq!(
            route_wallpaper_drop(&["file:///tmp/a.webp".to_string()]),
            Some(WallpaperDropResult::SelectWallpaper("/tmp/a.webp".to_string()))
        );
        assert!(matches!(
            route_wallpaper_drop(&["file:///tmp/a.png".to_string(), "file:///tmp/b.png".to_string()]),
            Some(WallpaperDropResult::ShowDropShelf(_))
        ));
        let policy = LiveWallpaperPolicy {
            available: true,
            battery_available: true,
            is_plugged_in: false,
            battery_pct: 0.45,
            pause_on_battery: true,
            pause_below_percent: 0.0,
        };
        assert_eq!(policy.desired_paused_state(), Some(true));
    }

    #[test]
    fn centered_wallpaper_cycle_and_thump() {
        let t0 = Instant::now();
        let mut c = CenteredWallpaperState::default();
        assert_eq!(c.shape_name(), "Cookie7Sided");
        assert!(c.cycle_shape(1, t0));
        assert!(!c.cycle_shape(1, t0 + Duration::from_millis(100)));
        assert!(c.cycle_shape(1, t0 + Duration::from_millis(450)));
        c.trigger_thump(t0);
        assert!(c.tick_thump(t0 + Duration::from_millis(300)));
        assert!((c.shape_zoom - 1.06).abs() < 0.01);
        assert!(!c.tick_thump(t0 + Duration::from_millis(850)));
        assert_eq!(CenteredWallpaperState::glass_capture_scale(1920.0, 1080.0), 0.5);
    }
}
