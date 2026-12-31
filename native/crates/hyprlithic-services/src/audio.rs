use crate::util::{command_exists, run_cmd_timeout};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

const CMD_TIMEOUT: Duration = Duration::from_secs(3);
pub const HARD_MAX_VOLUME: f64 = 2.0;

/// PipeWire node summary extracted from `pw-dump`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioNode {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub media_class: String,
    pub app_name: String,
    pub volume: f64,
    pub muted: bool,
    pub state: String,
    pub is_default: bool,
}

/// Active media capture privacy state matching `spec-sys.md` (`Privacy`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyState {
    pub mic_active: bool,
    pub cam_active: bool,
    pub screen_sharing: bool,
    pub mic_apps: Vec<String>,
    pub cam_apps: Vec<String>,
    pub screen_share_apps: Vec<String>,
}

/// Complete PipeWire audio & privacy snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioSnapshot {
    pub ready: bool,
    pub default_sink: Option<AudioNode>,
    pub default_source: Option<AudioNode>,
    pub sinks: Vec<AudioNode>,
    pub sources: Vec<AudioNode>,
    pub output_app_nodes: Vec<AudioNode>,
    pub input_app_nodes: Vec<AudioNode>,
    pub video_sources: Vec<AudioNode>,
    pub privacy: PrivacyState,
    pub hard_max_value: f64,
}

impl Default for AudioSnapshot {
    fn default() -> Self {
        Self {
            ready: false,
            default_sink: None,
            default_source: None,
            sinks: Vec::new(),
            sources: Vec::new(),
            output_app_nodes: Vec::new(),
            input_app_nodes: Vec::new(),
            video_sources: Vec::new(),
            privacy: PrivacyState::default(),
            hard_max_value: HARD_MAX_VOLUME,
        }
    }
}

/// Volume spike protection matching `audio.protection.*` in `spec-sys.md`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AudioProtection {
    pub enable: bool,
    pub max_allowed: f64,
    pub max_allowed_increase: f64,
    pub hard_max_value: f64,
}

impl Default for AudioProtection {
    fn default() -> Self {
        Self {
            enable: true,
            max_allowed: 0.99,
            max_allowed_increase: 0.10,
            hard_max_value: HARD_MAX_VOLUME,
        }
    }
}

impl AudioProtection {
    /// Clamps `target` and returns an optional warning string if protection triggered.
    pub fn check_and_clamp(&self, previous: f64, target: f64) -> (f64, Option<String>) {
        let clamped_hard = target.clamp(0.0, self.hard_max_value);
        if !self.enable {
            return (clamped_hard, None);
        }
        if clamped_hard > self.max_allowed {
            let safe = self.max_allowed.min(self.hard_max_value);
            return (
                safe,
                Some(format!(
                    "Volume clamped to {}% (safety limit)",
                    (safe * 100.0).round() as u32
                )),
            );
        }
        if clamped_hard - previous > self.max_allowed_increase {
            let safe = (previous + self.max_allowed_increase).min(self.max_allowed);
            return (
                safe,
                Some(format!(
                    "Sudden volume jump limited to {}%",
                    (safe * 100.0).round() as u32
                )),
            );
        }
        (clamped_hard, None)
    }
}

/// Computes next volume using `spec-sys.md` step rule (`0.01` below `0.1`, else `0.02`).
pub fn volume_step(current: f64, increase: bool) -> f64 {
    let step = if current < 0.1 || (!increase && current <= 0.1) {
        0.01
    } else {
        0.02
    };
    let next = if increase {
        current + step
    } else {
        current - step
    };
    ((next * 100.0).round() / 100.0).clamp(0.0, HARD_MAX_VOLUME)
}

/// Parses `wpctl get-volume @DEFAULT_AUDIO_SINK@` output (`"Volume: 0.40 [MUTED]"`).
pub fn parse_wpctl_volume(stdout: &str) -> Option<(f64, bool)> {
    let line = stdout.lines().next()?.trim();
    let rest = line.strip_prefix("Volume:")?.trim();
    let vol_str = rest.split_whitespace().next()?;
    let vol = vol_str.parse::<f64>().ok()?;
    let muted = rest.contains("[MUTED]");
    Some((vol.clamp(0.0, HARD_MAX_VOLUME), muted))
}

