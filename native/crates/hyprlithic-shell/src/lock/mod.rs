//! `ext-session-lock-v1` Lock Screen state machine, PAM/fprintd flow, and island UI layout.
//!
//! Mirrors `modules/ii/lock/` & `modules/common/panels/lock/`:
//! - Protocol: `ext-session-lock-v1` (`WlSessionLock` + per-output lock surface).
//! - Shared password buffer across monitors, zeroized on submit, clear, timeout, and drop.
//! - Auto-clear password & armed power action after `10000ms` inactivity.
//! - `Ctrl+Enter` sets `also_inhibit_idle = true`.
//! - `PasswordGuardedAction` for `Poweroff` / `Reboot` when `require_password_to_power` is set.
//! - PAM auth adapter trait (`PamAuthenticator`) ready to wire directly to `hyprlithic-services::pam_auth`.
//! - `fprintd` status + automatic retry on transient error.
//! - Error shake animation offset curve.
//! - 3 bottom-center floating glass islands (`left`, `main`, `right`).
//! - 7 cycling `MaterialShape` password glyphs (`Clover4Leaf`, `Arrow`, `Pill`, `SoftBurst`,
//!   `Diamond`, `ClamShell`, `Pentagon`) with 1000ms color fade.

pub mod adapter;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub const PASSWORD_AUTO_CLEAR_MS: u64 = 10_000;
pub const GLASS_NAMESPACE: &str = "hyprlithic-lock";
pub const PASSWORD_CHAR_FADE_MS: u64 = 1000;
pub const ISLAND_BOTTOM_MARGIN_PX: i32 = 20;
pub const PASSWORD_CHAR_SLOT_PX: i32 = 20;
pub const SHAKE_DURATION_MS: u64 = 420;
pub const SHAKE_AMPLITUDE_PX: f32 = 10.0;
pub const MEDIA_ARTIST_MAX_CHARS: usize = 25;
pub const MEDIA_TITLE_MAX_CHARS: usize = 30;

/// 7 cycling Material shapes used for masked password dots.
pub const PASSWORD_SHAPES: [&str; 7] = [
    "Clover4Leaf",
    "Arrow",
    "Pill",
    "SoftBurst",
    "Diamond",
    "ClamShell",
    "Pentagon",
];

/// Zeroizes a string buffer in place.
fn zeroize_string(s: &mut String) {
    // SAFETY: writing ASCII zeroes preserves valid UTF-8.
    unsafe {
        for b in s.as_bytes_mut() {
            std::ptr::write_volatile(b, 0);
        }
    }
    s.clear();
}

/// Optional queued action executed immediately after unlocking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetUnlockAction {
    UnlockOnly,
    Poweroff,
    Reboot,
}

/// Fingerprint daemon (`fprintd`) state shown on the main island.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FingerprintStatus {
    Unavailable,
    Idle,
    Scanning,
    Matched,
    FailedRetry,
}

/// Result returned by a PAM authenticator implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PamAuthOutcome {
    Success,
    AuthFailed,
    ErrorRetry,
}

/// Pluggable PAM backend wired to `hyprlithic-services::pam_auth` at integration time.
pub trait PamAuthenticator {
    fn authenticate(&mut self, username: &str, password: &str) -> PamAuthOutcome;
}

/// Event emitted to the shell after lock state transitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockEvent {
    None,
    Unlocked {
        action: TargetUnlockAction,
        inhibit_idle: bool,
        unlock_keyring: bool,
    },
    ImmediatePower(TargetUnlockAction),
    SleepRequested,
    AuthFailed,
}

/// Media card preview shown inside the left lock toolbar island.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LockMediaPreview {
    pub visible: bool,
    pub art_path: String,
    pub artist: String,
    pub title: String,
    /// `0.0..=1.0`
    pub progress: f32,
}

impl LockMediaPreview {
    pub fn truncated_artist(&self) -> String {
        truncate_chars(&self.artist, MEDIA_ARTIST_MAX_CHARS)
    }

    pub fn truncated_title(&self) -> String {
        truncate_chars(&self.title, MEDIA_TITLE_MAX_CHARS)
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// Metadata for each masked password glyph slot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PasswordGlyph {
    pub index: usize,
    pub shape: &'static str,
    pub slot_px: i32,
    /// `0.0` = fresh `colPrimary`, `1.0` = settled `colOnLayer1` after 1000ms.
    pub color_fade: f32,
}

/// Lock screen security/display configuration subset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockConfig {
    pub show_toolbars: bool,
    pub material_shape_chars: bool,
    pub require_password_to_power: bool,
    pub unlock_keyring: bool,
    pub use_hyprlock: bool,
    pub center_clock: bool,
    pub show_locked_text: bool,
    pub show_widgets: bool,
}

