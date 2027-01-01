use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fmt;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Deserializer};

/// Hyprland special workspace used to store minimized dock windows.
pub const MINIMIZED_WORKSPACE: &str = "special:minimized";

/// Errors returned by Hyprland IPC operations.
#[derive(Debug)]
pub enum HyprError {
    SocketNotFound(&'static str),
    Io(io::Error),
    Json(serde_json::Error),
    InvalidArgument(String),
    DispatchFailed(String),
}

impl fmt::Display for HyprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SocketNotFound(name) => write!(f, "Hyprland socket {name} not found"),
            Self::Io(err) => write!(f, "Hyprland IPC I/O error: {err}"),
            Self::Json(err) => write!(f, "Hyprland IPC JSON error: {err}"),
            Self::InvalidArgument(msg) => write!(f, "invalid Hyprland IPC argument: {msg}"),
            Self::DispatchFailed(resp) => write!(f, "Hyprland dispatch failed: {resp}"),
        }
    }
}

impl std::error::Error for HyprError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Json(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for HyprError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for HyprError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

/// Discover a Hyprland Unix socket (`.socket.sock` or `.socket2.sock`).
///
/// Checks `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/<filename>` first,
/// then falls back to `/tmp/hypr/$HYPRLAND_INSTANCE_SIGNATURE/<filename>`.
pub fn hyprland_socket_path(filename: &str) -> Option<PathBuf> {
    let sig = env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    let runtime_dir = env::var("XDG_RUNTIME_DIR").ok();
    resolve_socket_path(&sig, runtime_dir.as_deref(), filename)
}

fn resolve_socket_path(sig: &str, runtime_dir: Option<&str>, filename: &str) -> Option<PathBuf> {
    if sig.is_empty() {
        return None;
    }
    let primary_root = runtime_dir.filter(|s| !s.is_empty()).unwrap_or("/tmp");
    let primary = PathBuf::from(primary_root)
        .join("hypr")
        .join(sig)
        .join(filename);
    if primary.exists() {
        return Some(primary);
    }
    if primary_root != "/tmp" {
        let legacy = PathBuf::from("/tmp/hypr").join(sig).join(filename);
        if legacy.exists() {
            return Some(legacy);
        }
    }
    None
}

/// Discover Hyprland's request/dispatch socket (`.socket.sock`).
pub fn request_socket_path() -> Option<PathBuf> {
    hyprland_socket_path(".socket.sock")
}

/// Discover Hyprland's event stream socket (`.socket2.sock`).
pub fn event_socket_path() -> Option<PathBuf> {
    hyprland_socket_path(".socket2.sock")
}

/// Normalize a Hyprland window address to lowercase `0x...` form.
///
/// Returns an empty string for empty or null (`0x0`, `0`) addresses so
/// `.socket2.sock` (no `0x` prefix) and `j/clients` (`0x` prefix) match reliably.
pub fn normalize_address(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.is_empty() || hex.bytes().all(|b| b == b'0') {
        return String::new();
    }
    format!("0x{}", hex.to_ascii_lowercase())
}

fn validate_address(addr: &str) -> Result<String, HyprError> {
    let trimmed = addr.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(HyprError::InvalidArgument(format!(
            "invalid window address: {addr:?}"
        )));
    }
    if hex.bytes().all(|b| b == b'0') {
        return Err(HyprError::InvalidArgument(format!(
            "null window address: {addr:?}"
        )));
    }
    Ok(format!("0x{}", hex.to_ascii_lowercase()))
}

fn validate_workspace_name(workspace: &str) -> Result<&str, HyprError> {
    let trimmed = workspace.trim();
    if trimmed.is_empty()
        || trimmed.contains('\0')
        || trimmed.contains('\n')
        || trimmed.contains('\r')
        || trimmed.contains(',')
    {
        return Err(HyprError::InvalidArgument(format!(
            "invalid workspace name: {workspace:?}"
        )));
    }
    Ok(trimmed)
}

fn validate_exec_cmd(cmd: &str) -> Result<&str, HyprError> {
    if cmd.trim().is_empty() || cmd.contains('\0') || cmd.contains('\n') || cmd.contains('\r') {
        return Err(HyprError::InvalidArgument(
            "exec command must be non-empty and single-line".to_string(),
        ));
    }
    Ok(cmd)
}

/// Flattened window metadata returned by Hyprland `j/clients` and `j/activewindow`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HyprClientInfo {
    pub address: String,
    pub class: String,
    pub initial_class: String,
    pub title: String,
    pub pid: i32,
    pub workspace_id: i64,
    pub workspace_name: String,
    pub monitor_id: i64,
    pub mapped: bool,
    pub hidden: bool,
    pub floating: bool,
    /// Window top-left position `[x, y]` in Hyprland logical layout coordinates.
    pub at: [i32; 2],
    /// Window dimensions `[w, h]` in Hyprland logical layout coordinates.
    pub size: [i32; 2],
    /// Hyprland fullscreen mode (`0` = none, `1` = maximized, `2` = fullscreen, `3` = both).
    pub fullscreen: u8,
}

