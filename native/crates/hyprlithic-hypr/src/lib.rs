pub mod backend;
pub mod events;
mod mini_json;
pub mod shortcuts;

pub use backend::{
    CursorPos, FocusGrabController, HyprlandBackend, HyprsunsetState, LayerSurfaceInfo,
    MonitorInfo, WindowInfo, WmBackend, WorkspaceInfo, XkbLayoutInfo, parse_active_window_json,
    parse_clients_json, parse_cursor_pos_json, parse_devices_xkb_json, parse_layers_json,
    parse_monitors_json, parse_workspace_obj_json, parse_workspaces_json, translate_hl_dsp,
};
pub use events::{HyprEvent, HyprEventStream, ScreencastKind, parse_event_line};
pub use shortcuts::{ShortcutAction, ShortcutEvent, ShortcutStatus, Wave};

use hyprlithic_ipc::json_escape;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

const EXT_TAG_HDR_STATIC_METADATA: u8 = 0x06;
const EXT_TAG_HDR_DYNAMIC_METADATA: u8 = 0x14;
const EXT_TAG_HF_EEODB: u8 = 0x78;
const DISPLAYID_TAG_CTA861: u8 = 0x81;

pub fn hypr_socket_path(index: u8) -> Result<PathBuf, String> {
    let runtime = env::var("XDG_RUNTIME_DIR").map_err(|_| "XDG_RUNTIME_DIR not set".to_string())?;
    let sig = env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .map_err(|_| "HYPRLAND_INSTANCE_SIGNATURE not set".to_string())?;
    let name = if index == 2 { ".socket2.sock" } else { ".socket.sock" };
    Ok(PathBuf::from(runtime).join("hypr").join(sig).join(name))
}

pub fn query_ipc(cmd: &str) -> Result<String, String> {
    let sock_path = hypr_socket_path(1)?;
    let mut stream = UnixStream::connect(&sock_path)
        .map_err(|e| format!("failed to connect to {}: {e}", sock_path.display()))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    stream
        .write_all(cmd.as_bytes())
        .map_err(|e| format!("write error: {e}"))?;
    let mut buf = String::new();
    stream
        .read_to_string(&mut buf)
        .map_err(|e| format!("read error: {e}"))?;
    Ok(buf)
}