impl Default for LockConfig {
    fn default() -> Self {
        Self {
            show_toolbars: true,
            material_shape_chars: true,
            require_password_to_power: false,
            unlock_keyring: true,
            use_hyprlock: false,
            center_clock: true,
            show_locked_text: true,
            show_widgets: false,
        }
    }
}

/// Shared lock screen state across all monitors.
#[derive(Debug)]
pub struct LockState {
    pub locked: bool,
    pub username: String,
    pub avatar_path: String,
    pub date_text: String,
    pub xkb_layout: String,
    pub battery_pct: Option<f32>,
    pub battery_charging: bool,
    pub media: LockMediaPreview,
    pub fingerprint: FingerprintStatus,
    pub target_action: TargetUnlockAction,
    pub also_inhibit_idle: bool,
    pub unlock_failed: bool,
    pub show_failure: bool,
    pub ctrl_held: bool,
    pub should_refocus: bool,
    pub cfg: LockConfig,
    /// Saved Hyprland active workspace per monitor before pushing to empty workspace.
    saved_workspaces: BTreeMap<String, i32>,
    password: String,
    char_entered_at: Vec<Instant>,
    auto_clear_at: Option<Instant>,
    shake_started_at: Option<Instant>,
}

impl Drop for LockState {
    fn drop(&mut self) {
        zeroize_string(&mut self.password);
    }
}

impl LockState {
    pub fn new(username: impl Into<String>, cfg: LockConfig) -> Self {
        Self {
            locked: false,
            username: username.into(),
            avatar_path: String::new(),
            date_text: String::new(),
            xkb_layout: "EN".to_string(),
            battery_pct: None,
            battery_charging: false,
            media: LockMediaPreview::default(),
            fingerprint: FingerprintStatus::Unavailable,
            target_action: TargetUnlockAction::UnlockOnly,
            also_inhibit_idle: false,
            unlock_failed: false,
            show_failure: false,
            ctrl_held: false,
            should_refocus: false,
            cfg,
            saved_workspaces: BTreeMap::new(),
            password: String::new(),
            char_entered_at: Vec::new(),
            auto_clear_at: None,
            shake_started_at: None,
        }
    }

    pub fn lock(&mut self, fingerprint_available: bool) {
        zeroize_string(&mut self.password);
        self.char_entered_at.clear();
        self.locked = true;
        self.target_action = TargetUnlockAction::UnlockOnly;
        self.also_inhibit_idle = false;
        self.unlock_failed = false;
        self.show_failure = false;
        self.should_refocus = true;
        self.auto_clear_at = None;
        self.shake_started_at = None;
        self.fingerprint = if fingerprint_available {
            FingerprintStatus::Scanning
        } else {
            FingerprintStatus::Unavailable
        };
    }

    pub fn save_monitor_workspace(&mut self, monitor: impl Into<String>, workspace_id: i32) {
        self.saved_workspaces.insert(monitor.into(), workspace_id);
    }

    pub fn take_saved_workspaces(&mut self) -> BTreeMap<String, i32> {
        std::mem::take(&mut self.saved_workspaces)
    }

    pub fn push_char(&mut self, ch: char, now: Instant) {
        if !self.locked || ch.is_control() {
            return;
        }
        self.password.push(ch);
        self.char_entered_at.push(now);
        self.show_failure = false;
        self.auto_clear_at = Some(now + Duration::from_millis(PASSWORD_AUTO_CLEAR_MS));
    }

    pub fn backspace(&mut self, now: Instant) {
        if !self.locked {
            return;
        }
        if self.password.pop().is_some() {
            self.char_entered_at.pop();
        }
        self.auto_clear_at = (!self.password.is_empty())
            .then(|| now + Duration::from_millis(PASSWORD_AUTO_CLEAR_MS));
    }

    pub fn clear_password(&mut self) {
        zeroize_string(&mut self.password);
        self.char_entered_at.clear();
        self.target_action = TargetUnlockAction::UnlockOnly;
        self.also_inhibit_idle = false;
        self.auto_clear_at = None;
    }

    pub fn password_len(&self) -> usize {
        self.password.chars().count()
    }

    pub fn password_glyphs(&self, now: Instant) -> Vec<PasswordGlyph> {
        let len = self.password_len();
        (0..len)
            .map(|idx| {
                let fade = self
                    .char_entered_at
                    .get(idx)
                    .map(|t| {
                        let ms = now.saturating_duration_since(*t).as_secs_f32() * 1000.0;
                        (ms / PASSWORD_CHAR_FADE_MS as f32).clamp(0.0, 1.0)
                    })
                    .unwrap_or(1.0);
                let shape = if self.cfg.material_shape_chars {
                    PASSWORD_SHAPES[idx % PASSWORD_SHAPES.len()]
                } else {
                    "Circle"
                };
                PasswordGlyph {
                    index: idx,
                    shape,
                    slot_px: PASSWORD_CHAR_SLOT_PX,
                    color_fade: fade,
                }
            })
            .collect()
    }

