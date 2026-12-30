use std::env;
use std::f32::consts::TAU;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::schema::{SoundPlayer, SoundsConfig, expand_tilde_path};

pub const WAV_SAMPLE_RATE: u32 = 44_100;
const WAV_CHANNELS: u16 = 1;
const WAV_BITS_PER_SAMPLE: u16 = 16;

static WAV_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns `$XDG_CACHE_HOME/hyprlithic-dock/sounds` (or `~/.cache/hyprlithic-dock/sounds`).
pub fn default_sound_cache_dir() -> PathBuf {
    let base = env::var_os("XDG_CACHE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("hyprlithic-dock").join("sounds")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SoundEvent {
    Poof,
    TrashMove,
    TrashEmpty,
    Bounce,
    Minimize,
    Restore,
}

impl SoundEvent {
    pub const ALL: [SoundEvent; 6] = [
        Self::Poof,
        Self::TrashMove,
        Self::TrashEmpty,
        Self::Bounce,
        Self::Minimize,
        Self::Restore,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Poof => "poof",
            Self::TrashMove => "trash_move",
            Self::TrashEmpty => "trash_empty",
            Self::Bounce => "bounce",
            Self::Minimize => "minimize",
            Self::Restore => "restore",
        }
    }

    pub const fn filename(self) -> &'static str {
        match self {
            Self::Poof => "poof.wav",
            Self::TrashMove => "trash_move.wav",
            Self::TrashEmpty => "trash_empty.wav",
            Self::Bounce => "bounce.wav",
            Self::Minimize => "minimize.wav",
            Self::Restore => "restore.wav",
        }
    }
}

/// Non-blocking sound player with lazy synthesized PCM WAV caching.
///
/// Creating a `SoundEngine` performs no disk I/O; default WAV assets are only
/// written to `cache_dir` the first time an event without an existing custom
/// override is actually requested.
#[derive(Debug, Clone)]
pub struct SoundEngine {
    cache_dir: PathBuf,
}

impl SoundEngine {
    pub fn new(cache_dir: impl Into<PathBuf>) -> Self {
        Self {
            cache_dir: cache_dir.into(),
        }
    }

