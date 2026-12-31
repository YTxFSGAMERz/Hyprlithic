use crate::util::{command_exists, now_unix_ms, run_cmd_timeout};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(25);

/// Detected package-update backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateBackend {
    ArchCheckupdates,
    Apt,
    None,
}

/// Snapshot of available package updates matching `spec-sys.md` (`Updates`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdatesState {
    pub available: bool,
    pub checking: bool,
    pub backend: UpdateBackend,
    pub repo_count: u32,
    pub aur_count: u32,
    pub count: u32,
    pub update_advised: bool,
    pub update_strongly_advised: bool,
    pub last_checked_unix_ms: i64,
    pub last_error: Option<String>,
}

impl Default for UpdatesState {
    fn default() -> Self {
        let backend = detect_backend();
        Self {
            available: backend != UpdateBackend::None,
            checking: false,
            backend,
            repo_count: 0,
            aur_count: 0,
            count: 0,
            update_advised: false,
            update_strongly_advised: false,
            last_checked_unix_ms: 0,
            last_error: None,
        }
    }
}

/// Detects the preferred update-counter tool on this host.
pub fn detect_backend() -> UpdateBackend {
    if command_exists("checkupdates") {
        UpdateBackend::ArchCheckupdates
    } else if command_exists("apt") {
        UpdateBackend::Apt
    } else {
        UpdateBackend::None
    }
}

/// Counts non-empty package lines produced by `checkupdates`, `yay -Qua`, or `paru -Qua`.
pub fn parse_checkupdates_output(stdout: &str) -> u32 {
    stdout.lines().filter(|l| !l.trim().is_empty()).count() as u32
}

/// Counts upgradable packages produced by `apt list --upgradable`.
pub fn parse_apt_upgradable_output(stdout: &str) -> u32 {
    stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("Listing") && l.contains("[upgradable"))
        .count() as u32
}

/// Executes a bounded-timeout package update count check synchronously.
pub fn check_updates_now(timeout: Duration) -> UpdatesState {
    let backend = detect_backend();
    let mut state = UpdatesState {
        available: backend != UpdateBackend::None,
        checking: false,
        backend,
        last_checked_unix_ms: now_unix_ms(),
        ..UpdatesState::default()
    };

    match backend {
        UpdateBackend::ArchCheckupdates => {
            match run_cmd_timeout("checkupdates", &[], None, timeout) {
                Ok(out) if out.timed_out => {
                    state.last_error = Some("checkupdates timed out".to_string());
                }
                Ok(out) if out.success || out.status == Some(2) => {
                    // checkupdates exits 2 when there are no updates.
                    state.repo_count = if out.status == Some(2) {
                        0
                    } else {
                        parse_checkupdates_output(&out.stdout)
                    };
                }
                Ok(out) => {
                    state.last_error = Some(out.stderr.trim().to_string());
                }
                Err(e) => state.last_error = Some(e),
            }

            let aur_helper = if command_exists("yay") {
                Some("yay")
            } else if command_exists("paru") {
                Some("paru")
            } else {
                None
            };
            if let Some(helper) = aur_helper
                && let Ok(out) = run_cmd_timeout(helper, &["-Qua"], None, timeout)
                && !out.timed_out
                && out.success
            {
                state.aur_count = parse_checkupdates_output(&out.stdout);
            }
        }
        UpdateBackend::Apt => {
            match run_cmd_timeout("apt", &["list", "--upgradable"], None, timeout) {
                Ok(out) if out.timed_out => {
                    state.last_error = Some("apt list --upgradable timed out".to_string());
                }
                Ok(out) if out.success => {
                    state.repo_count = parse_apt_upgradable_output(&out.stdout);
                }
                Ok(out) => {
                    state.last_error = Some(out.stderr.trim().to_string());
                }
                Err(e) => state.last_error = Some(e),
            }
        }
        UpdateBackend::None => {
            state.last_error = Some("no supported package update checker found".to_string());
        }
    }

    state.count = state.repo_count.saturating_add(state.aur_count);
    state.update_advised = state.count > 75;
    state.update_strongly_advised = state.count > 200;
    state
}

/// Non-blocking updates watcher holding shared state updated on a bounded background thread.
#[derive(Clone)]
pub struct UpdatesService {
    state: Arc<Mutex<UpdatesState>>,
}

impl Default for UpdatesService {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdatesService {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(UpdatesState::default())),
        }
    }

    pub fn snapshot(&self) -> UpdatesState {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Triggers an asynchronous bounded update check if one is not already running.
    pub fn refresh_async(&self) {
        if let Ok(mut guard) = self.state.lock() {
            if guard.checking {
                return;
            }
            guard.checking = true;
        }
        let shared = Arc::clone(&self.state);
        thread::Builder::new()
            .name("hl-updates-check".into())
            .spawn(move || {
                let fresh = check_updates_now(DEFAULT_TIMEOUT);
                if let Ok(mut guard) = shared.lock() {
                    *guard = fresh;
                }
            })
            .ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_apt_and_checkupdates_outputs() {
        let apt_sample = "\
Listing... Done
curl/noble-updates 8.5.0-2ubuntu10.6 amd64 [upgradable from: 8.5.0-2ubuntu10.5]
libssl3t64/noble-updates 3.0.13-0ubuntu3.5 amd64 [upgradable from: 3.0.13-0ubuntu3.4]
";
        assert_eq!(parse_apt_upgradable_output(apt_sample), 2);

        let arch_sample = "linux 6.13.1-1 -> 6.13.2-1\nmesa 24.3.3-1 -> 24.3.4-1\n\n";
        assert_eq!(parse_checkupdates_output(arch_sample), 2);
        assert_eq!(parse_checkupdates_output(""), 0);
    }
}