    /// Computes horizontal shake offset (px) during password-failure animation.
    pub fn shake_offset_px(&self, now: Instant) -> f32 {
        let Some(start) = self.shake_started_at else {
            return 0.0;
        };
        let elapsed_ms = now.saturating_duration_since(start).as_secs_f32() * 1000.0;
        let dur = SHAKE_DURATION_MS as f32;
        if elapsed_ms >= dur {
            return 0.0;
        }
        let t = elapsed_ms / dur;
        let decay = 1.0 - t;
        (t * std::f32::consts::TAU * 3.0).sin() * SHAKE_AMPLITUDE_PX * decay
    }

    /// Confirm button icon matching `LockSurface.qml`.
    pub const fn confirm_icon(&self) -> &'static str {
        match self.target_action {
            TargetUnlockAction::Poweroff => "power_settings_new",
            TargetUnlockAction::Reboot => "restart_alt",
            TargetUnlockAction::UnlockOnly => {
                if self.ctrl_held {
                    "coffee"
                } else {
                    "arrow_right_alt"
                }
            }
        }
    }

    /// Handles right-island power/reboot buttons (guarded if `require_password_to_power`).
    pub fn request_power_action(&mut self, action: TargetUnlockAction, now: Instant) -> LockEvent {
        if action == TargetUnlockAction::UnlockOnly {
            return LockEvent::None;
        }
        if !self.cfg.require_password_to_power {
            return LockEvent::ImmediatePower(action);
        }
        self.target_action = action;
        self.should_refocus = true;
        self.auto_clear_at = Some(now + Duration::from_millis(PASSWORD_AUTO_CLEAR_MS));
        LockEvent::None
    }

    pub fn submit_password<P: PamAuthenticator>(
        &mut self,
        pam: &mut P,
        ctrl_enter: bool,
        now: Instant,
    ) -> LockEvent {
        if !self.locked {
            return LockEvent::None;
        }
        self.also_inhibit_idle = ctrl_enter;
        let outcome = pam.authenticate(&self.username, &self.password);
        match outcome {
            PamAuthOutcome::Success => {
                let action = self.target_action;
                let inhibit = self.also_inhibit_idle;
                self.finish_unlock();
                LockEvent::Unlocked {
                    action,
                    inhibit_idle: inhibit,
                    unlock_keyring: self.cfg.unlock_keyring && action == TargetUnlockAction::UnlockOnly,
                }
            }
            PamAuthOutcome::AuthFailed | PamAuthOutcome::ErrorRetry => {
                self.clear_password();
                self.unlock_failed = true;
                self.show_failure = true;
                self.shake_started_at = Some(now);
                self.should_refocus = true;
                if self.fingerprint != FingerprintStatus::Unavailable {
                    self.fingerprint = FingerprintStatus::Scanning;
                }
                LockEvent::AuthFailed
            }
        }
    }

    /// Handles fingerprint PAM callback result.
    pub fn on_fingerprint_result(&mut self, outcome: PamAuthOutcome) -> LockEvent {
        if !self.locked || self.fingerprint == FingerprintStatus::Unavailable {
            return LockEvent::None;
        }
        match outcome {
            PamAuthOutcome::Success => {
                self.fingerprint = FingerprintStatus::Matched;
                let action = self.target_action;
                self.finish_unlock();
                LockEvent::Unlocked {
                    action,
                    inhibit_idle: false,
                    unlock_keyring: false,
                }
            }
            PamAuthOutcome::AuthFailed => {
                self.fingerprint = FingerprintStatus::FailedRetry;
                self.show_failure = true;
                LockEvent::AuthFailed
            }
            PamAuthOutcome::ErrorRetry => {
                self.fingerprint = FingerprintStatus::Scanning;
                LockEvent::None
            }
        }
    }

    fn finish_unlock(&mut self) {
        zeroize_string(&mut self.password);
        self.char_entered_at.clear();
        self.locked = false;
        self.unlock_failed = false;
        self.show_failure = false;
        self.auto_clear_at = None;
        self.shake_started_at = None;
        self.target_action = TargetUnlockAction::UnlockOnly;
        self.also_inhibit_idle = false;
    }

    pub fn battery_is_low_unplugged(&self) -> bool {
        self.battery_pct
            .is_some_and(|p| p <= 0.20 && !self.battery_charging)
    }

    /// Advances password auto-clear timer and clears finished shake animation.
    pub fn tick(&mut self, now: Instant) -> bool {
        let mut changed = false;
        if let Some(deadline) = self.auto_clear_at
            && now >= deadline
        {
            self.clear_password();
            changed = true;
        }
        if let Some(start) = self.shake_started_at
            && now.saturating_duration_since(start).as_millis() as u64 >= SHAKE_DURATION_MS
        {
            self.shake_started_at = None;
            changed = true;
        }
        changed
    }

    pub fn take_refocus(&mut self) -> bool {
        std::mem::replace(&mut self.should_refocus, false)
    }

    /// Computes bottom-center floating glass island visibility & vertical anchor.
    pub fn island_layout(&self, screen_w: f32, screen_h: f32) -> LockIslandLayout {
        let bottom_y = screen_h - ISLAND_BOTTOM_MARGIN_PX as f32;
        LockIslandLayout {
            show_left: self.cfg.show_toolbars,
            show_main: true,
            show_right: self.cfg.show_toolbars,
            center_x: screen_w * 0.5,
            bottom_y,
            island_height: 52.0,
            island_gap: 10.0,
        }
    }
}

