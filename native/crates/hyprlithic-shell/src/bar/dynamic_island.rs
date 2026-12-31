//! Full `DynamicIsland` state machine + all views (`DiIdle`, `DiMedia`, `DiNotifs`, `DiOsd`,
//! `DiSession`, `DiTimers`, `recording`, `battery`).
//!
//! Fixes ALL `spec-bar.md` parity traps:
//! 1. `is_dynamic_island_enabled` checks `leftLayout`, `middleLayout`, AND `rightLayout`.
//! 2. `recording_width` explicitly computed (`116.0` base, never undefined/0).
//! 3. `alwaysWin` priority order puts `session` first so user-invoked lock/power menu is never
//!    preempted by transient notifications/battery/OSD:
//!    `session > notification > battery > osd`.
//! 4. `DiIdle` checks `profile.avatar_picture` (not `profile.avatar_path`), falling back to `$HOME/.face`.
//! 5. `DiNotifs` anchors `notifTextColumn` to whichever icon is actually visible (`notifIcon` or
//!    `Cookie12Sided` `notifMaterialIcon`).
//! 6. `DiSession` implements full keyboard navigation (`Left`/`Right`/`h`/`l`/`Tab`/`BackTab`/
//!    `Home`/`End`/`Enter`/`Space`/`Escape`).
//! 7. `DiMedia` reads `self` directly (no outer-scope `root` bug).

#![allow(dead_code)]

use crate::bar::config_theme::{BarConfig, BarTheme, VisualizerStyle};
use crate::bar::snapshot::{BarSnapshot, OsdIndicatorType, TimerKind};
use crate::bar::types::{
    AnimatedScalar, BarAction, Corners, DrawNode, EasingCurve, HitRegion, HitTarget, IconSpec,
    KeySym, MaterialShapeKind, Rect, Rgba, TextAlign, TextStyle, estimate_text_width,
    format_duration_mmss,
};

pub const DI_PILL_HEIGHT: f32 = 32.0;
pub const DI_IDLE_COLLAPSED_WIDTH: f32 = 144.0;
pub const DI_SESSION_WIDTH: f32 = 164.0;
pub const DI_MEDIA_COLLAPSED_WIDTH: f32 = 140.0;
pub const DI_MEDIA_EXPANDED_CAP: f32 = 220.0;
pub const DI_TIMER_WIDTH: f32 = 130.0;
pub const DI_OSD_WIDTH: f32 = 132.0;
pub const DI_NOTIFICATION_WIDTH: f32 = 268.0;
pub const DI_BATTERY_WIDTH: f32 = 170.0;
pub const DI_RECORDING_WIDTH: f32 = 116.0;
pub const DI_BADGE_SIZE: f32 = 32.0;
pub const DI_BADGE_SPACING: f32 = 6.0;
pub const DI_BATTERY_ALERT_DURATION_MS: u64 = 4000;
pub const DI_MEDIA_CHANGE_EXPAND_MS: u64 = 3000;
pub const DI_WHEEL_DEBOUNCE_MS: u64 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiProviderId {
    Session,
    Notification,
    Battery,
    Osd,
    Recording,
    Timer,
    Media,
}

impl DiProviderId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Notification => "notification",
            Self::Battery => "battery",
            Self::Osd => "osd",
            Self::Recording => "recording",
            Self::Timer => "timer",
            Self::Media => "media",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "session" => Some(Self::Session),
            "notification" => Some(Self::Notification),
            "battery" => Some(Self::Battery),
            "osd" => Some(Self::Osd),
            "recording" => Some(Self::Recording),
            "timer" => Some(Self::Timer),
            "media" => Some(Self::Media),
            _ => None,
        }
    }

    pub const fn is_always_win(self) -> bool {
        matches!(
            self,
            Self::Session | Self::Notification | Self::Battery | Self::Osd
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryAlertKind {
    Critical,
    Low,
    Charging,
}

impl BatteryAlertKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Critical => "Critical Battery",
            Self::Charging => "Charging",
            Self::Low => "Low Battery",
        }
    }
}

/// Checks ALL three bar layout lists (fixing `GlobalStates.dynamicIslandEnabled` leftLayout-only trap).
pub fn is_dynamic_island_enabled(cfg: &BarConfig) -> bool {
    let contains = |list: &[String]| list.iter().any(|s| s == "dynamicIsland");
    contains(&cfg.layouts.left_layout)
        || contains(&cfg.layouts.middle_layout)
        || contains(&cfg.layouts.right_layout)
}

#[derive(Debug, Clone, PartialEq)]
pub struct DynamicIslandState {
    pub manual_focus: Option<DiProviderId>,
    pub force_idle: bool,
    pub engaged_timer: TimerKind,
    pub recording_elapsed_s: u64,
    recording_last_tick_ms: Option<u64>,
    pub battery_alert: Option<(BatteryAlertKind, u64)>,
    prev_bat_critical: bool,
    prev_bat_low: bool,
    prev_bat_plugged: bool,
    prev_track_key: String,
    media_change_until_ms: u64,
    pub media_hovered: bool,
    wheel_cooldown_until_ms: u64,
    pub session_focused_index: usize,
    pub pill_width: AnimatedScalar,
    pub total_width: AnimatedScalar,
    pub media_info_opacity: AnimatedScalar,
    prev_active_id: Option<DiProviderId>,
}

impl Default for DynamicIslandState {
    fn default() -> Self {
        Self {
            manual_focus: None,
            force_idle: false,
            engaged_timer: TimerKind::None,
            recording_elapsed_s: 0,
            recording_last_tick_ms: None,
            battery_alert: None,
            prev_bat_critical: false,
            prev_bat_low: false,
            prev_bat_plugged: false,
            prev_track_key: String::new(),
            media_change_until_ms: 0,
            media_hovered: false,
            wheel_cooldown_until_ms: 0,
            session_focused_index: 0,
            pill_width: AnimatedScalar::new_settled(DI_IDLE_COLLAPSED_WIDTH),
            total_width: AnimatedScalar::new_settled(DI_IDLE_COLLAPSED_WIDTH),
            media_info_opacity: AnimatedScalar::new_settled(0.0),
            prev_active_id: None,
        }
    }
}

