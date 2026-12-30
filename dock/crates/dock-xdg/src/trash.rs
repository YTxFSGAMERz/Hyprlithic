use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};

const WATCH_STOP_BYTE: [u8; 1] = [1];

/// Freedesktop Trash directory tuple (`root`, `info`, `files`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashDir {
    pub root: PathBuf,
    pub info_dir: PathBuf,
    pub files_dir: PathBuf,
}

/// Metadata for a single trashed item in `Trash/files`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashItem {
    pub name: String,
    pub file_path: PathBuf,
    pub info_path: PathBuf,
    pub original_path: Option<PathBuf>,
    pub deletion_date: Option<String>,
    pub is_dir: bool,
}

/// Returns the user's home Freedesktop Trash directory (`$XDG_DATA_HOME/Trash` or `~/.local/share/Trash`).
pub fn default_trash_dir() -> TrashDir {
    let data_home = env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    TrashDir::from_root(data_home.join("Trash"))
}

/// Convenience wrapper that moves `path` into the appropriate Freedesktop Trash directory.
pub fn move_to_trash(path: &Path) -> io::Result<TrashItem> {
    let trash = TrashDir::for_path(path);
    trash.move_to_trash(path)
}

impl TrashDir {
    pub fn from_root(root: PathBuf) -> Self {
        let info_dir = root.join("info");
        let files_dir = root.join("files");
        Self {
            root,
            info_dir,
            files_dir,
        }
    }

