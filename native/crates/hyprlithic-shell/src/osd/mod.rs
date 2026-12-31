//! `quickshell:onScreenDisplay` — floating pill OSD indicators & timer state machine.
//!
//! Mirrors `modules/ii/onScreenDisplay/OnScreenDisplay.qml` and `indicators/*`:
//! - Implemented QML indicators: `volume` (`0..2.0`), `brightness` (`0..1.0`), `gamma` (`0.25..1.0`).
//! - Clean optional hooks for `mic`, `caps`, `numlock` (not present in QML per `spec-sys.md`).
//! - Outer width: `osdWidth (180) + 4 * elevationMargin (40) + 80 = 300px`.
//! - Single-shot timeout (`1000ms` default), restarted on every trigger; hover dismisses immediately.
//! - Layer-shell namespace `quickshell:onScreenDisplay`, `WlrLayer::Overlay`, margin `barHeight (44)`.

pub mod adapter;

use std::time::{Duration, Instant};

pub const NAMESPACE: &str = "quickshell:onScreenDisplay";
pub const GLASS_NAMESPACE: &str = "hyprlithic-osd";
pub const LAYER_OVERLAY: u32 = 3;
pub const OSD_BASE_WIDTH: i32 = 180;
pub const ELEVATION_MARGIN: i32 = 10;
pub const OSD_OUTER_WIDTH: i32 = OSD_BASE_WIDTH + 4 * ELEVATION_MARGIN + 80; // 300px
pub const OSD_ICON_PILL_PX: i32 = 40;
pub const OSD_VALUE_PILL_PX: i32 = 46;
pub const OSD_ROW_PADDING_PX: i32 = 6;
pub const OSD_ROW_SPACING_PX: i32 = 8;
pub const OSD_PILL_RADIUS: f32 = 9999.0;
pub const DEFAULT_TIMEOUT_MS: u64 = 1000;
pub const DEFAULT_BAR_HEIGHT: i32 = 44;
pub const GAMMA_LOWER_LIMIT_PCT: f32 = 25.0;

/// OSD indicator variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OsIndicatorKind {
    Volume,
    Brightness,
    Gamma,
    /// Optional hook (not present in stock QML).
    MicMute,
    /// Optional hook (not present in stock QML).
    CapsLock,
    /// Optional hook (not present in stock QML).
    NumLock,
}

impl OsIndicatorKind {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Volume => "volume",
            Self::Brightness => "brightness",
            Self::Gamma => "gamma",
            Self::MicMute => "mic",
            Self::CapsLock => "caps",
            Self::NumLock => "numlock",
        }
    }

    pub const fn value_range(self) -> (f32, f32) {
        match self {
            Self::Volume => (0.0, 2.0),
            Self::Brightness => (0.0, 1.0),
            Self::Gamma => (GAMMA_LOWER_LIMIT_PCT / 100.0, 1.0),
            Self::MicMute | Self::CapsLock | Self::NumLock => (0.0, 1.0),
        }
    }

    pub const fn is_stock_qml(self) -> bool {
        matches!(self, Self::Volume | Self::Brightness | Self::Gamma)
    }
}

/// Indicator display payload rendered inside the pill.
#[derive(Debug, Clone, PartialEq)]
pub struct OsdViewModel {
    pub kind: OsIndicatorKind,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub icon: &'static str,
    pub icon_rotation_deg: f32,
    pub scale_icon: bool,
    pub readout_text: String,
    pub protection_message: String,
    pub outer_width: i32,
    pub pill_radius: f32,
    pub anchor_top: bool,
    pub edge_margin_px: i32,
}

impl OsdViewModel {
    pub fn normalized(&self) -> f32 {
        let span = (self.max - self.min).max(0.0001);
        ((self.value - self.min) / span).clamp(0.0, 1.0)
    }

    pub fn has_protection_banner(&self) -> bool {
        !self.protection_message.is_empty()
    }
}