impl DynamicIslandState {
    pub fn sync_from_snapshot(&mut self, snap: &BarSnapshot, now_ms: u64) {
        // Latch engaged timer when any timer starts running.
        if snap.timers.pomodoro_running {
            self.engaged_timer = TimerKind::Pomodoro;
        } else if snap.timers.countdown_running {
            self.engaged_timer = TimerKind::Countdown;
        } else if snap.timers.stopwatch_running {
            self.engaged_timer = TimerKind::Stopwatch;
        }

        // Recording elapsed clock.
        if snap.globals.is_recording {
            match self.recording_last_tick_ms {
                None => self.recording_last_tick_ms = Some(now_ms),
                Some(prev) => {
                    let dt_s = now_ms.saturating_sub(prev) / 1000;
                    if dt_s > 0 {
                        self.recording_elapsed_s += dt_s;
                        self.recording_last_tick_ms = Some(prev + dt_s * 1000);
                    }
                }
            }
        } else {
            self.recording_elapsed_s = 0;
            self.recording_last_tick_ms = None;
        }

        // Battery alert edge detection (4000 ms duration).
        let crit = snap.battery.is_critical_and_not_charging();
        let low = snap.battery.is_low_and_not_charging();
        let plugged = snap.battery.available && snap.battery.is_plugged_in;
        if crit && !self.prev_bat_critical {
            self.trigger_battery_alert(BatteryAlertKind::Critical, now_ms);
        } else if low && !crit && !self.prev_bat_low {
            self.trigger_battery_alert(BatteryAlertKind::Low, now_ms);
        } else if plugged && !self.prev_bat_plugged {
            self.trigger_battery_alert(BatteryAlertKind::Charging, now_ms);
        }
        self.prev_bat_critical = crit;
        self.prev_bat_low = low;
        self.prev_bat_plugged = plugged;

        if let Some((_, expires_at)) = self.battery_alert
            && now_ms >= expires_at
        {
            self.battery_alert = None;
        }

        // Media track change expansion (3000 ms).
        let track_key = format!("{}|{}", snap.media.track_title, snap.media.track_artist);
        if track_key != self.prev_track_key {
            if !self.prev_track_key.is_empty() && snap.media.has_media() {
                self.media_change_until_ms = now_ms + DI_MEDIA_CHANGE_EXPAND_MS;
            }
            self.prev_track_key = track_key;
        }

        // Always-win arrival clears `force_idle`.
        let active = self.resolve_active_provider(snap);
        if active != self.prev_active_id {
            if active.is_some_and(DiProviderId::is_always_win) {
                self.force_idle = false;
            }
            if active == Some(DiProviderId::Session) {
                self.session_focused_index = 0;
            }
            self.prev_active_id = active;
        }
    }

    pub fn trigger_battery_alert(&mut self, kind: BatteryAlertKind, now_ms: u64) {
        self.battery_alert = Some((kind, now_ms + DI_BATTERY_ALERT_DURATION_MS));
        self.force_idle = false;
    }

    /// Wheel scroll toggles `force_idle` with 200 ms debounce.
    pub fn on_wheel_toggle_idle(&mut self, now_ms: u64) -> bool {
        if now_ms < self.wheel_cooldown_until_ms {
            return false;
        }
        self.wheel_cooldown_until_ms = now_ms + DI_WHEEL_DEBOUNCE_MS;
        self.force_idle = !self.force_idle;
        true
    }

    /// Keyboard handler for `DiSession` (fixes missing key handlers in QML source).
    pub fn on_session_key(&mut self, key: KeySym, snap: &BarSnapshot) -> Option<(Vec<BarAction>, bool)> {
        if self.displayed_provider(snap) != Some(DiProviderId::Session) {
            return None;
        }
        let mut actions = Vec::new();
        let mut close_session = false;
        match key {
            KeySym::Left | KeySym::Char('h') | KeySym::BackTab => {
                self.session_focused_index = (self.session_focused_index + 3) % 4;
            }
            KeySym::Right | KeySym::Char('l') | KeySym::Tab => {
                self.session_focused_index = (self.session_focused_index + 1) % 4;
            }
            KeySym::Home => self.session_focused_index = 0,
            KeySym::End => self.session_focused_index = 3,
            KeySym::Escape => close_session = true,
            KeySym::Enter | KeySym::Space => {
                actions.push(self.session_action_for(self.session_focused_index));
                close_session = true;
            }
            _ => return None,
        }
        Some((actions, close_session))
    }

    pub fn session_action_for(&self, index: usize) -> BarAction {
        match index {
            0 => BarAction::SessionLock,
            1 => BarAction::SessionSuspend,
            2 => BarAction::SessionReboot,
            _ => BarAction::SessionPoweroff,
        }
    }

    pub fn active_providers(&self, snap: &BarSnapshot) -> Vec<DiProviderId> {
        let mut out = Vec::new();
        // Fixed priority order: session > notification > battery > osd > recording > timer > media.
        if snap.globals.di_session_open {
            out.push(DiProviderId::Session);
        }
        if !snap.notifications.popups.is_empty() {
            out.push(DiProviderId::Notification);
        }
        if self.battery_alert.is_some() {
            out.push(DiProviderId::Battery);
        }
        if snap.globals.osd_open {
            out.push(DiProviderId::Osd);
        }
        if snap.globals.is_recording {
            out.push(DiProviderId::Recording);
        }
        if self.engaged_timer != TimerKind::None {
            out.push(DiProviderId::Timer);
        }
        if snap.media.has_media() {
            out.push(DiProviderId::Media);
        }
        out
    }