    /// Resolves the appropriate Trash directory for `path`: uses the home Trash when on the same
    /// filesystem, otherwise probes `$topdir/.Trash/$uid` (verifying non-symlink + sticky bit) and
    /// `$topdir/.Trash-$uid` (verifying non-symlink + ownership) before falling back to home Trash.
    pub fn for_path(path: &Path) -> Self {
        let home = default_trash_dir();
        let Ok(target_meta) = fs::symlink_metadata(path) else {
            return home;
        };
        let target_dev = target_meta.dev();

        let home_dev = fs::metadata(&home.root)
            .or_else(|_| home.root.parent().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound)).and_then(fs::metadata))
            .map(|m| m.dev())
            .ok();
        if home_dev == Some(target_dev) {
            return home;
        }

        // Find the mount-point topdir by walking ancestors until st_dev changes.
        let abs = absolute_lexical(path);
        if let Some(topdir) = find_mount_topdir(&abs, target_dev) {
            // Safety: geteuid() has no preconditions or failure modes.
            let uid = unsafe { libc::geteuid() };

            // Spec option 1: $topdir/.Trash/$uid (only if .Trash is a real dir with sticky bit).
            let shared = topdir.join(".Trash");
            if let Ok(sm) = fs::symlink_metadata(&shared)
                && sm.file_type().is_dir()
                && !sm.file_type().is_symlink()
                && (sm.mode() & 0o1000) != 0
            {
                let candidate = shared.join(uid.to_string());
                if validate_or_create_uid_trash(&candidate, uid) {
                    return Self::from_root(candidate);
                }
            }

            // Spec option 2: $topdir/.Trash-$uid (real dir owned by uid).
            let per_user = topdir.join(format!(".Trash-{uid}"));
            if validate_or_create_uid_trash(&per_user, uid) {
                return Self::from_root(per_user);
            }
        }

        home
    }

    /// Ensures `root`, `info`, and `files` directories exist with mode `0700`.
    pub fn ensure_dirs(&self) -> io::Result<()> {
        for dir in [&self.root, &self.info_dir, &self.files_dir] {
            if !dir.exists() {
                fs::create_dir_all(dir)?;
                let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
            } else if !dir.is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("trash path is not a directory: {}", dir.display()),
                ));
            }
        }
        Ok(())
    }

    /// Moves `path` into this Trash directory.
    ///
    /// Strictly creates and syncs `info/<unique>.trashinfo` via `create_new(true)` BEFORE moving
    /// `path` into `files/<unique>`, rolling back `.trashinfo` if the move fails. Handles `EXDEV`
    /// with a symlink-safe recursive copy + source removal fallback.
    pub fn move_to_trash(&self, path: &Path) -> io::Result<TrashItem> {
        let src_meta = fs::symlink_metadata(path)?;
        let raw_name = path
            .file_name()
            .filter(|n| !n.is_empty() && *n != OsStr::new(".") && *n != OsStr::new(".."))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid trash target name"))?;
        let base_name = raw_name.to_string_lossy().into_owned();
        if base_name.contains('/') || base_name.contains('\0') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid characters in trash target name",
            ));
        }

        self.ensure_dirs()?;

        let orig_abs = absolute_lexical(path);
        let deletion_date = current_deletion_date();
        let encoded = percent_encode_trash_path(&orig_abs);
        let info_body = format!("[Trash Info]\nPath={encoded}\nDeletionDate={deletion_date}\n");

        // Strictly reserve unique `info/<name>.trashinfo` BEFORE moving the file.
        let (unique_name, info_path, dest_path) =
            self.reserve_trashinfo(&base_name, &info_body)?;

        let move_res = move_entry_no_overwrite(path, &dest_path, &src_meta);
        if let Err(err) = move_res {
            let _ = fs::remove_file(&info_path);
            return Err(err);
        }

        Ok(TrashItem {
            name: unique_name,
            file_path: dest_path,
            info_path,
            original_path: Some(orig_abs),
            deletion_date: Some(deletion_date),
            is_dir: src_meta.file_type().is_dir() && !src_meta.file_type().is_symlink(),
        })
    }

    fn reserve_trashinfo(
        &self,
        base_name: &str,
        content: &str,
    ) -> io::Result<(String, PathBuf, PathBuf)> {
        let (stem, ext) = split_name_ext(base_name);
        for attempt in 0u32..10_000 {
            let candidate = if attempt == 0 {
                base_name.to_string()
            } else {
                let n = attempt + 1;
                if ext.is_empty() {
                    format!("{stem}_{n}")
                } else {
                    format!("{stem}_{n}{ext}")
                }
            };
            let dest_path = self.files_dir.join(&candidate);
            if fs::symlink_metadata(&dest_path).is_ok() {
                continue;
            }
            let info_path = self.info_dir.join(format!("{candidate}.trashinfo"));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&info_path)
            {
                Ok(mut file) => {
                    if let Err(e) = file.write_all(content.as_bytes()).and_then(|()| file.sync_all()) {
                        drop(file);
                        let _ = fs::remove_file(&info_path);
                        return Err(e);
                    }
                    return Ok((candidate, info_path, dest_path));
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not allocate unique trashinfo filename",
        ))
    }

    /// Lists all items currently present in `files_dir`, sorted deterministically by name.
    pub fn list_items(&self) -> Vec<TrashItem> {
        let Ok(read_dir) = fs::read_dir(&self.files_dir) else {
            return Vec::new();
        };
        let mut items = Vec::new();
        for entry in read_dir.flatten() {
            let fname = entry.file_name();
            let name = fname.to_string_lossy().into_owned();
            let file_path = entry.path();
            let is_dir = fs::symlink_metadata(&file_path)
                .map(|m| m.file_type().is_dir() && !m.file_type().is_symlink())
                .unwrap_or(false);
            let info_path = self.info_dir.join(format!("{name}.trashinfo"));
            let (original_path, deletion_date) = fs::read_to_string(&info_path)
                .ok()
                .map(|txt| parse_trashinfo(&txt))
                .unwrap_or((None, None));
            items.push(TrashItem {
                name,
                file_path,
                info_path,
                original_path,
                deletion_date,
                is_dir,
            });
        }
        items.sort_by(|a, b| a.name.cmp(&b.name));
        items
    }

    /// Fast count of entries in `files_dir`.
    pub fn item_count(&self) -> usize {
        fs::read_dir(&self.files_dir)
            .map(|rd| rd.filter_map(Result::ok).count())
            .unwrap_or(0)
    }

    /// Returns `true` when `files_dir` is absent or contains no entries.
    pub fn is_empty(&self) -> bool {
        let Ok(mut rd) = fs::read_dir(&self.files_dir) else {
            return true;
        };
        rd.next().is_none()
    }

    /// Permanently removes every item in `files_dir` and every `.trashinfo` file in `info_dir`.
    /// Never follows symlinks into external directories. Returns count of `files_dir` entries removed.
    pub fn empty_trash(&self) -> io::Result<u64> {
        let mut removed = 0u64;
        if let Ok(rd) = fs::read_dir(&self.files_dir) {
            for entry in rd {
                let entry = entry?;
                let path = entry.path();
                let meta = fs::symlink_metadata(&path)?;
                if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
                    fs::remove_dir_all(&path)?;
                } else {
                    fs::remove_file(&path)?;
                }
                removed += 1;
            }
        }
        if let Ok(rd) = fs::read_dir(&self.info_dir) {
            for entry in rd {
                let entry = entry?;
                let path = entry.path();
                let meta = fs::symlink_metadata(&path)?;
                if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
                    fs::remove_dir_all(&path)?;
                } else {
                    fs::remove_file(&path)?;
                }
            }
        }
        Ok(removed)
    }

    /// Restores `name` from `files/<name>` to the original `Path=` recorded in `info/<name>.trashinfo`.
    /// Refuses path traversal, invalid metadata, and overwriting an existing destination.
    pub fn restore_item(&self, name: &str) -> io::Result<PathBuf> {
        validate_item_name(name)?;
        let src_path = self.files_dir.join(name);
        let src_meta = fs::symlink_metadata(&src_path)?;
        let info_path = self.info_dir.join(format!("{name}.trashinfo"));
        let info_text = fs::read_to_string(&info_path)?;
        let (orig_opt, _) = parse_trashinfo(&info_text);
        let dest_path = orig_opt.ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "trashinfo missing valid Path=")
        })?;
        if !dest_path.is_absolute()
            || dest_path.components().any(|c| matches!(c, Component::ParentDir))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "trashinfo destination path is unsafe",
            ));
        }
        if fs::symlink_metadata(&dest_path).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("restore target already exists: {}", dest_path.display()),
            ));
        }
        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent)?;
        }

        move_entry_no_overwrite(&src_path, &dest_path, &src_meta)?;
        let _ = fs::remove_file(&info_path);
        Ok(dest_path)
    }
}

