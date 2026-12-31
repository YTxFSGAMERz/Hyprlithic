use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use zbus::blocking::{Connection, Proxy};
use zvariant::OwnedObjectPath;

pub const LOW_THRESHOLD_PCT: u8 = 20;
pub const CRITICAL_THRESHOLD_PCT: u8 = 5;
pub const SUSPEND_THRESHOLD_PCT: u8 = 3;

/// UPower `Device.State` enum values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UPowerChargeState {
    #[default]
    Unknown = 0,
    Charging = 1,
    Discharging = 2,
    Empty = 3,
    FullyCharged = 4,
    PendingCharge = 5,
    PendingDischarge = 6,
}

impl UPowerChargeState {
    pub fn from_upower(v: u32) -> Self {
        match v {
            1 => Self::Charging,
            2 => Self::Discharging,
            3 => Self::Empty,
            4 => Self::FullyCharged,
            5 => Self::PendingCharge,
            6 => Self::PendingDischarge,
            _ => Self::Unknown,
        }
    }

    pub fn from_sysfs(status: &str) -> Self {
        match status.trim() {
            "Charging" => Self::Charging,
            "Discharging" => Self::Discharging,
            "Full" => Self::FullyCharged,
            "Not charging" => Self::PendingCharge,
            _ => Self::Unknown,
        }
    }
}

/// Peripheral device categories matching `PeripheralBattery.qml` in `spec-sys.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeripheralKind {
    Mouse,
    Keyboard,
    Headset,
    Headphones,
    GamingInput,
    Touchpad,
    Tablet,
    Phone,
}

impl PeripheralKind {
    /// Maps UPower `Device.Type` integer to peripheral categories (returns `None` for laptop/AC).
    pub fn from_upower_type(dev_type: u32) -> Option<Self> {
        match dev_type {
            5 => Some(Self::Mouse),
            6 => Some(Self::Keyboard),
            17 => Some(Self::Headset),
            19 => Some(Self::Headphones),
            12 => Some(Self::GamingInput),
            20 => Some(Self::Touchpad),
            14 => Some(Self::Tablet),
            7 => Some(Self::Phone),
            _ => None,
        }
    }
}

/// Primary laptop battery & AC snapshot.
/// Exposes both `is_full` and `is_full_and_charging` (fixing the `ResourcesPopup` `isFullyCharged` mismatch).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BatteryState {
    pub available: bool,
    pub charge_state: UPowerChargeState,
    pub is_charging: bool,
    pub is_plugged_in: bool,
    pub ac_online: bool,
    pub is_full: bool,
    pub is_full_and_charging: bool,
    pub is_low: bool,
    pub is_critical: bool,
    pub is_suspending: bool,
    /// Fractional percentage `[0.0, 1.0]`.
    pub percentage: f64,
    /// Rounded percentage `0..=100`.
    pub percentage_u8: u8,
    pub energy_rate_w: f64,
    pub time_to_empty_s: i64,
    pub time_to_full_s: i64,
    pub health_percent: f64,
    pub charge_cycles: i32,
}

impl BatteryState {
    /// Canonical compatibility alias for `ResourcesPopup`'s `isFullyCharged` reference.
    pub fn is_fully_charged(&self) -> bool {
        self.is_full
    }