impl HyprClientInfo {
    /// Returns `Some((x, y, w, h))` suitable for `grim -g` when the window has positive dimensions.
    pub fn capture_geometry(&self) -> Option<(i32, i32, i32, i32)> {
        if self.size[0] > 0 && self.size[1] > 0 {
            Some((self.at[0], self.at[1], self.size[0], self.size[1]))
        } else {
            None
        }
    }

    /// Returns `true` if the window is on `special:minimized`.
    pub fn is_minimized(&self) -> bool {
        self.workspace_name == MINIMIZED_WORKSPACE
    }

    /// Returns `true` if the window has a fullscreen or maximized mode set.
    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen != 0
    }

    /// Returns `true` only for true fullscreen (`fullscreen >= 2`), excluding maximize-only.
    pub fn is_true_fullscreen(&self) -> bool {
        self.fullscreen >= 2
    }

    /// Returns a positive PID suitable for `/proc/<pid>` inspection.
    pub fn positive_pid(&self) -> Option<u32> {
        u32::try_from(self.pid).ok().filter(|&p| p > 0)
    }
}

#[derive(Debug, Default, Deserialize)]
struct RawWorkspaceRef {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    name: String,
}

#[derive(Debug, Default, Deserialize)]
struct RawHyprClient {
    #[serde(default)]
    address: String,
    #[serde(default)]
    class: String,
    #[serde(default, rename = "initialClass")]
    initial_class: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    pid: i32,
    #[serde(default)]
    workspace: RawWorkspaceRef,
    #[serde(default, rename = "monitor")]
    monitor_id: i64,
    #[serde(default)]
    mapped: bool,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    floating: bool,
    #[serde(default)]
    at: [i32; 2],
    #[serde(default)]
    size: [i32; 2],
    #[serde(default, deserialize_with = "deserialize_fullscreen")]
    fullscreen: u8,
}

impl From<RawHyprClient> for HyprClientInfo {
    fn from(raw: RawHyprClient) -> Self {
        Self {
            address: normalize_address(&raw.address),
            class: raw.class,
            initial_class: raw.initial_class,
            title: raw.title,
            pid: raw.pid,
            workspace_id: raw.workspace.id,
            workspace_name: raw.workspace.name,
            monitor_id: raw.monitor_id,
            mapped: raw.mapped,
            hidden: raw.hidden,
            floating: raw.floating,
            at: raw.at,
            size: raw.size,
            fullscreen: raw.fullscreen,
        }
    }
}

fn deserialize_fullscreen<'de, D>(deserializer: D) -> Result<u8, D::Error>
where
    D: Deserializer<'de>,
{
    struct FullscreenVisitor;

    impl serde::de::Visitor<'_> for FullscreenVisitor {
        type Value = u8;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a fullscreen mode integer or boolean")
        }

        fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
            Ok(if value { 2 } else { 0 })
        }

        fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
            Ok(value.min(u8::MAX as u64) as u8)
        }

        fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
            Ok(value.clamp(0, u8::MAX as i64) as u8)
        }
    }

    deserializer.deserialize_any(FullscreenVisitor)
}

#[derive(Debug, Default, Deserialize)]
struct RawActiveWorkspace {
    #[serde(default)]
    hasfullscreen: bool,
}

/// Parse Hyprland's `j/clients` JSON response.
pub fn parse_clients_json(json: &str) -> Result<Vec<HyprClientInfo>, HyprError> {
    let raw: Vec<RawHyprClient> = serde_json::from_str(json)?;
    Ok(raw
        .into_iter()
        .map(HyprClientInfo::from)
        .filter(|c| !c.address.is_empty())
        .collect())
}

/// Parse Hyprland's `j/activewindow` JSON response.
///
/// Hyprland returns `{}` when no window is focused, which maps to `Ok(None)`.
pub fn parse_active_window_json(json: &str) -> Result<Option<HyprClientInfo>, HyprError> {
    let raw: RawHyprClient = serde_json::from_str(json)?;
    let info = HyprClientInfo::from(raw);
    if info.address.is_empty() {
        Ok(None)
    } else {
        Ok(Some(info))
    }
}

/// Parse Hyprland's `j/activeworkspace` JSON response for `hasfullscreen`.
pub fn parse_active_workspace_fullscreen_json(json: &str) -> Result<bool, HyprError> {
    let raw: RawActiveWorkspace = serde_json::from_str(json)?;
    Ok(raw.hasfullscreen)
}

/// Spawn a command detached from the dock without invoking a shell.
///
/// Uses a `setsid()` + double-fork inside `pre_exec` so the grandchild is
/// reparented to PID 1 / subreaper and no zombie or reaper thread remains.
pub fn spawn_detached(argv: &[String], activation_token: Option<&str>) -> io::Result<()> {
    let Some(program) = argv.first() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "spawn argv must not be empty",
        ));
    };
    if program.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "spawn program must not be empty",
        ));
    }

    let mut cmd = Command::new(program);
    cmd.args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    if let Some(token) = activation_token.filter(|t| !t.is_empty()) {
        cmd.env("XDG_ACTIVATION_TOKEN", token);
    }

    // SAFETY: `setsid`, `fork`, and `_exit` are all async-signal-safe POSIX calls.
    // The intermediate child exits immediately with status 0; the grandchild inherits
    // Command's CLOEXEC error pipe until execvp succeeds or reports errno back to spawn().
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            let pid = libc::fork();
            if pid < 0 {
                return Err(io::Error::last_os_error());
            }
            if pid > 0 {
                libc::_exit(0);
            }
            Ok(())
        });
    }

    let mut child = cmd.spawn()?;
    // Reap the immediate intermediate child, which called _exit(0).
    let _ = child.wait();
    Ok(())
}