/// Geometry descriptor for the 3 bottom-center Lock screen glass islands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LockIslandLayout {
    pub show_left: bool,
    pub show_main: bool,
    pub show_right: bool,
    pub center_x: f32,
    pub bottom_y: f32,
    pub island_height: f32,
    pub island_gap: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockPam(bool);
    impl PamAuthenticator for MockPam {
        fn authenticate(&mut self, _user: &str, password: &str) -> PamAuthOutcome {
            if self.0 && password == "correct" {
                PamAuthOutcome::Success
            } else {
                PamAuthOutcome::AuthFailed
            }
        }
    }

    #[test]
    fn password_masking_auto_clear_and_shake() {
        let t0 = Instant::now();
        let mut st = LockState::new("fsociety", LockConfig::default());
        st.lock(true);
        assert_eq!(st.fingerprint, FingerprintStatus::Scanning);
        for c in "wrong".chars() {
            st.push_char(c, t0);
        }
        let glyphs = st.password_glyphs(t0 + Duration::from_millis(500));
        assert_eq!(glyphs.len(), 5);
        assert_eq!(glyphs[0].shape, "Clover4Leaf");
        assert_eq!(glyphs[4].shape, "Diamond");
        assert!((glyphs[0].color_fade - 0.5).abs() < 0.01);

        let mut pam = MockPam(true);
        assert_eq!(st.submit_password(&mut pam, false, t0), LockEvent::AuthFailed);
        assert_eq!(st.password_len(), 0);
        assert!(st.show_failure);
        assert!(st.shake_offset_px(t0 + Duration::from_millis(35)).abs() > 0.1);
        assert_eq!(st.shake_offset_px(t0 + Duration::from_millis(500)), 0.0);

        st.push_char('a', t0);
        assert!(st.tick(t0 + Duration::from_millis(PASSWORD_AUTO_CLEAR_MS + 1)));
        assert_eq!(st.password_len(), 0);
    }

    #[test]
    fn guarded_power_and_ctrl_enter_unlock() {
        let now = Instant::now();
        let mut cfg = LockConfig::default();
        cfg.require_password_to_power = true;
        let mut st = LockState::new("fsociety", cfg);
        st.lock(false);
        assert_eq!(st.request_power_action(TargetUnlockAction::Poweroff, now), LockEvent::None);
        assert_eq!(st.confirm_icon(), "power_settings_new");
        for c in "correct".chars() {
            st.push_char(c, now);
        }
        let mut pam = MockPam(true);
        assert_eq!(
            st.submit_password(&mut pam, true, now),
            LockEvent::Unlocked {
                action: TargetUnlockAction::Poweroff,
                inhibit_idle: true,
                unlock_keyring: false,
            }
        );
        assert!(!st.locked);
    }

    #[test]
    fn media_truncation_and_fingerprint_unlock() {
        let preview = LockMediaPreview {
            visible: true,
            art_path: "/tmp/cover.png".to_string(),
            artist: "An Extremely Long Artist Name Exceeding Limit".to_string(),
            title: "A Very Very Long Song Title Over Thirty Characters".to_string(),
            progress: 0.42,
        };
        assert!(preview.truncated_artist().ends_with('…'));
        assert!(preview.truncated_title().ends_with('…'));

        let mut st = LockState::new("fsociety", LockConfig::default());
        st.lock(true);
        assert_eq!(
            st.on_fingerprint_result(PamAuthOutcome::Success),
            LockEvent::Unlocked {
                action: TargetUnlockAction::UnlockOnly,
                inhibit_idle: false,
                unlock_keyring: false,
            }
        );
        assert!(!st.locked);
    }
}
