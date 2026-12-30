pub mod launch;
pub mod reclaim;

use hyprlithic_ipc::{
    BatterySnapshot, CpuSnapshot, DgpuSnapshot, DiskSnapshot, IgpuSnapshot, MemorySnapshot,
    NetworkSnapshot, Severity, TelemetrySnapshot,
};
use std::ffi::CString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Strict Mbps/Kbps formatter (bits/sec = bytes/sec * 8, switches at 1000 Kbps).
pub fn format_speed_bps(bytes_per_sec: f64) -> String {
    let kbps = (bytes_per_sec.max(0.0) * 8.0) / 1000.0;
    if kbps >= 1000.0 {
        format!("{:.1} Mbps", kbps / 1000.0)
    } else {
        format!("{} Kbps", kbps.round() as u64)
    }
}

/// Compact top-bar speed formatter (strictly Mb or Kb).
pub fn format_speed_compact_bps(bytes_per_sec: f64) -> String {
    let kbps = (bytes_per_sec.max(0.0) * 8.0) / 1000.0;
    if kbps >= 1000.0 {
        format!("{:.1} Mb", kbps / 1000.0)
    } else {
        format!("{} Kb", kbps.round() as u64)
    }
}

pub fn format_duration(secs: u64) -> String {
    if secs == 0 {
        return String::new();
    }
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{}m", m.max(1))
    }
}

/// Reversed battery severity: <=30% Critical (red), 31-60% Warning, >60% Normal.
pub fn battery_severity(percentage: f64) -> Severity {
    if percentage <= 0.30 {
        Severity::Critical
    } else if percentage <= 0.60 {
        Severity::Warning
    } else {
        Severity::Normal
    }
}

pub fn build_battery_sublabel(
    available: bool,
    charging: bool,
    fully_charged: bool,
    plugged_in: bool,
    energy_rate_w: f64,
    time_to_full_s: u64,
    time_to_empty_s: u64,
) -> String {
    if !available {
        return "No battery".to_string();
    }
    let watts = energy_rate_w.abs();
    let has_watts = watts > 0.05;
    if charging {
        let t = format_duration(time_to_full_s);
        let time_part = if t.is_empty() {
            "Charging".to_string()
        } else {
            format!("Full in {t}")
        };
        if has_watts {
            format!("{time_part} · +{watts:.1}W in")
        } else {
            time_part
        }
    } else if fully_charged {
        if plugged_in {
            "Full · Plugged in".to_string()
        } else {
            "Full".to_string()
        }
    } else if plugged_in {
        if has_watts {
            format!("Plugged in · +{watts:.1}W in")
        } else {
            "Plugged in".to_string()
        }
    } else {
        let t = format_duration(time_to_empty_s);
        let time_part = if t.is_empty() {
            "Discharging".to_string()
        } else {
            format!("{t} left")
        };
        if has_watts {
            format!("{time_part} · {watts:.1}W out")
        } else {
            time_part
        }
    }
}

pub fn build_dgpu_sublabel(
    available: bool,
    suspended: bool,
    mem_used_mib: f64,
    mem_total_mib: f64,
    temp_c: f64,
) -> String {
    if !available {
        return "Unavailable".to_string();
    }
    if suspended {
        return "Sleeping".to_string();
    }
    let vram = if mem_total_mib > 0.0 {
        format!("{:.1} / {:.1} GB", mem_used_mib / 1024.0, mem_total_mib / 1024.0)
    } else {
        String::new()
    };
    let temp = if temp_c > 0.0 {
        format!("{}°C", temp_c.round() as i64)
    } else {
        String::new()
    };
    match (!vram.is_empty(), !temp.is_empty()) {
        (true, true) => format!("{vram} · {temp}"),
        (true, false) => vram,
        (false, true) => temp,
        (false, false) => "--".to_string(),
    }
}

#[derive(Debug, Clone, Copy)]
struct CpuTotals {
    total: u64,
    idle: u64,
}

#[derive(Debug, Clone, Copy)]
struct NetTotals {
    rx: u64,
    tx: u64,
    at: Instant,
}

