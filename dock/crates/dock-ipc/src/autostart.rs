use std::env;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::ctl::atomic_write_file;

const MAX_DESKTOP_FILE_BYTES: u64 = 256 * 1024;

/// Resolve the user's XDG autostart directory (`$XDG_CONFIG_HOME/autostart`).
pub fn default_autostart_dir() -> PathBuf {
    if let Some(cfg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(cfg).join("autostart");
    }
    let home = env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".config").join("autostart")
}

/// Strictly validate a desktop ID against path traversal and control characters.
///
/// Strips a single trailing `.desktop` suffix if supplied and returns the stem.
pub fn validate_desktop_id(desktop_id: &str) -> io::Result<&str> {
    let trimmed = desktop_id.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed.contains('\r')
        || trimmed.contains('\n')
        || trimmed.contains("..")
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid desktop_id: {desktop_id:?}"),
        ));
    }
    let stem = trimmed.strip_suffix(".desktop").unwrap_or(trimmed);
    if stem.is_empty() || stem == "." || stem == ".." {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid desktop_id: {desktop_id:?}"),
        ));
    }
    Ok(stem)
}

/// Compute `~/.config/autostart/<desktop_id>.desktop` after strict ID validation.
pub fn autostart_entry_path(desktop_id: &str) -> io::Result<PathBuf> {
    autostart_entry_path_in(&default_autostart_dir(), desktop_id)
}

/// Compute `<autostart_dir>/<desktop_id>.desktop` after strict ID validation.
pub fn autostart_entry_path_in(autostart_dir: &Path, desktop_id: &str) -> io::Result<PathBuf> {
    let stem = validate_desktop_id(desktop_id)?;
    Ok(autostart_dir.join(format!("{stem}.desktop")))
}

/// Return `true` if `desktop_id` is enabled in `~/.config/autostart/`.
pub fn is_open_at_login(desktop_id: &str) -> bool {
    is_open_at_login_in(&default_autostart_dir(), desktop_id)
}

/// Return `true` if `desktop_id` is enabled in `autostart_dir`.
pub fn is_open_at_login_in(autostart_dir: &Path, desktop_id: &str) -> bool {
    let Ok(path) = autostart_entry_path_in(autostart_dir, desktop_id) else {
        return false;
    };
    let Ok(content) = read_desktop_bounded(&path) else {
        return false;
    };
    desktop_entry_autostart_enabled(&content)
}

/// Enable or disable Open-at-Login autostart for `desktop_id` in `~/.config/autostart/`.
pub fn set_open_at_login(
    desktop_id: &str,
    source_desktop_path: &Path,
    enabled: bool,
) -> io::Result<()> {
    set_open_at_login_in(&default_autostart_dir(), desktop_id, source_desktop_path, enabled)
}

/// Enable or disable Open-at-Login autostart for `desktop_id` in `autostart_dir`.
///
/// When enabling, copies `source_desktop_path` atomically (mode `0644`), clears
/// `Hidden=true`, and ensures `X-GNOME-Autostart-enabled=true` inside `[Desktop Entry]`.
/// When disabling, removes the autostart file cleanly (idempotent if absent).
pub fn set_open_at_login_in(
    autostart_dir: &Path,
    desktop_id: &str,
    source_desktop_path: &Path,
    enabled: bool,
) -> io::Result<()> {
    let target = autostart_entry_path_in(autostart_dir, desktop_id)?;
    if !enabled {
        match fs::remove_file(&target) {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err),
        }
    }

    if source_desktop_path.as_os_str().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "source_desktop_path must not be empty",
        ));
    }
    let content = read_desktop_bounded(source_desktop_path)?;
    let updated = normalize_autostart_desktop(&content)?;
    atomic_write_file(&target, updated.as_bytes(), 0o644)
}

fn read_desktop_bounded(path: &Path) -> io::Result<String> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    if len > MAX_DESKTOP_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("desktop file exceeds {MAX_DESKTOP_FILE_BYTES} bytes: {}", path.display()),
        ));
    }
    let mut content = String::new();
    file.take(MAX_DESKTOP_FILE_BYTES + 1)
        .read_to_string(&mut content)?;
    if content.len() as u64 > MAX_DESKTOP_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("desktop file exceeds {MAX_DESKTOP_FILE_BYTES} bytes: {}", path.display()),
        ));
    }
    Ok(content)
}

fn desktop_entry_autostart_enabled(content: &str) -> bool {
    let mut in_main_section = false;
    let mut saw_main_section = false;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(section) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            in_main_section = section.trim() == "Desktop Entry";
            saw_main_section |= in_main_section;
            continue;
        }
        if !in_main_section {
            continue;
        }
        if let Some((key, val)) = line.split_once('=') {
            let key = key.trim();
            let val = val.trim();
            if key == "Hidden" && val.eq_ignore_ascii_case("true") {
                return false;
            }
            if key == "X-GNOME-Autostart-enabled" && val.eq_ignore_ascii_case("false") {
                return false;
            }
        }
    }
    saw_main_section
}

