use crate::util::{command_exists, run_cmd_timeout};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const CMD_TIMEOUT: Duration = Duration::from_secs(3);
const GNOME_COLOR_SCHEMA: &str = "org.gnome.settings-daemon.plugins.color";
const DCONF_COLOR_PATH: &str = "/org/gnome/settings-daemon/plugins/color/";
pub const DCONF_DEBOUNCE_MS: u64 = 150;
pub const GAMMA_LOWER_LIMIT: u32 = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HyprsunsetBackend {
    Hyprland,
    Wlsunset,
    None,
}

/// Night-light and software gamma state matching `spec-sys.md` (`Hyprsunset`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HyprsunsetState {
    pub backend: HyprsunsetBackend,
    pub temperature_active: bool,
    pub automatic: bool,
    pub color_temperature: u32,
    pub gamma: u32,
    pub gamma_lower_limit: u32,
    pub from_hour: f64,
    pub to_hour: f64,
}

impl Default for HyprsunsetState {
    fn default() -> Self {
        Self {
            backend: detect_backend(),
            temperature_active: false,
            automatic: false,
            color_temperature: 2700,
            gamma: 100,
            gamma_lower_limit: GAMMA_LOWER_LIMIT,
            from_hour: 20.0,
            to_hour: 6.0,
        }
    }
}

/// GNOME night-light configuration synced over `gsettings` / `dconf watch`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GnomeNightLightState {
    pub enabled: bool,
    pub temperature: u32,
    pub automatic: bool,
    pub schedule_from: f64,
    pub schedule_to: f64,
}

pub fn detect_backend() -> HyprsunsetBackend {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() && command_exists("hyprctl") {
        HyprsunsetBackend::Hyprland
    } else if command_exists("wlsunset") {
        HyprsunsetBackend::Wlsunset
    } else {
        HyprsunsetBackend::None
    }
}

/// Evaluates whether night-light should be active for `current_hour` in `[0, 24)`.
pub fn is_night_light_scheduled(from_hour: f64, to_hour: f64, current_hour: f64) -> bool {
    let h = current_hour.rem_euclid(24.0);
    let from = from_hour.rem_euclid(24.0);
    let to = to_hour.rem_euclid(24.0);
    if (from - to).abs() < 1e-6 {
        return false;
    }
    if from < to {
        h >= from && h < to
    } else {
        h >= from || h < to
    }
}

/// Parses `hyprctl hyprsunset temperature` output.
pub fn parse_hyprsunset_u32(stdout: &str) -> Option<u32> {
    stdout
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| !s.is_empty())
        .and_then(|s| s.parse::<u32>().ok())
}

/// Parses `gsettings` `uint32 2700` output.
pub fn parse_gsettings_u32(stdout: &str) -> Option<u32> {
    stdout
        .trim()
        .strip_prefix("uint32 ")
        .unwrap_or(stdout.trim())
        .trim()
        .parse::<u32>()
        .ok()
}

