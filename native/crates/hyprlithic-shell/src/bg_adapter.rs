//! Coordinates all 8 `wave1-bg-sys` surface controllers (`frame`, `screen_corners`, `background`,
//! `notifications`, `osd`, `session`, `lock`, `polkit`) using their real `adapter.rs` modules.

#![allow(dead_code)]

use crate::background::adapter as bg_mod_adapter;
use crate::background::widgets::visualizer::VisualizerMode;
use crate::background::BackgroundState;
use crate::frame::adapter as frame_adapter;
use crate::frame::{FrameSide, ScreenFrameConfig, ScreenFrameState};
use crate::lock::adapter as lock_adapter;
use crate::lock::{LockConfig, LockMediaPreview, LockState};
use crate::notifications::adapter as notif_adapter;
use crate::notifications::{
    NotificationAction, NotificationItem, NotificationPopupState, Urgency,
};
use crate::osd::adapter as osd_adapter;
use crate::osd::OsdState;
use crate::polkit::adapter as polkit_adapter;
use crate::polkit::{PolkitRequest, PolkitState};
use crate::screen_corners::adapter as corners_adapter;
use crate::screen_corners::ScreenCornersConfig;
use crate::session::adapter as session_adapter;
use crate::session::{SessionAction, SessionState, SessionWarnings};
use hyprlithic_config::Config;
use hyprlithic_hypr::HyprlandBackend;
use hyprlithic_services::battery::PowerSnapshot;
use hyprlithic_services::cava::VisualizerEnvelope;
use hyprlithic_services::notifications::NotificationServerHandle;
use hyprlithic_services::polkit::PolkitServiceHandle;
use hyprlithic_services::weather::WeatherData;
use hyprlithic_theme::Rgba;
use std::env;
use std::time::Instant;

/// Runtime container holding all 8 Wave 1 non-bar surface state machines.
pub struct BgSysRuntime {
    pub frame_cfg: ScreenFrameConfig,
    pub frame_state: ScreenFrameState,
    pub corners_cfg: ScreenCornersConfig,
    pub background: BackgroundState,
    pub notifications: NotificationPopupState,
    pub osd: OsdState,
    pub session: SessionState,
    pub lock: LockState,
    pub polkit: PolkitState,
    pub polkit_cookie: Option<String>,
    pub polkit_service: Option<PolkitServiceHandle>,
    pub notif_service: Option<NotificationServerHandle>,
}

impl BgSysRuntime {
    pub fn new(cfg: &Config) -> Self {
        let user = env::var("USER").unwrap_or_else(|_| "user".into());
        let mut rt = Self {
            frame_cfg: ScreenFrameConfig::default(),
            frame_state: ScreenFrameState::new(),
            corners_cfg: ScreenCornersConfig::default(),
            background: BackgroundState::default(),
            notifications: NotificationPopupState::default(),
            osd: OsdState::default(),
            session: SessionState::new(),
            lock: LockState::new(user, LockConfig::default()),
            polkit: PolkitState::new(),
            polkit_cookie: None,
            polkit_service: None,
            notif_service: None,
        };
        rt.apply_config(cfg);
        rt
    }

    /// Re-applies live `hyprlithic_config::Config` across all 8 surface controllers.
    pub fn apply_config(&mut self, cfg: &Config) {
        let frame_col = Rgba::rgba(0.0, 0.0, 0.0, 1.0);
        self.frame_cfg = frame_adapter::config_from_app(
            &cfg.bar,
            frame_col,
            false,
            false,
            FrameSide::Bottom,
        );
        self.corners_cfg = corners_adapter::config_from_app(
            &cfg.appearance,
            &cfg.bar,
            &cfg.sidebar_corner_open,
            23,
            frame_col,
        );
        bg_mod_adapter::apply_background_config(&mut self.background, &cfg.background);
        notif_adapter::apply_config(&mut self.notifications, &cfg.notifications);
        let bar_h = match cfg.bar.corner_style {
            1 => 50,
            4 | 5 | 6 => 44,
            _ => 40,
        };
        osd_adapter::apply_config(&mut self.osd, &cfg.osd, cfg.bar.bottom, bar_h);
        self.lock.cfg = lock_adapter::lock_config_from_app(&cfg.lock);
    }