/// Native replacement for scripts/glass/floating_tracker.py.
/// Streams JSON lines whenever the active window title or coordinates change.
pub fn run_floating_tracker(interval_ms: u64) -> Result<(), String> {
    let interval = Duration::from_millis(interval_ms.clamp(4, 250));
    let mut last_key = String::new();
    let stdout = std::io::stdout();
    loop {
        if let Ok(raw) = query_ipc("j/activewindow")
            && let (Some(title), Some((x, y))) =
                (extract_json_string(&raw, "title"), extract_json_at(&raw))
            && !title.is_empty()
        {
            let key = format!("{title}|{x}|{y}");
            if key != last_key {
                last_key = key;
                let mut handle = stdout.lock();
                let _ = writeln!(
                    handle,
                    "{{\"title\":\"{}\",\"at\":[{x},{y}]}}",
                    json_escape(&title)
                );
                let _ = handle.flush();
            }
        }
        thread::sleep(interval);
    }
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":");
    let start = json.find(&needle)? + needle.len();
    let rest = json[start..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

fn extract_json_at(json: &str) -> Option<(i64, i64)> {
    let start = json.find("\"at\":")? + 5;
    let rest = json[start..].trim_start().strip_prefix('[')?;
    let end = rest.find(']')?;
    let inner = &rest[..end];
    let mut parts = inner.split(',').map(|s| s.trim().parse::<i64>().ok());
    let x = parts.next()??;
    let y = parts.next()??;
    Some((x, y))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorCaps {
    pub digital: Option<bool>,
    pub max_bpc: Option<u8>,
    pub hdr: Option<bool>,
    pub hdr_dynamic: Option<bool>,
    pub source: String,
}

impl MonitorCaps {
    pub fn to_json(&self) -> String {
        let opt_bool = |b: Option<bool>| match b {
            Some(true) => "true",
            Some(false) => "false",
            None => "null",
        };
        let opt_u8 = |v: Option<u8>| match v {
            Some(n) => n.to_string(),
            None => "null".to_string(),
        };
        format!(
            "{{\"digital\":{},\"maxBpc\":{},\"hdr\":{},\"hdrDynamic\":{},\"source\":\"{}\"}}",
            opt_bool(self.digital),
            opt_u8(self.max_bpc),
            opt_bool(self.hdr),
            opt_bool(self.hdr_dynamic),
            json_escape(&self.source)
        )
    }
}

fn bpc_from_code(code: u8) -> Option<u8> {
    match code {
        1 => Some(6),
        2 => Some(8),
        3 => Some(10),
        4 => Some(12),
        5 => Some(14),
        6 => Some(16),
        _ => None,
    }
}

fn scan_cta_data_blocks(data: &[u8], start: usize, end: usize) -> (bool, bool) {
    let mut hdr = false;
    let mut hdr_dynamic = false;
    let mut pos = start;
    let limit = end.min(data.len());
    while pos < limit {
        let header = data[pos];
        let tag = header >> 5;
        let len = (header & 0x1F) as usize;
        if tag == 7 && len >= 1 && pos + 1 < data.len() {
            match data[pos + 1] {
                EXT_TAG_HDR_STATIC_METADATA => hdr = true,
                EXT_TAG_HDR_DYNAMIC_METADATA => hdr_dynamic = true,
                _ => {}
            }
        }
        pos = pos.saturating_add(len + 1);
    }
    (hdr, hdr_dynamic)
}

fn find_hf_eeodb_count(ext: &[u8]) -> Option<usize> {
    if ext.len() < 5 {
        return None;
    }
    let end = (ext[2] as usize).min(ext.len());
    let mut pos = 4;
    while pos < end {
        let header = ext[pos];
        let tag = header >> 5;
        let len = (header & 0x1F) as usize;
        if tag == 7 && len == 2 && pos + 2 < ext.len() && ext[pos + 1] == EXT_TAG_HF_EEODB {
            return Some(ext[pos + 2] as usize);
        }
        pos = pos.saturating_add(len + 1);
    }
    None
}

fn scan_displayid_extension(ext: &[u8]) -> (bool, bool) {
    let mut hdr = false;
    let mut hdr_dynamic = false;
    if ext.len() < 5 {
        return (hdr, hdr_dynamic);
    }
    let end = (5 + ext[2] as usize).min(ext.len());
    let mut pos = 5;
    while pos + 3 <= end {
        let tag = ext[pos];
        let len = ext[pos + 2] as usize;
        let payload_start = pos + 3;
        let payload_end = payload_start.saturating_add(len);
        if payload_end > ext.len() {
            break;
        }
        if tag == DISPLAYID_TAG_CTA861 {
            let (bh, bd) = scan_cta_data_blocks(ext, payload_start, payload_end);
            hdr |= bh;
            hdr_dynamic |= bd;
        }
        pos = payload_end;
    }
    (hdr, hdr_dynamic)
}

pub fn parse_edid(data: &[u8], source: String) -> MonitorCaps {
    if data.len() < 128 {
        return MonitorCaps {
            digital: Some(false),
            max_bpc: None,
            hdr: Some(false),
            hdr_dynamic: Some(false),
            source,
        };
    }

    let b20 = data[20];
    let digital = (b20 & 0x80) != 0;
    let max_bpc = if digital {
        bpc_from_code((b20 >> 4) & 0x07)
    } else {
        None
    };

    let mut n_ext = data[126] as usize;
    for i in 0..n_ext {
        let start = 128 + 128 * i;
        let Some(ext) = data.get(start..start + 128) else {
            break;
        };
        if ext[0] == 0x02 {
            if let Some(real_count) = find_hf_eeodb_count(ext)
                && real_count > n_ext
            {
                n_ext = real_count;
            }
            break;
        }
    }

    let truncated = data.len() < 128 + 128 * n_ext;
    let mut hdr = false;
    let mut hdr_dynamic = false;

    for i in 0..n_ext {
        let start = 128 + 128 * i;
        let Some(ext) = data.get(start..start + 128) else {
            break;
        };
        let (eh, ed) = match ext[0] {
            0x02 => scan_cta_data_blocks(ext, 4, (ext[2] as usize).min(ext.len())),
            0x70 => scan_displayid_extension(ext),
            _ => continue,
        };
        hdr |= eh;
        hdr_dynamic |= ed;
    }

    MonitorCaps {
        digital: Some(digital),
        max_bpc,
        hdr: if truncated && !hdr { None } else { Some(hdr) },
        hdr_dynamic: if truncated && !hdr_dynamic {
            None
        } else {
            Some(hdr_dynamic)
        },
        source,
    }
}

pub fn get_monitor_caps(output_name: &str) -> MonitorCaps {
    let suffix = format!("-{output_name}");
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("card") && name.ends_with(&suffix) {
                let edid_path = entry.path().join("edid");
                if edid_path.exists() {
                    let src = edid_path.to_string_lossy().to_string();
                    return match fs::read(&edid_path) {
                        Ok(bytes) if !bytes.is_empty() => parse_edid(&bytes, src),
                        Ok(_) => MonitorCaps {
                            digital: None,
                            max_bpc: None,
                            hdr: None,
                            hdr_dynamic: None,
                            source: "empty-edid".to_string(),
                        },
                        Err(_) => MonitorCaps {
                            digital: None,
                            max_bpc: None,
                            hdr: None,
                            hdr_dynamic: None,
                            source: "read-error".to_string(),
                        },
                    };
                }
            }
        }
    }
    MonitorCaps {
        digital: None,
        max_bpc: None,
        hdr: None,
        hdr_dynamic: None,
        source: "no-edid".to_string(),
    }
}

