use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering, compiler_fence};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Default upper bound on captured subprocess output (2 MiB).
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 2 * 1024 * 1024;

/// Output captured from a bounded subprocess execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmdOutput {
    pub status: Option<i32>,
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// Runs a command with a wall-clock timeout and bounded stdout/stderr capture.
/// Kills and reaps the child if the timeout expires.
pub fn run_cmd_timeout(
    program: &str,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
    timeout: Duration,
) -> Result<CmdOutput, String> {
    run_cmd_timeout_capped(program, args, stdin_bytes, timeout, DEFAULT_MAX_OUTPUT_BYTES)
}

/// Runs a command with explicit output byte cap and wall-clock timeout.
pub fn run_cmd_timeout_capped(
    program: &str,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
    timeout: Duration,
    max_bytes: usize,
) -> Result<CmdOutput, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if stdin_bytes.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn '{program}': {e}"))?;

    if let Some(payload) = stdin_bytes
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(payload);
    }

    let stdout_handle = child
        .stdout
        .take()
        .map(|pipe| thread::spawn(move || read_capped(pipe, max_bytes)));
    let stderr_handle = child
        .stderr
        .take()
        .map(|pipe| thread::spawn(move || read_capped(pipe, max_bytes)));

    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let exit_status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    break child.wait().ok();
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("wait failed for '{program}': {e}"));
            }
        }
    };

    let stdout = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    Ok(CmdOutput {
        status: exit_status.and_then(|s| s.code()),
        success: !timed_out && exit_status.is_some_and(|s| s.success()),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        timed_out,
    })
}

fn read_capped<R: Read>(mut reader: R, max_bytes: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if out.len() < max_bytes {
                    let take = n.min(max_bytes - out.len());
                    out.extend_from_slice(&buf[..take]);
                }
            }
            Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    out
}

/// Checks whether an executable exists on `$PATH`.
pub fn command_exists(name: &str) -> bool {
    if name.contains('/') {
        return is_executable_file(Path::new(name));
    }
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path_var).any(|dir| is_executable_file(&dir.join(name)))
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
        .unwrap_or(false)
}

/// Atomically writes `data` to `path` with `create_new`, `sync_all`, and `rename`.
pub fn atomic_write_file(path: &Path, data: &[u8], mode: u32) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent directory"))?;
    fs::create_dir_all(parent)?;

    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let pid = std::process::id();

    let (tmp_path, mut file) = loop {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{file_name}.{pid}.{seq}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&candidate)
        {
            Ok(f) => break (candidate, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };

    let write_res = (|| -> io::Result<()> {
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, path)?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_res
}

/// Returns `$XDG_CACHE_HOME` or `~/.cache`.
pub fn xdg_cache_home() -> PathBuf {
    env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// Returns `$XDG_CONFIG_HOME` or `~/.config`.
pub fn xdg_config_home() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// Returns `$XDG_DATA_HOME` or `~/.local/share`.
pub fn xdg_data_home() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// Returns `$XDG_RUNTIME_DIR` or `/run/user/<uid>`.
pub fn xdg_runtime_dir() -> PathBuf {
    if let Some(dir) = env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/run/user/{uid}"))
}

/// Current UNIX timestamp in milliseconds.
pub fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Volatile-wipes a byte slice so the compiler cannot optimize away zeroization.
pub fn volatile_zero(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        unsafe {
            std::ptr::write_volatile(b, 0);
        }
    }
    compiler_fence(Ordering::SeqCst);
}

/// Heap byte buffer that zeroes its backing storage on `Drop`.
#[derive(Clone, Default)]
pub struct ZeroizingBytes {
    inner: Vec<u8>,
}

impl ZeroizingBytes {
    pub fn new(mut data: Vec<u8>) -> Self {
        if data.len() < data.capacity() {
            data.shrink_to_fit();
        }
        Self { inner: data }
    }

    pub fn from_slice(data: &[u8]) -> Self {
        Self {
            inner: data.to_vec(),
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.inner
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn zeroize(&mut self) {
        let cap = self.inner.capacity();
        if cap > 0 {
            let ptr = self.inner.as_mut_ptr();
            for i in 0..cap {
                unsafe {
                    std::ptr::write_volatile(ptr.add(i), 0);
                }
            }
            compiler_fence(Ordering::SeqCst);
        }
        self.inner.clear();
    }
}

impl Drop for ZeroizingBytes {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl std::fmt::Debug for ZeroizingBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ZeroizingBytes([REDACTED])")
    }
}

/// UTF-8 secret string wrapper that zeroes its entire capacity on `zeroize()` and `Drop`.
#[derive(Clone, Default)]
pub struct ZeroizingString {
    inner: String,
}

impl ZeroizingString {
    pub fn new(mut s: String) -> Self {
        s.shrink_to_fit();
        Self { inner: s }
    }

    pub fn as_str(&self) -> &str {
        &self.inner
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.inner.as_bytes()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn zeroize(&mut self) {
        // SAFETY: zero bytes are valid UTF-8 and we clear the String immediately after wiping capacity.
        unsafe {
            let vec = self.inner.as_mut_vec();
            let cap = vec.capacity();
            let ptr = vec.as_mut_ptr();
            for i in 0..cap {
                std::ptr::write_volatile(ptr.add(i), 0);
            }
            compiler_fence(Ordering::SeqCst);
            vec.clear();
        }
    }
}

impl From<String> for ZeroizingString {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl Drop for ZeroizingString {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl std::fmt::Debug for ZeroizingString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ZeroizingString([REDACTED])")
    }
}

/// Minimal RAII temp directory helper for unit tests.
#[cfg(test)]
pub(crate) struct TestTempDir {
    pub path: PathBuf,
}

#[cfg(test)]
impl TestTempDir {
    pub fn new(prefix: &str) -> Self {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("{prefix}-{}-{seq}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create test temp dir");
        Self { path }
    }
}

#[cfg(test)]
impl Drop for TestTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeroizing_string_wipes_and_redacts_debug() {
        let mut s = ZeroizingString::from("super-secret-pass".to_string());
        assert_eq!(format!("{s:?}"), "ZeroizingString([REDACTED])");
        s.zeroize();
        assert!(s.is_empty());
        assert_eq!(s.as_str(), "");
    }

    #[test]
    fn atomic_write_creates_file_with_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestTempDir::new("hl-util");
        let path = dir.path.join("nested/test.json");
        atomic_write_file(&path, br#"{"ok":true}"#, 0o600).expect("atomic write");
        assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"ok":true}"#);
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn run_cmd_timeout_enforces_deadline() {
        let out = run_cmd_timeout("sh", &["-c", "sleep 2"], None, Duration::from_millis(80))
            .expect("spawn sh");
        assert!(out.timed_out);
        assert!(!out.success);
    }
}
