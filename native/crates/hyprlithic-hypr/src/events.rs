//! Real-time Hyprland `.socket2.sock` event parser and stream reader.

use crate::hypr_socket_path;
use std::io::{ErrorKind, Read};
use std::os::unix::io::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreencastKind {
    Monitor,
    Window,
    Unknown(u8),
}

/// Typed events emitted over Hyprland's `.socket2.sock` stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HyprEvent {
    Workspace { name: String },
    WorkspaceV2 { id: i32, name: String },
    FocusedMonitor { monitor: String, workspace: String },
    FocusedMonitorV2 { monitor: String, workspace_id: i32 },
    ActiveWindow { class: String, title: String },
    ActiveWindowV2 { address: String },
    Fullscreen(bool),
    MonitorAdded(String),
    MonitorAddedV2 { id: i32, name: String, description: String },
    MonitorRemoved(String),
    MonitorRemovedV2 { id: i32, name: String, description: String },
    CreateWorkspace(String),
    CreateWorkspaceV2 { id: i32, name: String },
    DestroyWorkspace(String),
    DestroyWorkspaceV2 { id: i32, name: String },
    MoveWorkspace { workspace: String, monitor: String },
    MoveWorkspaceV2 { id: i32, name: String, monitor: String },
    RenameWorkspace { id: i32, name: String },
    ActiveSpecial { workspace: String, monitor: String },
    ActiveSpecialV2 { id: Option<i32>, name: String, monitor: String },
    Urgent { address: String },
    ActiveLayout { keyboard: String, layout: String },
    Screencast { active: bool, kind: ScreencastKind },
    OpenWindow { address: String, workspace: String, class: String, title: String },
    CloseWindow { address: String },
    MoveWindow { address: String, workspace: String },
    MoveWindowV2 { address: String, workspace_id: i32, workspace_name: String },
    ChangeFloatingMode { address: String, floating: bool },
    OpenLayer { namespace: String },
    CloseLayer { namespace: String },
    Submap(String),
    Minimize { address: String, minimized: bool },
    Bell { address: String },
    Pin { address: String, pinned: bool },
    FocusGrab { active: bool },
    ConfigReloaded,
    Unknown { event: String, data: String },
}

impl HyprEvent {
    /// Returns `true` when this event warrants refreshing clients/workspaces/monitors
    /// (mirrors `HyprlandData.qml` ignoring `openlayer`, `closelayer`, `screencast`,
    /// `submap`, and `activelayout`).
    pub fn should_debounce_refresh(&self) -> bool {
        !matches!(
            self,
            Self::OpenLayer { .. }
                | Self::CloseLayer { .. }
                | Self::Screencast { .. }
                | Self::Submap(_)
                | Self::ActiveLayout { .. }
                | Self::FocusGrab { .. }
        )
    }
}