/// Percent-encodes raw path bytes for `[Trash Info] Path=` (preserves unreserved RFC 3986 chars and `/`).
pub fn percent_encode_trash_path(path: &Path) -> String {
    let bytes = path.as_os_str().as_bytes();
    let mut out = String::with_capacity(bytes.len());
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &b in bytes {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

/// Decodes a percent-encoded `[Trash Info] Path=` value into a raw Unix `PathBuf`.
pub fn percent_decode_trash_path(encoded: &str) -> Option<PathBuf> {
    let raw = encoded.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            if i + 2 >= raw.len() {
                return None;
            }
            let hi = from_hex(raw[i + 1])?;
            let lo = from_hex(raw[i + 2])?;
            let byte = (hi << 4) | lo;
            if byte == 0 {
                return None;
            }
            out.push(byte);
            i += 3;
        } else {
            if raw[i] == 0 {
                return None;
            }
            out.push(raw[i]);
            i += 1;
        }
    }
    Some(PathBuf::from(OsString::from_vec(out)))
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'A'..=b'F' => Some(b - b'A' + 10),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

fn parse_trashinfo(text: &str) -> (Option<PathBuf>, Option<String>) {
    let mut in_section = false;
    let mut path = None;
    let mut date = None;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_section = &line[1..line.len() - 1] == "Trash Info";
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "Path" => path = percent_decode_trash_path(v.trim()),
            "DeletionDate" => {
                let d = v.trim();
                if !d.is_empty() {
                    date = Some(d.to_string());
                }
            }
            _ => {}
        }
    }
    (path, date)
}

fn validate_item_name(name: &str) -> io::Result<()> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\0')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid trash item name",
        ));
    }
    Ok(())
}

fn split_name_ext(name: &str) -> (&str, &str) {
    if let Some(idx) = name.rfind('.')
        && idx > 0
        && idx + 1 < name.len()
    {
        (&name[..idx], &name[idx..])
    } else {
        (name, "")
    }
}

fn absolute_lexical(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

fn find_mount_topdir(abs_path: &Path, dev: u64) -> Option<PathBuf> {
    let mut cur = abs_path.parent()?;
    while let Some(parent) = cur.parent() {
        if let Ok(pm) = fs::metadata(parent) {
            if pm.dev() != dev {
                return Some(cur.to_path_buf());
            }
        } else {
            break;
        }
        cur = parent;
    }
    Some(cur.to_path_buf())
}

fn validate_or_create_uid_trash(candidate: &Path, uid: u32) -> bool {
    match fs::symlink_metadata(candidate) {
        Ok(meta) => meta.file_type().is_dir() && !meta.file_type().is_symlink() && meta.uid() == uid,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if fs::create_dir(candidate).is_ok() {
                let _ = fs::set_permissions(candidate, fs::Permissions::from_mode(0o700));
                true
            } else {
                false
            }
        }
        Err(_) => false,
    }
}