    /// Computes derived booleans from raw fields.
    pub fn derive(
        available: bool,
        charge_state: UPowerChargeState,
        ac_online: bool,
        pct_0_100: f64,
        energy_rate_w: f64,
        time_to_empty_s: i64,
        time_to_full_s: i64,
        health_percent: f64,
        charge_cycles: i32,
    ) -> Self {
        let clamped_pct = pct_0_100.clamp(0.0, 100.0);
        let percentage = clamped_pct / 100.0;
        let percentage_u8 = clamped_pct.round() as u8;
        let is_charging = charge_state == UPowerChargeState::Charging;
        let is_plugged_in = ac_online
            || matches!(
                charge_state,
                UPowerChargeState::Charging
                    | UPowerChargeState::FullyCharged
                    | UPowerChargeState::PendingCharge
            );
        let is_full = available && (charge_state == UPowerChargeState::FullyCharged || percentage_u8 >= 100);
        let is_full_and_charging = is_full && is_plugged_in;
        let draining = available && !is_plugged_in;

        Self {
            available,
            charge_state,
            is_charging,
            is_plugged_in,
            ac_online,
            is_full,
            is_full_and_charging,
            is_low: draining && percentage_u8 <= LOW_THRESHOLD_PCT,
            is_critical: draining && percentage_u8 <= CRITICAL_THRESHOLD_PCT,
            is_suspending: draining && percentage_u8 <= SUSPEND_THRESHOLD_PCT,
            percentage,
            percentage_u8,
            energy_rate_w: energy_rate_w.max(0.0),
            time_to_empty_s: time_to_empty_s.max(0),
            time_to_full_s: time_to_full_s.max(0),
            health_percent: health_percent.clamp(0.0, 100.0),
            charge_cycles: charge_cycles.max(0),
        }
    }
}

/// Wireless peripheral battery entry (mouse, keyboard, headset, etc.).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeripheralBatteryState {
    pub object_path: String,
    pub model: String,
    pub kind: PeripheralKind,
    pub percentage_u8: u8,
    pub charge_state: UPowerChargeState,
    pub is_charging: bool,
}

/// Combined primary + peripheral battery snapshot.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PowerSnapshot {
    pub battery: BatteryState,
    pub peripherals: Vec<PeripheralBatteryState>,
}

impl PowerSnapshot {
    pub fn low_peripherals(&self, threshold_pct: u8) -> Vec<&PeripheralBatteryState> {
        self.peripherals
            .iter()
            .filter(|d| !d.is_charging && d.percentage_u8 <= threshold_pct)
            .collect()
    }
}

