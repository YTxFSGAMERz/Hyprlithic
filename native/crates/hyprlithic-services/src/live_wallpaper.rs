use crate::util::xdg_runtime_dir;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

const IPC_TIMEOUT: Duration = Duration::from_millis(1000);

/// Snapshot of live `mpvpaper` wallpaper playback state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveWallpaperState {
    pub available: bool,
    pub sockets: Vec<PathBuf>,
    pub paused: bool,
}

/// Discovers `$XDG_RUNTIME_DIR/mpvpaper-*.sock` IPC sockets.
pub fn discover_sockets() -> Vec<PathBuf> {
    discover_sockets_in(&xdg_runtime_dir())
}

/// Discovers `mpvpaper-*.sock` sockets inside an explicit runtime directory.
pub fn discover_sockets_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut sockets: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.starts_with("mpvpaper-") && name.ends_with(".sock"))
        })
        .collect();
    sockets.sort();
    sockets
}

/// Sends a JSON IPC command to an `mpvpaper` Unix socket with bounded timeouts.
pub fn send_mpv_command(socket: &Path, command: Value) -> Result<Value, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|e| format!("failed to connect to {}: {e}", socket.display()))?;
    stream
        .set_read_timeout(Some(IPC_TIMEOUT))
        .map_err(|e| format!("set_read_timeout failed: {e}"))?;
    stream
        .set_write_timeout(Some(IPC_TIMEOUT))
        .map_err(|e| format!("set_write_timeout failed: {e}"))?;

    let mut payload = serde_json::to_vec(&command)
        .map_err(|e| format!("failed to serialize mpv IPC command: {e}"))?;
    payload.push(b'\n');
    stream
        .write_all(&payload)
        .map_err(|e| format!("failed to write to {}: {e}", socket.display()))?;
    stream.flush().ok();

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    for _ in 0..8 {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("failed to read from {}: {e}", socket.display()))?;
        if n == 0 {
            return Err(format!("EOF reading mpv reply from {}", socket.display()));
        }
        if let Ok(val) = serde_json::from_str::<Value>(line.trim())
            && val.get("error").is_some()
        {
            if val.get("error").and_then(Value::as_str) != Some("success") {
                return Err(format!("mpv error: {}", val["error"]));
            }
            return Ok(val);
        }
    }
    Err("no command reply received from mpvpaper socket".to_string())
}

/// Reads the `pause` property from an `mpvpaper` socket.
pub fn get_pause(socket: &Path) -> Result<bool, String> {
    let reply = send_mpv_command(socket, json!({ "command": ["get_property", "pause"] }))?;
    reply
        .get("data")
        .and_then(Value::as_bool)
        .ok_or_else(|| "mpv reply missing boolean 'data'".to_string())
}

/// Sets the `pause` property on an `mpvpaper` socket.
pub fn set_pause(socket: &Path, paused: bool) -> Result<(), String> {
    send_mpv_command(socket, json!({ "command": ["set_property", "pause", paused] }))?;
    Ok(())
}

/// Loads a new video file on an `mpvpaper` socket.
pub fn load_file(socket: &Path, path: &Path) -> Result<(), String> {
    let p = path.to_string_lossy();
    send_mpv_command(socket, json!({ "command": ["loadfile", p] }))?;
    Ok(())
}

/// Sets playback volume (0..=100) on an `mpvpaper` socket.
pub fn set_volume(socket: &Path, volume_pct: f64) -> Result<(), String> {
    let clamped = volume_pct.clamp(0.0, 100.0);
    send_mpv_command(socket, json!({ "command": ["set_property", "volume", clamped] }))?;
    Ok(())
}

/// Queries all discovered `mpvpaper-*.sock` instances in `$XDG_RUNTIME_DIR`.
pub fn poll_state() -> LiveWallpaperState {
    poll_state_in(&xdg_runtime_dir())
}

/// Queries all discovered `mpvpaper-*.sock` instances inside `dir`.
pub fn poll_state_in(dir: &Path) -> LiveWallpaperState {
    let sockets = discover_sockets_in(dir);
    if sockets.is_empty() {
        return LiveWallpaperState::default();
    }
    let mut paused = false;
    let mut any_live = false;
    for sock in &sockets {
        if let Ok(is_paused) = get_pause(sock) {
            any_live = true;
            paused |= is_paused;
        }
    }
    LiveWallpaperState {
        available: any_live,
        sockets,
        paused,
    }
}

/// Applies pause/resume across all discovered `mpvpaper` sockets.
pub fn set_all_paused(paused: bool) -> Result<usize, String> {
    set_all_paused_in(&xdg_runtime_dir(), paused)
}

/// Applies pause/resume across all discovered sockets in `dir`.
pub fn set_all_paused_in(dir: &Path, paused: bool) -> Result<usize, String> {
    let sockets = discover_sockets_in(dir);
    let mut updated = 0usize;
    let mut last_err = None;
    for sock in sockets {
        match set_pause(&sock, paused) {
            Ok(()) => updated += 1,
            Err(e) => last_err = Some(e),
        }
    }
    if updated == 0
        && let Some(e) = last_err
    {
        return Err(e);
    }
    Ok(updated)
}

/// Power policy helper matching `spec-sys.md` (`LiveWallpaper.qml`).
pub fn should_auto_pause(
    available: bool,
    battery_available: bool,
    is_plugged_in: bool,
    battery_percent_0_100: f64,
    pause_on_battery: bool,
    pause_below_percent: f64,
) -> bool {
    if !available || !battery_available || is_plugged_in {
        return false;
    }
    pause_on_battery || (pause_below_percent > 0.0 && battery_percent_0_100 <= pause_below_percent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestTempDir;
    use std::os::unix::net::UnixListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    #[test]
    fn mpv_ipc_round_trip_against_mock_socket() {
        let dir = TestTempDir::new("hl-mpv");
        let sock_path = dir.path.join("mpvpaper-eDP-1.sock");
        let listener = UnixListener::bind(&sock_path).expect("bind mock sock");
        let paused_state = Arc::new(Mutex::new(false));
        let state_clone = Arc::clone(&paused_state);

        let srv = thread::spawn(move || {
            for stream in listener.incoming().take(3) {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let req: Value = serde_json::from_str(&line).unwrap();
                let cmd = req["command"].as_array().unwrap();
                let reply = match cmd[0].as_str().unwrap() {
                    "set_property" => {
                        *state_clone.lock().unwrap() = cmd[2].as_bool().unwrap();
                        json!({"error":"success"})
                    }
                    "get_property" => {
                        json!({"error":"success","data": *state_clone.lock().unwrap()})
                    }
                    _ => json!({"error":"unsupported"}),
                };
                let mut buf = serde_json::to_vec(&reply).unwrap();
                buf.push(b'\n');
                stream.write_all(&buf).unwrap();
            }
        });

        set_pause(&sock_path, true).expect("set pause");
        let is_paused = get_pause(&sock_path).expect("get pause");
        assert!(is_paused);
        let state = poll_state_in(&dir.path);
        assert!(state.available);
        assert!(state.paused);
        assert_eq!(state.sockets.len(), 1);
        srv.join().unwrap();
    }

    #[test]
    fn auto_pause_policy_matches_spec() {
        assert!(should_auto_pause(true, true, false, 80.0, true, 0.0));
        assert!(!should_auto_pause(true, true, true, 20.0, true, 50.0));
        assert!(should_auto_pause(true, true, false, 15.0, false, 20.0));
        assert!(!should_auto_pause(true, true, false, 50.0, false, 20.0));
    }
}