    /// Syncs battery state into lock screen and evaluates `mpvpaper` live wallpaper policy.
    pub fn sync_power(&mut self, power: &PowerSnapshot, cfg: &Config) {
        lock_adapter::sync_lock_battery(&mut self.lock, &power.battery);
        if let Ok(runtime_dir) = env::var("XDG_RUNTIME_DIR") {
            let _ = bg_mod_adapter::reconcile_live_wallpaper_in(
                std::path::Path::new(&runtime_dir),
                &power.battery,
                &cfg.background.live_wallpaper,
            );
        }
    }

    pub fn sync_weather(&mut self, data: &WeatherData) {
        bg_mod_adapter::sync_weather_widget(&mut self.background, data);
    }

    pub fn feed_cava(&mut self, env: &VisualizerEnvelope, dt: f32) -> bool {
        bg_mod_adapter::feed_cava_envelope(&mut self.background.widgets.visualizer, env, dt)
    }

    /// Attempts to start D-Bus Notification & Polkit agent servers cleanly.
    /// Skips gracefully if another shell (e.g. live Quickshell) already owns the bus name.
    pub fn try_start_services(&mut self) {
        if self.notif_service.is_none() {
            let store = std::sync::Arc::new(std::sync::Mutex::new(
                hyprlithic_services::notifications::NotificationStore::new(hyprlithic_services::notifications::default_history_path()),
            ));
            match hyprlithic_services::notifications::start_notification_server(store) {
                Ok(handle) => self.notif_service = Some(handle),
                Err(e) => eprintln!("[hyprlithic-shell] notification server skipped: {e}"),
            }
        }
        if self.polkit_service.is_none() {
            let session_id = env::var("XDG_SESSION_ID").unwrap_or_else(|_| "auto".into());
            let locale = env::var("LANG").unwrap_or_else(|_| "en_US.UTF-8".into());
            match hyprlithic_services::polkit::start_polkit_agent(session_id, locale) {
                Ok(handle) => self.polkit_service = Some(handle),
                Err(e) => eprintln!("[hyprlithic-shell] polkit agent skipped: {e}"),
            }
        }
    }

    /// Drains non-blocking service events (Polkit D-Bus + notification server).
    pub fn drain_services(&mut self, now: Instant) -> bool {
        let mut changed = false;
        if let Some(ref handle) = self.polkit_service {
            let n = polkit_adapter::drain_polkit_events(
                handle,
                &mut self.polkit,
                &mut self.polkit_cookie,
            );
            changed |= n > 0;
        }
        if let Some(ref handle) = self.notif_service {
            while let Ok(ev) = handle.events.try_recv() {
                notif_adapter::apply_service_event(&mut self.notifications, ev, now);
                changed = true;
            }
        }
        changed
    }

    /// Advances timers/animations across notifications, OSD, and background shaders.
    /// Returns `true` if any surface needs another animation frame.
    pub fn tick(&mut self, now: Instant) -> bool {
        let mut active = false;
        let _ = self.notifications.tick(now);
        let _ = self.osd.tick(now);
        active |= self.background.transition.active;
        active |= self.background.centered.tick_thump(now);
        active |= self.background.widgets.visualizer.engine.is_running();
        active
    }

    /// Executes a `SessionAction` via the shell-free `session::adapter`.
    pub fn execute_session_action(&mut self, wm: &HyprlandBackend, action: SessionAction) {
        if action == SessionAction::Lock {
            let _ = lock_adapter::lock_with_fprintd_probe(&mut self.lock);
            self.session.on_screen_locked(true);
            return;
        }
        let _ = session_adapter::execute_session_action(wm, action, &[]);
        self.session.close();
    }