/// Parses `gsettings` boolean output.
pub fn parse_gsettings_bool(stdout: &str) -> Option<bool> {
    match stdout.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Parses `gsettings` float output (`20.0`).
pub fn parse_gsettings_f64(stdout: &str) -> Option<f64> {
    stdout.trim().parse::<f64>().ok()
}

/// Controller for `hyprctl hyprsunset`, `wlsunset`, and GNOME `dconf watch` sync.
pub struct HyprsunsetService {
    pub state: HyprsunsetState,
    wlsunset_child: Option<Child>,
    dconf_stop: Arc<AtomicBool>,
    dconf_child: Option<Arc<Mutex<Child>>>,
    dconf_thread: Option<JoinHandle<()>>,
}

impl Default for HyprsunsetService {
    fn default() -> Self {
        Self::new()
    }
}

impl HyprsunsetService {
    pub fn new() -> Self {
        Self {
            state: HyprsunsetState::default(),
            wlsunset_child: None,
            dconf_stop: Arc::new(AtomicBool::new(false)),
            dconf_child: None,
            dconf_thread: None,
        }
    }

    pub fn fetch_state(&mut self) -> HyprsunsetState {
        if self.state.backend == HyprsunsetBackend::Hyprland {
            if let Ok(out) = run_cmd_timeout("hyprctl", &["hyprsunset", "temperature"], None, CMD_TIMEOUT)
                && out.success
                && let Some(t) = parse_hyprsunset_u32(&out.stdout)
            {
                self.state.temperature_active = t < 6400;
                if t > 0 && t < 6400 {
                    self.state.color_temperature = t;
                }
            }
            if let Ok(out) = run_cmd_timeout("hyprctl", &["hyprsunset", "gamma"], None, CMD_TIMEOUT)
                && out.success
                && let Some(g) = parse_hyprsunset_u32(&out.stdout)
            {
                self.state.gamma = g.clamp(self.state.gamma_lower_limit, 100);
            }
        }
        self.state.clone()
    }

    pub fn set_temperature(&mut self, kelvin: u32) -> Result<(), String> {
        let k = kelvin.clamp(1000, 10_000);
        self.state.color_temperature = k;
        if self.state.temperature_active {
            self.apply_temperature_active(true)?;
        }
        Ok(())
    }

    pub fn enable_temperature(&mut self) -> Result<(), String> {
        self.apply_temperature_active(true)
    }

    pub fn disable_temperature(&mut self) -> Result<(), String> {
        self.apply_temperature_active(false)
    }

    pub fn toggle_temperature(&mut self, active: Option<bool>) -> Result<bool, String> {
        let next = active.unwrap_or(!self.state.temperature_active);
        self.apply_temperature_active(next)?;
        Ok(self.state.temperature_active)
    }

    fn apply_temperature_active(&mut self, enable: bool) -> Result<(), String> {
        match self.state.backend {
            HyprsunsetBackend::Hyprland => {
                let res = if enable {
                    let k = self.state.color_temperature.to_string();
                    run_cmd_timeout("hyprctl", &["hyprsunset", "temperature", &k], None, CMD_TIMEOUT)?
                } else {
                    run_cmd_timeout("hyprctl", &["hyprsunset", "identity"], None, CMD_TIMEOUT)?
                };
                if !res.success {
                    return Err(format!("hyprctl hyprsunset failed: {}", res.stderr.trim()));
                }
            }
            HyprsunsetBackend::Wlsunset => {
                self.stop_wlsunset();
                if enable {
                    let t_low = self.state.color_temperature.clamp(1000, 6500);
                    let t_high = (t_low + 50).min(6500);
                    let child = Command::new("wlsunset")
                        .args([
                            "-T",
                            &t_high.to_string(),
                            "-t",
                            &t_low.to_string(),
                            "-S",
                            "23:59",
                            "-s",
                            "00:00",
                            "-d",
                            "1",
                        ])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .map_err(|e| format!("failed to spawn wlsunset: {e}"))?;
                    self.wlsunset_child = Some(child);
                }
            }
            HyprsunsetBackend::None => {
                return Err("no hyprsunset or wlsunset backend available".to_string());
            }
        }
        self.state.temperature_active = enable;
        Ok(())
    }

    /// Sets software gamma clamped to `[gamma_lower_limit, 100]` (Hyprland only).
    pub fn set_gamma(&mut self, gamma_pct: u32) -> Result<u32, String> {
        let clamped = gamma_pct.clamp(self.state.gamma_lower_limit, 100);
        if self.state.backend != HyprsunsetBackend::Hyprland {
            return Err("gamma adjustment is only supported on Hyprland".to_string());
        }
        let g = clamped.to_string();
        let out = run_cmd_timeout("hyprctl", &["hyprsunset", "gamma", &g], None, CMD_TIMEOUT)?;
        if !out.success {
            return Err(format!("hyprctl hyprsunset gamma failed: {}", out.stderr.trim()));
        }
        self.state.gamma = clamped;
        Ok(clamped)
    }

    /// Reads GNOME night-light settings via `gsettings`.
    pub fn read_gnome_night_light() -> Result<GnomeNightLightState, String> {
        if !command_exists("gsettings") {
            return Err("gsettings not installed".to_string());
        }
        let enabled = run_cmd_timeout("gsettings", &["get", GNOME_COLOR_SCHEMA, "night-light-enabled"], None, CMD_TIMEOUT)
            .ok()
            .and_then(|o| parse_gsettings_bool(&o.stdout))
            .unwrap_or(false);
        let temperature = run_cmd_timeout("gsettings", &["get", GNOME_COLOR_SCHEMA, "night-light-temperature"], None, CMD_TIMEOUT)
            .ok()
            .and_then(|o| parse_gsettings_u32(&o.stdout))
            .unwrap_or(2700);
        let automatic = run_cmd_timeout("gsettings", &["get", GNOME_COLOR_SCHEMA, "night-light-schedule-automatic"], None, CMD_TIMEOUT)
            .ok()
            .and_then(|o| parse_gsettings_bool(&o.stdout))
            .unwrap_or(false);
        let schedule_from = run_cmd_timeout("gsettings", &["get", GNOME_COLOR_SCHEMA, "night-light-schedule-from"], None, CMD_TIMEOUT)
            .ok()
            .and_then(|o| parse_gsettings_f64(&o.stdout))
            .unwrap_or(20.0);
        let schedule_to = run_cmd_timeout("gsettings", &["get", GNOME_COLOR_SCHEMA, "night-light-schedule-to"], None, CMD_TIMEOUT)
            .ok()
            .and_then(|o| parse_gsettings_f64(&o.stdout))
            .unwrap_or(6.0);
        Ok(GnomeNightLightState {
            enabled,
            temperature,
            automatic,
            schedule_from,
            schedule_to,
        })
    }

    /// Watches `/org/gnome/settings-daemon/plugins/color/` with 150ms debounce.
    pub fn start_dconf_watcher<F>(&mut self, on_change: F) -> Result<(), String>
    where
        F: Fn(GnomeNightLightState) + Send + 'static,
    {
        if !command_exists("dconf") {
            return Err("dconf not installed".to_string());
        }
        self.stop_dconf_watcher();
        let mut child = Command::new("dconf")
            .args(["watch", DCONF_COLOR_PATH])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to spawn dconf watch: {e}"))?;
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err("dconf stdout unavailable".to_string());
        };
        self.dconf_stop.store(false, Ordering::SeqCst);
        let stop = Arc::clone(&self.dconf_stop);
        let handle = thread::Builder::new()
            .name("hl-dconf-watch".into())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                let mut last_fire: Option<Instant> = None;
                for line in reader.lines() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    if line.is_err() {
                        break;
                    }
                    let now = Instant::now();
                    if last_fire.is_some_and(|prev| now.duration_since(prev) < Duration::from_millis(DCONF_DEBOUNCE_MS)) {
                        continue;
                    }
                    last_fire = Some(now);
                    thread::sleep(Duration::from_millis(DCONF_DEBOUNCE_MS));
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Ok(nl) = Self::read_gnome_night_light() {
                        on_change(nl);
                    }
                }
            })
            .map_err(|e| format!("failed to spawn dconf watch thread: {e}"))?;
        self.dconf_child = Some(Arc::new(Mutex::new(child)));
        self.dconf_thread = Some(handle);
        Ok(())
    }

    pub fn stop_dconf_watcher(&mut self) {
        self.dconf_stop.store(true, Ordering::SeqCst);
        if let Some(child_arc) = self.dconf_child.take()
            && let Ok(mut child) = child_arc.lock()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(handle) = self.dconf_thread.take() {
            let _ = handle.join();
        }
    }

    fn stop_wlsunset(&mut self) {
        if let Some(mut child) = self.wlsunset_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for HyprsunsetService {
    fn drop(&mut self) {
        self.stop_dconf_watcher();
        self.stop_wlsunset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gsettings_and_hyprsunset_outputs() {
        assert_eq!(parse_gsettings_bool("false\n"), Some(false));
        assert_eq!(parse_gsettings_u32("uint32 2700\n"), Some(2700));
        assert_eq!(parse_gsettings_f64("20.0\n"), Some(20.0));
        assert_eq!(parse_hyprsunset_u32("3500\n"), Some(3500));
    }

    #[test]
    fn overnight_schedule_check() {
        assert!(is_night_light_scheduled(20.0, 6.0, 23.5));
        assert!(is_night_light_scheduled(20.0, 6.0, 4.0));
        assert!(!is_night_light_scheduled(20.0, 6.0, 12.0));
        assert!(is_night_light_scheduled(8.0, 18.0, 10.0));
    }
}