    pub fn with_default_cache() -> Self {
        Self::new(default_sound_cache_dir())
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    /// Resolves the audio file for `event`: returns the custom override if set
    /// and existing as a file, otherwise lazily generates and returns the cached
    /// synthesized PCM WAV default.
    pub fn resolve_path(&self, event: SoundEvent, config: &SoundsConfig) -> io::Result<PathBuf> {
        if let Some(custom) = config.override_for(event) {
            let expanded = expand_tilde_path(custom);
            if expanded.is_file() {
                return Ok(expanded);
            }
        }
        self.ensure_default_wav(event)
    }

    /// Ensures the synthesized default WAV for `event` exists in `cache_dir`.
    pub fn ensure_default_wav(&self, event: SoundEvent) -> io::Result<PathBuf> {
        let target = self.cache_dir.join(event.filename());
        if target.is_file() {
            return Ok(target);
        }
        fs::create_dir_all(&self.cache_dir)?;
        let wav = synthesize_wav(event);

        let (tmp, mut file) = loop {
            let seq = WAV_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let candidate = self
                .cache_dir
                .join(format!(".{}.{}.{seq}.tmp", event.filename(), std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&candidate) {
                Ok(file) => break (candidate, file),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        };

        let result = (|| -> io::Result<()> {
            file.write_all(&wav)?;
            drop(file);
            fs::rename(&tmp, &target)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
            // If another thread/process beat us to creating the file, reuse it.
            if target.is_file() {
                return Ok(target);
            }
        }
        result?;
        Ok(target)
    }

    /// Plays `event` detached without blocking or polling. Respects `enabled` and `volume`.
    pub fn play(&self, event: SoundEvent, config: &SoundsConfig) {
        if !config.enabled {
            return;
        }
        let volume = if config.volume.is_finite() {
            config.volume.clamp(0.0, 1.0)
        } else {
            return;
        };
        if volume <= 0.0 {
            return;
        }
        let Ok(path) = self.resolve_path(event, config) else {
            return;
        };
        spawn_detached(config.player, &path, volume);
    }
}

fn spawn_detached(player: SoundPlayer, path: &Path, volume: f32) {
    let spawned = match player {
        SoundPlayer::PwPlay => spawn_pw_play(path, volume),
        SoundPlayer::Paplay => spawn_paplay(path, volume),
        SoundPlayer::Auto => match spawn_pw_play(path, volume) {
            Ok(child) => Ok(child),
            Err(err) if err.kind() == io::ErrorKind::NotFound => spawn_paplay(path, volume),
            Err(err) => Err(err),
        },
    };
    if let Ok(mut child) = spawned {
        // Reap asynchronously so long-running sessions never accumulate zombies.
        let _ = std::thread::Builder::new()
            .name("dock-snd-reap".into())
            .spawn(move || {
                let _ = child.wait();
            });
    }
}

fn spawn_pw_play(path: &Path, volume: f32) -> io::Result<std::process::Child> {
    Command::new("pw-play")
        .arg("--media-role=Event")
        .arg(format!("--volume={volume:.3}"))
        .arg("--")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

fn spawn_paplay(path: &Path, volume: f32) -> io::Result<std::process::Child> {
    let pa_vol = (volume * 65_536.0).round().clamp(0.0, 65_536.0) as u32;
    Command::new("paplay")
        .arg(format!("--volume={pa_vol}"))
        .arg("--")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

/// Synthesizes a subtle 16-bit mono 44.1 kHz PCM WAV file for `event`.
pub fn synthesize_wav(event: SoundEvent) -> Vec<u8> {
    let samples = match event {
        SoundEvent::Poof => synth_poof(),
        SoundEvent::TrashMove => synth_trash_move(),
        SoundEvent::TrashEmpty => synth_trash_empty(),
        SoundEvent::Bounce => synth_bounce(),
        SoundEvent::Minimize => synth_sweep(740.0, 260.0, 0.20, 0.30),
        SoundEvent::Restore => synth_sweep(260.0, 740.0, 0.20, 0.28),
    };
    encode_pcm16_wav(&samples, WAV_SAMPLE_RATE)
}

fn encode_pcm16_wav(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let byte_rate = sample_rate * WAV_CHANNELS as u32 * (WAV_BITS_PER_SAMPLE / 8) as u32;
    let block_align = WAV_CHANNELS * (WAV_BITS_PER_SAMPLE / 8);

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // linear PCM
    out.extend_from_slice(&WAV_CHANNELS.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&WAV_BITS_PER_SAMPLE.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

fn to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16
}

struct Xorshift64(u64);

impl Xorshift64 {
    fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        // Map top 24 bits into [-1.0, 1.0].
        let u = (x >> 40) as f32 / ((1u32 << 24) - 1) as f32;
        u * 2.0 - 1.0
    }
}

fn synth_poof() -> Vec<i16> {
    let n = (WAV_SAMPLE_RATE as f32 * 0.18) as usize;
    let mut rng = Xorshift64(0x9E37_79B9_7F4A_7C15);
    let mut lp = 0.0f32;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / n as f32;
        let noise = rng.next_f32();
        let cutoff = 0.34 - 0.24 * t;
        lp += cutoff * (noise - lp);
        let attack = (t / 0.08).min(1.0);
        let decay = (1.0 - t).powf(1.8);
        samples.push(to_i16(lp * attack * decay * 0.72));
    }
    samples
}

fn synth_trash_move() -> Vec<i16> {
    let n = (WAV_SAMPLE_RATE as f32 * 0.14) as usize;
    let mut rng = Xorshift64(0xD1B5_4A32_D192_ED03);
    let mut lp = 0.0f32;
    let mut phase = 0.0f32;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / n as f32;
        let sec = i as f32 / WAV_SAMPLE_RATE as f32;
        let freq = 220.0 - 125.0 * t;
        phase += TAU * freq / WAV_SAMPLE_RATE as f32;
        let thud = phase.sin() * (-(sec * 34.0)).exp() * 0.38;

        let noise = rng.next_f32();
        lp += 0.28 * (noise - lp);
        let rustle = (noise - lp) * (-(sec * 24.0)).exp() * (t / 0.05).min(1.0) * 0.34;
        samples.push(to_i16(thud + rustle));
    }
    samples
}

fn synth_trash_empty() -> Vec<i16> {
    let n = (WAV_SAMPLE_RATE as f32 * 0.32) as usize;
    let mut rng = Xorshift64(0x517C_C1B7_2722_0A95);
    let mut lp = 0.0f32;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / n as f32;
        let noise = rng.next_f32();
        let cutoff = 0.22 + 0.16 * (1.0 - t);
        lp += cutoff * (noise - lp);
        let hp = noise - lp;

        // Two overlapping gentle paper-crumple bursts.
        let b1 = (-(t - 0.14).powi(2) / 0.008).exp();
        let b2 = 0.72 * (-(t - 0.42).powi(2) / 0.018).exp();
        let tail = (1.0 - t).min(1.0).max(0.0);
        let env = (b1 + b2) * tail.sqrt();
        samples.push(to_i16(hp * env * 0.42));
    }
    samples
}

fn synth_bounce() -> Vec<i16> {
    let n = (WAV_SAMPLE_RATE as f32 * 0.11) as usize;
    let mut phase = 0.0f32;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / n as f32;
        let sec = i as f32 / WAV_SAMPLE_RATE as f32;
        let freq = 320.0 - 180.0 * t.sqrt();
        phase += TAU * freq / WAV_SAMPLE_RATE as f32;
        let attack = (t / 0.04).min(1.0);
        let env = attack * (-(sec * 36.0)).exp();
        let tone = phase.sin() + 0.18 * (2.0 * phase).sin();
        samples.push(to_i16(tone * env * 0.34));
    }
    samples
}

fn synth_sweep(start_hz: f32, end_hz: f32, duration_secs: f32, amp: f32) -> Vec<i16> {
    let n = (WAV_SAMPLE_RATE as f32 * duration_secs) as usize;
    let mut phase = 0.0f32;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / n as f32;
        let ratio = end_hz / start_hz;
        let freq = start_hz * ratio.powf(t);
        phase += TAU * freq / WAV_SAMPLE_RATE as f32;
        let env = (std::f32::consts::PI * t).sin().powf(1.3);
        let tone = phase.sin() + 0.15 * (2.0 * phase).sin();
        samples.push(to_i16(tone * env * amp));
    }
    samples
}