struct AmdIgpuPaths {
    busy: Option<PathBuf>,
    temp: Option<PathBuf>,
    vram_used: Option<PathBuf>,
    vram_total: Option<PathBuf>,
}

pub struct SysMonitor {
    cpu_temp_path: Option<PathBuf>,
    cpu_freq_paths: Vec<PathBuf>,
    cpu_max_ghz: f64,
    igpu: AmdIgpuPaths,
    dgpu_status_path: Option<PathBuf>,
    battery_path: Option<PathBuf>,
    ac_online_paths: Vec<PathBuf>,
    prev_cpu: Option<CpuTotals>,
    prev_net: Option<NetTotals>,
    net_peak_bps: f64,
    last_dgpu: DgpuSnapshot,
}

impl Default for SysMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl SysMonitor {
    pub fn new() -> Self {
        let cpu_temp_path = find_cpu_temp_path();
        let cpu_freq_paths = find_cpu_freq_paths();
        let cpu_max_ghz = find_cpu_max_ghz();
        let igpu = find_amd_igpu_paths();
        let dgpu_status_path = find_nvidia_status_path();
        let (battery_path, ac_online_paths) = find_power_paths();

        let dgpu_available = dgpu_status_path.is_some();
        Self {
            cpu_temp_path,
            cpu_freq_paths,
            cpu_max_ghz,
            igpu,
            dgpu_status_path,
            battery_path,
            ac_online_paths,
            prev_cpu: read_cpu_totals(),
            prev_net: read_net_totals().map(|(rx, tx)| NetTotals {
                rx,
                tx,
                at: Instant::now(),
            }),
            net_peak_bps: 1024.0 * 100.0,
            last_dgpu: DgpuSnapshot {
                available: dgpu_available,
                suspended: true,
                usage_ratio: 0.0,
                temp_c: 0.0,
                mem_used_mib: 0.0,
                mem_total_mib: 0.0,
                power_w: 0.0,
                sublabel: if dgpu_available {
                    "Sleeping".to_string()
                } else {
                    "Unavailable".to_string()
                },
            },
        }
    }

    pub fn sample(&mut self) -> TelemetrySnapshot {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let memory = read_memory_snapshot();
        let cpu = self.sample_cpu();
        let disk = read_disk_snapshot("/");
        let igpu = self.sample_igpu();
        let dgpu = self.sample_dgpu();
        let battery = self.sample_battery();
        let network = self.sample_network();

        TelemetrySnapshot {
            timestamp_ms,
            cpu,
            memory,
            disk,
            igpu,
            dgpu,
            battery,
            network,
        }
    }