/// State machine driving the OSD window and IPC handler `osdVolume`.
#[derive(Debug, Clone)]
pub struct OsdState {
    pub open: bool,
    pub active_kind: OsIndicatorKind,
    pub volume: f32,
    pub muted: bool,
    pub brightness: f32,
    pub night_light_active: bool,
    pub gamma_pct: f32,
    pub mic_muted: bool,
    pub caps_lock: bool,
    pub num_lock: bool,
    pub protection_message: String,
    pub timeout_ms: u64,
    pub bar_bottom: bool,
    pub bar_height: i32,
    pub dynamic_island_enabled: bool,
    expires_at: Option<Instant>,
}

impl Default for OsdState {
    fn default() -> Self {
        Self::new(DEFAULT_TIMEOUT_MS)
    }
}

impl OsdState {
    pub fn new(timeout_ms: u64) -> Self {
        Self {
            open: false,
            active_kind: OsIndicatorKind::Volume,
            volume: 0.5,
            muted: false,
            brightness: 0.5,
            night_light_active: false,
            gamma_pct: 100.0,
            mic_muted: false,
            caps_lock: false,
            num_lock: false,
            protection_message: String::new(),
            timeout_ms: timeout_ms.max(100),
            bar_bottom: false,
            bar_height: DEFAULT_BAR_HEIGHT,
            dynamic_island_enabled: false,
            expires_at: None,
        }
    }

    pub fn is_window_visible(&self) -> bool {
        self.open && !self.dynamic_island_enabled
    }

    pub fn trigger_at(&mut self, kind: OsIndicatorKind, now: Instant) {
        self.active_kind = kind;
        self.open = true;
        self.expires_at = Some(now + Duration::from_millis(self.timeout_ms));
    }

    pub fn set_volume(&mut self, volume: f32, muted: bool, now: Instant) {
        self.volume = volume.clamp(0.0, 2.0);
        self.muted = muted;
        self.trigger_at(OsIndicatorKind::Volume, now);
    }

    pub fn trigger_volume_protection(
        &mut self,
        reason: impl Into<String>,
        clamped_volume: f32,
        now: Instant,
    ) {
        self.volume = clamped_volume.clamp(0.0, 2.0);
        self.protection_message = reason.into();
        self.trigger_at(OsIndicatorKind::Volume, now);
    }

    pub fn set_brightness(&mut self, brightness: f32, night_light_active: bool, now: Instant) {
        self.brightness = brightness.clamp(0.0, 1.0);
        self.night_light_active = night_light_active;
        self.trigger_at(OsIndicatorKind::Brightness, now);
    }

    pub fn set_gamma_pct(&mut self, gamma_pct: f32, now: Instant) {
        self.gamma_pct = gamma_pct.clamp(GAMMA_LOWER_LIMIT_PCT, 100.0);
        self.trigger_at(OsIndicatorKind::Gamma, now);
    }

    pub fn set_mic_muted(&mut self, muted: bool, now: Instant) {
        self.mic_muted = muted;
        self.trigger_at(OsIndicatorKind::MicMute, now);
    }

    pub fn set_caps_lock(&mut self, on: bool, now: Instant) {
        self.caps_lock = on;
        self.trigger_at(OsIndicatorKind::CapsLock, now);
    }

    pub fn set_num_lock(&mut self, on: bool, now: Instant) {
        self.num_lock = on;
        self.trigger_at(OsIndicatorKind::NumLock, now);
    }

    /// Hovering the OSD dismisses it immediately per `OnScreenDisplay.qml`.
    pub fn on_hover(&mut self) {
        self.hide();
    }

    pub fn hide(&mut self) {
        self.open = false;
        self.expires_at = None;
        self.protection_message.clear();
    }

    pub fn toggle(&mut self, now: Instant) {
        if self.open {
            self.hide();
        } else {
            self.trigger_at(self.active_kind, now);
        }
    }

    /// Advances the single-shot timeout; returns `true` if OSD transitioned to hidden.
    pub fn tick(&mut self, now: Instant) -> bool {
        if let Some(deadline) = self.expires_at
            && now >= deadline
        {
            self.hide();
            return true;
        }
        false
    }