fn normalize_autostart_desktop(content: &str) -> io::Result<String> {
    let mut out = String::with_capacity(content.len() + 32);
    let mut in_main_section = false;
    let mut saw_main_section = false;
    let mut wrote_enabled = false;

    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if let Some(section) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if in_main_section && !wrote_enabled {
                out.push_str("X-GNOME-Autostart-enabled=true\n");
                wrote_enabled = true;
            }
            in_main_section = section.trim() == "Desktop Entry";
            saw_main_section |= in_main_section;
            out.push_str(raw_line);
            out.push('\n');
            continue;
        }
        if in_main_section && let Some((key, _)) = trimmed.split_once('=') {
            match key.trim() {
                "Hidden" => {
                    out.push_str("Hidden=false\n");
                    continue;
                }
                "X-GNOME-Autostart-enabled" => {
                    out.push_str("X-GNOME-Autostart-enabled=true\n");
                    wrote_enabled = true;
                    continue;
                }
                _ => {}
            }
        }
        out.push_str(raw_line);
        out.push('\n');
    }

    if !saw_main_section {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "source file missing [Desktop Entry] section",
        ));
    }
    if in_main_section && !wrote_enabled {
        out.push_str("X-GNOME-Autostart-enabled=true\n");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let seq = SEQ.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "hyprlithic_dock_autostart_{tag}_{}_{nanos}_{seq}",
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
    fn validates_desktop_ids_against_traversal() {
        assert_eq!(validate_desktop_id("firefox").unwrap(), "firefox");
        assert_eq!(
            validate_desktop_id("thunderbird_thunderbird.desktop").unwrap(),
            "thunderbird_thunderbird"
        );
        assert_eq!(
            validate_desktop_id("org.gnome.Nautilus").unwrap(),
            "org.gnome.Nautilus"
        );
        for bad in [
            "",
            "   ",
            ".desktop",
            ".",
            "..",
            "../evil",
            "a/b",
            "a\\b",
            "foo..bar",
            "bad\0id",
            "bad\nid",
        ] {
            assert!(validate_desktop_id(bad).is_err(), "expected reject for {bad:?}");
        }
    }

    #[test]
    fn enables_and_disables_autostart_cleanly() {
        let dir = TempDir::new("toggle");
        let autostart_dir = dir.path().join("autostart");
        let src = dir.path().join("kitty.desktop");
        fs::write(
            &src,
            "[Desktop Entry]\nType=Application\nName=Kitty\nExec=kitty\nHidden=true\nX-GNOME-Autostart-enabled=false\n\n[Desktop Action New]\nName=New\nHidden=true\n",
        )
        .unwrap();

        assert!(!is_open_at_login_in(&autostart_dir, "kitty"));

        set_open_at_login_in(&autostart_dir, "kitty", &src, true).unwrap();
        assert!(is_open_at_login_in(&autostart_dir, "kitty"));

        let written = fs::read_to_string(autostart_dir.join("kitty.desktop")).unwrap();
        assert!(written.contains("Hidden=false\n"));
        assert!(written.contains("X-GNOME-Autostart-enabled=true\n"));
        // Action section remains untouched.
        assert!(written.contains("[Desktop Action New]\nName=New\nHidden=true\n"));

        set_open_at_login_in(&autostart_dir, "kitty.desktop", &src, false).unwrap();
        assert!(!is_open_at_login_in(&autostart_dir, "kitty"));
        assert!(!autostart_dir.join("kitty.desktop").exists());

        // Disabling again is idempotent.
        set_open_at_login_in(&autostart_dir, "kitty", &src, false).unwrap();

        // Traversal is rejected on both read and write.
        assert!(!is_open_at_login_in(&autostart_dir, "../kitty"));
        assert!(set_open_at_login_in(&autostart_dir, "../kitty", &src, true).is_err());
    }

    #[test]
    fn detects_disabled_autostart_entry() {
        let dir = TempDir::new("disabled");
        let autostart_dir = dir.path().join("autostart");
        fs::create_dir_all(&autostart_dir).unwrap();
        let entry = autostart_dir.join("app.desktop");

        fs::write(
            &entry,
            "[Desktop Entry]\nName=App\nX-GNOME-Autostart-enabled=false\n",
        )
        .unwrap();
        assert!(!is_open_at_login_in(&autostart_dir, "app"));

        fs::write(&entry, "[Desktop Entry]\nName=App\nHidden=true\n").unwrap();
        assert!(!is_open_at_login_in(&autostart_dir, "app"));

        // Hidden=true in a secondary action section must not disable autostart.
        fs::write(
            &entry,
            "[Desktop Entry]\nName=App\n[Desktop Action X]\nHidden=true\n",
        )
        .unwrap();
        assert!(is_open_at_login_in(&autostart_dir, "app"));
    }
}