    fn sample_cpu(&mut self) -> CpuSnapshot {
        let usage_ratio = if let Some(curr) = read_cpu_totals() {
            let ratio = if let Some(prev) = self.prev_cpu {
                let total_diff = curr.total.saturating_sub(prev.total);
                let idle_diff = curr.idle.saturating_sub(prev.idle);
                if total_diff > 0 {
                    (1.0 - idle_diff as f64 / total_diff as f64).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            } else {
                0.0
            };
            self.prev_cpu = Some(curr);
            ratio
        } else {
            0.0
        };

        let temp_c = self
            .cpu_temp_path
            .as_deref()
            .and_then(read_temp_c)
            .unwrap_or(0.0);

        let cur_ghz = read_cpu_avg_ghz(&self.cpu_freq_paths);

        CpuSnapshot {
            usage_ratio,
            temp_c,
            cur_ghz,
            max_ghz: self.cpu_max_ghz,
        }
    }

    fn sample_igpu(&self) -> IgpuSnapshot {
        let Some(busy_path) = self.igpu.busy.as_deref() else {
            return IgpuSnapshot {
                available: false,
                usage_ratio: 0.0,
                temp_c: 0.0,
                mem_used_mib: 0.0,
                mem_total_mib: 0.0,
                label: "Unavailable".to_string(),
            };
        };
        let usage_ratio = read_f64_file(busy_path)
            .map(|v| (v / 100.0).clamp(0.0, 1.0))
            .unwrap_or(0.0);
        let temp_c = self
            .igpu
            .temp
            .as_deref()
            .and_then(read_temp_c)
            .unwrap_or(0.0);
        let (mem_used_mib, mem_total_mib) = read_igpu_mem_mib(&self.igpu);
        IgpuSnapshot {
            available: true,
            usage_ratio,
            temp_c,
            mem_used_mib,
            mem_total_mib,
            label: "AMD iGPU".to_string(),
        }
    }

    /// Never invokes nvidia-smi when runtime_status != "active" so the dGPU stays asleep.
    fn sample_dgpu(&mut self) -> DgpuSnapshot {
        let Some(status_path) = self.dgpu_status_path.as_deref() else {
            return self.last_dgpu.clone();
        };
        let status = fs::read_to_string(status_path).unwrap_or_default();
        if status.trim() != "active" {
            self.last_dgpu.available = true;
            self.last_dgpu.suspended = true;
            self.last_dgpu.usage_ratio = 0.0;
            self.last_dgpu.power_w = 0.0;
            self.last_dgpu.sublabel = "Sleeping".to_string();
            return self.last_dgpu.clone();
        }

        if let Ok(out) = Command::new("nvidia-smi")
            .args([
                "--query-gpu=utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw",
                "--format=csv,noheader,nounits",
            ])
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(line) = text.lines().next() {
                let parts: Vec<f64> = line
                    .split(',')
                    .map(|s| s.trim().parse::<f64>().unwrap_or(f64::NAN))
                    .collect();
                if parts.len() >= 4 && !parts[0].is_nan() {
                    let usage_ratio = (parts[0] / 100.0).clamp(0.0, 1.0);
                    let mem_used_mib = if parts[1].is_nan() { 0.0 } else { parts[1] };
                    let mem_total_mib = if parts[2].is_nan() { 0.0 } else { parts[2] };
                    let temp_c = if parts[3].is_nan() { 0.0 } else { parts[3] };
                    let power_w = parts
                        .get(4)
                        .copied()
                        .filter(|v| !v.is_nan())
                        .unwrap_or(0.0);
                    self.last_dgpu = DgpuSnapshot {
                        available: true,
                        suspended: false,
                        usage_ratio,
                        temp_c,
                        mem_used_mib,
                        mem_total_mib,
                        power_w,
                        sublabel: build_dgpu_sublabel(
                            true,
                            false,
                            mem_used_mib,
                            mem_total_mib,
                            temp_c,
                        ),
                    };
                }
            }
        }
        self.last_dgpu.clone()
    }

    fn sample_battery(&self) -> BatterySnapshot {
        let Some(bat) = self.battery_path.as_deref() else {
            return BatterySnapshot {
                available: false,
                percentage: 0.0,
                status: "None".to_string(),
                plugged_in: false,
                charging: false,
                fully_charged: false,
                energy_rate_w: 0.0,
                time_to_full_s: 0,
                time_to_empty_s: 0,
                severity: Severity::Normal,
                sublabel: "No battery".to_string(),
            };
        };

        let status = fs::read_to_string(bat.join("status"))
            .unwrap_or_default()
            .trim()
            .to_string();
        let pct = read_f64_file(&bat.join("capacity"))
            .map(|c| (c / 100.0).clamp(0.0, 1.0))
            .unwrap_or(0.0);
        let ac_online = self
            .ac_online_paths
            .iter()
            .any(|p| fs::read_to_string(p).map(|s| s.trim() == "1").unwrap_or(false));

        let charging = status.eq_ignore_ascii_case("charging");
        let fully_charged = status.eq_ignore_ascii_case("full");
        let plugged_in = ac_online || charging || fully_charged;

        let energy_rate_w = read_battery_watts(bat);
        let (time_to_full_s, time_to_empty_s) = estimate_battery_times(bat, charging, energy_rate_w);
        let severity = battery_severity(pct);
        let sublabel = build_battery_sublabel(
            true,
            charging,
            fully_charged,
            plugged_in,
            energy_rate_w,
            time_to_full_s,
            time_to_empty_s,
        );

        BatterySnapshot {
            available: true,
            percentage: pct,
            status,
            plugged_in,
            charging,
            fully_charged,
            energy_rate_w,
            time_to_full_s,
            time_to_empty_s,
            severity,
            sublabel,
        }
    }