    /// Next wake deadline for zero-polling event loops.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.expires_at
    }

    pub fn view_model(&self) -> OsdViewModel {
        let (min, max) = self.active_kind.value_range();
        let (value, icon, icon_rotation_deg, scale_icon, readout_text) = match self.active_kind {
            OsIndicatorKind::Volume => {
                let icon = if self.muted { "volume_off" } else { "volume_up" };
                let pct = (self.volume * 100.0).round() as i32;
                (self.volume, icon, 0.0, false, pct.to_string())
            }
            OsIndicatorKind::Brightness => {
                let icon = if self.night_light_active {
                    "routine"
                } else {
                    "light_mode"
                };
                let pct = (self.brightness * 100.0).round() as i32;
                (
                    self.brightness,
                    icon,
                    180.0 * self.brightness,
                    true,
                    pct.to_string(),
                )
            }
            OsIndicatorKind::Gamma => {
                let v = self.gamma_pct / 100.0;
                let pct = self.gamma_pct.round() as i32;
                (v, "wb_twilight", 0.0, false, pct.to_string())
            }
            OsIndicatorKind::MicMute => {
                let icon = if self.mic_muted { "mic_off" } else { "mic" };
                let label = if self.mic_muted { "OFF" } else { "ON" };
                (
                    if self.mic_muted { 0.0 } else { 1.0 },
                    icon,
                    0.0,
                    false,
                    label.to_string(),
                )
            }
            OsIndicatorKind::CapsLock => {
                let label = if self.caps_lock { "CAPS" } else { "caps" };
                (
                    if self.caps_lock { 1.0 } else { 0.0 },
                    "keyboard_capslock",
                    0.0,
                    false,
                    label.to_string(),
                )
            }
            OsIndicatorKind::NumLock => {
                let label = if self.num_lock { "NUM" } else { "num" };
                (
                    if self.num_lock { 1.0 } else { 0.0 },
                    "pin",
                    0.0,
                    false,
                    label.to_string(),
                )
            }
        };

        OsdViewModel {
            kind: self.active_kind,
            value,
            min,
            max,
            icon,
            icon_rotation_deg,
            scale_icon,
            readout_text,
            protection_message: if self.active_kind == OsIndicatorKind::Volume {
                self.protection_message.clone()
            } else {
                String::new()
            },
            outer_width: OSD_OUTER_WIDTH,
            pill_radius: OSD_PILL_RADIUS,
            anchor_top: !self.bar_bottom,
            edge_margin_px: self.bar_height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_brightness_gamma_ranges_and_icons() {
        let now = Instant::now();
        let mut st = OsdState::new(1000);
        st.set_volume(1.45, false, now);
        let vm = st.view_model();
        assert_eq!(vm.outer_width, 300);
        assert_eq!(vm.icon, "volume_up");
        assert_eq!(vm.readout_text, "145");
        assert!((vm.normalized() - 0.725).abs() < 0.001);

        st.set_volume(0.3, true, now);
        assert_eq!(st.view_model().icon, "volume_off");

        st.set_brightness(0.5, true, now);
        let bvm = st.view_model();
        assert_eq!(bvm.icon, "routine");
        assert!((bvm.icon_rotation_deg - 90.0).abs() < 0.01);
        assert!(bvm.scale_icon);

        st.set_gamma_pct(10.0, now); // clamped to 25%
        let gvm = st.view_model();
        assert_eq!(gvm.readout_text, "25");
        assert!((gvm.value - 0.25).abs() < 0.001);
    }

    #[test]
    fn timeout_restart_protection_and_hover_dismiss() {
        let t0 = Instant::now();
        let mut st = OsdState::new(1000);
        st.trigger_volume_protection("Clamped at 99%", 0.99, t0);
        assert!(st.view_model().has_protection_banner());
        assert!(!st.tick(t0 + Duration::from_millis(800)));
        st.set_volume(0.95, false, t0 + Duration::from_millis(800));
        assert!(!st.tick(t0 + Duration::from_millis(1200)));
        assert!(st.tick(t0 + Duration::from_millis(1900)));
        assert!(!st.open);
        assert!(st.protection_message.is_empty());

        st.set_caps_lock(true, t0 + Duration::from_millis(2000));
        assert!(st.open);
        st.on_hover();
        assert!(!st.open);
    }

    #[test]
    fn hidden_when_dynamic_island_enabled() {
        let now = Instant::now();
        let mut st = OsdState::default();
        st.dynamic_island_enabled = true;
        st.set_volume(0.5, false, now);
        assert!(st.open);
        assert!(!st.is_window_visible());
    }
}