    pub fn resolve_active_provider(&self, snap: &BarSnapshot) -> Option<DiProviderId> {
        let active = self.active_providers(snap);
        if let Some(&forced_top) = active.iter().find(|p| p.is_always_win()) {
            return Some(forced_top);
        }
        let others: Vec<DiProviderId> = active.into_iter().filter(|p| !p.is_always_win()).collect();
        if let Some(manual) = self.manual_focus
            && others.contains(&manual)
        {
            return Some(manual);
        }
        others.first().copied()
    }

    pub fn displayed_provider(&self, snap: &BarSnapshot) -> Option<DiProviderId> {
        if self.force_idle {
            None
        } else {
            self.resolve_active_provider(snap)
        }
    }

    pub fn badge_providers(&self, snap: &BarSnapshot) -> Vec<DiProviderId> {
        let active = self.active_providers(snap);
        if active.iter().any(|p| p.is_always_win()) {
            return Vec::new();
        }
        let shown = self.resolve_active_provider(snap);
        active
            .into_iter()
            .filter(|p| !p.is_always_win() && Some(*p) != shown)
            .collect()
    }

    pub fn media_track_info_visible(&self, now_ms: u64) -> bool {
        self.media_hovered || now_ms < self.media_change_until_ms
    }

    pub fn timer_icon(&self, snap: &BarSnapshot) -> &'static str {
        match self.engaged_timer {
            TimerKind::Pomodoro => {
                if snap.timers.pomodoro_break { "coffee" } else { "visibility" }
            }
            TimerKind::Countdown => "hourglass_top",
            TimerKind::Stopwatch | TimerKind::None => "timer",
        }
    }

    pub fn timer_value_text(&self, snap: &BarSnapshot) -> String {
        match self.engaged_timer {
            TimerKind::Pomodoro => format_duration_mmss(snap.timers.pomodoro_seconds_left),
            TimerKind::Countdown => format_duration_mmss(snap.timers.countdown_seconds_left),
            TimerKind::Stopwatch => format_duration_mmss(snap.timers.stopwatch_centiseconds / 100),
            TimerKind::None => String::new(),
        }
    }

    pub fn timer_running(&self, snap: &BarSnapshot) -> bool {
        match self.engaged_timer {
            TimerKind::Pomodoro => snap.timers.pomodoro_running,
            TimerKind::Countdown => snap.timers.countdown_running,
            TimerKind::Stopwatch => snap.timers.stopwatch_running,
            TimerKind::None => false,
        }
    }

    pub fn battery_icon(&self, snap: &BarSnapshot) -> &'static str {
        let charging = matches!(self.battery_alert, Some((BatteryAlertKind::Charging, _)))
            || snap.battery.is_charging;
        if charging {
            return "battery_android_frame_bolt";
        }
        let p = snap.battery.percentage;
        if p <= 0.1 {
            "battery_android_frame_alert"
        } else if p <= 0.2 {
            "battery_android_frame_1"
        } else if p <= 0.4 {
            "battery_android_frame_2"
        } else if p <= 0.6 {
            "battery_android_frame_3"
        } else if p <= 0.8 {
            "battery_android_frame_4"
        } else if p < 1.0 {
            "battery_android_frame_5"
        } else {
            "battery_android_full"
        }
    }

    pub fn osd_icon(&self, snap: &BarSnapshot) -> &'static str {
        match snap.globals.osd_indicator_type {
            OsdIndicatorType::Brightness => {
                if snap.brightness.temperature_active { "routine" } else { "light_mode" }
            }
            OsdIndicatorType::Gamma => "wb_twilight",
            OsdIndicatorType::Volume => "volume_up",
        }
    }

    pub fn osd_value_text(&self, snap: &BarSnapshot) -> String {
        match snap.globals.osd_indicator_type {
            OsdIndicatorType::Brightness => format!("{}", (snap.brightness.level * 100.0).round() as i32),
            OsdIndicatorType::Gamma => format!("{}", snap.brightness.gamma.round() as i32),
            OsdIndicatorType::Volume => format!("{}", (snap.audio.sink_volume * 100.0).round() as i32),
        }
    }

    pub fn icon_for_provider(&self, id: DiProviderId, snap: &BarSnapshot) -> &'static str {
        match id {
            DiProviderId::Media => "music_note",
            DiProviderId::Recording => "screen_record",
            DiProviderId::Timer => self.timer_icon(snap),
            DiProviderId::Battery => self.battery_icon(snap),
            DiProviderId::Osd => self.osd_icon(snap),
            DiProviderId::Notification => "notifications",
            DiProviderId::Session => "power_settings_new",
        }
    }

    /// Computes exact idle content width matching `DiIdle.qml`.
    pub fn idle_width(&self, cfg: &BarConfig, theme: &BarTheme, snap: &BarSnapshot) -> f32 {
        let is_material = cfg.corner_style.is_material();
        let avatar_w = if is_material { DI_PILL_HEIGHT } else { DI_PILL_HEIGHT - 8.0 };
        let sys_elsewhere = cfg.layouts.left_layout.iter().any(|s| s == "systemIcons")
            || cfg.layouts.right_layout.iter().any(|s| s == "systemIcons");
        let mut icons_w = 0.0f32;
        if !sys_elsewhere {
            if snap.audio.source_muted {
                icons_w += 20.0;
            }
            if snap.audio.sink_muted {
                icons_w += 20.0;
            }
            if !snap.network.ethernet && matches!(snap.network.wifi_status.as_str(), "disconnected" | "disabled") {
                icons_w += 20.0;
            }
        }
        if snap.notifications.unread > 0 {
            icons_w += 28.0 + estimate_text_width(&snap.notifications.unread.to_string(), theme.fonts.smallest, 0.0);
        }
        let right_text = if cfg.dynamic_island.left_widget == "clockWidget" {
            if snap.weather.temp.is_empty() { "--°" } else { &snap.weather.temp }
        } else {
            &snap.datetime.time_str
        };
        let font_px = if is_material { theme.fonts.normal } else { theme.fonts.small };
        let right_w = estimate_text_width(right_text, font_px, 0.0)
            + if cfg.dynamic_island.left_widget == "clockWidget" { 20.0 } else { 0.0 };
        let computed = avatar_w + if is_material { 0.0 } else { 4.0 } + 10.0 + icons_w + right_w + 14.0;
        DI_IDLE_COLLAPSED_WIDTH.max(computed)
    }

    pub fn media_content_width(&self, cfg: &BarConfig, theme: &BarTheme, snap: &BarSnapshot) -> f32 {
        let is_material = cfg.corner_style.is_material();
        let art_w = if is_material { DI_PILL_HEIGHT } else { DI_PILL_HEIGHT - 8.0 };
        let title_w = estimate_text_width(&snap.media.track_title, theme.fonts.smaller, 0.0);
        let artist_w = estimate_text_width(&snap.media.track_artist, theme.fonts.smallest, 0.0);
        let right_w = if cfg.dynamic_island.show_media_controls {
            64.0
        } else if cfg.dynamic_island.visualizer_style == VisualizerStyle::Wave {
            if is_material { 60.0 } else { 50.0 }
        } else if cfg.dynamic_island.visualizer_style == VisualizerStyle::Dots {
            27.0
        } else {
            0.0
        };
        let total = art_w + if is_material { 14.0 } else { 8.0 } + title_w.max(artist_w) + 12.0 + right_w + 14.0;
        total.min(DI_MEDIA_EXPANDED_CAP).max(DI_MEDIA_COLLAPSED_WIDTH)
    }

    pub fn provider_target_width(
        &self,
        provider: Option<DiProviderId>,
        cfg: &BarConfig,
        theme: &BarTheme,
        snap: &BarSnapshot,
        now_ms: u64,
    ) -> f32 {
        match provider {
            None => self.idle_width(cfg, theme, snap),
            Some(DiProviderId::Session) => DI_SESSION_WIDTH,
            Some(DiProviderId::Notification) => DI_NOTIFICATION_WIDTH,
            Some(DiProviderId::Battery) => DI_BATTERY_WIDTH,
            Some(DiProviderId::Osd) => DI_OSD_WIDTH,
            Some(DiProviderId::Recording) => DI_RECORDING_WIDTH,
            Some(DiProviderId::Timer) => DI_TIMER_WIDTH,
            Some(DiProviderId::Media) => {
                if self.media_track_info_visible(now_ms) {
                    self.media_content_width(cfg, theme, snap)
                } else {
                    DI_MEDIA_COLLAPSED_WIDTH
                }
            }
        }
    }

    pub fn target_total_width(&self, cfg: &BarConfig, theme: &BarTheme, snap: &BarSnapshot, now_ms: u64) -> f32 {
        let pill_w = self.provider_target_width(self.displayed_provider(snap), cfg, theme, snap, now_ms);
        let badges = if cfg.vertical { 0 } else { self.badge_providers(snap).len() };
        pill_w + badges as f32 * (DI_BADGE_SIZE + DI_BADGE_SPACING)
    }

    pub fn tick(&mut self, cfg: &BarConfig, theme: &BarTheme, snap: &BarSnapshot, now_ms: u64) -> bool {
        self.sync_from_snapshot(snap, now_ms);
        let pill_target = self.provider_target_width(self.displayed_provider(snap), cfg, theme, snap, now_ms);
        let total_target = self.target_total_width(cfg, theme, snap, now_ms);
        let info_target = if self.media_track_info_visible(now_ms) { 1.0 } else { 0.0 };
        self.pill_width
            .set_target(pill_target, now_ms, 350, EasingCurve::ExpressiveDefaultSpatial);
        self.total_width
            .set_target(total_target, now_ms, 350, EasingCurve::ExpressiveDefaultSpatial);
        self.media_info_opacity
            .set_target(info_target, now_ms, 200, EasingCurve::OutCubic);
        self.pill_width.tick(now_ms);
        self.total_width.tick(now_ms);
        self.media_info_opacity.tick(now_ms);

        let recording_ticking = snap.globals.is_recording;
        let battery_pending = self.battery_alert.is_some();
        let media_pending = now_ms < self.media_change_until_ms;
        recording_ticking
            || battery_pending
            || media_pending
            || !self.pill_width.settled
            || !self.total_width.settled
            || !self.media_info_opacity.settled
    }

    /// Resolves avatar path using `profile.avatar_picture` (fixing `DiIdle` `avatarPath` bug).
    pub fn resolved_avatar_source(snap: &BarSnapshot) -> String {
        if !snap.profile.avatar_picture.is_empty() {
            snap.profile.avatar_picture.clone()
        } else {
            format!("{}/.face", snap.profile.home_dir.trim_end_matches('/'))
        }
    }

    /// Emits complete `DynamicIsland` pill + active view + `Cookie7Sided` overflow badges.
    pub fn emit(
        &self,
        origin: Rect,
        cfg: &BarConfig,
        theme: &BarTheme,
        snap: &BarSnapshot,
        center_only: bool,
        now_ms: u64,
        nodes: &mut Vec<DrawNode>,
        hits: &mut Vec<HitRegion>,
    ) {
        if cfg.vertical {
            return;
        }
        let is_material = cfg.corner_style.is_material();
        let pill_w = self.pill_width.current.max(DI_RECORDING_WIDTH);
        let pill_y = origin.y + (origin.h - DI_PILL_HEIGHT) * 0.5;
        let pill_rect = Rect::new(origin.x, pill_y, pill_w, DI_PILL_HEIGHT);
        let bg = if is_material || (center_only && cfg.corner_style == crate::bar::config_theme::CornerStyle::Hug) {
            Rgba::TRANSPARENT
        } else if cfg.follow_frame_color && !cfg.frame_color.is_empty() {
            theme.get_color_from_name(&cfg.frame_color)
        } else {
            theme.col_ui_background
        };

        nodes.push(DrawNode::RoundedRect {
            rect: pill_rect,
            radii: Corners::all(DI_PILL_HEIGHT * 0.5),
            fill: bg,
            border_width: 0.0,
            border_color: Rgba::TRANSPARENT,
        });
        nodes.push(DrawNode::PushClip {
            rect: pill_rect,
            radii: Corners::all(DI_PILL_HEIGHT * 0.5),
        });
        hits.push(HitRegion {
            rect: pill_rect,
            target: HitTarget::DynamicIslandPill,
            z: 5,
        });

        match self.displayed_provider(snap) {
            None => self.emit_idle(pill_rect, cfg, theme, snap, nodes, hits),
            Some(DiProviderId::Media) => self.emit_media(pill_rect, cfg, theme, snap, now_ms, nodes, hits),
            Some(DiProviderId::Notification) => self.emit_notifs(pill_rect, cfg, theme, snap, nodes, hits),
            Some(DiProviderId::Osd) => self.emit_osd(pill_rect, cfg, theme, snap, nodes),
            Some(DiProviderId::Session) => self.emit_session(pill_rect, theme, nodes, hits),
            Some(DiProviderId::Timer) => self.emit_timers(pill_rect, cfg, theme, snap, nodes, hits),
            Some(DiProviderId::Recording) => self.emit_recording(pill_rect, cfg, theme, nodes, hits),
            Some(DiProviderId::Battery) => self.emit_battery(pill_rect, theme, snap, nodes),
        }

        nodes.push(DrawNode::PopClip);

        // Overflow `Cookie7Sided` badges when no `alwaysWin` provider is active.
        let mut bx = pill_rect.right() + DI_BADGE_SPACING;
        for badge_id in self.badge_providers(snap) {
            let br = Rect::new(bx, pill_rect.y, DI_BADGE_SIZE, DI_BADGE_SIZE);
            nodes.push(DrawNode::MaterialShape {
                rect: br,
                shape: MaterialShapeKind::Cookie7Sided,
                fill: if is_material { theme.col_primary } else { theme.col_layer0 },
                border_width: 0.0,
                border_color: Rgba::TRANSPARENT,
            });
            nodes.push(DrawNode::Icon {
                rect: br.inset(8.0, 8.0, 8.0, 8.0),
                spec: IconSpec::new(
                    self.icon_for_provider(badge_id, snap),
                    16.0,
                    1.0,
                    if is_material { theme.col_on_primary } else { theme.col_on_layer0 },
                ),
            });
            hits.push(HitRegion {
                rect: br,
                target: HitTarget::DynamicIslandBadge {
                    provider_id: badge_id.as_str().to_string(),
                },
                z: 6,
            });
            bx += DI_BADGE_SIZE + DI_BADGE_SPACING;
        }
    }

    fn emit_idle(
        &self,
        rect: Rect,
        cfg: &BarConfig,
        theme: &BarTheme,
        snap: &BarSnapshot,
        nodes: &mut Vec<DrawNode>,
        hits: &mut Vec<HitRegion>,
    ) {
        let is_material = cfg.corner_style.is_material();
        let av_size = if is_material { DI_PILL_HEIGHT } else { DI_PILL_HEIGHT - 8.0 };
        let av_rect = Rect::new(
            rect.x + if is_material { 0.0 } else { 4.0 },
            rect.center_y() - av_size * 0.5,
            av_size,
            av_size,
        );
        nodes.push(DrawNode::RoundedRect {
            rect: av_rect,
            radii: Corners::all(av_size * 0.5),
            fill: theme.col_primary_container,
            border_width: 0.0,
            border_color: Rgba::TRANSPARENT,
        });
        nodes.push(DrawNode::Image {
            rect: av_rect,
            source: Self::resolved_avatar_source(snap),
            radii: Corners::all(av_size * 0.5),
            monochrome: false,
            tint: None,
        });

        // Right-aligned slot: weather when DI left widget is `clockWidget`, else time.
        let mut rx = rect.right() - 10.0;
        let font_px = if is_material { theme.fonts.normal } else { theme.fonts.small };
        if cfg.dynamic_island.left_widget == "clockWidget" {
            let temp = if snap.weather.temp.is_empty() { "--°" } else { &snap.weather.temp };
            let tw = estimate_text_width(temp, font_px, 0.0);
            rx -= tw;
            nodes.push(DrawNode::Text {
                rect: Rect::new(rx, rect.y, tw, rect.h),
                text: temp.to_string(),
                style: TextStyle::body(&theme.font_numbers, font_px, theme.col_on_layer0).numeric(),
            });
            rx -= 20.0;
            let icon = if snap.weather.icon_name.is_empty() { "cloud" } else { &snap.weather.icon_name };
            nodes.push(DrawNode::Icon {
                rect: Rect::new(rx, rect.center_y() - 8.0, 16.0, 16.0),
                spec: IconSpec::new(icon, theme.fonts.normal, 0.0, theme.col_on_layer0),
            });
        } else {
            let tw = estimate_text_width(&snap.datetime.time_str, font_px, 0.0);
            rx -= tw;
            nodes.push(DrawNode::Text {
                rect: Rect::new(rx, rect.y, tw, rect.h),
                text: snap.datetime.time_str.clone(),
                style: TextStyle::body(&theme.font_numbers, font_px, theme.col_on_layer0).numeric(),
            });
        }
        rx -= 8.0;

        if snap.notifications.unread > 0 {
            let ntxt = snap.notifications.unread.to_string();
            let nw = 18.0 + estimate_text_width(&ntxt, theme.fonts.smallest, 0.0);
            rx -= nw;
            let nrect = Rect::new(rx, rect.center_y() - 9.0, nw, 18.0);
            nodes.push(DrawNode::Icon {
                rect: Rect::new(nrect.x, nrect.y + 1.0, 16.0, 16.0),
                spec: IconSpec::new("notifications", theme.fonts.normal, 0.0, theme.col_on_layer0),
            });
            nodes.push(DrawNode::Text {
                rect: Rect::new(nrect.x + 17.0, nrect.y, nw - 17.0, 18.0),
                text: ntxt,
                style: TextStyle::body(&theme.font_numbers, theme.fonts.smallest, theme.col_on_layer0).numeric(),
            });
            hits.push(HitRegion {
                rect: nrect,
                target: HitTarget::DynamicIslandNotifUnread,
                z: 7,
            });
            rx -= 4.0;
        }

        let sys_elsewhere = cfg.layouts.left_layout.iter().any(|s| s == "systemIcons")
            || cfg.layouts.right_layout.iter().any(|s| s == "systemIcons");
        if !sys_elsewhere {
            if !snap.network.ethernet && matches!(snap.network.wifi_status.as_str(), "disconnected" | "disabled") {
                rx -= 18.0;
                nodes.push(DrawNode::Icon {
                    rect: Rect::new(rx, rect.center_y() - 8.0, 16.0, 16.0),
                    spec: IconSpec::new("wifi_off", theme.fonts.normal, 0.0, theme.col_error),
                });
                rx -= 4.0;
            }
            if snap.audio.sink_muted {
                rx -= 18.0;
                nodes.push(DrawNode::Icon {
                    rect: Rect::new(rx, rect.center_y() - 8.0, 16.0, 16.0),
                    spec: IconSpec::new("volume_off", theme.fonts.normal, 0.0, theme.col_on_layer0),
                });
                rx -= 4.0;
            }
            if snap.audio.source_muted {
                rx -= 18.0;
                nodes.push(DrawNode::Icon {
                    rect: Rect::new(rx, rect.center_y() - 8.0, 16.0, 16.0),
                    spec: IconSpec::new("mic_off", theme.fonts.normal, 0.0, theme.col_on_layer0),
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_media(
        &self,
        rect: Rect,
        cfg: &BarConfig,
        theme: &BarTheme,
        snap: &BarSnapshot,
        _now_ms: u64,
        nodes: &mut Vec<DrawNode>,
        hits: &mut Vec<HitRegion>,
    ) {
        let is_material = cfg.corner_style.is_material();
        let art_size = if is_material { DI_PILL_HEIGHT } else { DI_PILL_HEIGHT - 8.0 };
        let art_r = if is_material { art_size * 0.5 } else { theme.rounding.small };
        let art_rect = Rect::new(
            rect.x + if is_material { 0.0 } else { 4.0 },
            rect.center_y() - art_size * 0.5,
            art_size,
            art_size,
        );
        nodes.push(DrawNode::RoundedRect {
            rect: art_rect,
            radii: Corners::all(art_r),
            fill: theme.col_layer1,
            border_width: 0.0,
            border_color: Rgba::TRANSPARENT,
        });
        if !snap.media.track_art_url.is_empty() {
            nodes.push(DrawNode::Image {
                rect: art_rect,
                source: snap.media.track_art_url.clone(),
                radii: Corners::all(art_r),
                monochrome: false,
                tint: None,
            });
        } else {
            nodes.push(DrawNode::Icon {
                rect: art_rect.inset(5.0, 5.0, 5.0, 5.0),
                spec: IconSpec::new("music_note", 14.0, 0.0, theme.col_on_layer1),
            });
        }

        let mut right_limit = rect.right() - 10.0;
        if cfg.dynamic_island.show_media_controls {
            let next_r = Rect::new(rect.right() - 28.0, rect.center_y() - 10.0, 20.0, 20.0);
            let play_r = Rect::new(next_r.x - 22.0, rect.center_y() - 11.0, 22.0, 22.0);
            let prev_r = Rect::new(play_r.x - 20.0, rect.center_y() - 10.0, 20.0, 20.0);
            if snap.media.can_go_previous {
                nodes.push(DrawNode::Icon {
                    rect: prev_r,
                    spec: IconSpec::new("skip_previous", if is_material { 20.0 } else { 16.0 }, 1.0, theme.col_on_layer0),
                });
                hits.push(HitRegion { rect: prev_r, target: HitTarget::DynamicIslandMediaPrev, z: 7 });
            }
            nodes.push(DrawNode::Icon {
                rect: play_r,
                spec: IconSpec::new(
                    if snap.media.is_playing { "pause" } else { "play_arrow" },
                    if is_material { 20.0 } else { 18.0 },
                    1.0,
                    theme.col_on_layer0,
                ),
            });
            hits.push(HitRegion { rect: play_r, target: HitTarget::DynamicIslandMediaPlayPause, z: 7 });
            if snap.media.can_go_next {
                nodes.push(DrawNode::Icon {
                    rect: next_r,
                    spec: IconSpec::new("skip_next", if is_material { 20.0 } else { 16.0 }, 1.0, theme.col_on_layer0),
                });
                hits.push(HitRegion { rect: next_r, target: HitTarget::DynamicIslandMediaNext, z: 7 });
            }
            right_limit = prev_r.x - 6.0;
        } else if cfg.dynamic_island.visualizer_style == VisualizerStyle::Wave {
            let vw = if is_material { 60.0 } else { 50.0 };
            let vh = if is_material { DI_PILL_HEIGHT * 1.5 } else { DI_PILL_HEIGHT * 0.85 };
            let vr = Rect::new(rect.right() - 10.0 - vw, rect.center_y() - vh * 0.5, vw, vh);
            nodes.push(DrawNode::Waveform {
                rect: vr,
                points: snap.visualizer_points.clone(),
                color: theme.col_on_layer0,
                smoothing: 2,
            });
            right_limit = vr.x - 8.0;
        } else if cfg.dynamic_island.visualizer_style == VisualizerStyle::Dots {
            let vw = 5.0 * 6.0 - 3.0;
            let vh = DI_PILL_HEIGHT * 0.85;
            let vr = Rect::new(rect.right() - 10.0 - vw, rect.center_y() - vh * 0.5, vw, vh);
            let levels: Vec<f32> = snap.visualizer_levels.iter().take(5).copied().collect();
            nodes.push(DrawNode::VisualizerBars {
                rect: vr,
                levels,
                dot_size: 3.0,
                dot_spacing: 3.0,
                color: theme.col_on_layer0,
                opacity: if snap.media.is_playing { 0.85 } else { 0.3 },
                mirrored: false,
            });
            right_limit = vr.x - 8.0;
        }

        if self.media_info_opacity.current > 0.01 && right_limit > art_rect.right() + 12.0 {
            let tx = art_rect.right() + 8.0;
            let tw = (right_limit - tx).max(0.0);
            nodes.push(DrawNode::PushOpacity { opacity: self.media_info_opacity.current });
            nodes.push(DrawNode::Text {
                rect: Rect::new(tx, rect.y + 4.0, tw, 12.0),
                text: snap.media.track_title.clone(),
                style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.col_on_layer0)
                    .weight(600)
                    .elide(),
            });
            nodes.push(DrawNode::Text {
                rect: Rect::new(tx, rect.y + 16.0, tw, 12.0),
                text: snap.media.track_artist.clone(),
                style: TextStyle::body(&theme.font_main, theme.fonts.smallest, theme.col_on_layer0.with_alpha(0.7))
                    .elide(),
            });
            nodes.push(DrawNode::PopOpacity);
        }
    }

    fn emit_notifs(
        &self,
        rect: Rect,
        cfg: &BarConfig,
        theme: &BarTheme,
        snap: &BarSnapshot,
        nodes: &mut Vec<DrawNode>,
        hits: &mut Vec<HitRegion>,
    ) {
        let Some(notif) = snap.notifications.popups.last() else {
            return;
        };
        let is_material = cfg.corner_style.is_material();
        // Fixed from DiNotifs.qml bug: anchor text to whichever icon is actually rendered!
        let icon_right = if !notif.app_icon.is_empty() {
            let ir = Rect::new(
                rect.x + if is_material { 4.0 } else { 12.0 },
                rect.center_y() - 10.0,
                20.0,
                20.0,
            );
            nodes.push(DrawNode::Image {
                rect: ir,
                source: notif.app_icon.clone(),
                radii: Corners::all(4.0),
                monochrome: false,
                tint: None,
            });
            ir.right()
        } else {
            let mr = Rect::new(
                rect.x + if is_material { 0.0 } else { 4.0 },
                rect.center_y() - 12.0,
                24.0,
                24.0,
            );
            nodes.push(DrawNode::MaterialShape {
                rect: mr,
                shape: MaterialShapeKind::Cookie12Sided,
                fill: theme.col_primary,
                border_width: 0.0,
                border_color: Rgba::TRANSPARENT,
            });
            nodes.push(DrawNode::Icon {
                rect: mr.inset(4.0, 4.0, 4.0, 4.0),
                spec: IconSpec::new("notifications", if is_material { 20.0 } else { 14.0 }, 1.0, theme.col_on_primary),
            });
            mr.right()
        };

        let time_font_px = theme.fonts.small - 2.0;
        let time_w = (snap.datetime.time_str.chars().count() as f32 * time_font_px * 0.68)
            .max(estimate_text_width(&snap.datetime.time_str, time_font_px, 0.0))
            + 10.0;
        let time_x = rect.right() - 10.0 - time_w;
        nodes.push(DrawNode::Text {
            rect: Rect::new(time_x, rect.center_y() - 7.0, time_w, 14.0),
            text: snap.datetime.time_str.clone(),
            style: TextStyle::body(&theme.font_numbers, time_font_px, theme.col_on_layer0.with_alpha(0.8))
                .numeric()
                .align(TextAlign::Right),
        });

        let text_x = icon_right + if is_material { 10.0 } else { 6.0 };
        let text_w = (time_x - 8.0 - text_x).max(0.0);
        nodes.push(DrawNode::Text {
            rect: Rect::new(text_x, rect.y + 4.0, text_w, 12.0),
            text: notif.summary.replace('\n', " "),
            style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.col_on_layer0)
                .weight(600)
                .elide(),
        });
        nodes.push(DrawNode::Text {
            rect: Rect::new(text_x, rect.y + 16.0, text_w, 12.0),
            text: notif.body.replace('\n', " "),
            style: TextStyle::body(&theme.font_main, theme.fonts.smallest, theme.col_on_layer0.with_alpha(0.7))
                .elide(),
        });

        hits.push(HitRegion {
            rect,
            target: HitTarget::DynamicIslandNotifBody,
            z: 7,
        });
    }

    fn emit_osd(
        &self,
        rect: Rect,
        cfg: &BarConfig,
        theme: &BarTheme,
        snap: &BarSnapshot,
        nodes: &mut Vec<DrawNode>,
    ) {
        let is_material = cfg.corner_style.is_material();
        let icon_rect = Rect::new(
            rect.x + if is_material { 0.0 } else { 4.0 },
            rect.center_y() - 12.0,
            24.0,
            24.0,
        );
        nodes.push(DrawNode::MaterialShape {
            rect: icon_rect,
            shape: MaterialShapeKind::Cookie12Sided,
            fill: theme.col_primary,
            border_width: 0.0,
            border_color: Rgba::TRANSPARENT,
        });
        nodes.push(DrawNode::Icon {
            rect: icon_rect.inset(4.0, 4.0, 4.0, 4.0),
            spec: IconSpec::new(
                self.osd_icon(snap),
                if is_material { 20.0 } else { 16.0 },
                1.0,
                theme.col_on_primary,
            ),
        });
        let val = self.osd_value_text(snap);
        let vw = estimate_text_width(&val, theme.fonts.normal, 0.0) + 4.0;
        nodes.push(DrawNode::Text {
            rect: Rect::new(rect.right() - 10.0 - vw, rect.y, vw, rect.h),
            text: val,
            style: TextStyle::body(
                &theme.font_numbers,
                if is_material { theme.fonts.normal } else { theme.fonts.small },
                theme.col_on_layer0,
            )
            .numeric()
            .align(TextAlign::Right),
        });
    }

    fn emit_session(
        &self,
        rect: Rect,
        theme: &BarTheme,
        nodes: &mut Vec<DrawNode>,
        hits: &mut Vec<HitRegion>,
    ) {
        const ICONS: [&str; 4] = ["lock", "dark_mode", "restart_alt", "power_settings_new"];
        let total_w = 4.0 * 34.0 + 3.0 * 8.0;
        let mut x = rect.center_x() - total_w * 0.5;
        let y = rect.center_y() - 17.0;
        for (i, icon) in ICONS.iter().enumerate() {
            let focused = self.session_focused_index == i;
            let br = Rect::new(x, y, 34.0, 34.0);
            nodes.push(DrawNode::MaterialShape {
                rect: br,
                shape: MaterialShapeKind::Cookie12Sided,
                fill: if focused { theme.col_primary } else { theme.col_layer1 },
                border_width: 0.0,
                border_color: Rgba::TRANSPARENT,
            });
            nodes.push(DrawNode::Icon {
                rect: br.inset(8.0, 8.0, 8.0, 8.0),
                spec: IconSpec::new(
                    *icon,
                    18.0,
                    if focused { 1.0 } else { 0.0 },
                    if focused { theme.col_on_primary } else { theme.col_on_layer1 },
                ),
            });
            hits.push(HitRegion {
                rect: br,
                target: HitTarget::DynamicIslandSessionAction { index: i },
                z: 8,
            });
            x += 42.0;
        }
    }

    fn emit_timers(
        &self,
        rect: Rect,
        cfg: &BarConfig,
        theme: &BarTheme,
        snap: &BarSnapshot,
        nodes: &mut Vec<DrawNode>,
        hits: &mut Vec<HitRegion>,
    ) {
        let is_material = cfg.corner_style.is_material();
        let lm = if is_material { 4.0 } else { 8.0 };
        let toggle_r = Rect::new(rect.x + lm, rect.center_y() - 8.0, 16.0, 16.0);
        let stop_r = Rect::new(toggle_r.right() + 6.0, rect.center_y() - 8.0, 16.0, 16.0);
        nodes.push(DrawNode::Icon {
            rect: toggle_r,
            spec: IconSpec::new(
                if self.timer_running(snap) { "pause" } else { "play_arrow" },
                if is_material { 24.0 } else { 16.0 },
                1.0,
                theme.col_on_layer0,
            ),
        });
        hits.push(HitRegion { rect: toggle_r, target: HitTarget::DynamicIslandTimerToggle, z: 7 });
        nodes.push(DrawNode::Icon {
            rect: stop_r,
            spec: IconSpec::new("stop_circle", if is_material { 24.0 } else { 16.0 }, 1.0, theme.col_on_layer0),
        });
        hits.push(HitRegion { rect: stop_r, target: HitTarget::DynamicIslandTimerStop, z: 7 });

        let text = self.timer_value_text(snap);
        let tw = estimate_text_width(&text, theme.fonts.small, 0.0) + 4.0;
        nodes.push(DrawNode::Text {
            rect: Rect::new(rect.right() - 10.0 - tw, rect.y, tw, rect.h),
            text,
            style: TextStyle::body(&theme.font_numbers, theme.fonts.small, theme.col_on_layer0)
                .numeric()
                .align(TextAlign::Right),
        });
    }

    fn emit_recording(
        &self,
        rect: Rect,
        cfg: &BarConfig,
        theme: &BarTheme,
        nodes: &mut Vec<DrawNode>,
        hits: &mut Vec<HitRegion>,
    ) {
        let is_material = cfg.corner_style.is_material();
        let stop_r = Rect::new(rect.x + if is_material { 4.0 } else { 8.0 }, rect.center_y() - 8.0, 16.0, 16.0);
        nodes.push(DrawNode::Icon {
            rect: stop_r,
            spec: IconSpec::new("stop_circle", if is_material { 26.0 } else { 16.0 }, 1.0, theme.col_error),
        });
        hits.push(HitRegion { rect: stop_r, target: HitTarget::DynamicIslandRecordingStop, z: 7 });
        let txt = format_duration_mmss(self.recording_elapsed_s);
        let tw = estimate_text_width(&txt, theme.fonts.small, 0.0) + 4.0;
        nodes.push(DrawNode::Text {
            rect: Rect::new(rect.right() - 10.0 - tw, rect.y, tw, rect.h),
            text: txt,
            style: TextStyle::body(&theme.font_numbers, theme.fonts.small, theme.col_on_layer0)
                .numeric()
                .align(TextAlign::Right),
        });
    }

    fn emit_battery(
        &self,
        rect: Rect,
        theme: &BarTheme,
        snap: &BarSnapshot,
        nodes: &mut Vec<DrawNode>,
    ) {
        let kind = self
            .battery_alert
            .map(|(k, _)| k)
            .unwrap_or(BatteryAlertKind::Low);
        let color = if kind == BatteryAlertKind::Charging {
            theme.col_success
        } else {
            theme.col_error
        };
        let label = kind.label();
        let pct_txt = format!("{}", (snap.battery.percentage * 100.0).round() as i32);
        let pct_w = estimate_text_width(&pct_txt, theme.fonts.small, 0.0) + 2.0;
        nodes.push(DrawNode::Text {
            rect: Rect::new(rect.x + 10.0, rect.y, (rect.w - 50.0 - pct_w).max(0.0), rect.h),
            text: label.to_string(),
            style: TextStyle::body(&theme.font_main, theme.fonts.small, color).weight(600).elide(),
        });
        nodes.push(DrawNode::Icon {
            rect: Rect::new(rect.right() - 10.0 - pct_w - 22.0, rect.center_y() - 8.0, 16.0, 16.0),
            spec: IconSpec::new(self.battery_icon(snap), 16.0, 1.0, color),
        });
        nodes.push(DrawNode::Text {
            rect: Rect::new(rect.right() - 10.0 - pct_w, rect.y, pct_w, rect.h),
            text: pct_txt,
            style: TextStyle::body(&theme.font_numbers, theme.fonts.small, color)
                .numeric()
                .align(TextAlign::Right),
        });
    }
}