    fn sample_network(&mut self) -> NetworkSnapshot {
        let mut down_bps = 0.0;
        let mut up_bps = 0.0;
        if let Some((rx, tx)) = read_net_totals() {
            let now = Instant::now();
            if let Some(prev) = self.prev_net {
                let dt = now.duration_since(prev.at).as_secs_f64().max(0.1);
                down_bps = rx.saturating_sub(prev.rx) as f64 / dt;
                up_bps = tx.saturating_sub(prev.tx) as f64 / dt;
                let total = down_bps + up_bps;
                if total > self.net_peak_bps {
                    self.net_peak_bps = total;
                } else {
                    self.net_peak_bps = (self.net_peak_bps * 0.96).max(total).max(1024.0 * 100.0);
                }
            }
            self.prev_net = Some(NetTotals { rx, tx, at: now });
        }
        let total_bps = down_bps + up_bps;
        let usage_ratio = if self.net_peak_bps > 0.0 {
            (total_bps / self.net_peak_bps).clamp(0.0, 1.0)
        } else {
            0.0
        };
        NetworkSnapshot {
            down_bps,
            up_bps,
            total_bps,
            peak_bps: self.net_peak_bps,
            usage_ratio,
            down_formatted: format_speed_bps(down_bps),
            up_formatted: format_speed_bps(up_bps),
            total_formatted: format_speed_bps(total_bps),
            total_compact: format_speed_compact_bps(total_bps),
        }
    }
}

pub fn read_memory_snapshot() -> MemorySnapshot {
    let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut total_kb = 1u64;
    let mut available_kb = 0u64;
    let mut swap_total_kb = 0u64;
    let mut swap_free_kb = 0u64;
    for line in text.lines() {
        let mut it = line.split_whitespace();
        match (it.next(), it.next().and_then(|v| v.parse::<u64>().ok())) {
            (Some("MemTotal:"), Some(v)) => total_kb = v,
            (Some("MemAvailable:"), Some(v)) => available_kb = v,
            (Some("SwapTotal:"), Some(v)) => swap_total_kb = v,
            (Some("SwapFree:"), Some(v)) => swap_free_kb = v,
            _ => {}
        }
    }
    let used_kb = total_kb.saturating_sub(available_kb);
    let swap_used_kb = swap_total_kb.saturating_sub(swap_free_kb);
    MemorySnapshot {
        total_kb,
        available_kb,
        used_kb,
        used_ratio: if total_kb > 0 {
            (used_kb as f64 / total_kb as f64).clamp(0.0, 1.0)
        } else {
            0.0
        },
        swap_total_kb,
        swap_free_kb,
        swap_used_kb,
        swap_used_ratio: if swap_total_kb > 0 {
            (swap_used_kb as f64 / swap_total_kb as f64).clamp(0.0, 1.0)
        } else {
            0.0
        },
    }
}

pub fn read_disk_snapshot(mount: &str) -> DiskSnapshot {
    let Ok(c_path) = CString::new(mount) else {
        return DiskSnapshot {
            total_kb: 0,
            used_kb: 0,
            free_kb: 0,
            used_ratio: 0.0,
        };
    };
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
    if rc != 0 {
        return DiskSnapshot {
            total_kb: 0,
            used_kb: 0,
            free_kb: 0,
            used_ratio: 0.0,
        };
    }
    let bsize = if stat.f_frsize > 0 {
        stat.f_frsize
    } else {
        stat.f_bsize
    };
    let total_bytes = stat.f_blocks.saturating_mul(bsize);
    let free_bytes = stat.f_bavail.saturating_mul(bsize);
    let used_bytes = total_bytes.saturating_sub(stat.f_bfree.saturating_mul(bsize));
    let total_kb = total_bytes / 1024;
    let used_kb = used_bytes / 1024;
    let free_kb = free_bytes / 1024;
    let denom = used_kb.saturating_add(free_kb);
    DiskSnapshot {
        total_kb,
        used_kb,
        free_kb,
        used_ratio: if denom > 0 {
            (used_kb as f64 / denom as f64).clamp(0.0, 1.0)
        } else {
            0.0
        },
    }
}

