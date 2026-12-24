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
}
