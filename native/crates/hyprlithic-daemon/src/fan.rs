use hyprlithic_ipc::TelemetrySnapshot;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

const FAN_SPEED_PATH: &str = "/sys/devices/platform/acer-wmi/nitro_sense/fan_speed";
const EPP_PATH: &str = "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference";
const PLATFORM_PROFILE_PATH: &str = "/sys/firmware/acpi/platform_profile";
const PLATFORM_PROFILE_CHOICES_PATH: &str = "/sys/firmware/acpi/platform_profile_choices";
const AC_ONLINE_PATH: &str = "/sys/class/power_supply/ACAD/online";

const TEMP_AUTO_ENTER_C: f64 = 80.0;
const TEMP_MAX_ENTER_C: f64 = 90.0;
const TEMP_OVERRIDE_EXIT_C: f64 = 72.0;
const SUSPEND_DRIFT_THRESHOLD: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PowerMode {
    Quiet,
    Balanced,
    Performance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThermalOverride {
    Normal,
    Auto,
    Max,
}

pub struct FanController {
    available: bool,
    last_fan: Option<&'static str>,
    last_profile: Option<&'static str>,
    last_mode: Option<PowerMode>,
    last_on_ac: Option<bool>,
    override_state: ThermalOverride,
    last_wall: SystemTime,
    last_mono: Instant,
    logged_fan_err: bool,
    logged_profile_err: bool,
}

impl FanController {
    pub fn new() -> Self {
        let available = Path::new(FAN_SPEED_PATH).exists();
        if available {
            eprintln!("hyprlithic-daemon: fan controller enabled ({FAN_SPEED_PATH})");
        }
        Self {
            available,
            last_fan: None,
            last_profile: None,
            last_mode: None,
            last_on_ac: None,
            override_state: ThermalOverride::Normal,
            last_wall: SystemTime::now(),
            last_mono: Instant::now(),
            logged_fan_err: false,
            logged_profile_err: false,
        }
    }

    pub fn update(&mut self, snap: &TelemetrySnapshot) {
        if !self.available {
            return;
        }

        let now_wall = SystemTime::now();
        let now_mono = Instant::now();
        let wall_elapsed = now_wall.duration_since(self.last_wall).unwrap_or_default();
        let mono_elapsed = now_mono.duration_since(self.last_mono);
        let resumed = wall_elapsed > mono_elapsed.saturating_add(SUSPEND_DRIFT_THRESHOLD);
        self.last_wall = now_wall;
        self.last_mono = now_mono;

        let Some(mode) = read_power_mode(Path::new(EPP_PATH)) else {
            return;
        };
        let on_ac = read_on_ac(Path::new(AC_ONLINE_PATH), snap.battery.plugged_in);
        let max_temp = snapshot_max_temp(snap);

        let mode_changed = self.last_mode != Some(mode);
        let ac_changed = self.last_on_ac != Some(on_ac);
        let force = resumed || self.last_mode.is_none() || mode_changed || ac_changed;

        if resumed {
            eprintln!("hyprlithic-daemon: resume detected, re-applying fan and platform profile");
        }

        self.override_state = next_override(mode, self.override_state, max_temp);
        let target_fan = fan_target(mode, self.override_state);

        // Write platform_profile BEFORE fan_speed: linuwu_sense resets fan_speed
        // to 0,0 whenever switching to quiet or low-power.
        if let Some(choices) = read_trimmed(Path::new(PLATFORM_PROFILE_CHOICES_PATH)) {
            let target_profile = platform_profile_target(mode, on_ac, &choices);
            if let Some(profile) = target_profile
                && (force || self.last_profile != Some(profile))
            {
                match write_sysfs(Path::new(PLATFORM_PROFILE_PATH), profile) {
                    Ok(()) => {
                        if self.last_profile != Some(profile) || force {
                            eprintln!(
                                "hyprlithic-daemon: mode={mode:?} ac={on_ac} -> platform_profile={profile}"
                            );
                        }
                        self.last_profile = Some(profile);
                        self.logged_profile_err = false;
                    }
                    Err(e) => {
                        if !self.logged_profile_err {
                            eprintln!(
                                "hyprlithic-daemon: failed writing {PLATFORM_PROFILE_PATH} ({profile}): {e}"
                            );
                            self.logged_profile_err = true;
                        }
                    }
                }
            }
        }

        if force || self.last_fan != Some(target_fan) {
            match write_sysfs(Path::new(FAN_SPEED_PATH), target_fan) {
                Ok(()) => {
                    if self.last_fan != Some(target_fan) || force {
                        eprintln!(
                            "hyprlithic-daemon: mode={mode:?} override={:?} temp={max_temp:.1}C -> fan_speed={target_fan}",
                            self.override_state
                        );
                    }
                    self.last_fan = Some(target_fan);
                    self.logged_fan_err = false;
                }
                Err(e) => {
                    if !self.logged_fan_err {
                        eprintln!("hyprlithic-daemon: failed writing {FAN_SPEED_PATH}: {e}");
                        self.logged_fan_err = true;
                    }
                }
            }
        }

        self.last_mode = Some(mode);
        self.last_on_ac = Some(on_ac);
    }
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn read_power_mode(path: &Path) -> Option<PowerMode> {
    let val = read_trimmed(path)?;
    parse_power_mode(&val)
}

fn parse_power_mode(epp: &str) -> Option<PowerMode> {
    match epp.trim() {
        "power" => Some(PowerMode::Quiet),
        "balance_power" | "balance_performance" => Some(PowerMode::Balanced),
        "performance" => Some(PowerMode::Performance),
        _ => None,
    }
}

fn read_on_ac(path: &Path, fallback: bool) -> bool {
    match read_trimmed(path).as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => fallback,
    }
}

fn snapshot_max_temp(snap: &TelemetrySnapshot) -> f64 {
    let mut max_t = snap.cpu.temp_c.max(snap.igpu.temp_c);
    if snap.dgpu.available && !snap.dgpu.suspended {
        max_t = max_t.max(snap.dgpu.temp_c);
    }
    max_t
}

fn next_override(mode: PowerMode, current: ThermalOverride, max_temp: f64) -> ThermalOverride {
    if mode == PowerMode::Performance {
        return ThermalOverride::Normal;
    }
    if max_temp >= TEMP_MAX_ENTER_C {
        ThermalOverride::Max
    } else if max_temp >= TEMP_AUTO_ENTER_C {
        match current {
            ThermalOverride::Max => ThermalOverride::Max,
            ThermalOverride::Auto | ThermalOverride::Normal => ThermalOverride::Auto,
        }
    } else if max_temp < TEMP_OVERRIDE_EXIT_C {
        ThermalOverride::Normal
    } else {
        current
    }
}

fn fan_target(mode: PowerMode, ovr: ThermalOverride) -> &'static str {
    match ovr {
        ThermalOverride::Max => "100,100",
        ThermalOverride::Auto => "0,0",
        ThermalOverride::Normal => match mode {
            PowerMode::Quiet => "25,25",
            PowerMode::Balanced => "55,55",
            PowerMode::Performance => "100,100",
        },
    }
}