fn read_cpu_totals() -> Option<CpuTotals> {
    let text = fs::read_to_string("/proc/stat").ok()?;
    let line = text.lines().next()?;
    let vals: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse::<u64>().ok())
        .collect();
    if vals.len() < 4 {
        return None;
    }
    Some(CpuTotals {
        total: vals.iter().sum(),
        idle: vals[3],
    })
}

fn read_net_totals() -> Option<(u64, u64)> {
    let text = fs::read_to_string("/proc/net/dev").ok()?;
    let mut rx = 0u64;
    let mut tx = 0u64;
    for line in text.lines().skip(2) {
        let Some((iface, rest)) = line.split_once(':') else {
            continue;
        };
        let iface = iface.trim();
        if iface == "lo"
            || iface.starts_with("virbr")
            || iface.starts_with("docker")
            || iface.starts_with("veth")
            || iface.starts_with("br-")
        {
            continue;
        }
        let cols: Vec<u64> = rest
            .split_whitespace()
            .filter_map(|v| v.parse::<u64>().ok())
            .collect();
        if cols.len() >= 9 {
            rx = rx.saturating_add(cols[0]);
            tx = tx.saturating_add(cols[8]);
        }
    }
    Some((rx, tx))
}

fn read_f64_file(path: &Path) -> Option<f64> {
    fs::read_to_string(path).ok()?.trim().parse::<f64>().ok()
}

fn read_temp_c(path: &Path) -> Option<f64> {
    let raw = read_f64_file(path)?;
    if raw <= 0.0 {
        return None;
    }
    Some(if raw > 200.0 {
        (raw / 100.0).round() / 10.0
    } else {
        raw
    })
}

fn find_cpu_temp_path() -> Option<PathBuf> {
    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        for entry in entries.flatten() {
            let dir = entry.path();
            if let Ok(files) = fs::read_dir(&dir) {
                for f in files.flatten() {
                    let name = f.file_name();
                    let name = name.to_string_lossy();
                    if name.starts_with("temp") && name.ends_with("_label") {
                        let label = fs::read_to_string(f.path()).unwrap_or_default();
                        if label.contains("Package id 0")
                            || label.contains("Tctl")
                            || label.contains("Tdie")
                        {
                            let inp = dir.join(name.replace("_label", "_input"));
                            if inp.is_file() {
                                return Some(inp);
                            }
                        }
                    }
                }
            }
        }
    }
    let tz = PathBuf::from("/sys/class/thermal/thermal_zone0/temp");
    tz.is_file().then_some(tz)
}

fn find_cpu_max_ghz() -> f64 {
    let path = Path::new("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq");
    read_f64_file(path).map(|khz| khz / 1_000_000.0).unwrap_or(0.0)
}

fn find_cpu_freq_paths() -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if let Some(rest) = name.strip_prefix("cpu")
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
        {
            let freq = entry.path().join("cpufreq/scaling_cur_freq");
            if freq.is_file() {
                paths.push(freq);
            }
        }
    }
    paths.sort();
    paths
}