fn current_deletion_date() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // Safety: localtime_r writes into our valid stack-allocated `tm` without shared static state.
    let ptr = unsafe { libc::localtime_r(&secs, &mut tm) };
    if !ptr.is_null() {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    } else {
        "1970-01-01T00:00:00".to_string()
    }
}

fn move_entry_no_overwrite(src: &Path, dest: &Path, src_meta: &fs::Metadata) -> io::Result<()> {
    match fs::rename(src, dest) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
            // Cross-device copy + remove fallback (symlink-safe, rolling back partial dest on error).
            if let Err(copy_err) = copy_entry_recursive(src, dest, src_meta) {
                let _ = remove_entry_no_follow(dest);
                return Err(copy_err);
            }
            if src_meta.file_type().is_dir() && !src_meta.file_type().is_symlink() {
                fs::remove_dir_all(src)
            } else {
                fs::remove_file(src)
            }
        }
        Err(e) => Err(e),
    }
}

fn copy_entry_recursive(src: &Path, dest: &Path, meta: &fs::Metadata) -> io::Result<()> {
    let ft = meta.file_type();
    if ft.is_symlink() {
        let target = fs::read_link(src)?;
        std::os::unix::fs::symlink(target, dest)?;
    } else if ft.is_dir() {
        fs::create_dir(dest)?;
        let _ = fs::set_permissions(dest, meta.permissions());
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let child_src = entry.path();
            let child_dest = dest.join(entry.file_name());
            let child_meta = fs::symlink_metadata(&child_src)?;
            copy_entry_recursive(&child_src, &child_dest, &child_meta)?;
        }
    } else {
        let mut reader = File::open(src)?;
        let mut writer = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(meta.mode() & 0o7777)
            .open(dest)?;
        io::copy(&mut reader, &mut writer)?;
        writer.sync_all()?;
    }
    Ok(())
}