/// Synchronous request/dispatch client for Hyprland's `.socket.sock`.
#[derive(Debug, Clone)]
pub struct HyprlandClient {
    socket_path: PathBuf,
}

fn escape_lua_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\0' => {}
            _ => out.push(ch),
        }
    }
    out
}

fn format_lua_workspace_arg(workspace: &str) -> String {
    if workspace.chars().all(|c| c.is_ascii_digit()) {
        workspace.to_string()
    } else {
        format!("\"{}\"", escape_lua_string(workspace))
    }
}

fn parse_cursor_pos(raw: &str) -> Option<(i32, i32)> {
    let (xs, ys) = raw.trim().split_once(',')?;
    let x = xs.trim().parse::<i32>().ok()?;
    let y = ys.trim().parse::<i32>().ok()?;
    Some((x, y))
}

impl HyprlandClient {
    /// Discover Hyprland's `.socket.sock` from the environment.
    pub fn new() -> Result<Self, HyprError> {
        let socket_path = request_socket_path().ok_or(HyprError::SocketNotFound(".socket.sock"))?;
        Ok(Self { socket_path })
    }

    /// Construct a client targeting an explicit socket path (useful in tests).
    pub fn with_socket_path(socket_path: PathBuf) -> Self {
        Self { socket_path }
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Send a raw request string to `.socket.sock` and return the UTF-8 response.
    pub fn send_raw(&self, request: &str) -> Result<String, HyprError> {
        let mut stream = UnixStream::connect(&self.socket_path)?;
        stream.write_all(request.as_bytes())?;
        stream.flush()?;
        let mut buf = String::with_capacity(512);
        stream.read_to_string(&mut buf)?;
        Ok(buf)
    }

    fn dispatch_dual(&self, lua_cmd: &str, legacy_cmd: &str) -> Result<(), HyprError> {
        let lua_resp = self.send_raw(&format!("dispatch {lua_cmd}"))?;
        let lua_trimmed = lua_resp.trim();
        if lua_trimmed == "ok" {
            return Ok(());
        }
        // Fallback cleanly to legacy hyprlang syntax for Hyprland <= 0.54.
        let legacy_resp = self.send_raw(&format!("dispatch {legacy_cmd}"))?;
        let legacy_trimmed = legacy_resp.trim();
        if legacy_trimmed == "ok" {
            return Ok(());
        }
        Err(HyprError::DispatchFailed(format!(
            "{lua_trimmed} (legacy fallback: {legacy_trimmed})"
        )))
    }

    /// Query all clients via `j/clients`.
    pub fn clients(&self) -> Result<Vec<HyprClientInfo>, HyprError> {
        let json = self.send_raw("j/clients")?;
        parse_clients_json(&json)
    }

    /// Query the currently focused client via `j/activewindow`.
    pub fn active_window(&self) -> Result<Option<HyprClientInfo>, HyprError> {
        let json = self.send_raw("j/activewindow")?;
        parse_active_window_json(&json)
    }

    /// Query whether the active workspace currently has a fullscreen window.
    pub fn active_workspace_fullscreen(&self) -> Result<bool, HyprError> {
        let json = self.send_raw("j/activeworkspace")?;
        parse_active_workspace_fullscreen_json(&json)
    }

    /// Query current global cursor position via `cursorpos`.
    pub fn cursor_pos(&self) -> Option<(i32, i32)> {
        let raw = self.send_raw("cursorpos").ok()?;
        parse_cursor_pos(&raw)
    }

    /// Move cursor back to `(x, y)` without warping to newly focused windows.
    pub fn move_cursor(&self, x: i32, y: i32) -> Result<(), HyprError> {
        self.dispatch_dual(
            &format!("hl.dsp.cursor.move({{ x = {x}, y = {y} }})"),
            &format!("movecursor {x} {y}"),
        )
    }

    /// Focus a window by address without warping the pointer away from the dock.
    pub fn focus_window(&self, addr: &str) -> Result<(), HyprError> {
        let addr = validate_address(addr)?;
        let saved_cursor = self.cursor_pos();
        if let Some((x, y)) = saved_cursor {
            let batch_lua = format!(
                "[[BATCH]]dispatch hl.dsp.focus({{ window = \"address:{addr}\" }});dispatch hl.dsp.cursor.move({{ x = {x}, y = {y} }})"
            );
            if let Ok(resp) = self.send_raw(&batch_lua)
                && resp.lines().all(|l| l.trim().is_empty() || l.trim() == "ok")
                && resp.contains("ok")
            {
                return Ok(());
            }
        }
        self.dispatch_dual(
            &format!("hl.dsp.focus({{ window = \"address:{addr}\" }})"),
            &format!("focuswindow address:{addr}"),
        )?;
        if let Some((x, y)) = saved_cursor {
            let _ = self.move_cursor(x, y);
        }
        Ok(())
    }

    /// Close a window gracefully by address (with or without `0x` prefix).
    pub fn close_window(&self, addr: &str) -> Result<(), HyprError> {
        let addr = validate_address(addr)?;
        self.dispatch_dual(
            &format!("hl.dsp.window.close({{ window = \"address:{addr}\" }})"),
            &format!("closewindow address:{addr}"),
        )
    }

    /// Minimize a window silently into `special:minimized`.
    pub fn minimize_window(&self, addr: &str) -> Result<(), HyprError> {
        let addr = validate_address(addr)?;
        self.dispatch_dual(
            &format!(
                "hl.dsp.window.move({{ workspace = \"{MINIMIZED_WORKSPACE}\", follow = false, window = \"address:{addr}\" }})"
            ),
            &format!("movetoworkspacesilent {MINIMIZED_WORKSPACE},address:{addr}"),
        )
    }

    /// Restore a window from `special:minimized` to `target_workspace` and focus it
    /// without warping the pointer to the center of the window.
    pub fn restore_window(&self, addr: &str, target_workspace: &str) -> Result<(), HyprError> {
        let addr = validate_address(addr)?;
        let workspace = validate_workspace_name(target_workspace)?;
        let lua_ws = format_lua_workspace_arg(workspace);
        let saved_cursor = self.cursor_pos();
        self.dispatch_dual(
            &format!(
                "hl.dsp.window.move({{ workspace = {lua_ws}, follow = true, window = \"address:{addr}\" }})"
            ),
            &format!("movetoworkspace {workspace},address:{addr}"),
        )?;
        let _ = self.focus_window(&addr);
        if let Some((x, y)) = saved_cursor {
            let _ = self.move_cursor(x, y);
        }
        Ok(())
    }

    /// Ask Hyprland to run a single-line command via `dispatch exec`.
    pub fn exec_cmd(&self, cmd: &str) -> Result<(), HyprError> {
        let cmd = validate_exec_cmd(cmd)?;
        let escaped = escape_lua_string(cmd);
        self.dispatch_dual(
            &format!("hl.dsp.exec_cmd(\"{escaped}\")"),
            &format!("exec {cmd}"),
        )
    }

    /// Spawn an executable directly (detached, no shell), setting `XDG_ACTIVATION_TOKEN` if given.
    pub fn spawn_argv(
        &self,
        argv: &[String],
        activation_token: Option<&str>,
    ) -> Result<(), HyprError> {
        spawn_detached(argv, activation_token).map_err(HyprError::Io)
    }
}

/// Typed events parsed from Hyprland's `.socket2.sock` stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HyprEvent {
    OpenWindow {
        addr: String,
        workspace: String,
        class: String,
        title: String,
    },
    CloseWindow {
        addr: String,
    },
    ActiveWindow {
        class: String,
        title: String,
    },
    ActiveWindowAddr {
        addr: String,
    },
    MoveWindow {
        addr: String,
        workspace: String,
    },
    Fullscreen(bool),
    Urgent {
        addr: String,
    },
    Workspace {
        name: String,
    },
    FocusedMon {
        name: String,
        workspace: String,
    },
}