/// Parses `pw-dump` JSON into audio nodes, defaults, and privacy mic/cam/screen-share flags.
pub fn parse_pw_dump(json: &str) -> Result<AudioSnapshot, String> {
    let values: Vec<Value> =
        serde_json::from_str(json).map_err(|e| format!("failed to parse pw-dump JSON: {e}"))?;

    let mut default_sink_name: Option<String> = None;
    let mut default_source_name: Option<String> = None;
    let mut nodes: HashMap<u32, AudioNode> = HashMap::new();
    let mut links: Vec<(u32, u32, String)> = Vec::new();

    for obj in &values {
        let obj_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
        match obj_type {
            "PipeWire:Interface:Metadata" => {
                if let Some(meta) = obj.get("metadata").and_then(Value::as_array) {
                    for entry in meta {
                        let key = entry.get("key").and_then(Value::as_str).unwrap_or("");
                        let val_name = entry
                            .get("value")
                            .and_then(|v| v.get("name"))
                            .and_then(Value::as_str);
                        if key == "default.audio.sink"
                            && let Some(n) = val_name
                        {
                            default_sink_name = Some(n.to_string());
                        } else if key == "default.audio.source"
                            && let Some(n) = val_name
                        {
                            default_source_name = Some(n.to_string());
                        }
                    }
                }
            }
            "PipeWire:Interface:Node" => {
                let Some(id) = obj.get("id").and_then(Value::as_u64).map(|v| v as u32) else {
                    continue;
                };
                let info = obj.get("info").unwrap_or(&Value::Null);
                let props = info.get("props").unwrap_or(&Value::Null);
                let media_class = props
                    .get("media.class")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if media_class.is_empty() {
                    continue;
                }
                let name = props
                    .get("node.name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let description = props
                    .get("node.description")
                    .or_else(|| props.get("node.nick"))
                    .or_else(|| props.get("application.name"))
                    .and_then(Value::as_str)
                    .unwrap_or(&name)
                    .to_string();
                let app_name = props
                    .get("application.name")
                    .or_else(|| props.get("node.description"))
                    .and_then(Value::as_str)
                    .unwrap_or(&name)
                    .to_string();
                let state = info
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("suspended")
                    .to_string();
                let (volume, muted) = extract_node_volume_mute(info);
                nodes.insert(
                    id,
                    AudioNode {
                        id,
                        name,
                        description,
                        media_class,
                        app_name,
                        volume,
                        muted,
                        state,
                        is_default: false,
                    },
                );
            }
            "PipeWire:Interface:Link" => {
                let info = obj.get("info").unwrap_or(&Value::Null);
                let out_id = info.get("output-node-id").and_then(Value::as_u64).map(|v| v as u32);
                let in_id = info.get("input-node-id").and_then(Value::as_u64).map(|v| v as u32);
                let state = info
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if let (Some(o), Some(i)) = (out_id, in_id) {
                    links.push((o, i, state));
                }
            }
            _ => {}
        }
    }

    let mut snap = AudioSnapshot {
        ready: true,
        hard_max_value: HARD_MAX_VOLUME,
        ..AudioSnapshot::default()
    };

    for mut node in nodes.values().cloned() {
        match node.media_class.as_str() {
            "Audio/Sink" => {
                if default_sink_name.as_deref() == Some(node.name.as_str()) {
                    node.is_default = true;
                    snap.default_sink = Some(node.clone());
                }
                snap.sinks.push(node);
            }
            "Audio/Source" => {
                if default_source_name.as_deref() == Some(node.name.as_str()) {
                    node.is_default = true;
                    snap.default_source = Some(node.clone());
                }
                snap.sources.push(node);
            }
            "Stream/Output/Audio" => snap.output_app_nodes.push(node),
            "Stream/Input/Audio" => snap.input_app_nodes.push(node),
            "Video/Source" => snap.video_sources.push(node),
            _ => {}
        }
    }

    if snap.default_sink.is_none()
        && let Some(first) = snap.sinks.first_mut()
    {
        first.is_default = true;
        snap.default_sink = Some(first.clone());
    }
    if snap.default_source.is_none()
        && let Some(first) = snap.sources.first_mut()
    {
        first.is_default = true;
        snap.default_source = Some(first.clone());
    }

    snap.sinks.sort_by_key(|n| n.id);
    snap.sources.sort_by_key(|n| n.id);
    snap.output_app_nodes.sort_by_key(|n| n.id);
    snap.input_app_nodes.sort_by_key(|n| n.id);
    snap.video_sources.sort_by_key(|n| n.id);

    // Privacy detection across active/running links.
    let mut mic_apps = BTreeSet::new();
    let mut cam_apps = BTreeSet::new();
    let mut screen_apps = BTreeSet::new();

    for (out_id, in_id, link_state) in &links {
        let is_live = matches!(link_state.as_str(), "active" | "paused");
        if !is_live {
            continue;
        }
        let Some(src) = nodes.get(out_id) else {
            continue;
        };
        let Some(dst) = nodes.get(in_id) else {
            continue;
        };
        if src.media_class == "Audio/Source" && dst.media_class == "Stream/Input/Audio" {
            mic_apps.insert(dst.app_name.clone());
        } else if src.media_class == "Video/Source" {
            let src_low = src.name.to_ascii_lowercase();
            let dst_low = dst.name.to_ascii_lowercase();
            let is_screen = src_low.contains("screen")
                || src_low.contains("portal")
                || src_low.contains("screencast")
                || src_low.contains("xdp")
                || dst_low.contains("screen");
            if is_screen {
                screen_apps.insert(dst.app_name.clone());
            } else {
                cam_apps.insert(dst.app_name.clone());
            }
        }
    }

    // Fallback: some compositors expose running Video/Source nodes directly during screen sharing.
    for vnode in &snap.video_sources {
        if vnode.state == "running" {
            let low = vnode.name.to_ascii_lowercase();
            if low.contains("screen") || low.contains("portal") || low.contains("screencast") {
                if screen_apps.is_empty() {
                    screen_apps.insert(vnode.description.clone());
                }
            } else if cam_apps.is_empty() {
                cam_apps.insert(vnode.description.clone());
            }
        }
    }

    snap.privacy = PrivacyState {
        mic_active: !mic_apps.is_empty(),
        cam_active: !cam_apps.is_empty(),
        screen_sharing: !screen_apps.is_empty(),
        mic_apps: mic_apps.into_iter().collect(),
        cam_apps: cam_apps.into_iter().collect(),
        screen_share_apps: screen_apps.into_iter().collect(),
    };

    Ok(snap)
}

fn extract_node_volume_mute(info: &Value) -> (f64, bool) {
    let props = info
        .get("params")
        .and_then(|p| p.get("Props"))
        .and_then(Value::as_array);
    let Some(props) = props else {
        return (1.0, false);
    };
    let mut vol = 1.0_f64;
    let mut muted = false;
    for entry in props {
        if let Some(m) = entry.get("mute").and_then(Value::as_bool) {
            muted = m;
        }
        if let Some(vols) = entry.get("channelVolumes").and_then(Value::as_array)
            && !vols.is_empty()
        {
            let avg: f64 = vols.iter().filter_map(Value::as_f64).sum::<f64>() / vols.len() as f64;
            // PipeWire stores cubic linear gain; perceptual volume is cbrt(gain).
            vol = avg.max(0.0).cbrt().clamp(0.0, HARD_MAX_VOLUME);
        } else if let Some(v) = entry.get("volume").and_then(Value::as_f64) {
            vol = v.clamp(0.0, HARD_MAX_VOLUME);
        }
    }
    (vol, muted)
}

/// PipeWire controller backed by bounded `wpctl` and `pw-dump` subprocesses.
#[derive(Debug, Clone)]
pub struct AudioService {
    pub protection: AudioProtection,
}

impl Default for AudioService {
    fn default() -> Self {
        Self {
            protection: AudioProtection::default(),
        }
    }
}

impl AudioService {
    pub fn is_available() -> bool {
        command_exists("wpctl") && command_exists("pw-dump")
    }

    pub fn refresh_snapshot(&self) -> Result<AudioSnapshot, String> {
        let dump = run_cmd_timeout("pw-dump", &[], None, CMD_TIMEOUT)?;
        if !dump.success {
            return Err(format!("pw-dump failed: {}", dump.stderr.trim()));
        }
        let mut snap = parse_pw_dump(&dump.stdout)?;
        if let Ok((v, m)) = self.get_default_sink_volume()
            && let Some(ref mut sink) = snap.default_sink
        {
            sink.volume = v;
            sink.muted = m;
        }
        if let Ok((v, m)) = self.get_default_source_volume()
            && let Some(ref mut source) = snap.default_source
        {
            source.volume = v;
            source.muted = m;
        }
        Ok(snap)
    }

    pub fn get_default_sink_volume(&self) -> Result<(f64, bool), String> {
        let out = run_cmd_timeout("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"], None, CMD_TIMEOUT)?;
        parse_wpctl_volume(&out.stdout)
            .ok_or_else(|| format!("failed to parse wpctl sink volume: '{}'", out.stdout.trim()))
    }

    pub fn get_default_source_volume(&self) -> Result<(f64, bool), String> {
        let out = run_cmd_timeout(
            "wpctl",
            &["get-volume", "@DEFAULT_AUDIO_SOURCE@"],
            None,
            CMD_TIMEOUT,
        )?;
        parse_wpctl_volume(&out.stdout)
            .ok_or_else(|| format!("failed to parse wpctl source volume: '{}'", out.stdout.trim()))
    }

    pub fn set_sink_volume(&self, target: &str, volume: f64) -> Result<(f64, Option<String>), String> {
        let prev = if target == "@DEFAULT_AUDIO_SINK@" {
            self.get_default_sink_volume().map(|(v, _)| v).unwrap_or(volume)
        } else {
            volume
        };
        let (safe_vol, warning) = self.protection.check_and_clamp(prev, volume);
        let vol_arg = format!("{safe_vol:.2}");
        let limit_arg = format!("{:.2}", self.protection.hard_max_value);
        let out = run_cmd_timeout(
            "wpctl",
            &["set-volume", "-l", &limit_arg, target, &vol_arg],
            None,
            CMD_TIMEOUT,
        )?;
        if !out.success {
            return Err(format!("wpctl set-volume failed: {}", out.stderr.trim()));
        }
        Ok((safe_vol, warning))
    }

    pub fn set_source_volume(&self, target: &str, volume: f64) -> Result<f64, String> {
        let clamped = volume.clamp(0.0, HARD_MAX_VOLUME);
        let vol_arg = format!("{clamped:.2}");
        let out = run_cmd_timeout(
            "wpctl",
            &["set-volume", "-l", "2.00", target, &vol_arg],
            None,
            CMD_TIMEOUT,
        )?;
        if !out.success {
            return Err(format!("wpctl set-volume failed: {}", out.stderr.trim()));
        }
        Ok(clamped)
    }

    pub fn increment_volume(&self) -> Result<(f64, Option<String>), String> {
        let (cur, _) = self.get_default_sink_volume()?;
        let next = volume_step(cur, true);
        self.set_sink_volume("@DEFAULT_AUDIO_SINK@", next)
    }

    pub fn decrement_volume(&self) -> Result<(f64, Option<String>), String> {
        let (cur, _) = self.get_default_sink_volume()?;
        let next = volume_step(cur, false);
        self.set_sink_volume("@DEFAULT_AUDIO_SINK@", next)
    }

    pub fn toggle_mute(&self) -> Result<(), String> {
        let out = run_cmd_timeout(
            "wpctl",
            &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"],
            None,
            CMD_TIMEOUT,
        )?;
        if !out.success {
            return Err(format!("wpctl set-mute failed: {}", out.stderr.trim()));
        }
        Ok(())
    }

    pub fn toggle_mic_mute(&self) -> Result<(), String> {
        let out = run_cmd_timeout(
            "wpctl",
            &["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"],
            None,
            CMD_TIMEOUT,
        )?;
        if !out.success {
            return Err(format!("wpctl mic mute failed: {}", out.stderr.trim()));
        }
        Ok(())
    }

    pub fn set_mute(&self, target: &str, muted: bool) -> Result<(), String> {
        let flag = if muted { "1" } else { "0" };
        let out = run_cmd_timeout("wpctl", &["set-mute", target, flag], None, CMD_TIMEOUT)?;
        if !out.success {
            return Err(format!("wpctl set-mute failed: {}", out.stderr.trim()));
        }
        Ok(())
    }

    pub fn set_default_sink(&self, node_id: u32) -> Result<(), String> {
        let id = node_id.to_string();
        let out = run_cmd_timeout("wpctl", &["set-default", &id], None, CMD_TIMEOUT)?;
        if !out.success {
            return Err(format!("wpctl set-default sink failed: {}", out.stderr.trim()));
        }
        Ok(())
    }

    pub fn set_default_source(&self, node_id: u32) -> Result<(), String> {
        let id = node_id.to_string();
        let out = run_cmd_timeout("wpctl", &["set-default", &id], None, CMD_TIMEOUT)?;
        if !out.success {
            return Err(format!("wpctl set-default source failed: {}", out.stderr.trim()));
        }
        Ok(())
    }
}