    /// Prepares realistic populated states across all 8 surfaces for `--render-preview`.
    pub fn populate_preview_states(&mut self, date_text: &str, power: Option<&PowerSnapshot>) {
        let now = Instant::now();
        // Notifications preview: 2 grouped apps with action pills + progress bar.
        self.notifications.push(
            NotificationItem {
                id: 101,
                app_name: "Hyprlithic Shell".into(),
                app_icon: "spark".into(),
                summary: "Wave 1 Native Engine Ready".into(),
                body: "Split Hug glass, 35 M3 shapes, Pango/HarfBuzz variable fonts active.".into(),
                urgency: Urgency::Normal,
                actions: vec![
                    NotificationAction {
                        identifier: "inspect".into(),
                        label: "Inspect".into(),
                    },
                    NotificationAction {
                        identifier: "dismiss".into(),
                        label: "Dismiss".into(),
                    },
                ],
                expire_timeout_ms: 0,
                transient: false,
                progress: Some(0.72),
                timestamp_ms: 1_767_200_000,
                popup: true,
                read: false,
                copy_feedback_until: None,
                deadline: None,
            },
            101,
            now,
        );
        self.notifications.push(
            NotificationItem {
                id: 102,
                app_name: "System Monitor".into(),
                app_icon: "warning".into(),
                summary: "Memory Pressure Guard".into(),
                body: "dGPU RTX 3050 stays suspended · rendering on AMD Radeon 660M.".into(),
                urgency: Urgency::Critical,
                actions: vec![NotificationAction {
                    identifier: "reclaim".into(),
                    label: "Free RAM → Swap".into(),
                }],
                expire_timeout_ms: 0,
                transient: false,
                progress: None,
                timestamp_ms: 1_767_200_010,
                popup: true,
                read: false,
                copy_feedback_until: None,
                deadline: None,
            },
            102,
            now,
        );

        // OSD preview: volume indicator with protection warning pill.
        self.osd.dynamic_island_enabled = false;
        self.osd.set_volume(0.82, false, now);
        self.osd.trigger_volume_protection(
            "Volume spike clamped to protect hearing",
            0.82,
            now,
        );

        // Session preview: 4x2 grid focused on Lock with active warning pill.
        self.session.open_overlay(SessionWarnings {
            download_running: true,
            package_manager_running: false,
        });
        self.session.focused_index = 0;

        // Lock preview: 3 glass islands + cycling M3 password dots + media card.
        self.lock.locked = true;
        self.lock.date_text = date_text.to_string();
        self.lock.xkb_layout = "US".into();
        self.lock.media = LockMediaPreview {
            visible: true,
            art_path: String::new(),
            artist: "M83".into(),
            title: "Midnight City".into(),
            progress: 0.42,
        };
        if let Some(p) = power {
            lock_adapter::sync_lock_battery(&mut self.lock, &p.battery);
        } else {
            self.lock.battery_pct = Some(0.86);
            self.lock.battery_charging = false;
        }
        for ch in "hypr!".chars() {
            self.lock.push_char(ch, now);
        }

        // Polkit preview: centered 450px glass dialog.
        self.polkit.start_request(PolkitRequest {
            action_id: "org.freedesktop.policykit.exec".into(),
            message: "Authentication is needed to run /usr/bin/hyprlithic-ctl as super user.".into(),
            prompt: "Password:".into(),
            response_visible: false,
        });
        for ch in "secret".chars() {
            self.polkit.push_char(ch);
        }

        // Background + widgets preview: Aurora visualizer shader + weather + user card.
        self.background.widgets.visualizer.mode = VisualizerMode::Aurora;
        self.background.widgets.visualizer.engine.fade = 0.92;
        self.background.widgets.visualizer.engine.bass = 0.42;
        self.background.widgets.visualizer.engine.band_count = 40;
        self.background.widgets.visualizer.engine.time = 2.4;
        for i in 0..40 {
            let x = i as f32 * 0.24;
            let v = (x.sin().abs() * 0.65 + (x * 0.5).cos().abs() * 0.25).clamp(0.08, 0.95);
            self.background.widgets.visualizer.engine.levels[i] = v;
            self.background.widgets.visualizer.engine.peaks[i] = (v + 0.08).min(1.0);
        }
        self.background.widgets.user_card.username = env::var("USER").unwrap_or_else(|_| "user".into());
        self.background.widgets.user_card.hostname = "hyprlithic".into();
        self.background.widgets.weather.temp = "21°C".into();
        self.background.widgets.weather.city = "San Francisco".into();
        self.background.widgets.weather.description = "Clear Sky".into();
        if self.background.widgets.todo.items.is_empty() {
            if let Some(id1) = self.background.widgets.todo.add_task("Wire ABI v1 render loop") {
                self.background.widgets.todo.set_done(id1, true);
            }
            self.background.widgets.todo.add_task("Verify AMD 660M previews");
            self.background.widgets.todo.add_task("Keep RTX 3050 asleep");
        }
    }
}