/// Parse a single `.socket2.sock` line into a typed `HyprEvent`.
///
/// Uses bounded splits so commas inside window titles are preserved intact.
pub fn parse_socket2_line(line: &str) -> Option<HyprEvent> {
    let line = line.trim_end_matches(['\r', '\n']);
    let (kind, payload) = line.split_once(">>")?;
    match kind {
        "openwindow" => {
            let mut parts = payload.splitn(4, ',');
            let addr = normalize_address(parts.next()?);
            let workspace = parts.next()?.to_string();
            let class = parts.next()?.to_string();
            let title = parts.next()?.to_string();
            Some(HyprEvent::OpenWindow {
                addr,
                workspace,
                class,
                title,
            })
        }
        "closewindow" => Some(HyprEvent::CloseWindow {
            addr: normalize_address(payload),
        }),
        "activewindow" => {
            let (class, title) = payload.split_once(',')?;
            Some(HyprEvent::ActiveWindow {
                class: class.to_string(),
                title: title.to_string(),
            })
        }
        "activewindowv2" => Some(HyprEvent::ActiveWindowAddr {
            addr: normalize_address(payload),
        }),
        "movewindow" => {
            let (addr, workspace) = payload.split_once(',')?;
            Some(HyprEvent::MoveWindow {
                addr: normalize_address(addr),
                workspace: workspace.to_string(),
            })
        }
        "fullscreen" => match payload {
            "1" => Some(HyprEvent::Fullscreen(true)),
            "0" => Some(HyprEvent::Fullscreen(false)),
            _ => None,
        },
        "urgent" => Some(HyprEvent::Urgent {
            addr: normalize_address(payload),
        }),
        "workspace" => Some(HyprEvent::Workspace {
            name: payload.to_string(),
        }),
        "focusedmon" => {
            let (name, workspace) = payload.split_once(',')?;
            Some(HyprEvent::FocusedMon {
                name: name.to_string(),
                workspace: workspace.to_string(),
            })
        }
        _ => None,
    }
}