/// Parses one raw `.socket2.sock` line (`event>>data`).
pub fn parse_event_line(raw: &str) -> Option<HyprEvent> {
    let line = raw.trim_end_matches(['\r', '\n']);
    let (event, data) = line.split_once(">>")?;
    let parsed = match event {
        "workspace" => HyprEvent::Workspace { name: data.into() },
        "workspacev2" => {
            let (id_s, name) = data.split_once(',')?;
            HyprEvent::WorkspaceV2 { id: id_s.parse().ok()?, name: name.into() }
        }
        "focusedmon" => {
            let (monitor, workspace) = data.split_once(',')?;
            HyprEvent::FocusedMonitor { monitor: monitor.into(), workspace: workspace.into() }
        }
        "focusedmonv2" => {
            let (monitor, ws_s) = data.split_once(',')?;
            HyprEvent::FocusedMonitorV2 { monitor: monitor.into(), workspace_id: ws_s.parse().ok()? }
        }
        "activewindow" => {
            let (class, title) = data.split_once(',').unwrap_or((data, ""));
            HyprEvent::ActiveWindow { class: class.into(), title: title.into() }
        }
        "activewindowv2" => HyprEvent::ActiveWindowV2 { address: data.into() },
        "fullscreen" => HyprEvent::Fullscreen(data == "1"),
        "monitoradded" => HyprEvent::MonitorAdded(data.into()),
        "monitoraddedv2" => {
            let mut it = data.splitn(3, ',');
            let id = it.next()?.parse().ok()?;
            let name = it.next()?.into();
            let description = it.next().unwrap_or("").into();
            HyprEvent::MonitorAddedV2 { id, name, description }
        }
        "monitorremoved" => HyprEvent::MonitorRemoved(data.into()),
        "monitorremovedv2" => {
            let mut it = data.splitn(3, ',');
            let id = it.next()?.parse().ok()?;
            let name = it.next()?.into();
            let description = it.next().unwrap_or("").into();
            HyprEvent::MonitorRemovedV2 { id, name, description }
        }
        "createworkspace" => HyprEvent::CreateWorkspace(data.into()),
        "createworkspacev2" => {
            let (id_s, name) = data.split_once(',')?;
            HyprEvent::CreateWorkspaceV2 { id: id_s.parse().ok()?, name: name.into() }
        }
        "destroyworkspace" => HyprEvent::DestroyWorkspace(data.into()),
        "destroyworkspacev2" => {
            let (id_s, name) = data.split_once(',')?;
            HyprEvent::DestroyWorkspaceV2 { id: id_s.parse().ok()?, name: name.into() }
        }
        "moveworkspace" => {
            let (workspace, monitor) = data.split_once(',')?;
            HyprEvent::MoveWorkspace { workspace: workspace.into(), monitor: monitor.into() }
        }
        "moveworkspacev2" => {
            let mut it = data.splitn(3, ',');
            let id = it.next()?.parse().ok()?;
            let name = it.next()?.into();
            let monitor = it.next().unwrap_or("").into();
            HyprEvent::MoveWorkspaceV2 { id, name, monitor }
        }
        "renameworkspace" => {
            let (id_s, name) = data.split_once(',')?;
            HyprEvent::RenameWorkspace { id: id_s.parse().ok()?, name: name.into() }
        }
        "activespecial" => {
            let (workspace, monitor) = data.split_once(',').unwrap_or((data, ""));
            HyprEvent::ActiveSpecial { workspace: workspace.into(), monitor: monitor.into() }
        }
        "activespecialv2" => {
            let mut it = data.splitn(3, ',');
            let id = it.next().and_then(|s| if s.is_empty() { None } else { s.parse().ok() });
            let name = it.next().unwrap_or("").into();
            let monitor = it.next().unwrap_or("").into();
            HyprEvent::ActiveSpecialV2 { id, name, monitor }
        }
        "urgent" => HyprEvent::Urgent { address: data.into() },
        "activelayout" => {
            let (keyboard, layout) = data.split_once(',').unwrap_or((data, ""));
            HyprEvent::ActiveLayout { keyboard: keyboard.into(), layout: layout.into() }
        }
        "screencast" => {
            let (active_s, kind_s) = data.split_once(',').unwrap_or((data, "0"));
            let kind = match kind_s.parse::<u8>().ok() {
                Some(0) => ScreencastKind::Monitor,
                Some(1) => ScreencastKind::Window,
                Some(other) => ScreencastKind::Unknown(other),
                None => ScreencastKind::Unknown(255),
            };
            HyprEvent::Screencast { active: active_s == "1", kind }
        }
        "openwindow" => {
            let mut it = data.splitn(4, ',');
            HyprEvent::OpenWindow {
                address: it.next()?.into(),
                workspace: it.next()?.into(),
                class: it.next()?.into(),
                title: it.next().unwrap_or("").into(),
            }
        }
        "closewindow" => HyprEvent::CloseWindow { address: data.into() },
        "movewindow" => {
            let (address, workspace) = data.split_once(',')?;
            HyprEvent::MoveWindow { address: address.into(), workspace: workspace.into() }
        }
        "movewindowv2" => {
            let mut it = data.splitn(3, ',');
            HyprEvent::MoveWindowV2 {
                address: it.next()?.into(),
                workspace_id: it.next()?.parse().ok()?,
                workspace_name: it.next().unwrap_or("").into(),
            }
        }
        "changefloatingmode" => {
            let (address, mode) = data.split_once(',')?;
            HyprEvent::ChangeFloatingMode { address: address.into(), floating: mode == "1" }
        }
        "openlayer" => HyprEvent::OpenLayer { namespace: data.into() },
        "closelayer" => HyprEvent::CloseLayer { namespace: data.into() },
        "submap" => HyprEvent::Submap(data.into()),
        "minimize" => {
            let (address, state) = data.split_once(',')?;
            HyprEvent::Minimize { address: address.into(), minimized: state == "1" }
        }
        "bell" => HyprEvent::Bell { address: data.into() },
        "pin" => {
            let (address, state) = data.split_once(',')?;
            HyprEvent::Pin { address: address.into(), pinned: state == "1" }
        }
        "focusgrab" => HyprEvent::FocusGrab { active: data == "1" },
        "configreloaded" => HyprEvent::ConfigReloaded,
        _ => HyprEvent::Unknown { event: event.into(), data: data.into() },
    };
    Some(parsed)
}

/// Non-blocking line-buffered reader for Hyprland's `.socket2.sock`.
pub struct HyprEventStream {
    stream: UnixStream,
    buf: String,
    eof: bool,
}

impl HyprEventStream {
    pub fn connect() -> Result<Self, String> {
        let path = hypr_socket_path(2)?;
        Self::connect_path(&path)
    }

    pub fn connect_path(path: &Path) -> Result<Self, String> {
        let stream = UnixStream::connect(path)
            .map_err(|e| format!("failed to connect to {}: {e}", path.display()))?;
        stream
            .set_nonblocking(true)
            .map_err(|e| format!("failed to set nonblocking on {}: {e}", path.display()))?;
        Ok(Self {
            stream,
            buf: String::new(),
            eof: false,
        })
    }

    pub fn as_raw_fd(&self) -> RawFd {
        self.stream.as_raw_fd()
    }

    pub fn is_eof(&self) -> bool {
        self.eof
    }

    /// Reads all currently available events from `.socket2.sock` without blocking.
    pub fn drain_pending(&mut self) -> Result<Vec<HyprEvent>, String> {
        let mut chunk = [0u8; 4096];
        loop {
            match self.stream.read(&mut chunk) {
                Ok(0) => {
                    self.eof = true;
                    break;
                }
                Ok(n) => {
                    self.buf.push_str(&String::from_utf8_lossy(&chunk[..n]));
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("socket2 read error: {e}")),
            }
        }
        let mut events = Vec::new();
        while let Some(pos) = self.buf.find('\n') {
            let line = self.buf[..pos].to_string();
            self.buf.drain(..=pos);
            if let Some(ev) = parse_event_line(&line) {
                events.push(ev);
            }
        }
        Ok(events)
    }
}
