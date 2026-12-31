//! Zero-polling Linux `inotify` live hot-reload watcher for config and theme files.
//!
//! Watches parent directories rather than file inodes directly so atomic
//! write-temp-and-rename updates are always detected.

use crate::schema::ConfigDocument;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::io::RawFd;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchEventKind {
    Created,
    Modified,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchEvent {
    pub path: PathBuf,
    pub kind: WatchEventKind,
}

/// Linux `inotify` file watcher exposing its non-blocking `RawFd` for event loops.
pub struct InotifyWatcher {
    fd: RawFd,
    dir_watches: HashMap<i32, PathBuf>,
    path_to_wd: HashMap<PathBuf, i32>,
    targets: HashMap<PathBuf, Vec<String>>,
}

impl InotifyWatcher {
    pub fn new(paths: &[PathBuf]) -> Result<Self, String> {
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return Err(format!(
                "inotify_init1 failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        let mut watcher = Self {
            fd,
            dir_watches: HashMap::new(),
            path_to_wd: HashMap::new(),
            targets: HashMap::new(),
        };
        for p in paths {
            watcher.watch(p)?;
        }
        Ok(watcher)
    }

    pub fn watch(&mut self, path: &Path) -> Result<(), String> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let file_name = path
            .file_name()
            .ok_or_else(|| format!("watch path has no file name: {}", path.display()))?
            .to_string_lossy()
            .to_string();

        if !self.path_to_wd.contains_key(&parent) {
            let c_dir = CString::new(parent.as_os_str().as_bytes())
                .map_err(|_| format!("invalid path bytes: {}", parent.display()))?;
            let mask = libc::IN_CLOSE_WRITE
                | libc::IN_MOVED_TO
                | libc::IN_CREATE
                | libc::IN_DELETE
                | libc::IN_ATTRIB;
            let wd = unsafe { libc::inotify_add_watch(self.fd, c_dir.as_ptr(), mask) };
            if wd < 0 {
                return Err(format!(
                    "inotify_add_watch({}) failed: {}",
                    parent.display(),
                    std::io::Error::last_os_error()
                ));
            }
            self.dir_watches.insert(wd, parent.clone());
            self.path_to_wd.insert(parent.clone(), wd);
        }

        let names = self.targets.entry(parent).or_default();
        if !names.iter().any(|n| n == &file_name) {
            names.push(file_name);
        }
        Ok(())
    }

    /// Raw non-blocking inotify file descriptor for integration with `poll`/`epoll`/`calloop`.
    pub fn fd(&self) -> RawFd {
        self.fd
    }

    /// Waits up to `timeout_ms` (`0` = non-blocking, `-1` = wait indefinitely) and returns
    /// matching events for watched target files.
    pub fn poll_events(&mut self, timeout_ms: i32) -> Result<Vec<WatchEvent>, String> {
        let mut pfd = libc::pollfd {
            fd: self.fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let ready = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
        if ready < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EINTR) {
                return Ok(Vec::new());
            }
            return Err(format!("inotify poll failed: {err}"));
        }
        if ready == 0 || (pfd.revents & libc::POLLIN) == 0 {
            return Ok(Vec::new());
        }
        self.drain_events()
    }

    /// Reads all currently queued inotify events without blocking.
    pub fn drain_events(&mut self) -> Result<Vec<WatchEvent>, String> {
        let mut buf = [0u8; 4096];
        let mut out = Vec::new();
        let header_size = std::mem::size_of::<libc::inotify_event>();

        loop {
            let n = unsafe { libc::read(self.fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n < 0 {
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() == Some(libc::EAGAIN)
                    || err.raw_os_error() == Some(libc::EWOULDBLOCK)
                {
                    break;
                }
                if err.raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                return Err(format!("inotify read failed: {err}"));
            }
            if n == 0 {
                break;
            }
            let total = n as usize;
            let mut offset = 0usize;
            while offset + header_size <= total {
                let ev = unsafe {
                    std::ptr::read_unaligned(buf.as_ptr().add(offset).cast::<libc::inotify_event>())
                };
                let name_start = offset + header_size;
                let name_end = name_start + ev.len as usize;
                offset = name_end;
                if ev.len == 0 || name_end > total {
                    continue;
                }
                let raw_name = &buf[name_start..name_end];
                let Ok(cstr) = CStr::from_bytes_until_nul(raw_name) else {
                    continue;
                };
                let file_name = cstr.to_string_lossy();
                let Some(dir) = self.dir_watches.get(&ev.wd) else {
                    continue;
                };
                let Some(targets) = self.targets.get(dir) else {
                    continue;
                };
                if !targets.iter().any(|t| t == file_name.as_ref()) {
                    continue;
                }
                let kind = if (ev.mask & libc::IN_DELETE) != 0 {
                    WatchEventKind::Removed
                } else if (ev.mask & (libc::IN_CREATE | libc::IN_MOVED_TO)) != 0 {
                    WatchEventKind::Created
                } else {
                    WatchEventKind::Modified
                };
                out.push(WatchEvent {
                    path: dir.join(file_name.as_ref()),
                    kind,
                });
            }
        }
        Ok(out)
    }
}

impl Drop for InotifyWatcher {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                libc::close(self.fd);
            }
        }
    }
}

/// Stateful hot-reload watcher retaining the last-good `ConfigDocument` on malformed JSON edits.
pub struct ConfigWatcher {
    path: PathBuf,
    watcher: InotifyWatcher,
    current: ConfigDocument,
}

impl ConfigWatcher {
    pub fn open(path: PathBuf) -> Result<(Self, Option<String>), String> {
        let (current, warning) = ConfigDocument::load_or_default(&path);
        let watcher = InotifyWatcher::new(std::slice::from_ref(&path))?;
        Ok((
            Self {
                path,
                watcher,
                current,
            },
            warning,
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn fd(&self) -> RawFd {
        self.watcher.fd()
    }

    pub fn current(&self) -> &ConfigDocument {
        &self.current
    }

    /// Checks for file changes up to `timeout_ms`.
    /// Returns `Some(Ok(&ConfigDocument))` on valid reload, `Some(Err(warning))` if the file
    /// became unreadable or malformed (retaining the previous valid config), or `None` if no
    /// relevant event occurred.
    pub fn poll_reload(&mut self, timeout_ms: i32) -> Option<Result<&ConfigDocument, String>> {
        let events = match self.watcher.poll_events(timeout_ms) {
            Ok(ev) => ev,
            Err(e) => return Some(Err(e)),
        };
        if events.is_empty() {
            return None;
        }
        match ConfigDocument::load(&self.path) {
            Ok(doc) => {
                self.current = doc;
                Some(Ok(&self.current))
            }
            Err(e) => Some(Err(e)),
        }
    }
}