/// Non-blocking reader over Hyprland's `.socket2.sock` event stream.
///
/// Register `stream()` / `AsFd` with `calloop` or `epoll` for 0% CPU wakeups.
pub struct HyprlandEventStream {
    stream: UnixStream,
    pending: Vec<u8>,
    closed: bool,
}

impl HyprlandEventStream {
    /// Connect to Hyprland's `.socket2.sock` if present in the environment.
    pub fn connect() -> io::Result<Option<Self>> {
        let Some(path) = event_socket_path() else {
            return Ok(None);
        };
        Self::connect_path(&path).map(Some)
    }

    /// Connect to an explicit `.socket2.sock` path (useful in tests).
    pub fn connect_path(path: &Path) -> io::Result<Self> {
        let stream = UnixStream::connect(path)?;
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            pending: Vec::with_capacity(512),
            closed: false,
        })
    }

    pub fn stream(&self) -> &UnixStream {
        &self.stream
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Drain all currently available bytes and return parsed events without blocking.
    ///
    /// Returns `Err(UnexpectedEof)` once the peer closes the socket and all buffered
    /// complete lines have been drained.
    pub fn read_events(&mut self) -> io::Result<Vec<HyprEvent>> {
        let mut buf = [0u8; 4096];
        let mut saw_eof = false;

        if !self.closed {
            loop {
                match self.stream.read(&mut buf) {
                    Ok(0) => {
                        saw_eof = true;
                        break;
                    }
                    Ok(n) => self.pending.extend_from_slice(&buf[..n]),
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                    Err(err) => return Err(err),
                }
            }
        } else {
            saw_eof = true;
        }

        let mut events = Vec::new();
        while let Some(pos) = self.pending.iter().position(|&b| b == b'\n') {
            let line = String::from_utf8_lossy(&self.pending[..pos]);
            if let Some(ev) = parse_socket2_line(&line) {
                events.push(ev);
            }
            self.pending.drain(..=pos);
        }

        if saw_eof {
            self.closed = true;
            if events.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Hyprland socket2 closed",
                ));
            }
        }

        Ok(events)
    }
}

impl AsRawFd for HyprlandEventStream {
    fn as_raw_fd(&self) -> RawFd {
        self.stream.as_raw_fd()
    }
}

impl AsFd for HyprlandEventStream {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.stream.as_fd()
    }
}

/// Aggregated running/focused/minimized/urgent state for an application class.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppWindowState {
    pub running: bool,
    pub focused: bool,
    /// `true` when the app is running and all of its windows are in `special:minimized`.
    pub minimized: bool,
    pub urgent: bool,
    pub window_count: usize,
    pub minimized_count: usize,
    /// Normalized addresses of non-minimized open windows.
    pub windows: Vec<String>,
    /// Normalized addresses of windows currently in `special:minimized`.
    pub minimized_windows: Vec<String>,
}

/// In-memory store tracking open windows, minimized windows, focus, urgency, and fullscreen.
#[derive(Debug, Default)]
pub struct WindowTracker {
    clients: BTreeMap<String, HyprClientInfo>,
    minimized_last_workspace: HashMap<String, String>,
    focused_addr: Option<String>,
    urgent_addrs: BTreeSet<String>,
    active_workspace: Option<String>,
    focused_monitor: Option<String>,
    fullscreen: bool,
}

