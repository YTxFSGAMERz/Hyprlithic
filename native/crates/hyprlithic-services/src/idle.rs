use crate::util::command_exists;
use serde::{Deserialize, Serialize};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Threshold durations for idle progression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdleThresholds {
    pub dim_after_secs: u64,
    pub lock_after_secs: u64,
    pub suspend_after_secs: u64,
}

impl Default for IdleThresholds {
    fn default() -> Self {
        Self {
            dim_after_secs: 180,
            lock_after_secs: 300,
            suspend_after_secs: 900,
        }
    }
}

/// Current idle pipeline stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IdleStage {
    Active,
    Dim,
    Lock,
    Suspend,
}

/// RAII wrapper around `systemd-inhibit --what=idle ... sleep infinity`.
pub struct IdleInhibitorGuard {
    child: Child,
}

impl IdleInhibitorGuard {
    pub fn spawn(who: &str, why: &str) -> Result<Self, String> {
        if !command_exists("systemd-inhibit") {
            return Err("systemd-inhibit not found in PATH".to_string());
        }
        let child = Command::new("systemd-inhibit")
            .args([
                "--what=idle",
                &format!("--who={who}"),
                &format!("--why={why}"),
                "--mode=block",
                "sleep",
                "infinity",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to spawn systemd-inhibit: {e}"))?;
        Ok(Self { child })
    }

    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for IdleInhibitorGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Idle inhibition toggle + timer state machine matching `spec-sys.md` (`Idle.qml`).
pub struct IdleService {
    pub thresholds: IdleThresholds,
    inhibit: bool,
    ext_idle_triggered: bool,
    last_activity: Instant,
    guard: Option<IdleInhibitorGuard>,
}

impl Default for IdleService {
    fn default() -> Self {
        Self::new(IdleThresholds::default())
    }
}

impl IdleService {
    pub fn new(thresholds: IdleThresholds) -> Self {
        Self {
            thresholds,
            inhibit: false,
            ext_idle_triggered: false,
            last_activity: Instant::now(),
            guard: None,
        }
    }

    pub fn is_inhibited(&self) -> bool {
        self.inhibit
    }

    pub fn has_systemd_guard(&self) -> bool {
        self.guard.is_some()
    }

    /// Initializes inhibitor state from persisted shell settings.
    pub fn load(&mut self, persisted_inhibit: bool) -> Result<(), String> {
        self.set_inhibit(persisted_inhibit)
    }

    /// Toggles idle inhibition (or sets it explicitly when `active` is `Some`).
    pub fn toggle_inhibit(&mut self, active: Option<bool>) -> Result<bool, String> {
        let next = active.unwrap_or(!self.inhibit);
        self.set_inhibit(next)?;
        Ok(self.inhibit)
    }

    pub fn set_inhibit(&mut self, enabled: bool) -> Result<(), String> {
        self.inhibit = enabled;
        if enabled {
            self.ext_idle_triggered = false;
            if self.guard.is_none() {
                // Keep logical inhibit flag enabled even if systemd-inhibit isn't installed in tests.
                match IdleInhibitorGuard::spawn("Hyprlithic", "Keep system awake") {
                    Ok(g) => self.guard = Some(g),
                    Err(e) => return Err(e),
                }
            }
        } else {
            self.guard = None;
            self.last_activity = Instant::now();
        }
        Ok(())
    }

    /// Called on user input or `ext-idle-notify-v1` `resumed`.
    pub fn notify_activity(&mut self, now: Instant) {
        self.ext_idle_triggered = false;
        self.last_activity = now;
    }

    /// Called when Wayland `ext-idle-notify-v1` fires `idled`.
    pub fn notify_ext_idle(&mut self) {
        if !self.inhibit {
            self.ext_idle_triggered = true;
        }
    }

    /// Evaluates current `IdleStage` at `now`.
    pub fn evaluate_stage(&self, now: Instant) -> IdleStage {
        if self.inhibit {
            return IdleStage::Active;
        }
        let elapsed_secs = now.saturating_duration_since(self.last_activity).as_secs();
        if elapsed_secs >= self.thresholds.suspend_after_secs && self.thresholds.suspend_after_secs > 0 {
            IdleStage::Suspend
        } else if (elapsed_secs >= self.thresholds.lock_after_secs && self.thresholds.lock_after_secs > 0)
            || self.ext_idle_triggered
        {
            IdleStage::Lock
        } else if elapsed_secs >= self.thresholds.dim_after_secs && self.thresholds.dim_after_secs > 0 {
            IdleStage::Dim
        } else {
            IdleStage::Active
        }
    }

    /// Returns the exact sleep duration until the next idle threshold transition (`None` if inhibited or terminal).
    pub fn next_deadline(&self, now: Instant) -> Option<Duration> {
        if self.inhibit {
            return None;
        }
        let elapsed = now.saturating_duration_since(self.last_activity);
        let candidates = [
            self.thresholds.dim_after_secs,
            self.thresholds.lock_after_secs,
            self.thresholds.suspend_after_secs,
        ];
        candidates
            .into_iter()
            .filter(|&s| s > 0)
            .map(Duration::from_secs)
            .find(|&target| target > elapsed)
            .map(|target| target - elapsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_stage_progression_and_inhibit_override() {
        let mut svc = IdleService::new(IdleThresholds {
            dim_after_secs: 60,
            lock_after_secs: 120,
            suspend_after_secs: 300,
        });
        let t0 = Instant::now();
        svc.notify_activity(t0);
        assert_eq!(svc.evaluate_stage(t0 + Duration::from_secs(10)), IdleStage::Active);
        assert_eq!(svc.next_deadline(t0 + Duration::from_secs(10)), Some(Duration::from_secs(50)));
        assert_eq!(svc.evaluate_stage(t0 + Duration::from_secs(60)), IdleStage::Dim);
        assert_eq!(svc.evaluate_stage(t0 + Duration::from_secs(125)), IdleStage::Lock);
        assert_eq!(svc.evaluate_stage(t0 + Duration::from_secs(300)), IdleStage::Suspend);

        svc.notify_ext_idle();
        assert_eq!(svc.evaluate_stage(t0 + Duration::from_secs(5)), IdleStage::Lock);
        svc.inhibit = true;
        assert_eq!(svc.evaluate_stage(t0 + Duration::from_secs(500)), IdleStage::Active);
        assert_eq!(svc.next_deadline(t0 + Duration::from_secs(10)), None);
    }
}
