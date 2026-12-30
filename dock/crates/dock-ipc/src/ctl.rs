use std::env;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, RawFd};
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const MAX_CTL_LINE_BYTES: usize = 256;
const MAX_CTL_RESPONSE_BYTES: u64 = 64 * 1024;
const SERVER_IO_TIMEOUT: Duration = Duration::from_millis(200);
const CLIENT_IO_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_TMP_RETRIES: u32 = 32;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Default path for the dock control Unix socket (`$XDG_RUNTIME_DIR/hyprlithic-dock.sock`).
pub fn default_ctl_socket_path() -> PathBuf {
    if let Some(dir) = env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir).join("hyprlithic-dock.sock");
    }
    let uid = current_uid();
    PathBuf::from(format!("/tmp/hyprlithic-dock-{uid}.sock"))
}

/// Default path for the atomic icon-rects JSON file (`$XDG_RUNTIME_DIR/hyprlithic-dock-icons.json`).
pub fn default_icon_rects_path() -> PathBuf {
    if let Some(dir) = env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir).join("hyprlithic-dock-icons.json");
    }
    let uid = current_uid();
    PathBuf::from(format!("/tmp/hyprlithic-dock-icons-{uid}.json"))
}

fn current_uid() -> u32 {
    // SAFETY: `geteuid` has no preconditions and never fails.
    unsafe { libc::geteuid() }
}

/// Commands accepted over the dock control socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CtlCommand {
    MinimizeActive,
    RestoreLast,
    Reveal,
    Hide,
    Toggle,
    Status,
    Quit,
}

impl CtlCommand {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MinimizeActive => "minimize-active",
            Self::RestoreLast => "restore-last",
            Self::Reveal => "reveal",
            Self::Hide => "hide",
            Self::Toggle => "toggle",
            Self::Status => "status",
            Self::Quit => "quit",
        }
    }
}

impl fmt::Display for CtlCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Parse a line-protocol control command (ASCII case-insensitive, supports kebab/snake case).
pub fn parse_ctl_command(input: &str) -> Option<CtlCommand> {
    let trimmed = input.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "minimize-active" | "minimize_active" => Some(CtlCommand::MinimizeActive),
        "restore-last" | "restore_last" => Some(CtlCommand::RestoreLast),
        "reveal" => Some(CtlCommand::Reveal),
        "hide" => Some(CtlCommand::Hide),
        "toggle" => Some(CtlCommand::Toggle),
        "status" => Some(CtlCommand::Status),
        "quit" => Some(CtlCommand::Quit),
        _ => None,
    }
}

/// Response handle paired with an accepted [`CtlCommand`].
pub struct CtlResponder {
    stream: UnixStream,
}

impl CtlResponder {
    /// Send a single- or multi-line UTF-8 response terminated with `\n`.
    pub fn reply(mut self, response: &str) -> io::Result<()> {
        self.stream.write_all(response.as_bytes())?;
        if !response.ends_with('\n') {
            self.stream.write_all(b"\n")?;
        }
        self.stream.flush()
    }

    pub fn reply_ok(self) -> io::Result<()> {
        self.reply("ok")
    }

    pub fn reply_err(self, message: &str) -> io::Result<()> {
        let sanitized = message.replace(['\r', '\n'], " ");
        self.reply(&format!("err: {sanitized}"))
    }
}

/// Non-blocking Unix domain socket server for `hyprlithic-dock ctl <cmd>`.
///
/// Register `AsFd` / `AsRawFd` directly with `calloop` for zero-polling wakeups.
/// Unlinks the socket file on [`Drop`] only if its `(dev, ino)` still matches.
pub struct CtlServer {
    listener: UnixListener,
    path: PathBuf,
    dev: u64,
    ino: u64,
}

impl CtlServer {
    /// Bind the default socket at `$XDG_RUNTIME_DIR/hyprlithic-dock.sock` (mode `0600`).
    pub fn bind_default() -> io::Result<Self> {
        Self::bind_path(default_ctl_socket_path())
    }