impl WindowTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace tracker state from a fresh `j/clients`, `j/activewindow`, and fullscreen snapshot.
    pub fn sync_snapshot(
        &mut self,
        clients: Vec<HyprClientInfo>,
        active_addr: Option<&str>,
        fullscreen: bool,
    ) {
        self.clients.clear();
        for mut info in clients {
            info.address = normalize_address(&info.address);
            if info.address.is_empty() {
                continue;
            }
            self.clients.insert(info.address.clone(), info);
        }

        self.urgent_addrs.retain(|addr| self.clients.contains_key(addr));
        self.minimized_last_workspace.retain(|addr, _| {
            self.clients
                .get(addr)
                .is_some_and(HyprClientInfo::is_minimized)
        });

        self.focused_addr = active_addr
            .map(normalize_address)
            .filter(|addr| !addr.is_empty() && self.clients.contains_key(addr));
        if let Some(ref addr) = self.focused_addr {
            self.urgent_addrs.remove(addr);
        }
        self.fullscreen = fullscreen;
    }

    /// Insert or refresh a single client record (e.g. to backfill PID after `OpenWindow`).
    pub fn refresh_client(&mut self, mut info: HyprClientInfo) -> bool {
        info.address = normalize_address(&info.address);
        if info.address.is_empty() {
            return false;
        }
        let changed = self.clients.get(&info.address) != Some(&info);
        self.clients.insert(info.address.clone(), info);
        changed
    }

    /// Apply a typed `.socket2.sock` event, returning `true` if observable state changed.
    pub fn apply_event(&mut self, event: &HyprEvent) -> bool {
        match event {
            HyprEvent::OpenWindow {
                addr,
                workspace,
                class,
                title,
            } => {
                let addr = normalize_address(addr);
                if addr.is_empty() {
                    return false;
                }
                let ws_id = workspace.parse::<i64>().unwrap_or(0);
                if let Some(existing) = self.clients.get_mut(&addr) {
                    existing.workspace_name = workspace.clone();
                    existing.workspace_id = ws_id;
                    existing.class = class.clone();
                    existing.title = title.clone();
                    existing.mapped = true;
                } else {
                    self.clients.insert(
                        addr.clone(),
                        HyprClientInfo {
                            address: addr,
                            class: class.clone(),
                            initial_class: class.clone(),
                            title: title.clone(),
                            pid: 0,
                            workspace_id: ws_id,
                            workspace_name: workspace.clone(),
                            monitor_id: 0,
                            mapped: true,
                            hidden: false,
                            floating: false,
                            at: [0, 0],
                            size: [0, 0],
                            fullscreen: 0,
                        },
                    );
                }
                true
            }
            HyprEvent::CloseWindow { addr } => {
                let addr = normalize_address(addr);
                let mut changed = self.clients.remove(&addr).is_some();
                changed |= self.urgent_addrs.remove(&addr);
                self.minimized_last_workspace.remove(&addr);
                if self.focused_addr.as_deref() == Some(addr.as_str()) {
                    self.focused_addr = None;
                    changed = true;
                }
                changed
            }
            HyprEvent::ActiveWindow { class, title } => {
                let Some(ref addr) = self.focused_addr else {
                    return false;
                };
                let Some(client) = self.clients.get_mut(addr) else {
                    return false;
                };
                if !class.is_empty() && !client.class.eq_ignore_ascii_case(class) {
                    return false;
                }
                let mut changed = false;
                if !class.is_empty() && client.class != *class {
                    client.class = class.clone();
                    changed = true;
                }
                if client.title != *title {
                    client.title = title.clone();
                    changed = true;
                }
                changed
            }
            HyprEvent::ActiveWindowAddr { addr } => {
                let normalized = normalize_address(addr);
                let next = (!normalized.is_empty()).then_some(normalized);
                let mut changed = self.focused_addr != next;
                if let Some(ref focused) = next {
                    changed |= self.urgent_addrs.remove(focused);
                }
                self.focused_addr = next;
                changed
            }
            HyprEvent::MoveWindow { addr, workspace } => {
                let addr = normalize_address(addr);
                let Some(client) = self.clients.get_mut(&addr) else {
                    return false;
                };
                if client.workspace_name == *workspace {
                    return false;
                }
                let was_minimized = client.is_minimized();
                let now_minimized = workspace == MINIMIZED_WORKSPACE;
                if !was_minimized && now_minimized {
                    self.minimized_last_workspace
                        .insert(addr.clone(), client.workspace_name.clone());
                    if self.focused_addr.as_deref() == Some(addr.as_str()) {
                        self.focused_addr = None;
                    }
                } else if was_minimized && !now_minimized {
                    self.minimized_last_workspace.remove(&addr);
                }
                client.workspace_name = workspace.clone();
                client.workspace_id = workspace.parse::<i64>().unwrap_or(0);
                true
            }
            HyprEvent::Fullscreen(active) => self.set_fullscreen(*active),
            HyprEvent::Urgent { addr } => {
                let addr = normalize_address(addr);
                if addr.is_empty() || self.focused_addr.as_deref() == Some(addr.as_str()) {
                    return false;
                }
                self.urgent_addrs.insert(addr)
            }
            HyprEvent::Workspace { name } => {
                let next = (!name.is_empty()).then(|| name.clone());
                let changed = self.active_workspace != next;
                self.active_workspace = next;
                changed
            }
            HyprEvent::FocusedMon { name, workspace } => {
                let next_mon = (!name.is_empty()).then(|| name.clone());
                let next_ws = (!workspace.is_empty()).then(|| workspace.clone());
                let changed = self.focused_monitor != next_mon || self.active_workspace != next_ws;
                self.focused_monitor = next_mon;
                self.active_workspace = next_ws;
                changed
            }
        }
    }

    pub fn set_fullscreen(&mut self, fullscreen: bool) -> bool {
        let changed = self.fullscreen != fullscreen;
        self.fullscreen = fullscreen;
        changed
    }

    pub fn clients(&self) -> impl Iterator<Item = &HyprClientInfo> {
        self.clients.values()
    }

    pub fn client(&self, addr: &str) -> Option<&HyprClientInfo> {
        let normalized = normalize_address(addr);
        self.clients.get(&normalized)
    }

    pub fn minimized_clients(&self) -> Vec<&HyprClientInfo> {
        self.clients
            .values()
            .filter(|c| c.is_minimized())
            .collect()
    }

    pub fn minimized_return_workspace(&self, addr: &str) -> Option<&str> {
        let normalized = normalize_address(addr);
        self.minimized_last_workspace
            .get(&normalized)
            .map(String::as_str)
    }

    pub fn focused_address(&self) -> Option<&str> {
        self.focused_addr.as_deref()
    }

    pub fn focused_client(&self) -> Option<&HyprClientInfo> {
        self.focused_addr
            .as_deref()
            .and_then(|addr| self.clients.get(addr))
    }

    pub fn is_urgent(&self, addr: &str) -> bool {
        let normalized = normalize_address(addr);
        self.urgent_addrs.contains(&normalized)
    }

    pub fn urgent_addresses(&self) -> &BTreeSet<String> {
        &self.urgent_addrs
    }

    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen
    }

    pub fn active_workspace(&self) -> Option<&str> {
        self.active_workspace.as_deref()
    }

    pub fn focused_monitor(&self) -> Option<&str> {
        self.focused_monitor.as_deref()
    }

    /// Compute running/focused/minimized/urgent state for all windows matching `class`
    /// (case-insensitive against `client.class` or `client.initial_class`).
    pub fn app_state(&self, class: &str) -> AppWindowState {
        self.state_for_predicate(|c| {
            c.class.eq_ignore_ascii_case(class) || c.initial_class.eq_ignore_ascii_case(class)
        })
    }

    /// Compute running/focused/minimized/urgent state using an arbitrary matcher predicate.
    pub fn state_for_predicate(&self, mut matches: impl FnMut(&HyprClientInfo) -> bool) -> AppWindowState {
        let mut state = AppWindowState::default();
        for client in self.clients.values() {
            if !matches(client) {
                continue;
            }
            state.running = true;
            if self.focused_addr.as_deref() == Some(client.address.as_str()) {
                state.focused = true;
            }
            if self.urgent_addrs.contains(&client.address) {
                state.urgent = true;
            }
            if client.is_minimized() {
                state.minimized_count += 1;
                state.minimized_windows.push(client.address.clone());
            } else {
                state.window_count += 1;
                state.windows.push(client.address.clone());
            }
        }
        state.minimized = state.running && state.window_count == 0 && state.minimized_count > 0;
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_CLIENTS_JSON: &str = r#"[
        {
            "address": "0x5ecd16256490",
            "mapped": true,
            "hidden": false,
            "workspace": { "id": 2, "name": "2" },
            "floating": false,
            "monitor": 0,
            "class": "telegram-desktop_telegram-desktop",
            "title": "Farhan, Group Chat (1)",
            "initialClass": "telegram-desktop_telegram-desktop",
            "pid": 7905,
            "fullscreen": 0
        },
        {
            "address": "0x5ecd16432b80",
            "mapped": true,
            "hidden": false,
            "workspace": { "id": -98, "name": "special:minimized" },
            "floating": true,
            "at": [120, 80],
            "size": [1024, 768],
            "monitor": 0,
            "class": "firefox",
            "title": "Docs, Guides, and Notes",
            "initialClass": "Firefox",
            "pid": 12345,
            "fullscreen": 2
        }
    ]"#;

    #[test]
    fn parses_all_socket2_event_variants_including_commas_in_titles() {
        assert_eq!(
            parse_socket2_line("openwindow>>5ecd16432b80,2,firefox,Hello, World, from Rust"),
            Some(HyprEvent::OpenWindow {
                addr: "0x5ecd16432b80".to_string(),
                workspace: "2".to_string(),
                class: "firefox".to_string(),
                title: "Hello, World, from Rust".to_string(),
            })
        );
        assert_eq!(
            parse_socket2_line("closewindow>>5ECD16432B80\r\n"),
            Some(HyprEvent::CloseWindow {
                addr: "0x5ecd16432b80".to_string(),
            })
        );
        assert_eq!(
            parse_socket2_line("activewindow>>firefox,One, Two, Three"),
            Some(HyprEvent::ActiveWindow {
                class: "firefox".to_string(),
                title: "One, Two, Three".to_string(),
            })
        );
        assert_eq!(
            parse_socket2_line("activewindow>>,"),
            Some(HyprEvent::ActiveWindow {
                class: String::new(),
                title: String::new(),
            })
        );
        assert_eq!(
            parse_socket2_line("activewindowv2>>5ecd16432b80"),
            Some(HyprEvent::ActiveWindowAddr {
                addr: "0x5ecd16432b80".to_string(),
            })
        );
        assert_eq!(
            parse_socket2_line("activewindowv2>>"),
            Some(HyprEvent::ActiveWindowAddr {
                addr: String::new(),
            })
        );
        assert_eq!(
            parse_socket2_line("movewindow>>0x5ecd16432b80,special:minimized"),
            Some(HyprEvent::MoveWindow {
                addr: "0x5ecd16432b80".to_string(),
                workspace: "special:minimized".to_string(),
            })
        );
        assert_eq!(
            parse_socket2_line("fullscreen>>1"),
            Some(HyprEvent::Fullscreen(true))
        );
        assert_eq!(
            parse_socket2_line("fullscreen>>0"),
            Some(HyprEvent::Fullscreen(false))
        );
        assert_eq!(parse_socket2_line("fullscreen>>2"), None);
        assert_eq!(
            parse_socket2_line("urgent>>5ecd16256490"),
            Some(HyprEvent::Urgent {
                addr: "0x5ecd16256490".to_string(),
            })
        );
        assert_eq!(
            parse_socket2_line("workspace>>5"),
            Some(HyprEvent::Workspace {
                name: "5".to_string(),
            })
        );
        assert_eq!(
            parse_socket2_line("focusedmon>>eDP-1,5"),
            Some(HyprEvent::FocusedMon {
                name: "eDP-1".to_string(),
                workspace: "5".to_string(),
            })
        );
        assert_eq!(parse_socket2_line("unknown>>foo"), None);
    }

    #[test]
    fn parses_clients_json_and_tracks_minimized_focus_urgent() {
        let clients = parse_clients_json(SAMPLE_CLIENTS_JSON).unwrap();
        assert_eq!(clients.len(), 2);
        assert_eq!(clients[0].workspace_id, 2);
        assert_eq!(clients[0].monitor_id, 0);
        assert_eq!(clients[0].pid, 7905);
        assert!(!clients[0].is_minimized());
        assert_eq!(clients[0].capture_geometry(), None);
        assert!(clients[1].is_minimized());
        assert_eq!(clients[1].capture_geometry(), Some((120, 80, 1024, 768)));
        assert!(clients[1].floating);
        assert!(clients[1].is_fullscreen());
        assert!(clients[1].is_true_fullscreen());

        let mut tracker = WindowTracker::new();
        tracker.sync_snapshot(clients, Some("5ecd16256490"), false);

        let ff = tracker.app_state("firefox");
        assert!(ff.running);
        assert!(ff.minimized);
        assert!(!ff.focused);
        assert_eq!(ff.window_count, 0);
        assert_eq!(ff.minimized_count, 1);

        let tg = tracker.app_state("telegram-desktop_telegram-desktop");
        assert!(tg.running);
        assert!(tg.focused);
        assert!(!tg.minimized);
        assert_eq!(tg.window_count, 1);

        // Mark minimized firefox urgent, then restore and focus it.
        assert!(tracker.apply_event(&HyprEvent::Urgent {
            addr: "5ecd16432b80".to_string(),
        }));
        assert!(tracker.app_state("firefox").urgent);

        // Moving telegram to special:minimized records its prior workspace and clears focus.
        assert!(tracker.apply_event(&HyprEvent::MoveWindow {
            addr: "5ecd16256490".to_string(),
            workspace: MINIMIZED_WORKSPACE.to_string(),
        }));
        assert_eq!(tracker.minimized_return_workspace("5ecd16256490"), Some("2"));
        assert!(tracker.app_state("telegram-desktop_telegram-desktop").minimized);
        assert_eq!(tracker.focused_address(), None);

        // Restoring and focusing firefox clears minimized and urgent flags.
        assert!(tracker.apply_event(&HyprEvent::MoveWindow {
            addr: "5ecd16432b80".to_string(),
            workspace: "3".to_string(),
        }));
        assert!(tracker.apply_event(&HyprEvent::ActiveWindowAddr {
            addr: "5ecd16432b80".to_string(),
        }));
        let ff = tracker.app_state("firefox");
        assert!(ff.focused);
        assert!(!ff.minimized);
        assert!(!ff.urgent);
        assert_eq!(ff.window_count, 1);
        assert_eq!(ff.minimized_count, 0);
    }

    #[test]
    fn parses_activewindow_empty_and_activeworkspace_fullscreen() {
        assert_eq!(parse_active_window_json("{}").unwrap(), None);
        assert_eq!(
            parse_active_workspace_fullscreen_json(r#"{"id":1,"name":"1","hasfullscreen":true}"#)
                .unwrap(),
            true
        );
        assert_eq!(
            parse_active_workspace_fullscreen_json(r#"{"id":1,"name":"1","hasfullscreen":false}"#)
                .unwrap(),
            false
        );
    }

    #[test]
    fn parses_legacy_bool_fullscreen_field() {
        let json = r#"[{"address":"0x123","class":"foot","fullscreen":true}]"#;
        let clients = parse_clients_json(json).unwrap();
        assert_eq!(clients[0].fullscreen, 2);
        assert!(clients[0].is_true_fullscreen());
    }

    #[test]
    fn validates_addresses_against_injection() {
        assert_eq!(validate_address("5ECD12").unwrap(), "0x5ecd12");
        assert_eq!(validate_address("0x5ecd12").unwrap(), "0x5ecd12");
        assert!(validate_address("0x0").is_err());
        assert!(validate_address("12;exec whoami").is_err());
        assert!(validate_workspace_name("special:minimized").is_ok());
        assert!(validate_workspace_name("1,address:0x1").is_err());
    }

    #[test]
    fn socket_path_falls_back_to_tmp() {
        let base = std::env::temp_dir().join(format!("dock-ipc-sock-{}", std::process::id()));
        let sig = "test-sig";
        let sock_dir = base.join("hypr").join(sig);
        std::fs::create_dir_all(&sock_dir).unwrap();
        let sock = sock_dir.join(".socket.sock");
        std::fs::write(&sock, b"").unwrap();

        let resolved = resolve_socket_path(sig, base.to_str(), ".socket.sock");
        assert_eq!(resolved.as_deref(), Some(sock.as_path()));
        let _ = std::fs::remove_dir_all(&base);
    }
}