fn platform_profile_target(mode: PowerMode, on_ac: bool, choices: &str) -> Option<&'static str> {
    let has = |name: &str| choices.split_whitespace().any(|c| c == name);
    let preferred: &[&'static str] = match (mode, on_ac) {
        (PowerMode::Quiet, true) => &["quiet", "low-power"],
        (PowerMode::Quiet, false) => &["low-power", "balanced"],
        (PowerMode::Balanced, _) => &["balanced"],
        (PowerMode::Performance, true) => &["performance", "balanced-performance", "balanced"],
        (PowerMode::Performance, false) => &["balanced"],
    };
    preferred.iter().copied().find(|&p| has(p))
}

fn write_sysfs(path: &Path, value: &str) -> std::io::Result<()> {
    fs::write(path, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_epp_modes() {
        assert_eq!(parse_power_mode("power"), Some(PowerMode::Quiet));
        assert_eq!(parse_power_mode("balance_power"), Some(PowerMode::Balanced));
        assert_eq!(
            parse_power_mode("balance_performance"),
            Some(PowerMode::Balanced)
        );
        assert_eq!(parse_power_mode("performance"), Some(PowerMode::Performance));
        assert_eq!(parse_power_mode("unknown"), None);
    }

    #[test]
    fn thermal_hysteresis_transitions() {
        let mut ovr = ThermalOverride::Normal;
        ovr = next_override(PowerMode::Quiet, ovr, 79.9);
        assert_eq!(ovr, ThermalOverride::Normal);
        assert_eq!(fan_target(PowerMode::Quiet, ovr), "25,25");

        ovr = next_override(PowerMode::Quiet, ovr, 80.0);
        assert_eq!(ovr, ThermalOverride::Auto);
        assert_eq!(fan_target(PowerMode::Quiet, ovr), "0,0");

        // Stays in Auto inside hysteresis band
        ovr = next_override(PowerMode::Quiet, ovr, 75.0);
        assert_eq!(ovr, ThermalOverride::Auto);

        ovr = next_override(PowerMode::Quiet, ovr, 90.0);
        assert_eq!(ovr, ThermalOverride::Max);
        assert_eq!(fan_target(PowerMode::Quiet, ovr), "100,100");

        // Stays in Max at 82C and 75C
        ovr = next_override(PowerMode::Balanced, ovr, 82.0);
        assert_eq!(ovr, ThermalOverride::Max);
        ovr = next_override(PowerMode::Balanced, ovr, 75.0);
        assert_eq!(ovr, ThermalOverride::Max);

        // Exits to Normal below 72C
        ovr = next_override(PowerMode::Balanced, ovr, 71.9);
        assert_eq!(ovr, ThermalOverride::Normal);
        assert_eq!(fan_target(PowerMode::Balanced, ovr), "55,55");

        // Performance always resets override and runs at 100%
        ovr = next_override(PowerMode::Performance, ThermalOverride::Auto, 50.0);
        assert_eq!(ovr, ThermalOverride::Normal);
        assert_eq!(fan_target(PowerMode::Performance, ovr), "100,100");
    }

    #[test]
    fn platform_profile_ac_and_battery_mapping() {
        let choices = "low-power quiet balanced balanced-performance";
        assert_eq!(
            platform_profile_target(PowerMode::Quiet, true, choices),
            Some("quiet")
        );
        assert_eq!(
            platform_profile_target(PowerMode::Quiet, false, choices),
            Some("low-power")
        );
        assert_eq!(
            platform_profile_target(PowerMode::Balanced, true, choices),
            Some("balanced")
        );
        assert_eq!(
            platform_profile_target(PowerMode::Balanced, false, choices),
            Some("balanced")
        );
        assert_eq!(
            platform_profile_target(PowerMode::Performance, true, choices),
            Some("balanced-performance")
        );
        assert_eq!(
            platform_profile_target(PowerMode::Performance, false, choices),
            Some("balanced")
        );
    }
}
