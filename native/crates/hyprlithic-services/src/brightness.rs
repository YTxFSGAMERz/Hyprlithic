use crate::util::{command_exists, run_cmd_timeout};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const CMD_TIMEOUT: Duration = Duration::from_secs(4);
pub const DDC_DEBOUNCE_MS: u64 = 300;
pub const BRIGHTNESS_STEP: f64 = 0.05;

/// Detected backlight or external DDC/CI display.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrightnessMonitor {
    pub id: String,
    pub name: String,
    pub is_external: bool,
    pub bus: Option<u32>,
    pub connector: Option<String>,
    pub brightness: f64,
}

/// Resulting action from a brightness +/- step (integrates gamma-first logic per `spec-sys.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BrightnessStepAction {
    SetBrightness(f64),
    AdjustGamma(i32),
}

/// Pure step logic matching `Brightness.qml` (`gamma < 100` raises gamma first; `brightness == 0` lowers gamma).
pub fn plan_brightness_step(current_brightness: f64, current_gamma: i32, increase: bool) -> BrightnessStepAction {
    if increase {
        if current_gamma < 100 {
            return BrightnessStepAction::AdjustGamma((current_gamma + 5).min(100));
        }
        BrightnessStepAction::SetBrightness((current_brightness + BRIGHTNESS_STEP).clamp(0.0, 1.0))
    } else if current_brightness <= 0.005 {
        BrightnessStepAction::AdjustGamma((current_gamma - 5).max(25))
    } else {
        BrightnessStepAction::SetBrightness((current_brightness - BRIGHTNESS_STEP).clamp(0.0, 1.0))
    }
}

/// Parses `brightnessctl g` and `brightnessctl m` into `[0.0, 1.0]`.
pub fn parse_brightnessctl_ratio(current_out: &str, max_out: &str) -> Option<f64> {
    let cur = current_out.trim().parse::<f64>().ok()?;
    let max = max_out.trim().parse::<f64>().ok()?;
    if max <= 0.0 {
        return None;
    }
    Some((cur / max).clamp(0.0, 1.0))
}