    /// Bind an explicit socket path (mode `0600`), removing stale socket files safely.
    pub fn bind_path(path: PathBuf) -> io::Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }

        if let Ok(meta) = fs::symlink_metadata(&path) {
            if !meta.file_type().is_socket() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    format!("control socket path exists and is not a socket: {}", path.display()),
                ));
            }
            match UnixStream::connect(&path) {
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        format!("another dock instance is listening on {}", path.display()),
                    ));
                }
                Err(err)
                    if matches!(
                        err.kind(),
                        io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
                    ) =>
                {
                    fs::remove_file(&path)?;
                }
                Err(err) => return Err(err),
            }
        }

        let listener = UnixListener::bind(&path)?;
        if let Err(err) = fs::set_permissions(&path, fs::Permissions::from_mode(0o600)) {
            let _ = fs::remove_file(&path);
            return Err(err);
        }
        if let Err(err) = listener.set_nonblocking(true) {
            let _ = fs::remove_file(&path);
            return Err(err);
        }
        let meta = fs::symlink_metadata(&path)?;
        Ok(Self {
            listener,
            path,
            dev: meta.dev(),
            ino: meta.ino(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn listener(&self) -> &UnixListener {
        &self.listener
    }

    /// Accept all currently queued connections without blocking on the listener.
    ///
    /// Invalid or oversized command lines receive an immediate `err:` response
    /// and are not returned.
    pub fn accept_pending(&self) -> Vec<(CtlCommand, CtlResponder)> {
        let mut commands = Vec::new();
        loop {
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(SERVER_IO_TIMEOUT));
                    let _ = stream.set_write_timeout(Some(SERVER_IO_TIMEOUT));
                    match read_bounded_line(&mut stream) {
                        Ok(line) => {
                            if let Some(cmd) = parse_ctl_command(&line) {
                                commands.push((cmd, CtlResponder { stream }));
                            } else {
                                let _ = CtlResponder { stream }.reply_err("unknown command");
                            }
                        }
                        Err(_) => {
                            let _ = CtlResponder { stream }.reply_err("invalid request");
                        }
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        commands
    }
}

impl AsRawFd for CtlServer {
    fn as_raw_fd(&self) -> RawFd {
        self.listener.as_raw_fd()
    }
}

impl AsFd for CtlServer {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.listener.as_fd()
    }
}

impl Drop for CtlServer {
    fn drop(&mut self) {
        if let Ok(meta) = fs::symlink_metadata(&self.path)
            && meta.file_type().is_socket()
            && meta.dev() == self.dev
            && meta.ino() == self.ino
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn read_bounded_line(stream: &mut UnixStream) -> io::Result<String> {
    let mut buf = Vec::with_capacity(64);
    let mut byte = [0u8; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {
                if byte[0] == b'\n' {
                    break;
                }
                if buf.len() >= MAX_CTL_LINE_BYTES {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "control command exceeds maximum line length",
                    ));
                }
                buf.push(byte[0]);
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    String::from_utf8(buf).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid utf-8"))
}

/// Send a control command to the default dock socket and return the trimmed response.
pub fn send_ctl_command(cmd: CtlCommand) -> io::Result<String> {
    send_ctl_command_to(&default_ctl_socket_path(), cmd)
}

/// Send a control command to an explicit socket path and return the trimmed response.
pub fn send_ctl_command_to(path: &Path, cmd: CtlCommand) -> io::Result<String> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(CLIENT_IO_TIMEOUT))?;
    stream.set_write_timeout(Some(CLIENT_IO_TIMEOUT))?;
    stream.write_all(cmd.as_str().as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;

    let mut resp = String::new();
    stream
        .take(MAX_CTL_RESPONSE_BYTES)
        .read_to_string(&mut resp)?;
    Ok(resp.trim_end_matches(['\r', '\n']).to_string())
}

/// Screen-space dock icon rectangle exported for `hyprlithic-genie.so`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IconRect {
    pub class: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl IconRect {
    pub fn new(class: impl Into<String>, x: f64, y: f64, w: f64, h: f64) -> Self {
        Self {
            class: class.into(),
            x,
            y,
            w,
            h,
        }
    }
}

#[derive(Serialize)]
struct IconRectsPayload<'a> {
    icons: &'a [IconRect],
}

/// Atomically write icon rects JSON (`0644`) for consumption by `hyprlithic-genie.so`.
///
/// Format: `{"icons":[{"class":"...","x":...,"y":...,"w":...,"h":...}]}`.
pub fn write_icon_rects_json(path: &Path, rects: &[IconRect]) -> io::Result<()> {
    let bytes = serde_json::to_vec(&IconRectsPayload { icons: rects })
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    atomic_write_file(path, &bytes, 0o644)
}

pub(crate) fn atomic_write_file(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("dock");
    let pid = std::process::id();

    let (tmp_path, mut file) = {
        let mut last_err = None;
        let mut opened = None;
        for _ in 0..MAX_TMP_RETRIES {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let candidate = parent.join(format!(".{file_name}.{pid}.{nanos}.{seq}.tmp"));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(mode)
                .open(&candidate)
            {
                Ok(f) => {
                    opened = Some((candidate, f));
                    break;
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                    last_err = Some(err);
                }
                Err(err) => return Err(err),
            }
        }
        match opened {
            Some(pair) => pair,
            None => {
                return Err(last_err.unwrap_or_else(|| {
                    io::Error::new(io::ErrorKind::AlreadyExists, "failed to create temp file")
                }));
            }
        }
    };

    let result = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, path)
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "hyprlithic_dock_ipc_{tag}_{}_{nanos}_{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn parses_all_ctl_commands() {
        assert_eq!(
            parse_ctl_command("minimize-active\n"),
            Some(CtlCommand::MinimizeActive)
        );
        assert_eq!(
            parse_ctl_command("MINIMIZE_ACTIVE"),
            Some(CtlCommand::MinimizeActive)
        );
        assert_eq!(
            parse_ctl_command("restore-last"),
            Some(CtlCommand::RestoreLast)
        );
        assert_eq!(parse_ctl_command("restore_last"), Some(CtlCommand::RestoreLast));
        assert_eq!(parse_ctl_command("reveal"), Some(CtlCommand::Reveal));
        assert_eq!(parse_ctl_command("hide"), Some(CtlCommand::Hide));
        assert_eq!(parse_ctl_command("toggle"), Some(CtlCommand::Toggle));
        assert_eq!(parse_ctl_command("status"), Some(CtlCommand::Status));
        assert_eq!(parse_ctl_command("quit"), Some(CtlCommand::Quit));
        assert_eq!(parse_ctl_command("bogus"), None);
        assert_eq!(parse_ctl_command(""), None);
    }

    #[test]
    fn ctl_socket_round_trip_permissions_and_cleanup() {
        let dir = TempDir::new("ctl");
        let sock = dir.path().join("hyprlithic-dock.sock");

        let server = CtlServer::bind_path(sock.clone()).unwrap();
        let mode = fs::symlink_metadata(&sock).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        // Live socket must reject a second bind instead of clobbering it.
        assert_eq!(
            CtlServer::bind_path(sock.clone()).err().unwrap().kind(),
            io::ErrorKind::AddrInUse
        );

        let client_sock = sock.clone();
        let client_thread = thread::spawn(move || send_ctl_command_to(&client_sock, CtlCommand::Status));

        // Wait briefly for the client connection in this unit test.
        let mut accepted = Vec::new();
        for _ in 0..50 {
            accepted = server.accept_pending();
            if !accepted.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(accepted.len(), 1);
        let (cmd, responder) = accepted.pop().unwrap();
        assert_eq!(cmd, CtlCommand::Status);
        responder.reply("visible=true").unwrap();

        assert_eq!(client_thread.join().unwrap().unwrap(), "visible=true");

        drop(server);
        assert!(!sock.exists(), "socket file should be unlinked on drop");
    }

    #[test]
    fn ctl_server_replaces_stale_socket_and_rejects_regular_file() {
        let dir = TempDir::new("stale");
        let stale_sock = dir.path().join("stale.sock");
        let listener = UnixListener::bind(&stale_sock).unwrap();
        drop(listener);
        assert!(stale_sock.exists());

        let server = CtlServer::bind_path(stale_sock.clone()).unwrap();
        drop(server);
        assert!(!stale_sock.exists());

        let regular = dir.path().join("not-a-socket");
        fs::write(&regular, b"keep me").unwrap();
        assert_eq!(
            CtlServer::bind_path(regular.clone()).err().unwrap().kind(),
            io::ErrorKind::AddrInUse
        );
        assert_eq!(fs::read_to_string(&regular).unwrap(), "keep me");
    }

    #[test]
    fn writes_icon_rects_json_atomically_with_0644_mode() {
        let dir = TempDir::new("rects");
        let out = dir.path().join("nested").join("hyprlithic-dock-icons.json");
        let rects = vec![
            IconRect::new("firefox", 600.0, 1010.0, 48.0, 48.0),
            IconRect::new("kitty", 654.0, 1010.0, 48.0, 48.0),
        ];
        write_icon_rects_json(&out, &rects).unwrap();

        let mode = fs::symlink_metadata(&out).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644);

        let parsed: serde_json::Value = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
        let icons = parsed["icons"].as_array().unwrap();
        assert_eq!(icons.len(), 2);
        assert_eq!(icons[0]["class"], "firefox");
        assert_eq!(icons[0]["x"], 600.0);
        assert_eq!(icons[1]["class"], "kitty");
        assert_eq!(icons[1]["w"], 48.0);
    }
}
