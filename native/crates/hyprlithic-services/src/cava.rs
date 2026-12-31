use crate::util::{atomic_write_file, command_exists, xdg_runtime_dir};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

pub const DEFAULT_BANDS: usize = 50;
pub const MAX_BANDS: usize = 52;
pub const DEFAULT_ASCII_MAX: f32 = 1000.0;

/// Renders the `cava` configuration matching `spec-sys.md` (`raw_output_config.txt`).
pub fn render_cava_config(bands: usize, framerate: u32, noise_reduction: u32) -> String {
    let clamped_bands = bands.clamp(4, MAX_BANDS);
    format!(
        "[general]\n\
         framerate = {framerate}\n\
         autosens = 1\n\
         bars = {clamped_bands}\n\
         \n\
         [input]\n\
         method = pulse\n\
         source = auto\n\
         \n\
         [output]\n\
         method = raw\n\
         raw_target = /dev/stdout\n\
         data_format = ascii\n\
         ascii_max_range = 1000\n\
         channels = mono\n\
         mono_option = average\n\
         \n\
         [smoothing]\n\
         noise_reduction = {noise_reduction}\n"
    )
}

/// Parses one semicolon-delimited `cava` ASCII frame into normalized `[0.0, 1.0]` band values.
pub fn parse_cava_ascii_line(line: &str, max_value: f32, expected_bands: usize) -> Option<Vec<f32>> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let denom = max_value.max(1.0);
    let mut vals = Vec::with_capacity(expected_bands);
    for token in trimmed.split(';') {
        let tok = token.trim();
        if tok.is_empty() {
            continue;
        }
        let v = tok.parse::<f32>().ok()?;
        vals.push((v / denom).clamp(0.0, 1.0));
    }
    if vals.is_empty() {
        return None;
    }
    vals.truncate(MAX_BANDS);
    Some(vals)
}

/// Applies the 3-tap `[0.2, 0.6, 0.2]` spatial smoothing used by `VisualizerWidget`.
pub fn smooth_3tap(input: &[f32]) -> Vec<f32> {
    if input.len() < 3 {
        return input.to_vec();
    }
    let mut out = vec![0.0; input.len()];
    out[0] = input[0] * 0.8 + input[1] * 0.2;
    for i in 1..input.len() - 1 {
        out[i] = input[i - 1] * 0.2 + input[i] * 0.6 + input[i + 1] * 0.2;
    }
    let last = input.len() - 1;
    out[last] = input[last - 1] * 0.2 + input[last] * 0.8;
    out
}

/// Envelope physics matching `VisualizerEngine.qml` in `spec-sys.md`.
#[derive(Debug, Clone)]
pub struct VisualizerEnvelope {
    pub bands: Vec<f32>,
    pub peaks: Vec<f32>,
    peak_hold_timers: Vec<f32>,
    pub bass: f32,
    bass_avg: f32,
    pub fade: f32,
    pub active: bool,
}

impl Default for VisualizerEnvelope {
    fn default() -> Self {
        Self::new(DEFAULT_BANDS)
    }
}

impl VisualizerEnvelope {
    pub fn new(band_count: usize) -> Self {
        let n = band_count.clamp(1, MAX_BANDS);
        Self {
            bands: vec![0.0; n],
            peaks: vec![0.0; n],
            peak_hold_timers: vec![0.0; n],
            bass: 0.0,
            bass_avg: 0.0,
            fade: 0.0,
            active: false,
        }
    }

    /// Advances envelope attack/release, peak-hold, bass beat pulse, and silence fade.
    /// Returns `true` while animation should continue; `false` when settled at zero CPU.
    pub fn step(&mut self, targets: &[f32], playing: bool, dt_secs: f32) -> bool {
        let dt = dt_secs.clamp(0.0, 0.1);
        let n = self.bands.len();

        let target_fade = if playing { 1.0 } else { 0.0 };
        let fade_rate = if playing { 4.0 } else { 1.5 };
        self.fade += (target_fade - self.fade) * (dt * fade_rate).clamp(0.0, 1.0);

        for i in 0..n {
            let scale = if playing { 1.0 } else { 0.0 };
            let t = targets.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0) * scale;
            let cur = self.bands[i];
            let rate = if t > cur { 18.0 } else { 5.0 };
            let next = (cur + (t - cur) * (dt * rate).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            self.bands[i] = next;

            if next >= self.peaks[i] {
                self.peaks[i] = next;
                self.peak_hold_timers[i] = 0.35;
            } else if self.peak_hold_timers[i] > 0.0 {
                self.peak_hold_timers[i] = (self.peak_hold_timers[i] - dt).max(0.0);
            } else {
                self.peaks[i] = (self.peaks[i] - 0.45 * dt).max(next);
            }
        }

        let bass_end = n.min(4);
        let bass_now = if bass_end > 0 {
            self.bands[..bass_end].iter().sum::<f32>() / bass_end as f32
        } else {
            0.0
        };
        self.bass_avg = self.bass_avg * 0.92 + bass_now * 0.08;
        if bass_now > self.bass_avg * 1.3 + 0.04 && bass_now > 0.25 {
            self.bass = self.bass.max(bass_now);
        } else {
            self.bass *= (-dt * 5.0).exp();
        }

        self.active = playing || self.fade >= 0.002 || self.bands.iter().any(|&v| v > 0.002);
        self.active
    }
}

