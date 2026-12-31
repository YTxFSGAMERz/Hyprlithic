//! Adapter wiring `LockState` directly to `hyprlithic_services::pam_auth`,
//! `hyprlithic_services::idle`, `hyprlithic_services::battery`, `hyprlithic_config::LockConfig`,
//! and `hyprlithic_hypr::HyprlandBackend`.

use super::{FingerprintStatus, LockConfig, LockEvent, LockState, PamAuthOutcome, PamAuthenticator};
use hyprlithic_services::battery::BatteryState;
use hyprlithic_services::pam_auth::{
    FprintdStatus, PamAuthResult, PamAuthenticator as ServicePam, default_pam_service,
    probe_fprintd,
};
use hyprlithic_services::util::ZeroizingString;
use std::time::Instant;

/// Live PAM backend backed by `dlopen("/lib/x86_64-linux-gnu/libpam.so.0")`.
/// Immediately zeroizes caller and conversation password buffers after `pam_authenticate`.
pub struct ServicePamAuthenticator {
    pub service: String,
}

impl Default for ServicePamAuthenticator {
    fn default() -> Self {
        Self {
            service: default_pam_service().to_string(),
        }
    }
}

impl ServicePamAuthenticator {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    pub fn is_available() -> bool {
        ServicePam::is_library_available()
    }
}

impl PamAuthenticator for ServicePamAuthenticator {
    fn authenticate(&mut self, username: &str, password: &str) -> PamAuthOutcome {
        let secret = ZeroizingString::from(password.to_string());
        match ServicePam::authenticate(&self.service, username, secret) {
            PamAuthResult::Success => PamAuthOutcome::Success,
            PamAuthResult::AuthFailed(_) | PamAuthResult::AccountError(_) => {
                PamAuthOutcome::AuthFailed
            }
            PamAuthResult::Unavailable(_) => PamAuthOutcome::ErrorRetry,
        }
    }
}

/// Converts `hyprlithic_config::LockConfig` into lock screen UI config.
pub fn lock_config_from_app(cfg: &hyprlithic_config::LockConfig) -> LockConfig {
    LockConfig {
        show_toolbars: cfg.show_toolbars,
        material_shape_chars: cfg.material_shape_chars,
        require_password_to_power: cfg.security.require_password_to_power,
        unlock_keyring: cfg.security.unlock_keyring,
        use_hyprlock: cfg.use_hyprlock,
        center_clock: cfg.center_clock,
        show_locked_text: cfg.show_locked_text,
        show_widgets: cfg.show_widgets,
    }
}

/// Maps `fprintd` enrollment status from `hyprlithic_services::pam_auth` into UI status.
pub fn map_fprintd_status(st: &FprintdStatus) -> FingerprintStatus {
    if st.available && st.enrolled {
        FingerprintStatus::Scanning
    } else {
        FingerprintStatus::Unavailable
    }
}

/// Locks `state` using live `fprintd` enrollment probing for `state.username`.
pub fn lock_with_fprintd_probe(state: &mut LockState) -> FprintdStatus {
    let st = probe_fprintd(&state.username);
    state.lock(st.available && st.enrolled);
    st
}

/// Syncs battery pill state on the lock screen right island from `hyprlithic_services::battery`.
pub fn sync_lock_battery(state: &mut LockState, battery: &BatteryState) {
    if battery.available {
        state.battery_pct = Some(battery.percentage as f32);
        state.battery_charging = battery.is_charging || battery.is_plugged_in;
    } else {
        state.battery_pct = None;
        state.battery_charging = false;
    }
}

/// Submits buffered password through `ServicePamAuthenticator`.
pub fn submit_with_service_pam(
    state: &mut LockState,
    service: &str,
    ctrl_enter: bool,
    now: Instant,
) -> LockEvent {
    let mut pam = ServicePamAuthenticator::new(service);
    state.submit_password(&mut pam, ctrl_enter, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_pam_loads_and_maps_fprintd_and_battery() {
        assert!(ServicePamAuthenticator::is_available());
        let st = FprintdStatus {
            available: true,
            enrolled: true,
            fingers: vec!["right-index-finger".into()],
            summary: "1 enrolled".into(),
        };
        assert_eq!(map_fprintd_status(&st), FingerprintStatus::Scanning);

        let mut lock = LockState::new("fsociety", LockConfig::default());
        let bat = BatteryState {
            available: true,
            percentage: 0.15,
            is_charging: false,
            is_plugged_in: false,
            ..BatteryState::default()
        };
        sync_lock_battery(&mut lock, &bat);
        assert!(lock.battery_is_low_unplugged());
    }
}