fn avg_khz_to_ghz(samples_khz: impl IntoIterator<Item = f64>) -> f64 {
    let mut sum = 0.0;
    let mut count = 0usize;
    for khz in samples_khz {
        if khz > 0.0 && khz.is_finite() {
            sum += khz;
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        (sum / count as f64) / 1_000_000.0
    }
}

fn read_cpu_avg_ghz(paths: &[PathBuf]) -> f64 {
    avg_khz_to_ghz(paths.iter().filter_map(|p| read_f64_file(p)))
}

fn mem_pair_mib(vram: Option<(f64, f64)>) -> (f64, f64) {
    let Some((used, total)) = vram else {
        return (0.0, 0.0);
    };
    if total <= 0.0 || !total.is_finite() || !used.is_finite() {
        return (0.0, 0.0);
    }
    let mib = 1024.0 * 1024.0;
    (used.max(0.0) / mib, total / mib)
}

fn read_mem_pair(used_path: Option<&Path>, total_path: Option<&Path>) -> Option<(f64, f64)> {
    let (Some(u), Some(t)) = (used_path, total_path) else {
        return None;
    };
    Some((read_f64_file(u)?, read_f64_file(t)?))
}

fn read_igpu_mem_mib(igpu: &AmdIgpuPaths) -> (f64, f64) {
    let vram = read_mem_pair(igpu.vram_used.as_deref(), igpu.vram_total.as_deref());
    mem_pair_mib(vram)
}

fn find_amd_igpu_paths() -> AmdIgpuPaths {
    let empty = || AmdIgpuPaths {
        busy: None,
        temp: None,
        vram_used: None,
        vram_total: None,
    };
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return empty();
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let dev = entry.path().join("device");
        let uevent = fs::read_to_string(dev.join("uevent")).unwrap_or_default();
        if uevent.contains("DRIVER=amdgpu") {
            let busy = dev.join("gpu_busy_percent");
            let mut temp = None;
            if let Ok(hwmons) = fs::read_dir(dev.join("hwmon")) {
                for hw in hwmons.flatten() {
                    let candidate = hw.path().join("temp1_input");
                    if candidate.is_file() {
                        temp = Some(candidate);
                        break;
                    }
                }
            }
            let file_opt = |f: &str| {
                let p = dev.join(f);
                p.is_file().then_some(p)
            };
            return AmdIgpuPaths {
                busy: busy.is_file().then_some(busy),
                temp,
                vram_used: file_opt("mem_info_vram_used"),
                vram_total: file_opt("mem_info_vram_total"),
            };
        }
    }
    empty()
}

fn find_nvidia_status_path() -> Option<PathBuf> {
    let entries = fs::read_dir("/sys/class/drm").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let dev = entry.path().join("device");
        let uevent = fs::read_to_string(dev.join("uevent")).unwrap_or_default();
        if uevent.contains("DRIVER=nvidia") {
            let st = dev.join("power/runtime_status");
            if st.is_file() {
                return Some(st);
            }
        }
    }
    None
}

fn find_power_paths() -> (Option<PathBuf>, Vec<PathBuf>) {
    let mut bat = None;
    let mut acs = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for entry in entries.flatten() {
            let p = entry.path();
            let ty = fs::read_to_string(p.join("type")).unwrap_or_default();
            let ty = ty.trim();
            if ty.eq_ignore_ascii_case("battery") && bat.is_none() {
                bat = Some(p);
            } else if ty.eq_ignore_ascii_case("mains") {
                let online = p.join("online");
                if online.is_file() {
                    acs.push(online);
                }
            }
        }
    }
    (bat, acs)
}

fn read_battery_watts(bat: &Path) -> f64 {
    if let Some(power_uw) = read_f64_file(&bat.join("power_now")) {
        return power_uw / 1_000_000.0;
    }
    let current_ua = read_f64_file(&bat.join("current_now")).unwrap_or(0.0);
    let voltage_uv = read_f64_file(&bat.join("voltage_now")).unwrap_or(0.0);
    (current_ua * voltage_uv) / 1_000_000_000_000.0
}