fn remove_entry_no_follow(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Zero-polling Linux `inotify` + self-pipe directory watcher shared by `TrashWatcher` and `StackWatcher`.
pub(crate) struct InotifyDirWatcher {
    stop_write_fd: libc::c_int,
    join: Option<JoinHandle<()>>,
}

impl InotifyDirWatcher {
    pub(crate) fn spawn(
        target_dir: PathBuf,
        target_mask: u32,
        on_change: Arc<dyn Fn() + Send + Sync>,
    ) -> io::Result<Self> {
        // Safety: inotify_init1 with valid flags returns an owned fd or -1.
        let inotify_fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if inotify_fd < 0 {
            return Err(io::Error::last_os_error());
        }

        let mut pipe_fds = [0 as libc::c_int; 2];
        // Safety: pipe2 writes two valid fds into our stack array.
        if unsafe { libc::pipe2(pipe_fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) } != 0 {
            let err = io::Error::last_os_error();
            unsafe { libc::close(inotify_fd) };
            return Err(err);
        }
        let stop_read_fd = pipe_fds[0];
        let stop_write_fd = pipe_fds[1];

        let mut initial_wd = attach_watch(inotify_fd, &target_dir, target_mask);

        let join = thread::Builder::new()
            .name("dock-xdg-watch".to_string())
            .stack_size(256 * 1024)
            .spawn(move || {
                watcher_loop(
                    inotify_fd,
                    stop_read_fd,
                    &target_dir,
                    target_mask,
                    &mut initial_wd,
                    on_change,
                );
                unsafe {
                    if let Some((wd, _)) = initial_wd {
                        libc::inotify_rm_watch(inotify_fd, wd);
                    }
                    libc::close(inotify_fd);
                    libc::close(stop_read_fd);
                }
            })
            .map_err(|e| {
                unsafe {
                    if let Some((wd, _)) = initial_wd {
                        libc::inotify_rm_watch(inotify_fd, wd);
                    }
                    libc::close(inotify_fd);
                    libc::close(stop_read_fd);
                    libc::close(stop_write_fd);
                }
                e
            })?;

        Ok(Self {
            stop_write_fd,
            join: Some(join),
        })
    }

    pub(crate) fn stop(&mut self) {
        if self.stop_write_fd >= 0 {
            unsafe {
                let _ = libc::write(
                    self.stop_write_fd,
                    WATCH_STOP_BYTE.as_ptr().cast(),
                    WATCH_STOP_BYTE.len(),
                );
                libc::close(self.stop_write_fd);
            }
            self.stop_write_fd = -1;
        }
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for InotifyDirWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

fn attach_watch(
    inotify_fd: libc::c_int,
    target_dir: &Path,
    target_mask: u32,
) -> Option<(libc::c_int, bool)> {
    // Watch target_dir directly when it exists; otherwise walk up to the nearest existing ancestor.
    let mut cur = target_dir;
    loop {
        let is_target = cur == target_dir;
        if cur.is_dir() {
            let mask = if is_target {
                target_mask
            } else {
                libc::IN_CREATE | libc::IN_MOVED_TO | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF
            };
            let mut c_bytes = cur.as_os_str().as_bytes().to_vec();
            c_bytes.push(0);
            let wd = unsafe { libc::inotify_add_watch(inotify_fd, c_bytes.as_ptr().cast(), mask) };
            if wd >= 0 {
                return Some((wd, is_target));
            }
        }
        cur = cur.parent()?;
    }
}

fn watcher_loop(
    inotify_fd: libc::c_int,
    stop_read_fd: libc::c_int,
    target_dir: &Path,
    target_mask: u32,
    watch_state: &mut Option<(libc::c_int, bool)>,
    on_change: Arc<dyn Fn() + Send + Sync>,
) {
    let mut buf = [0u8; 4096];
    let mut fds = [
        libc::pollfd {
            fd: inotify_fd,
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: stop_read_fd,
            events: libc::POLLIN,
            revents: 0,
        },
    ];

    loop {
        fds[0].revents = 0;
        fds[1].revents = 0;
        // Safety: blocks indefinitely at 0% CPU until inotify or shutdown pipe becomes readable.
        let rc = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) };
        if rc < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if (fds[1].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR)) != 0 {
            break;
        }
        if (fds[0].revents & libc::POLLIN) == 0 {
            continue;
        }

        let mut should_notify = false;
        let mut need_reattach = false;
        loop {
            let n = unsafe { libc::read(inotify_fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
            let n = n as usize;
            let mut offset = 0usize;
            let header_size = std::mem::size_of::<libc::inotify_event>();
            while offset + header_size <= n {
                // Safety: inotify returns packed events; read_unaligned avoids UB on alignment.
                let ev = unsafe {
                    std::ptr::read_unaligned(buf.as_ptr().add(offset).cast::<libc::inotify_event>())
                };
                offset += header_size + ev.len as usize;
                let mask = ev.mask;
                if (mask & (libc::IN_IGNORED | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF)) != 0 {
                    need_reattach = true;
                }
                if watch_state.is_some_and(|(_, is_target)| is_target) {
                    if (mask & libc::IN_IGNORED) == 0 {
                        should_notify = true;
                    }
                } else if target_dir.is_dir() {
                    need_reattach = true;
                    should_notify = true;
                }
            }
        }

        if need_reattach {
            let was_target = watch_state.is_some_and(|(_, is_target)| is_target);
            if let Some((old_wd, _)) = watch_state.take() {
                unsafe { libc::inotify_rm_watch(inotify_fd, old_wd) };
            }
            *watch_state = attach_watch(inotify_fd, target_dir, target_mask);
            if !was_target && watch_state.is_some_and(|(_, is_target)| is_target) {
                should_notify = true;
            }
        }

        if should_notify {
            on_change();
        }
    }
}

/// Zero-polling `inotify` watcher over `Trash/files` notifying on add/remove/move/empty changes.
pub struct TrashWatcher {
    inner: InotifyDirWatcher,
}

impl TrashWatcher {
    /// Starts watching `trash.files_dir` (or its nearest existing ancestor until created).
    pub fn start(trash: &TrashDir, on_change: Arc<dyn Fn() + Send + Sync>) -> io::Result<Self> {
        let mask = libc::IN_CREATE
            | libc::IN_DELETE
            | libc::IN_MOVED_TO
            | libc::IN_MOVED_FROM
            | libc::IN_DELETE_SELF
            | libc::IN_MOVE_SELF;
        let inner = InotifyDirWatcher::spawn(trash.files_dir.clone(), mask, on_change)?;
        Ok(Self { inner })
    }

    pub fn stop(&mut self) {
        self.inner.stop();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    pub(crate) struct TempDir(pub PathBuf);

    impl TempDir {
        pub(crate) fn new(prefix: &str) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = env::temp_dir().join(format!("{prefix}_{}_{}_{}", std::process::id(), nanos, n));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn percent_encodes_and_decodes_paths_round_trip() {
        let orig = PathBuf::from("/home/user/My Docs/report 100% #1 (final).pdf");
        let enc = percent_encode_trash_path(&orig);
        assert_eq!(enc, "/home/user/My%20Docs/report%20100%25%20%231%20%28final%29.pdf");
        assert_eq!(percent_decode_trash_path(&enc), Some(orig));
        assert!(percent_decode_trash_path("/bad%2").is_none());
        assert!(percent_decode_trash_path("/bad%00x").is_none());
    }

    #[test]
    fn trashinfo_created_strictly_before_move_and_collision_suffixing() {
        let tmp = TempDir::new("dock_xdg_trash");
        let trash = TrashDir::from_root(tmp.0.join("Trash"));
        let src1 = tmp.0.join("report.txt");
        let src2 = tmp.0.join("report.txt");
        fs::write(&src1, b"first").unwrap();

        let item1 = trash.move_to_trash(&src1).expect("trash first");
        assert!(!src1.exists());
        assert!(item1.file_path.exists());
        assert!(item1.info_path.exists());
        assert_eq!(item1.name, "report.txt");
        assert_eq!(item1.original_path.as_deref(), Some(src1.as_path()));

        let info_txt = fs::read_to_string(&item1.info_path).unwrap();
        assert!(info_txt.starts_with("[Trash Info]\nPath="));
        assert!(info_txt.contains("\nDeletionDate="));

        // Verify rollback: if source does not exist, no orphaned .trashinfo is left.
        let missing = tmp.0.join("does_not_exist.txt");
        assert!(trash.move_to_trash(&missing).is_err());
        assert_eq!(fs::read_dir(&trash.info_dir).unwrap().count(), 1);

        // Second file with same name gets unique collision suffix preserving extension.
        fs::write(&src2, b"second").unwrap();
        let item2 = trash.move_to_trash(&src2).expect("trash second");
        assert_eq!(item2.name, "report_2.txt");
        assert_eq!(trash.item_count(), 2);
        assert!(!trash.is_empty());

        // Restore rejects path traversal and refuses overwrite when original path exists.
        assert!(trash.restore_item("../evil").is_err());
        let restored = trash.restore_item("report.txt").expect("restore first");
        assert_eq!(restored, src1);
        assert_eq!(fs::read(&src1).unwrap(), b"first");
        assert!(!item1.info_path.exists());
        assert!(trash.restore_item("report_2.txt").is_err()); // src1 now occupies path

        // Empty removes remaining file and .trashinfo cleanly.
        assert_eq!(trash.empty_trash().unwrap(), 1);
        assert!(trash.is_empty());
        assert_eq!(trash.item_count(), 0);
        assert_eq!(fs::read_dir(&trash.info_dir).unwrap().count(), 0);
    }

    #[test]
    fn trash_watcher_observes_empty_to_full_to_empty() {
        let tmp = TempDir::new("dock_xdg_trash_watch");
        let trash = TrashDir::from_root(tmp.0.join("Trash"));
        trash.ensure_dirs().unwrap();

        let hits = Arc::new(AtomicUsize::new(0));
        let hits_cb = Arc::clone(&hits);
        let mut watcher = TrashWatcher::start(&trash, Arc::new(move || {
            hits_cb.fetch_add(1, Ordering::SeqCst);
        }))
        .expect("start trash watcher");

        let sample = tmp.0.join("note.txt");
        fs::write(&sample, b"hello").unwrap();
        trash.move_to_trash(&sample).unwrap();

        let deadline = Instant::now() + Duration::from_secs(2);
        while hits.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        let after_move = hits.load(Ordering::SeqCst);
        assert!(after_move >= 1, "expected watcher notification on trash move");

        trash.empty_trash().unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while hits.load(Ordering::SeqCst) <= after_move && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            hits.load(Ordering::SeqCst) > after_move,
            "expected watcher notification on empty_trash"
        );
        watcher.stop();
    }
}