/// Parses `ddcutil detect --brief` into external monitor descriptors.
pub fn parse_ddcutil_detect(stdout: &str) -> Vec<BrightnessMonitor> {
    let mut monitors = Vec::new();
    let mut cur_display: Option<String> = None;
    let mut cur_bus: Option<u32> = None;
    let mut cur_connector: Option<String> = None;
    let mut cur_model: Option<String> = None;

    let flush = |monitors: &mut Vec<BrightnessMonitor>,
                 disp: &mut Option<String>,
                 bus: &mut Option<u32>,
                 conn: &mut Option<String>,
                 model: &mut Option<String>| {
        if let Some(bus_num) = bus.take() {
            let label = model
                .take()
                .or_else(|| conn.clone())
                .or_else(|| disp.clone())
                .unwrap_or_else(|| format!("DDC Bus {bus_num}"));
            monitors.push(BrightnessMonitor {
                id: format!("ddc-bus-{bus_num}"),
                name: label,
                is_external: true,
                bus: Some(bus_num),
                connector: conn.take(),
                brightness: 0.5,
            });
        }
        *disp = None;
        *conn = None;
        *model = None;
    };

    for raw in stdout.lines() {
        let line = raw.trim();
        if line.starts_with("Display ") {
            flush(&mut monitors, &mut cur_display, &mut cur_bus, &mut cur_connector, &mut cur_model);
            cur_display = Some(line.to_string());
        } else if let Some(rest) = line.strip_prefix("I2C bus:")
            && let Some(num_str) = rest.trim().rsplit("/dev/i2c-").next()
            && let Ok(bus) = num_str.trim().parse::<u32>()
        {
            cur_bus = Some(bus);
        } else if let Some(rest) = line.strip_prefix("DRM connector:") {
            cur_connector = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("Monitor:") {
            let m = rest.trim();
            if !m.is_empty() {
                cur_model = Some(m.to_string());
            }
        }
    }
    flush(&mut monitors, &mut cur_display, &mut cur_bus, &mut cur_connector, &mut cur_model);
    monitors
}

/// Parses `ddcutil -b <bus> getvcp 10` output (`current value = 50, max value = 100`).
pub fn parse_ddcutil_getvcp(stdout: &str) -> Option<f64> {
    let cur_part = stdout.split("current value =").nth(1)?;
    let cur = cur_part.split(',').next()?.trim().parse::<f64>().ok()?;
    let max_part = stdout.split("max value =").nth(1)?;
    let max = max_part.split(|c: char| !c.is_ascii_digit()).find(|s| !s.is_empty())?.parse::<f64>().ok()?;
    if max <= 0.0 {
        return None;
    }
    Some((cur / max).clamp(0.0, 1.0))
}

/// Per-bus 300ms debounce queue for slow `ddcutil setvcp 10` I2C writes.
#[derive(Debug, Default)]
pub struct DdcDebouncer {
    pending: HashMap<u32, (u8, Instant)>,
    debounce: Duration,
}

impl DdcDebouncer {
    pub fn new(debounce_ms: u64) -> Self {
        Self {
            pending: HashMap::new(),
            debounce: Duration::from_millis(debounce_ms),
        }
    }

    pub fn schedule(&mut self, bus: u32, brightness_0_to_1: f64, now: Instant) {
        let pct = (brightness_0_to_1.clamp(0.0, 1.0) * 100.0).round() as u8;
        self.pending.insert(bus, (pct, now + self.debounce));
    }

    pub fn due_commands(&mut self, now: Instant) -> Vec<(u32, u8)> {
        let ready: Vec<u32> = self
            .pending
            .iter()
            .filter_map(|(&bus, &(_, due))| (now >= due).then_some(bus))
            .collect();
        ready
            .into_iter()
            .filter_map(|bus| self.pending.remove(&bus).map(|(pct, _)| (bus, pct)))
            .collect()
    }

    pub fn next_deadline(&self, now: Instant) -> Option<Duration> {
        self.pending
            .values()
            .map(|&(_, due)| due.saturating_duration_since(now))
            .min()
    }
}

/// Brightness controller wrapping `brightnessctl` (laptop) + debounced `ddcutil` (external).
pub struct BrightnessService {
    debouncer: DdcDebouncer,
}

impl Default for BrightnessService {
    fn default() -> Self {
        Self {
            debouncer: DdcDebouncer::new(DDC_DEBOUNCE_MS),
        }
    }
}

impl BrightnessService {
    pub fn detect_monitors(&self) -> Vec<BrightnessMonitor> {
        let mut out = Vec::new();
        if command_exists("brightnessctl")
            && let Ok(b) = self.get_internal_brightness()
        {
            out.push(BrightnessMonitor {
                id: "internal-backlight".to_string(),
                name: "Built-in Display".to_string(),
                is_external: false,
                bus: None,
                connector: None,
                brightness: b,
            });
        }
        if command_exists("ddcutil")
            && let Ok(res) = run_cmd_timeout("ddcutil", &["detect", "--brief"], None, CMD_TIMEOUT)
            && res.success
        {
            for mut mon in parse_ddcutil_detect(&res.stdout) {
                if let Some(bus) = mon.bus
                    && let Ok(v) = self.get_ddc_brightness(bus)
                {
                    mon.brightness = v;
                }
                out.push(mon);
            }
        }
        out
    }

    pub fn get_internal_brightness(&self) -> Result<f64, String> {
        let g = run_cmd_timeout("brightnessctl", &["--class", "backlight", "g"], None, CMD_TIMEOUT)?;
        let m = run_cmd_timeout("brightnessctl", &["--class", "backlight", "m"], None, CMD_TIMEOUT)?;
        parse_brightnessctl_ratio(&g.stdout, &m.stdout)
            .ok_or_else(|| "failed to parse brightnessctl output".to_string())
    }

    /// Sets laptop backlight percentage with `1%` safety floor matching `spec-sys.md`.
    pub fn set_internal_brightness(&self, ratio: f64) -> Result<f64, String> {
        let pct = (ratio.clamp(0.0, 1.0) * 100.0).round().max(1.0) as u8;
        let arg = format!("{pct}%");
        let out = run_cmd_timeout(
            "brightnessctl",
            &["--class", "backlight", "s", &arg, "--quiet"],
            None,
            CMD_TIMEOUT,
        )?;
        if !out.success {
            return Err(format!("brightnessctl set failed: {}", out.stderr.trim()));
        }
        Ok(f64::from(pct) / 100.0)
    }

    pub fn get_ddc_brightness(&self, bus: u32) -> Result<f64, String> {
        let b = bus.to_string();
        let out = run_cmd_timeout("ddcutil", &["-b", &b, "getvcp", "10"], None, CMD_TIMEOUT)?;
        if !out.success {
            return Err(format!("ddcutil getvcp failed: {}", out.stderr.trim()));
        }
        parse_ddcutil_getvcp(&out.stdout)
            .ok_or_else(|| format!("failed to parse ddcutil output: {}", out.stdout.trim()))
    }

    /// Schedules a debounced (300ms) external DDC/CI brightness update.
    pub fn schedule_ddc_brightness(&mut self, bus: u32, ratio: f64) {
        self.debouncer.schedule(bus, ratio, Instant::now());
    }

    /// Flushes any due debounced `ddcutil setvcp 10` writes.
    pub fn flush_due_ddc(&mut self, now: Instant) -> Vec<(u32, Result<u8, String>)> {
        let cmds = self.debouncer.due_commands(now);
        let mut results = Vec::with_capacity(cmds.len());
        for (bus, pct) in cmds {
            let b = bus.to_string();
            let p = pct.to_string();
            let res = run_cmd_timeout("ddcutil", &["-b", &b, "setvcp", "10", &p], None, CMD_TIMEOUT)
                .and_then(|out| {
                    if out.success {
                        Ok(pct)
                    } else {
                        Err(format!("ddcutil setvcp failed: {}", out.stderr.trim()))
                    }
                });
            results.push((bus, res));
        }
        results
    }

    pub fn next_ddc_deadline(&self, now: Instant) -> Option<Duration> {
        self.debouncer.next_deadline(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_brightnessctl_and_ddcutil() {
        assert!((parse_brightnessctl_ratio("128\n", "255\n").unwrap() - 0.5019).abs() < 1e-3);
        let detect = "\
Display 1
   I2C bus:  /dev/i2c-4
   DRM connector:           card1-DP-1
   Monitor:                 DEL:DELL U2723QE:ABC123
";
        let mons = parse_ddcutil_detect(detect);
        assert_eq!(mons.len(), 1);
        assert_eq!(mons[0].bus, Some(4));
        assert_eq!(mons[0].connector.as_deref(), Some("card1-DP-1"));
        assert_eq!(
            parse_ddcutil_getvcp("VCP code 0x10 (Brightness): current value =   75, max value =  100"),
            Some(0.75)
        );
    }

    #[test]
    fn ddc_debouncer_coalesces_bursts_over_300ms() {
        let mut d = DdcDebouncer::new(DDC_DEBOUNCE_MS);
        let t0 = Instant::now();
        d.schedule(4, 0.2, t0);
        d.schedule(4, 0.5, t0 + Duration::from_millis(100));
        d.schedule(4, 0.8, t0 + Duration::from_millis(200));
        assert!(d.due_commands(t0 + Duration::from_millis(350)).is_empty());
        assert_eq!(d.due_commands(t0 + Duration::from_millis(500)), vec![(4, 80)]);
    }

    #[test]
    fn gamma_first_step_planning() {
        assert_eq!(plan_brightness_step(0.5, 80, true), BrightnessStepAction::AdjustGamma(85));
        assert_eq!(plan_brightness_step(0.5, 100, true), BrightnessStepAction::SetBrightness(0.55));
        assert_eq!(plan_brightness_step(0.0, 100, false), BrightnessStepAction::AdjustGamma(95));
    }
}