/// Edge-triggered low/critical peripheral battery notifier (avoids alert spam).
#[derive(Debug, Default)]
pub struct PeripheralAlertTracker {
    warned_low: HashSet<String>,
    warned_critical: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeripheralAlert {
    Low { model: String, percent: u8 },
    Critical { model: String, percent: u8 },
}

impl PeripheralAlertTracker {
    pub fn evaluate(
        &mut self,
        peripherals: &[PeripheralBatteryState],
        low_pct: u8,
        critical_pct: u8,
    ) -> Vec<PeripheralAlert> {
        let mut alerts = Vec::new();
        for dev in peripherals {
            if dev.is_charging || dev.percentage_u8 > low_pct {
                self.warned_low.remove(&dev.object_path);
                self.warned_critical.remove(&dev.object_path);
                continue;
            }
            if dev.percentage_u8 <= critical_pct {
                if self.warned_critical.insert(dev.object_path.clone()) {
                    alerts.push(PeripheralAlert::Critical {
                        model: dev.model.clone(),
                        percent: dev.percentage_u8,
                    });
                }
            } else if self.warned_low.insert(dev.object_path.clone()) {
                alerts.push(PeripheralAlert::Low {
                    model: dev.model.clone(),
                    percent: dev.percentage_u8,
                });
            }
        }
        alerts
    }
}

/// Reads UPower `DisplayDevice`, AC state, and peripheral batteries over the system D-Bus.
pub fn query_upower_snapshot() -> Result<PowerSnapshot, String> {
    let conn = Connection::system().map_err(|e| format!("system bus unavailable: {e}"))?;
    let upower = Proxy::new(
        &conn,
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower",
        "org.freedesktop.UPower",
    )
    .map_err(|e| format!("UPower proxy failed: {e}"))?;

    let on_battery: bool = upower.get_property("OnBattery").unwrap_or(false);
    let ac_online = !on_battery;

    let display = Proxy::new(
        &conn,
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower/devices/DisplayDevice",
        "org.freedesktop.UPower.Device",
    )
    .map_err(|e| format!("DisplayDevice proxy failed: {e}"))?;

    let is_present: bool = display.get_property("IsPresent").unwrap_or(false);
    let state_u32: u32 = display.get_property("State").unwrap_or(0);
    let pct: f64 = display.get_property("Percentage").unwrap_or(0.0);
    let energy_rate: f64 = display.get_property("EnergyRate").unwrap_or(0.0);
    let tte: i64 = display.get_property("TimeToEmpty").unwrap_or(0);
    let ttf: i64 = display.get_property("TimeToFull").unwrap_or(0);

    let mut health = 0.0_f64;
    let mut cycles = 0_i32;
    let mut peripherals = Vec::new();

    if let Ok(paths) = upower.call::<_, _, Vec<OwnedObjectPath>>("EnumerateDevices", &()) {
        for path in paths {
            let path_str = path.to_string();
            let Ok(dev) = Proxy::new(
                &conn,
                "org.freedesktop.UPower",
                path_str.as_str(),
                "org.freedesktop.UPower.Device",
            ) else {
                continue;
            };
            let dev_type: u32 = dev.get_property("Type").unwrap_or(0);
            if dev_type == 2 && path_str.contains("battery_") {
                health = dev.get_property::<f64>("Capacity").unwrap_or(health);
                cycles = dev.get_property::<i32>("ChargeCycles").unwrap_or(cycles);
            } else if let Some(kind) = PeripheralKind::from_upower_type(dev_type) {
                let p_present: bool = dev.get_property("IsPresent").unwrap_or(true);
                if !p_present {
                    continue;
                }
                let p_pct: f64 = dev.get_property("Percentage").unwrap_or(0.0);
                let p_state = UPowerChargeState::from_upower(dev.get_property::<u32>("State").unwrap_or(0));
                let model: String = dev
                    .get_property("Model")
                    .ok()
                    .filter(|s: &String| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("{kind:?}"));
                peripherals.push(PeripheralBatteryState {
                    object_path: path_str.clone(),
                    model,
                    kind,
                    percentage_u8: p_pct.clamp(0.0, 100.0).round() as u8,
                    charge_state: p_state,
                    is_charging: p_state == UPowerChargeState::Charging,
                });
            }
        }
    }

    let battery = BatteryState::derive(
        is_present,
        UPowerChargeState::from_upower(state_u32),
        ac_online,
        pct,
        energy_rate,
        tte,
        ttf,
        health,
        cycles,
    );

    Ok(PowerSnapshot {
        battery,
        peripherals,
    })
}

/// Reads fallback battery & AC state from `/sys/class/power_supply` (zero D-Bus required).
pub fn read_sysfs_battery_in(power_supply_dir: &Path) -> BatteryState {
    let Ok(entries) = fs::read_dir(power_supply_dir) else {
        return BatteryState::default();
    };
    let mut ac_online = false;
    let mut found_bat = false;
    let mut charge_state = UPowerChargeState::Unknown;
    let mut pct = 0.0_f64;
    let mut power_w = 0.0_f64;
    let mut cycles = 0_i32;
    let mut health = 0.0_f64;

    for entry in entries.flatten() {
        let p = entry.path();
        let dev_type = fs::read_to_string(p.join("type")).unwrap_or_default();
        match dev_type.trim() {
            "Mains" => {
                if fs::read_to_string(p.join("online")).unwrap_or_default().trim() == "1" {
                    ac_online = true;
                }
            }
            "Battery" if !found_bat => {
                found_bat = true;
                let status = fs::read_to_string(p.join("status")).unwrap_or_default();
                charge_state = UPowerChargeState::from_sysfs(&status);
                pct = fs::read_to_string(p.join("capacity"))
                    .ok()
                    .and_then(|s| s.trim().parse::<f64>().ok())
                    .unwrap_or(0.0);
                power_w = fs::read_to_string(p.join("power_now"))
                    .ok()
                    .and_then(|s| s.trim().parse::<f64>().ok())
                    .map(|uw| uw / 1_000_000.0)
                    .unwrap_or(0.0);
                cycles = fs::read_to_string(p.join("cycle_count"))
                    .ok()
                    .and_then(|s| s.trim().parse::<i32>().ok())
                    .unwrap_or(0);
                let full = fs::read_to_string(p.join("energy_full"))
                    .or_else(|_| fs::read_to_string(p.join("charge_full")))
                    .ok()
                    .and_then(|s| s.trim().parse::<f64>().ok());
                let design = fs::read_to_string(p.join("energy_full_design"))
                    .or_else(|_| fs::read_to_string(p.join("charge_full_design")))
                    .ok()
                    .and_then(|s| s.trim().parse::<f64>().ok());
                if let (Some(f), Some(d)) = (full, design)
                    && d > 0.0
                {
                    health = (f / d * 100.0).clamp(0.0, 100.0);
                }
            }
            _ => {}
        }
    }

    BatteryState::derive(found_bat, charge_state, ac_online, pct, power_w, 0, 0, health, cycles)
}

/// Queries UPower first, falling back cleanly to `/sys/class/power_supply`.
pub fn read_power_snapshot() -> PowerSnapshot {
    query_upower_snapshot().unwrap_or_else(|_| PowerSnapshot {
        battery: read_sysfs_battery_in(Path::new("/sys/class/power_supply")),
        peripherals: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestTempDir;

    #[test]
    fn exposes_is_full_and_is_full_and_charging() {
        let full_ac = BatteryState::derive(true, UPowerChargeState::FullyCharged, true, 100.0, 0.0, 0, 0, 96.0, 42);
        assert!(full_ac.is_full);
        assert!(full_ac.is_fully_charged());
        assert!(full_ac.is_full_and_charging);
        assert!(!full_ac.is_low);

        let full_bat = BatteryState::derive(true, UPowerChargeState::Discharging, false, 100.0, 8.0, 10_000, 0, 96.0, 42);
        assert!(full_bat.is_full);
        assert!(!full_bat.is_full_and_charging);

        let low = BatteryState::derive(true, UPowerChargeState::Discharging, false, 4.0, 10.0, 600, 0, 90.0, 50);
        assert!(low.is_low && low.is_critical && !low.is_suspending);
    }

    #[test]
    fn peripheral_alert_tracker_edge_triggers() {
        let mut tracker = PeripheralAlertTracker::default();
        let dev = vec![PeripheralBatteryState {
            object_path: "/org/freedesktop/UPower/devices/mouse_1".into(),
            model: "MX Master".into(),
            kind: PeripheralKind::Mouse,
            percentage_u8: 18,
            charge_state: UPowerChargeState::Discharging,
            is_charging: false,
        }];
        assert_eq!(
            tracker.evaluate(&dev, 20, 5),
            vec![PeripheralAlert::Low { model: "MX Master".into(), percent: 18 }]
        );
        assert!(tracker.evaluate(&dev, 20, 5).is_empty());
    }

    #[test]
    fn sysfs_fallback_parses_battery_and_ac() {
        let dir = TestTempDir::new("hl-sysfs");
        let bat = dir.path.join("BAT1");
        let ac = dir.path.join("ACAD");
        fs::create_dir_all(&bat).unwrap();
        fs::create_dir_all(&ac).unwrap();
        fs::write(ac.join("type"), "Mains\n").unwrap();
        fs::write(ac.join("online"), "1\n").unwrap();
        fs::write(bat.join("type"), "Battery\n").unwrap();
        fs::write(bat.join("status"), "Charging\n").unwrap();
        fs::write(bat.join("capacity"), "72\n").unwrap();
        fs::write(bat.join("power_now"), "12500000\n").unwrap();
        fs::write(bat.join("cycle_count"), "18\n").unwrap();
        fs::write(bat.join("energy_full"), "50000000\n").unwrap();
        fs::write(bat.join("energy_full_design"), "55000000\n").unwrap();

        let st = read_sysfs_battery_in(&dir.path);
        assert!(st.available && st.is_charging && st.ac_online);
        assert_eq!(st.percentage_u8, 72);
        assert_eq!(st.charge_cycles, 18);
        assert!(st.health_percent > 90.0);
    }
}
