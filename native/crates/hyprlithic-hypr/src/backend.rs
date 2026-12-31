//! Clean `WmBackend` trait with Hyprland `0.57.2` `.socket.sock` + `.hyprsunset.sock` impl.
//!
//! Translates `hl.dsp.*` dispatches onto `.socket.sock` with legacy `dispatch ...` fallback.

use crate::hypr_socket_path;
use crate::mini_json::Val;
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceInfo {
    pub id: i32,
    pub name: String,
    pub monitor: String,
    pub monitor_id: i32,
    pub windows: u32,
    pub has_fullscreen: bool,
    pub last_window: String,
    pub last_window_title: String,
    pub is_persistent: bool,
    pub tiled_layout: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonitorInfo {
    pub id: i32,
    pub name: String,
    pub description: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub refresh_rate: f64,
    pub reserved: [i32; 4],
    pub active_workspace_id: i32,
    pub active_workspace_name: String,
    pub special_workspace_name: String,
    pub focused: bool,
    pub dpms_status: bool,
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub address: String,
    pub mapped: bool,
    pub hidden: bool,
    pub visible: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub workspace_id: i32,
    pub workspace_name: String,
    pub monitor_id: i32,
    pub floating: bool,
    pub pinned: bool,
    pub fullscreen: i32,
    pub class: String,
    pub title: String,
    pub initial_class: String,
    pub pid: i32,
    pub xwayland: bool,
    pub focus_history_id: i32,
    pub urgent: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerSurfaceInfo {
    pub monitor: String,
    pub level: u8,
    pub address: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub alpha: f64,
    pub namespace: String,
    pub pid: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XkbLayoutInfo {
    pub keyboard: String,
    pub layout_code: String,
    pub active_keymap: String,
    pub active_layout_index: u32,
    pub caps_lock: bool,
    pub num_lock: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorPos {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HyprsunsetState {
    pub temperature: Option<u32>,
    pub gamma: Option<u32>,
}

/// Tracks focus-grab membership mirroring `GlobalFocusGrab.qml`.
#[derive(Debug, Clone, Default)]
pub struct FocusGrabController {
    persistent: BTreeSet<String>,
    dismissable: BTreeSet<String>,
}

impl FocusGrabController {
    pub fn add_persistent(&mut self, id: impl Into<String>) {
        self.persistent.insert(id.into());
    }
    pub fn remove_persistent(&mut self, id: &str) {
        self.persistent.remove(id);
    }
    pub fn add_dismissable(&mut self, id: impl Into<String>) {
        self.dismissable.insert(id.into());
    }
    pub fn remove_dismissable(&mut self, id: &str) {
        self.dismissable.remove(id);
    }
    pub fn dismiss(&mut self) -> Vec<String> {
        let cleared: Vec<String> = self.dismissable.iter().cloned().collect();
        self.dismissable.clear();
        cleared
    }
    pub fn is_active(&self) -> bool {
        !self.dismissable.is_empty()
    }
    pub fn persistent_count(&self) -> usize {
        self.persistent.len()
    }
    pub fn dismissable_count(&self) -> usize {
        self.dismissable.len()
    }
}

/// Compositor abstraction implemented for Hyprland (Niri intentionally skipped).
pub trait WmBackend {
    fn compositor_name(&self) -> &'static str;
    fn workspaces(&self) -> Result<Vec<WorkspaceInfo>, String>;
    fn active_workspace(&self) -> Result<WorkspaceInfo, String>;
    fn monitors(&self) -> Result<Vec<MonitorInfo>, String>;
    fn focused_monitor(&self) -> Result<Option<MonitorInfo>, String> {
        Ok(self.monitors()?.into_iter().find(|m| m.focused))
    }
    fn windows(&self) -> Result<Vec<WindowInfo>, String>;
    fn active_window(&self) -> Result<Option<WindowInfo>, String>;
    fn layers(&self) -> Result<Vec<LayerSurfaceInfo>, String>;
    fn cursor_pos(&self) -> Result<CursorPos, String>;
    fn active_xkb_layout(&self) -> Result<Option<XkbLayoutInfo>, String>;
    fn dispatch(&self, cmd: &str) -> Result<String, String>;
    fn dispatch_with_fallback(&self, primary: &str, fallback: &str) -> Result<String, String>;
    fn keyword(&self, key: &str, value: &str) -> Result<String, String>;
    fn focus_window(&self, address: &str) -> Result<String, String>;
    fn close_window(&self, address: &str) -> Result<String, String>;
    fn switch_workspace(&self, id: i32) -> Result<String, String>;
    fn switch_workspace_relative(&self, delta: &str) -> Result<String, String>;
    fn move_window_to_workspace(&self, address: &str, workspace_id: i32) -> Result<String, String>;
    fn toggle_special_workspace(&self, name: &str) -> Result<String, String>;
    fn exec(&self, command: &str) -> Result<String, String>;
    fn get_hyprsunset_state(&self) -> Result<HyprsunsetState, String>;
    fn set_hyprsunset_temperature(&self, kelvin: u32) -> Result<String, String>;
    fn reset_hyprsunset_identity(&self) -> Result<String, String>;
    fn set_hyprsunset_gamma(&self, percent: u32) -> Result<String, String>;
    fn fullscreen_on_monitor(&self, monitor_name: &str) -> Result<bool, String> {
        let monitors = self.monitors()?;
        let Some(mon) = monitors.iter().find(|m| m.name == monitor_name) else {
            return Ok(false);
        };
        if !mon.special_workspace_name.is_empty() {
            return Ok(false);
        }
        let ws_id = mon.active_workspace_id;
        Ok(self
            .windows()?
            .into_iter()
            .any(|w| w.workspace_id == ws_id && w.fullscreen > 0))
    }
}

/// Translates Hyprland `0.57.2` Lua `hl.dsp.*` syntax to `.socket.sock` `dispatch ...` command.
pub fn translate_hl_dsp(cmd: &str) -> String {
    let t = cmd.trim();
    let Some(rest) = t.strip_prefix("hl.dsp.") else {
        return if t.starts_with("dispatch ") {
            t.to_string()
        } else {
            format!("dispatch {t}")
        };
    };
    if let Some(arg) = rest.strip_prefix("exec(").and_then(|s| s.strip_suffix(')')) {
        return format!("dispatch exec {}", strip_quotes(arg));
    }
    if let Some(arg) = rest.strip_prefix("global(").and_then(|s| s.strip_suffix(')')) {
        return format!("dispatch global {}", strip_quotes(arg));
    }
    if let Some(arg) = rest.strip_prefix("workspace(").and_then(|s| s.strip_suffix(')')) {
        return format!("dispatch workspace {}", strip_quotes(arg));
    }
    if rest.starts_with("window.close(") {
        return "dispatch closewindow active".to_string();
    }
    if rest.starts_with("window.focus(")
        && let Some(arg) = rest.strip_prefix("window.focus(").and_then(|s| s.strip_suffix(')'))
    {
        return format!("dispatch focuswindow address:{}", strip_quotes(arg));
    }
    if rest.starts_with("window.moveToWorkspace(")
        && let Some(arg) = rest
            .strip_prefix("window.moveToWorkspace(")
            .and_then(|s| s.strip_suffix(')'))
    {
        return format!("dispatch movetoworkspace {}", strip_quotes(arg));
    }
    if rest.starts_with("specialWorkspace.toggle(")
        && let Some(arg) = rest
            .strip_prefix("specialWorkspace.toggle(")
            .and_then(|s| s.strip_suffix(')'))
    {
        return format!("dispatch togglespecialworkspace {}", strip_quotes(arg));
    }
    format!("dispatch {rest}")
}

fn strip_quotes(s: &str) -> &str {
    let t = s.trim();
    t.strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .or_else(|| t.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
        .unwrap_or(t)
}

fn is_ipc_error(resp: &str) -> bool {
    let t = resp.trim();
    t.is_empty() || t != "ok" && (t.starts_with("error") || t.contains("Invalid") || t.contains("unknown"))
}

/// Hyprland `0.57.2` backend speaking directly to `.socket.sock` and `.hyprsunset.sock`.
#[derive(Debug, Clone)]
pub struct HyprlandBackend {
    socket1: Option<PathBuf>,
    sunset_socket: Option<PathBuf>,
    timeout: Duration,
}

impl Default for HyprlandBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl HyprlandBackend {
    pub fn new() -> Self {
        let sunset_socket = hypr_socket_path(1)
            .ok()
            .and_then(|p| p.parent().map(|dir| dir.join(".hyprsunset.sock")));
        Self {
            socket1: None,
            sunset_socket,
            timeout: Duration::from_secs(2),
        }
    }

    pub fn with_sockets(socket1: PathBuf, sunset_socket: Option<PathBuf>) -> Self {
        Self {
            socket1: Some(socket1),
            sunset_socket,
            timeout: Duration::from_secs(2),
        }
    }

    fn resolve_socket1(&self) -> Result<PathBuf, String> {
        if let Some(p) = &self.socket1 {
            Ok(p.clone())
        } else {
            hypr_socket_path(1)
        }
    }

    fn send_socket(&self, path: &Path, payload: &str) -> Result<String, String> {
        let mut stream = UnixStream::connect(path)
            .map_err(|e| format!("failed to connect to {}: {e}", path.display()))?;
        let _ = stream.set_read_timeout(Some(self.timeout));
        let _ = stream.set_write_timeout(Some(self.timeout));
        stream
            .write_all(payload.as_bytes())
            .map_err(|e| format!("write error: {e}"))?;
        let mut buf = String::new();
        stream
            .read_to_string(&mut buf)
            .map_err(|e| format!("read error: {e}"))?;
        Ok(buf)
    }

    pub fn query(&self, cmd: &str) -> Result<String, String> {
        let sock = self.resolve_socket1()?;
        self.send_socket(&sock, cmd)
    }

    fn sunset_cmd(&self, cmd: &str) -> Result<String, String> {
        let path = self
            .sunset_socket
            .as_deref()
            .ok_or_else(|| "hyprsunset socket path unavailable".to_string())?;
        self.send_socket(path, cmd)
    }
}

impl WmBackend for HyprlandBackend {
    fn compositor_name(&self) -> &'static str {
        "hyprland"
    }

    fn workspaces(&self) -> Result<Vec<WorkspaceInfo>, String> {
        parse_workspaces_json(&self.query("j/workspaces")?)
    }

    fn active_workspace(&self) -> Result<WorkspaceInfo, String> {
        parse_workspace_obj_json(&self.query("j/activeworkspace")?)
    }

    fn monitors(&self) -> Result<Vec<MonitorInfo>, String> {
        parse_monitors_json(&self.query("j/monitors")?)
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, String> {
        parse_clients_json(&self.query("j/clients")?)
    }

    fn active_window(&self) -> Result<Option<WindowInfo>, String> {
        parse_active_window_json(&self.query("j/activewindow")?)
    }

    fn layers(&self) -> Result<Vec<LayerSurfaceInfo>, String> {
        parse_layers_json(&self.query("j/layers")?)
    }

    fn cursor_pos(&self) -> Result<CursorPos, String> {
        parse_cursor_pos_json(&self.query("j/cursorpos")?)
    }

    fn active_xkb_layout(&self) -> Result<Option<XkbLayoutInfo>, String> {
        parse_devices_xkb_json(&self.query("j/devices")?)
    }

    fn dispatch(&self, cmd: &str) -> Result<String, String> {
        let wire = translate_hl_dsp(cmd);
        let resp = self.query(&wire)?;
        if is_ipc_error(&resp) {
            Err(format!("hyprland dispatch failed for '{wire}': {}", resp.trim()))
        } else {
            Ok(resp.trim().to_string())
        }
    }

    fn dispatch_with_fallback(&self, primary: &str, fallback: &str) -> Result<String, String> {
        match self.dispatch(primary) {
            Ok(ok) => Ok(ok),
            Err(_) => self.dispatch(fallback),
        }
    }

    fn keyword(&self, key: &str, value: &str) -> Result<String, String> {
        let resp = self.query(&format!("keyword {key} {value}"))?;
        if is_ipc_error(&resp) {
            Err(format!("keyword {key} failed: {}", resp.trim()))
        } else {
            Ok(resp.trim().to_string())
        }
    }

    fn focus_window(&self, address: &str) -> Result<String, String> {
        self.dispatch_with_fallback(
            &format!("hl.dsp.window.focus(\"{address}\")"),
            &format!("focuswindow address:{address}"),
        )
    }

    fn close_window(&self, address: &str) -> Result<String, String> {
        self.dispatch(&format!("closewindow address:{address}"))
    }

    fn switch_workspace(&self, id: i32) -> Result<String, String> {
        self.dispatch_with_fallback(
            &format!("hl.dsp.workspace({id})"),
            &format!("workspace {id}"),
        )
    }

    fn switch_workspace_relative(&self, delta: &str) -> Result<String, String> {
        self.dispatch(&format!("workspace {delta}"))
    }

    fn move_window_to_workspace(&self, address: &str, workspace_id: i32) -> Result<String, String> {
        self.dispatch(&format!("movetoworkspace {workspace_id},address:{address}"))
    }

    fn toggle_special_workspace(&self, name: &str) -> Result<String, String> {
        self.dispatch_with_fallback(
            &format!("hl.dsp.specialWorkspace.toggle(\"{name}\")"),
            &format!("togglespecialworkspace {name}"),
        )
    }

    fn exec(&self, command: &str) -> Result<String, String> {
        self.dispatch_with_fallback(
            &format!("hl.dsp.exec(\"{command}\")"),
            &format!("exec {command}"),
        )
    }

    fn get_hyprsunset_state(&self) -> Result<HyprsunsetState, String> {
        let temp = self.sunset_cmd("temperature")?.trim().parse::<u32>().ok();
        let gamma = self.sunset_cmd("gamma")?.trim().parse::<u32>().ok();
        Ok(HyprsunsetState { temperature: temp, gamma })
    }

    fn set_hyprsunset_temperature(&self, kelvin: u32) -> Result<String, String> {
        self.sunset_cmd(&format!("temperature {kelvin}")).map(|s| s.trim().to_string())
    }

    fn reset_hyprsunset_identity(&self) -> Result<String, String> {
        self.sunset_cmd("identity").map(|s| s.trim().to_string())
    }

    fn set_hyprsunset_gamma(&self, percent: u32) -> Result<String, String> {
        let clamped = percent.clamp(25, 100);
        self.sunset_cmd(&format!("gamma {clamped}")).map(|s| s.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// JSON parsers for Hyprland 0.57.2 responses
// ---------------------------------------------------------------------------

fn ws_from_val(v: &Val) -> Option<WorkspaceInfo> {
    Some(WorkspaceInfo {
        id: v.get("id")?.as_i32()?,
        name: v.get("name").and_then(Val::as_str).unwrap_or("").into(),
        monitor: v.get("monitor").and_then(Val::as_str).unwrap_or("").into(),
        monitor_id: v.get("monitorID").and_then(Val::as_i32).unwrap_or(-1),
        windows: v.get("windows").and_then(Val::as_u32).unwrap_or(0),
        has_fullscreen: v.get("hasfullscreen").and_then(Val::as_bool).unwrap_or(false),
        last_window: v.get("lastwindow").and_then(Val::as_str).unwrap_or("").into(),
        last_window_title: v.get("lastwindowtitle").and_then(Val::as_str).unwrap_or("").into(),
        is_persistent: v.get("ispersistent").and_then(Val::as_bool).unwrap_or(false),
        tiled_layout: v.get("tiledLayout").and_then(Val::as_str).unwrap_or("").into(),
    })
}

pub fn parse_workspaces_json(raw: &str) -> Result<Vec<WorkspaceInfo>, String> {
    let root = Val::parse(raw)?;
    let arr = root.as_arr().ok_or("expected JSON array for workspaces")?;
    Ok(arr.iter().filter_map(ws_from_val).collect())
}

pub fn parse_workspace_obj_json(raw: &str) -> Result<WorkspaceInfo, String> {
    let root = Val::parse(raw)?;
    ws_from_val(&root).ok_or_else(|| "invalid activeworkspace JSON".into())
}

pub fn parse_monitors_json(raw: &str) -> Result<Vec<MonitorInfo>, String> {
    let root = Val::parse(raw)?;
    let arr = root.as_arr().ok_or("expected JSON array for monitors")?;
    let mut out = Vec::new();
    for m in arr {
        let mut reserved = [0i32; 4];
        if let Some(ra) = m.get("reserved").and_then(Val::as_arr) {
            for (idx, val) in ra.iter().take(4).enumerate() {
                reserved[idx] = val.as_i32().unwrap_or(0);
            }
        }
        let aw = m.get("activeWorkspace");
        let sw = m.get("specialWorkspace");
        out.push(MonitorInfo {
            id: m.get("id").and_then(Val::as_i32).unwrap_or(0),
            name: m.get("name").and_then(Val::as_str).unwrap_or("").into(),
            description: m.get("description").and_then(Val::as_str).unwrap_or("").into(),
            x: m.get("x").and_then(Val::as_i32).unwrap_or(0),
            y: m.get("y").and_then(Val::as_i32).unwrap_or(0),
            width: m.get("width").and_then(Val::as_u32).unwrap_or(0),
            height: m.get("height").and_then(Val::as_u32).unwrap_or(0),
            scale: m.get("scale").and_then(Val::as_f64).unwrap_or(1.0),
            refresh_rate: m.get("refreshRate").and_then(Val::as_f64).unwrap_or(60.0),
            reserved,
            active_workspace_id: aw.and_then(|v| v.get("id")).and_then(Val::as_i32).unwrap_or(0),
            active_workspace_name: aw.and_then(|v| v.get("name")).and_then(Val::as_str).unwrap_or("").into(),
            special_workspace_name: sw.and_then(|v| v.get("name")).and_then(Val::as_str).unwrap_or("").into(),
            focused: m.get("focused").and_then(Val::as_bool).unwrap_or(false),
            dpms_status: m.get("dpmsStatus").and_then(Val::as_bool).unwrap_or(true),
            disabled: m.get("disabled").and_then(Val::as_bool).unwrap_or(false),
        });
    }
    Ok(out)
}

fn win_from_val(w: &Val) -> Option<WindowInfo> {
    let address = w.get("address")?.as_str()?;
    if address.is_empty() {
        return None;
    }
    let at = w.get("at").and_then(Val::as_arr);
    let size = w.get("size").and_then(Val::as_arr);
    let ws = w.get("workspace");
    Some(WindowInfo {
        address: address.into(),
        mapped: w.get("mapped").and_then(Val::as_bool).unwrap_or(true),
        hidden: w.get("hidden").and_then(Val::as_bool).unwrap_or(false),
        visible: w.get("visible").and_then(Val::as_bool).unwrap_or(true),
        x: at.and_then(|a| a.first()).and_then(Val::as_i32).unwrap_or(0),
        y: at.and_then(|a| a.get(1)).and_then(Val::as_i32).unwrap_or(0),
        width: size.and_then(|a| a.first()).and_then(Val::as_i32).unwrap_or(0),
        height: size.and_then(|a| a.get(1)).and_then(Val::as_i32).unwrap_or(0),
        workspace_id: ws.and_then(|v| v.get("id")).and_then(Val::as_i32).unwrap_or(0),
        workspace_name: ws.and_then(|v| v.get("name")).and_then(Val::as_str).unwrap_or("").into(),
        monitor_id: w.get("monitor").and_then(Val::as_i32).unwrap_or(0),
        floating: w.get("floating").and_then(Val::as_bool).unwrap_or(false),
        pinned: w.get("pinned").and_then(Val::as_bool).unwrap_or(false),
        fullscreen: w.get("fullscreen").and_then(Val::as_i32).unwrap_or(0),
        class: w.get("class").and_then(Val::as_str).unwrap_or("").into(),
        title: w.get("title").and_then(Val::as_str).unwrap_or("").into(),
        initial_class: w.get("initialClass").and_then(Val::as_str).unwrap_or("").into(),
        pid: w.get("pid").and_then(Val::as_i32).unwrap_or(0),
        xwayland: w.get("xwayland").and_then(Val::as_bool).unwrap_or(false),
        focus_history_id: w.get("focusHistoryID").and_then(Val::as_i32).unwrap_or(0),
        urgent: false,
    })
}

pub fn parse_clients_json(raw: &str) -> Result<Vec<WindowInfo>, String> {
    let root = Val::parse(raw)?;
    let arr = root.as_arr().ok_or("expected JSON array for clients")?;
    Ok(arr.iter().filter_map(win_from_val).collect())
}

pub fn parse_active_window_json(raw: &str) -> Result<Option<WindowInfo>, String> {
    let root = Val::parse(raw)?;
    Ok(win_from_val(&root))
}

pub fn parse_layers_json(raw: &str) -> Result<Vec<LayerSurfaceInfo>, String> {
    let root = Val::parse(raw)?;
    let monitors = root.as_obj().ok_or("expected JSON object for layers")?;
    let mut out = Vec::new();
    for (mon_name, mon_val) in monitors {
        let Some(levels) = mon_val.get("levels").and_then(Val::as_obj) else {
            continue;
        };
        for (lvl_key, items_val) in levels {
            let level = lvl_key.parse::<u8>().unwrap_or(0);
            let Some(items) = items_val.as_arr() else {
                continue;
            };
            for it in items {
                out.push(LayerSurfaceInfo {
                    monitor: mon_name.clone(),
                    level,
                    address: it.get("address").and_then(Val::as_str).unwrap_or("").into(),
                    x: it.get("x").and_then(Val::as_i32).unwrap_or(0),
                    y: it.get("y").and_then(Val::as_i32).unwrap_or(0),
                    width: it.get("w").and_then(Val::as_i32).unwrap_or(0),
                    height: it.get("h").and_then(Val::as_i32).unwrap_or(0),
                    alpha: it.get("alpha").and_then(Val::as_f64).unwrap_or(1.0),
                    namespace: it.get("namespace").and_then(Val::as_str).unwrap_or("").into(),
                    pid: it.get("pid").and_then(Val::as_i32).unwrap_or(0),
                });
            }
        }
    }
    Ok(out)
}

pub fn parse_cursor_pos_json(raw: &str) -> Result<CursorPos, String> {
    let root = Val::parse(raw)?;
    Ok(CursorPos {
        x: root.get("x").and_then(Val::as_i32).unwrap_or(0),
        y: root.get("y").and_then(Val::as_i32).unwrap_or(0),
    })
}

pub fn parse_devices_xkb_json(raw: &str) -> Result<Option<XkbLayoutInfo>, String> {
    let root = Val::parse(raw)?;
    let Some(kbs) = root.get("keyboards").and_then(Val::as_arr) else {
        return Ok(None);
    };
    let chosen = kbs
        .iter()
        .find(|k| k.get("main").and_then(Val::as_bool) == Some(true))
        .or_else(|| kbs.first());
    let Some(kb) = chosen else {
        return Ok(None);
    };
    let layout_raw = kb.get("layout").and_then(Val::as_str).unwrap_or("us");
    let active_idx = kb.get("active_layout_index").and_then(Val::as_u32).unwrap_or(0);
    let code = layout_raw
        .split(',')
        .nth(active_idx as usize)
        .unwrap_or(layout_raw)
        .trim()
        .to_ascii_uppercase();
    Ok(Some(XkbLayoutInfo {
        keyboard: kb.get("name").and_then(Val::as_str).unwrap_or("").into(),
        layout_code: code,
        active_keymap: kb.get("active_keymap").and_then(Val::as_str).unwrap_or("").into(),
        active_layout_index: active_idx,
        caps_lock: kb.get("capsLock").and_then(Val::as_bool).unwrap_or(false),
        num_lock: kb.get("numLock").and_then(Val::as_bool).unwrap_or(false),
    }))
}