pub fn monitor_caps_json(outputs: &[String]) -> String {
    let inner = outputs
        .iter()
        .map(|name| format!("\"{}\":{}", json_escape(name), get_monitor_caps(name).to_json()))
        .collect::<Vec<_>>()
        .join(",");
    format!("{{{inner}}}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBind {
    pub mods: Vec<String>,
    pub key: String,
    pub dispatcher: String,
    pub description: String,
}

impl KeyBind {
    pub fn to_json(&self) -> String {
        let mods = self
            .mods
            .iter()
            .map(|m| format!("\"{}\"", json_escape(m)))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"mods\":[{mods}],\"key\":\"{}\",\"dispatcher\":\"{}\",\"comment\":\"{}\"}}",
            json_escape(&self.key),
            json_escape(&self.dispatcher),
            json_escape(&self.description)
        )
    }
}

pub fn parse_keybinds_file(path: &Path) -> Result<Vec<KeyBind>, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    Ok(parse_keybinds_lua(&text))
}

pub fn parse_keybinds_lua(source: &str) -> Vec<KeyBind> {
    let known_mods = ["SUPER", "SHIFT", "CTRL", "ALT", "META", "SUPER_L", "SUPER_R"];
    let mut binds = Vec::new();
    for line in source.lines() {
        let t = line.trim();
        if t.contains("[hidden]") || !t.starts_with("hl.bind") {
            continue;
        }
        let Some(open_paren) = t.find('(') else {
            continue;
        };
        let rest = &t[open_paren + 1..];
        let Some(first_q) = rest.find('"') else {
            continue;
        };
        let after_q = &rest[first_q + 1..];
        let Some(end_q) = after_q.find('"') else {
            continue;
        };
        let key_str = after_q[..end_q].trim();
        let tail = after_q[end_q + 1..].trim_start().trim_start_matches(',').trim();

        let description = if let Some(di) = tail.find("description") {
            let after_d = &tail[di + "description".len()..];
            if let Some(eq) = after_d.find('=') {
                let v = after_d[eq + 1..].trim_start();
                if let Some(inner) = v.strip_prefix('"') {
                    inner.find('"').map(|e| inner[..e].to_string()).unwrap_or_default()
                } else {
                    String::new()
                }
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        if description.is_empty() {
            continue;
        }

        let dispatcher = if let Some(dp) = tail.strip_prefix("hl.dsp.") {
            let name_end = dp
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
                .unwrap_or(dp.len());
            format!("hl.dsp.{}", &dp[..name_end])
        } else if tail.starts_with("function") {
            "function".to_string()
        } else {
            tail.split(',').next().unwrap_or("").trim().to_string()
        };

        let mut mods = Vec::new();
        let mut key = String::new();
        for part in key_str.split('+').map(str::trim) {
            if known_mods.iter().any(|m| m.eq_ignore_ascii_case(part)) {
                mods.push(part.to_string());
            } else {
                key = part.to_string();
            }
        }
        binds.push(KeyBind {
            mods,
            key,
            dispatcher,
            description,
        });
    }
    binds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edid_parses_digital_and_hdr() {
        let mut edid = vec![0u8; 256];
        edid[20] = 0x80 | (3 << 4); // digital, 10 bpc
        edid[126] = 1; // 1 extension
        // CTA-861 extension with HDR static metadata block
        edid[128] = 0x02;
        edid[130] = 10; // dtd offset
        edid[132] = (7 << 5) | 2; // extended tag, len 2
        edid[133] = EXT_TAG_HDR_STATIC_METADATA;
        let caps = parse_edid(&edid, "test".to_string());
        assert_eq!(caps.digital, Some(true));
        assert_eq!(caps.max_bpc, Some(10));
        assert_eq!(caps.hdr, Some(true));
        assert_eq!(caps.hdr_dynamic, Some(false));
    }

    #[test]
    fn lua_keybinds_parser_extracts_metadata() {
        let src = r#"
            hl.bind("SUPER + Q", hl.dsp.window.close(), {description = "Close window"})
            hl.bind("SUPER + X", hl.dsp.exec("foo"), {description = "Secret [hidden]"})
        "#;
        let binds = parse_keybinds_lua(src);
        assert_eq!(binds.len(), 1);
        assert_eq!(binds[0].mods, vec!["SUPER"]);
        assert_eq!(binds[0].key, "Q");
        assert_eq!(binds[0].dispatcher, "hl.dsp.window.close");
        assert_eq!(binds[0].description, "Close window");
    }

    #[test]
    fn activewindow_extractors_work() {
        let raw = r#"{"title":"Kitty — bash","at":[120,240]}"#;
        assert_eq!(extract_json_string(raw, "title").as_deref(), Some("Kitty — bash"));
        assert_eq!(extract_json_at(raw), Some((120, 240)));
    }

    #[test]
    fn shortcuts_cover_all_49_spec_sys_entries_and_3_dead_qml_binds() {
        assert_eq!(ShortcutAction::ALL.len(), 49);
        let mut w1 = 0;
        let mut w2 = 0;
        let mut w3 = 0;
        let mut dead = Vec::new();
        for &act in ShortcutAction::ALL {
            assert_eq!(ShortcutAction::parse(&act.as_global_name()), Some(act));
            assert_eq!(ShortcutAction::parse(act.as_name()), Some(act));
            match act.wave() {
                Wave::Wave1 => w1 += 1,
                Wave::Wave2 => w2 += 1,
                Wave::Wave3 => w3 += 1,
            }
            if act.is_legacy_dead_qml_bind() {
                dead.push(act);
            }
        }
        assert_eq!((w1, w2, w3), (11, 17, 21));
        assert_eq!(dead.len(), 3);
        assert!(dead.contains(&ShortcutAction::CheatsheetToggle));
        assert!(dead.contains(&ShortcutAction::ToggleLightDark));
        assert!(dead.contains(&ShortcutAction::PanelFamilyCycle));
        assert_eq!(ShortcutAction::parse("quickshell:nonexistent"), None);
    }

    #[test]
    fn event_parser_handles_socket2_events_and_debounce_filter() {
        assert_eq!(
            parse_event_line("workspacev2>>4,work"),
            Some(HyprEvent::WorkspaceV2 { id: 4, name: "work".into() })
        );
        assert_eq!(
            parse_event_line("activewindow>>kitty,a,b>>c"),
            Some(HyprEvent::ActiveWindow { class: "kitty".into(), title: "a,b>>c".into() })
        );
        assert_eq!(parse_event_line("fullscreen>>1"), Some(HyprEvent::Fullscreen(true)));
        assert_eq!(
            parse_event_line("urgent>>0xdeadbeef"),
            Some(HyprEvent::Urgent { address: "0xdeadbeef".into() })
        );
        assert_eq!(
            parse_event_line("activelayout>>at-translated-set-2-keyboard,English (US)"),
            Some(HyprEvent::ActiveLayout {
                keyboard: "at-translated-set-2-keyboard".into(),
                layout: "English (US)".into()
            })
        );
        assert_eq!(
            parse_event_line("screencast>>1,1"),
            Some(HyprEvent::Screencast { active: true, kind: ScreencastKind::Window })
        );
        assert_eq!(
            parse_event_line("openlayer>>hyprlithic-bar"),
            Some(HyprEvent::OpenLayer { namespace: "hyprlithic-bar".into() })
        );
        assert_eq!(
            parse_event_line("focusgrab>>1"),
            Some(HyprEvent::FocusGrab { active: true })
        );
        assert!(!parse_event_line("openlayer>>x").unwrap().should_debounce_refresh());
        assert!(!parse_event_line("screencast>>1,0").unwrap().should_debounce_refresh());
        assert!(parse_event_line("workspacev2>>2,2").unwrap().should_debounce_refresh());
    }

    #[test]
    fn hl_dsp_translation_and_json_parsers_match_hyprland_057() {
        assert_eq!(
            translate_hl_dsp(r#"hl.dsp.global("quickshell:barToggle")"#),
            "dispatch global quickshell:barToggle"
        );
        assert_eq!(translate_hl_dsp("hl.dsp.window.close()"), "dispatch closewindow active");
        assert_eq!(translate_hl_dsp("hl.dsp.workspace(4)"), "dispatch workspace 4");

        let mons = parse_monitors_json(
            r#"[{"id":0,"name":"eDP-1","width":1920,"height":1080,"reserved":[0,44,0,0],"scale":1,"focused":true,"activeWorkspace":{"id":4,"name":"4"},"specialWorkspace":{"name":""}}]"#,
        )
        .unwrap();
        assert_eq!(mons[0].reserved, [0, 44, 0, 0]);
        assert_eq!(mons[0].active_workspace_id, 4);

        let layers = parse_layers_json(
            r#"{"eDP-1":{"levels":{"2":[{"address":"0x1","x":0,"y":0,"w":1920,"h":44,"alpha":1,"namespace":"hyprlithic-bar","pid":123}]}}}"#,
        )
        .unwrap();
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].level, 2);
        assert_eq!(layers[0].namespace, "hyprlithic-bar");

        let kb = parse_devices_xkb_json(
            r#"{"keyboards":[{"name":"main-kb","layout":"us,ru","active_layout_index":1,"active_keymap":"Russian","capsLock":true,"numLock":false,"main":true}]}"#,
        )
        .unwrap()
        .unwrap();
        assert_eq!(kb.layout_code, "RU");
        assert!(kb.caps_lock);
    }

    #[test]
    fn backend_talks_to_mock_socket1_sunset_and_socket2() {
        use std::os::unix::net::UnixListener;
        let dir = env::temp_dir().join(format!("hyprlithic-hypr-mock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let sock1_path = dir.join(".socket.sock");
        let sunset_path = dir.join(".hyprsunset.sock");
        let sock2_path = dir.join(".socket2.sock");

        let l1 = UnixListener::bind(&sock1_path).unwrap();
        let lsun = UnixListener::bind(&sunset_path).unwrap();
        let l2 = UnixListener::bind(&sock2_path).unwrap();

        let t1 = thread::spawn(move || {
            for _ in 0..2 {
                let (mut s, _) = l1.accept().unwrap();
                let mut buf = [0u8; 256];
                let n = s.read(&mut buf).unwrap();
                let cmd = String::from_utf8_lossy(&buf[..n]).to_string();
                let reply = if cmd == "j/activeworkspace" {
                    r#"{"id":4,"name":"4","monitor":"eDP-1","monitorID":0,"windows":1,"hasfullscreen":false}"#
                } else if cmd.starts_with("dispatch workspace 4") {
                    "ok"
                } else {
                    "error: unknown"
                };
                s.write_all(reply.as_bytes()).unwrap();
            }
        });
        let tsun = thread::spawn(move || {
            for expected in ["temperature", "gamma", "temperature 3500"] {
                let (mut s, _) = lsun.accept().unwrap();
                let mut buf = [0u8; 64];
                let n = s.read(&mut buf).unwrap();
                assert_eq!(&buf[..n], expected.as_bytes());
                let reply = match expected {
                    "temperature" => "6500",
                    "gamma" => "100",
                    _ => "ok",
                };
                s.write_all(reply.as_bytes()).unwrap();
            }
        });
        let t2 = thread::spawn(move || {
            let (mut s, _) = l2.accept().unwrap();
            s.write_all(b"workspacev2>>4,4
fullscreen>>1
").unwrap();
        });

        let backend = HyprlandBackend::with_sockets(sock1_path, Some(sunset_path));
        assert_eq!(backend.compositor_name(), "hyprland");
        assert_eq!(backend.active_workspace().unwrap().id, 4);
        assert_eq!(backend.switch_workspace(4).unwrap(), "ok");
        assert_eq!(
            backend.get_hyprsunset_state().unwrap(),
            HyprsunsetState { temperature: Some(6500), gamma: Some(100) }
        );
        assert_eq!(backend.set_hyprsunset_temperature(3500).unwrap(), "ok");

        let mut evs = HyprEventStream::connect_path(&sock2_path).unwrap();
        let mut received = Vec::new();
        for _ in 0..20 {
            received.extend(evs.drain_pending().unwrap());
            if received.len() >= 2 { break; }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(received.len(), 2);
        assert_eq!(received[0], HyprEvent::WorkspaceV2 { id: 4, name: "4".into() });
        assert_eq!(received[1], HyprEvent::Fullscreen(true));

        let mut fg = FocusGrabController::default();
        fg.add_persistent("bar");
        assert!(!fg.is_active());
        fg.add_dismissable("popup");
        assert!(fg.is_active());
        assert_eq!(fg.dismiss(), vec!["popup"]);
        assert!(!fg.is_active());

        t1.join().unwrap();
        tsun.join().unwrap();
        t2.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }
}