fn estimate_battery_times(bat: &Path, charging: bool, watts: f64) -> (u64, u64) {
    if watts <= 0.05 {
        return (0, 0);
    }
    // Prefer energy_now/energy_full (uWh), fall back to charge_* * voltage_now.
    let (now_wh, full_wh) = if let (Some(e_now), Some(e_full)) = (
        read_f64_file(&bat.join("energy_now")),
        read_f64_file(&bat.join("energy_full")),
    ) {
        (e_now / 1_000_000.0, e_full / 1_000_000.0)
    } else if let (Some(c_now), Some(c_full), Some(v_uv)) = (
        read_f64_file(&bat.join("charge_now")),
        read_f64_file(&bat.join("charge_full")),
        read_f64_file(&bat.join("voltage_now")),
    ) {
        let v = v_uv / 1_000_000.0;
        ((c_now / 1_000_000.0) * v, (c_full / 1_000_000.0) * v)
    } else {
        return (0, 0);
    };

    if charging {
        let rem_wh = (full_wh - now_wh).max(0.0);
        let secs = ((rem_wh / watts) * 3600.0).round() as u64;
        (secs, 0)
    } else {
        let secs = ((now_wh.max(0.0) / watts) * 3600.0).round() as u64;
        (0, secs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_speed_strict_bits_units() {
        assert_eq!(format_speed_bps(0.0), "0 Kbps");
        assert_eq!(format_speed_bps(50_000.0), "400 Kbps");
        assert_eq!(format_speed_bps(125_000.0), "1.0 Mbps");
        assert_eq!(format_speed_bps(1_550_000.0), "12.4 Mbps");
        assert_eq!(format_speed_compact_bps(0.0), "0 Kb");
        assert_eq!(format_speed_compact_bps(50_000.0), "400 Kb");
        assert_eq!(format_speed_compact_bps(1_550_000.0), "12.4 Mb");
    }

    #[test]
    fn battery_severity_is_reversed() {
        assert_eq!(battery_severity(0.10), Severity::Critical);
        assert_eq!(battery_severity(0.30), Severity::Critical);
        assert_eq!(battery_severity(0.31), Severity::Warning);
        assert_eq!(battery_severity(0.60), Severity::Warning);
        assert_eq!(battery_severity(0.61), Severity::Normal);
        assert_eq!(battery_severity(1.00), Severity::Normal);
    }

    #[test]
    fn battery_sublabel_covers_all_states() {
        assert_eq!(
            build_battery_sublabel(true, true, false, true, 9.3, 19 * 60, 0),
            "Full in 19m · +9.3W in"
        );
        assert_eq!(
            build_battery_sublabel(true, false, false, false, 14.2, 0, 3 * 3600 + 15 * 60),
            "3h 15m left · 14.2W out"
        );
        assert_eq!(
            build_battery_sublabel(true, false, true, true, 0.0, 0, 0),
            "Full · Plugged in"
        );
        assert_eq!(
            build_battery_sublabel(true, false, true, false, 0.0, 0, 0),
            "Full"
        );
    }

    #[test]
    fn dgpu_sublabel_handles_sleep() {
        assert_eq!(
            build_dgpu_sublabel(true, true, 0.0, 6144.0, 0.0),
            "Sleeping"
        );
        assert_eq!(
            build_dgpu_sublabel(true, false, 102.4, 6144.0, 43.0),
            "0.1 / 6.0 GB · 43°C"
        );
    }

    #[test]
    fn cpu_avg_ghz_ignores_invalid_samples() {
        assert_eq!(avg_khz_to_ghz([]), 0.0);
        assert_eq!(avg_khz_to_ghz([0.0, -100.0]), 0.0);
        let avg = avg_khz_to_ghz([3_000_000.0, 4_000_000.0, 0.0]);
        assert!((avg - 3.5).abs() < 1e-6);
    }

    #[test]
    fn igpu_mem_reads_dedicated_vram_only() {
        let mib = 1024.0 * 1024.0;
        let (used, total) = mem_pair_mib(Some((463.0 * mib, 512.0 * mib)));
        assert!((used - 463.0).abs() < 1e-6);
        assert!((total - 512.0).abs() < 1e-6);
        assert_eq!(mem_pair_mib(None), (0.0, 0.0));
        assert_eq!(mem_pair_mib(Some((100.0, 0.0))), (0.0, 0.0));
    }
}