/// On-demand, refcounted `cava` pipe reader. Spawns zero processes/threads when hidden.
pub struct CavaService {
    bands: usize,
    framerate: u32,
    noise_reduction: u32,
    consumers: usize,
    latest: Arc<Mutex<Vec<f32>>>,
    stop_flag: Arc<AtomicBool>,
    child: Option<Arc<Mutex<Child>>>,
    reader_thread: Option<JoinHandle<()>>,
    config_path: Option<PathBuf>,
}

impl CavaService {
    pub fn new(bands: usize) -> Self {
        let clamped = bands.clamp(4, MAX_BANDS);
        Self {
            bands: clamped,
            framerate: 60,
            noise_reduction: 20,
            consumers: 0,
            latest: Arc::new(Mutex::new(vec![0.0; clamped])),
            stop_flag: Arc::new(AtomicBool::new(false)),
            child: None,
            reader_thread: None,
            config_path: None,
        }
    }

    pub fn is_available() -> bool {
        command_exists("cava")
    }

    pub fn is_running(&self) -> bool {
        self.reader_thread.is_some()
    }

    pub fn consumer_count(&self) -> usize {
        self.consumers
    }

    /// Registers a visible visualizer consumer; starts `cava` on the 0 -> 1 transition.
    pub fn acquire(&mut self) -> Result<(), String> {
        self.consumers += 1;
        if self.consumers == 1
            && let Err(e) = self.start_proc()
        {
            self.consumers = 0;
            return Err(e);
        }
        Ok(())
    }

    /// Releases a visualizer consumer; stops `cava` completely on the 1 -> 0 transition.
    pub fn release(&mut self) {
        if self.consumers == 0 {
            return;
        }
        self.consumers -= 1;
        if self.consumers == 0 {
            self.stop_proc();
        }
    }

    /// Convenience toggle for a single visualizer owner.
    pub fn set_visible(&mut self, visible: bool) -> Result<(), String> {
        if visible && self.consumers == 0 {
            self.acquire()
        } else if !visible && self.consumers > 0 {
            self.consumers = 0;
            self.stop_proc();
            Ok(())
        } else {
            Ok(())
        }
    }

    /// Returns a snapshot of the most recent normalized FFT bands.
    pub fn snapshot(&self) -> Vec<f32> {
        self.latest
            .lock()
            .map(|v| v.clone())
            .unwrap_or_else(|_| vec![0.0; self.bands])
    }

    fn start_proc(&mut self) -> Result<(), String> {
        if !Self::is_available() {
            return Err("cava binary not found in PATH".to_string());
        }
        let cfg_path = xdg_runtime_dir().join(format!("hyprlithic-cava-{}.conf", std::process::id()));
        let cfg = render_cava_config(self.bands, self.framerate, self.noise_reduction);
        atomic_write_file(&cfg_path, cfg.as_bytes(), 0o600)
            .map_err(|e| format!("failed to write cava config: {e}"))?;

        let mut child = Command::new("cava")
            .args(["-p", &cfg_path.to_string_lossy()])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| {
                let _ = fs::remove_file(&cfg_path);
                format!("failed to spawn cava: {e}")
            })?;

        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&cfg_path);
            return Err("cava stdout unavailable".to_string());
        };

        self.stop_flag.store(false, Ordering::SeqCst);
        let stop = Arc::clone(&self.stop_flag);
        let latest = Arc::clone(&self.latest);
        let bands = self.bands;

        let handle = thread::Builder::new()
            .name("hl-cava-reader".into())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(line) = line else {
                        break;
                    };
                    if let Some(parsed) = parse_cava_ascii_line(&line, DEFAULT_ASCII_MAX, bands)
                        && let Ok(mut guard) = latest.lock()
                    {
                        *guard = parsed;
                    }
                }
            })
            .map_err(|e| format!("failed to spawn cava reader thread: {e}"))?;

        self.child = Some(Arc::new(Mutex::new(child)));
        self.reader_thread = Some(handle);
        self.config_path = Some(cfg_path);
        Ok(())
    }

    fn stop_proc(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(child_arc) = self.child.take()
            && let Ok(mut child) = child_arc.lock()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(handle) = self.reader_thread.take() {
            let _ = handle.join();
        }
        if let Some(cfg) = self.config_path.take() {
            let _ = fs::remove_file(cfg);
        }
        if let Ok(mut guard) = self.latest.lock() {
            guard.fill(0.0);
        }
    }
}

impl Drop for CavaService {
    fn drop(&mut self) {
        self.stop_proc();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cava_ascii_and_smooths() {
        let parsed = parse_cava_ascii_line("0;500;1000;1500;", 1000.0, 4).expect("parse");
        assert_eq!(parsed, vec![0.0, 0.5, 1.0, 1.0]);
        let smoothed = smooth_3tap(&[0.0, 1.0, 0.0]);
        assert!((smoothed[1] - 0.6).abs() < 1e-5);
    }

    #[test]
    fn envelope_attack_peak_hold_and_idle_settle() {
        let mut env = VisualizerEnvelope::new(8);
        let loud = vec![0.9; 8];
        assert!(env.step(&loud, true, 0.05));
        assert!(env.bands[0] > 0.5);
        assert!(env.bass > 0.5);

        let silent = vec![0.0; 8];
        let mut active = true;
        for _ in 0..200 {
            active = env.step(&silent, false, 0.05);
            if !active {
                break;
            }
        }
        assert!(!active);
    }

    #[test]
    fn cava_service_starts_idle() {
        let svc = CavaService::new(50);
        assert!(!svc.is_running());
        assert_eq!(svc.consumer_count(), 0);
        assert_eq!(svc.snapshot().len(), 50);
        assert!(render_cava_config(50, 60, 20).contains("bars = 50"));
    }
}