/// Plays a freedesktop stereo system sound detached (`pw-play` -> `paplay` -> `ffplay`).
pub fn play_system_sound(sound_name: &str, theme: &str) -> bool {
    let themes = [theme, "freedesktop", "ocean"];
    let exts = ["oga", "ogg", "wav"];
    for th in themes {
        for ext in exts {
            let candidate = format!("/usr/share/sounds/{th}/stereo/{sound_name}.{ext}");
            if Path::new(&candidate).is_file() {
                if command_exists("pw-play") {
                    return Command::new("pw-play")
                        .arg(&candidate)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .is_ok();
                }
                if command_exists("paplay") {
                    return Command::new("paplay")
                        .arg(&candidate)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .is_ok();
                }
                if command_exists("ffplay") {
                    return Command::new("ffplay")
                        .args(["-nodisp", "-autoexit", "-loglevel", "quiet", &candidate])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .is_ok();
                }
                return false;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_volume_and_step_rules() {
        assert_eq!(parse_wpctl_volume("Volume: 0.40\n"), Some((0.4, false)));
        assert_eq!(parse_wpctl_volume("Volume: 0.00 [MUTED]"), Some((0.0, true)));
        assert!((volume_step(0.05, true) - 0.06).abs() < 1e-6);
        assert!((volume_step(0.40, true) - 0.42).abs() < 1e-6);
        assert!((volume_step(0.10, false) - 0.09).abs() < 1e-6);
    }

    #[test]
    fn protection_clamps_high_and_sudden_jumps() {
        let prot = AudioProtection::default();
        let (v1, w1) = prot.check_and_clamp(0.40, 0.80);
        assert!((v1 - 0.50).abs() < 1e-6);
        assert!(w1.is_some());
        let (v2, w2) = prot.check_and_clamp(0.95, 1.50);
        assert!((v2 - 0.99).abs() < 1e-6);
        assert!(w2.is_some());
    }

    #[test]
    fn parses_pw_dump_with_privacy_detection() {
        let sample = r#"[
            {"type":"PipeWire:Interface:Metadata","metadata":[
                {"key":"default.audio.sink","value":{"name":"sink0"}},
                {"key":"default.audio.source","value":{"name":"mic0"}}
            ]},
            {"id":10,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Audio/Sink","node.name":"sink0","node.description":"Speakers"},"params":{"Props":[{"mute":false,"channelVolumes":[0.064,0.064]}]}}},
            {"id":11,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Audio/Source","node.name":"mic0","node.description":"Mic"}}},
            {"id":12,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Input/Audio","node.name":"discord","application.name":"Discord"}}},
            {"id":13,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Video/Source","node.name":"v4l2_webcam","node.description":"Webcam"}}},
            {"id":14,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Input/Video","node.name":"zoom","application.name":"Zoom"}}},
            {"id":15,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Video/Source","node.name":"xdg-desktop-portal-screencast","node.description":"Portal"}}},
            {"type":"PipeWire:Interface:Link","info":{"output-node-id":11,"input-node-id":12,"state":"active"}},
            {"type":"PipeWire:Interface:Link","info":{"output-node-id":13,"input-node-id":14,"state":"active"}}
        ]"#;
        let snap = parse_pw_dump(sample).expect("parse pw-dump");
        assert!(snap.ready);
        assert_eq!(snap.default_sink.as_ref().unwrap().id, 10);
        assert!((snap.default_sink.as_ref().unwrap().volume - 0.4).abs() < 1e-3);
        assert!(snap.privacy.mic_active);
        assert_eq!(snap.privacy.mic_apps, vec!["Discord"]);
        assert!(snap.privacy.cam_active);
        assert_eq!(snap.privacy.cam_apps, vec!["Zoom"]);
        assert!(snap.privacy.screen_sharing);
    }
}
