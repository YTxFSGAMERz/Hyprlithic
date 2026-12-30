use std::cmp::Ordering;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use crate::trash::InotifyDirWatcher;

/// Sort ordering for Dock Stack directory scans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StackSortBy {
    Name,
    DateAdded,
    DateModified,
    DateCreated,
    Kind,
}

/// Requested or resolved display presentation for a Dock Stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StackViewMode {
    Auto,
    Fan,
    Grid,
    List,
}

/// Metadata for a single file or subdirectory displayed in a Dock Stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackItem {
    pub name: String,
    pub display_name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_secs: i64,
    pub added_ctime_secs: i64,
    pub created_secs: i64,
    pub kind_ext: String,
}

const DEFAULT_DISPLAY_MAX_CHARS: usize = 26;
const FAN_MAX_ITEMS: usize = 8;
const GRID_MAX_ITEMS: usize = 40;

/// Resolves `StackViewMode::Auto` into `Fan` (`<= 8`), `Grid` (`<= 40`), or `List` (`> 40`).
pub fn resolve_stack_view_mode(requested: StackViewMode, item_count: usize) -> StackViewMode {
    match requested {
        StackViewMode::Auto => {
            if item_count <= FAN_MAX_ITEMS {
                StackViewMode::Fan
            } else if item_count <= GRID_MAX_ITEMS {
                StackViewMode::Grid
            } else {
                StackViewMode::List
            }
        }
        other => other,
    }
}

/// Middle-ellipsizes `name` to at most `max_chars` Unicode characters while preserving file extensions.
///
/// Example: `middle_ellipsize("very_long_report_2026_final.pdf", 20)` -> `"very_long_...nal.pdf"`.
pub fn middle_ellipsize(name: &str, max_chars: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max_chars {
        return name.to_string();
    }
    if max_chars <= 3 {
        return ".".repeat(max_chars);
    }

    let keep = max_chars - 3;
    // Detect extension boundary for non-hidden filenames (dot after index 0, non-empty ext).
    let ext_char_len = chars
        .iter()
        .rposition(|&c| c == '.')
        .filter(|&dot| dot > 0 && dot + 1 < chars.len())
        .map(|dot| chars.len() - dot)
        .filter(|&ext_len| ext_len < keep)
        .unwrap_or(0);

    let (prefix_len, suffix_len) = if ext_char_len > 0 {
        let base_budget = keep - ext_char_len;
        // Favor prefix slightly while keeping ~3 trailing basename chars next to extension when space permits.
        let tail_context = base_budget.min(3);
        let suf = ext_char_len + tail_context;
        let pre = keep - suf;
        if pre == 0 {
            (1, keep - 1)
        } else {
            (pre, suf)
        }
    } else {
        let suf = keep / 2;
        let pre = keep - suf;
        (pre, suf)
    };

    let mut out = String::with_capacity(name.len());
    for &c in &chars[..prefix_len] {
        out.push(c);
    }
    out.push_str("...");
    for &c in &chars[chars.len() - suffix_len..] {
        out.push(c);
    }
    out
}

/// Scans `dir`, skips dotfiles and broken symlink loops, sorts by `sort_by`, and truncates to `max_items`.
pub fn scan_stack_dir(
    dir: &Path,
    sort_by: StackSortBy,
    max_items: usize,
) -> io::Result<Vec<StackItem>> {
    let dir_meta = fs::metadata(dir)?;
    if !dir_meta.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            format!("stack path is not a directory: {}", dir.display()),
        ));
    }

    let mut items = Vec::new();
    for entry_res in fs::read_dir(dir)? {
        let Ok(entry) = entry_res else {
            continue;
        };
        let os_name = entry.file_name();
        let name = os_name.to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(lmeta) = fs::symlink_metadata(&path) else {
            continue;
        };
        // Follow valid symlinks once for metadata, rejecting symlink loops/dangling links cleanly.
        let meta = if lmeta.file_type().is_symlink() {
            match fs::metadata(&path) {
                Ok(m) => m,
                Err(_) => continue,
            }
        } else {
            lmeta
        };

        let is_dir = meta.is_dir();
        let modified_secs = meta.mtime();
        let added_ctime_secs = meta.ctime();
        let created_secs = meta
            .created()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(modified_secs);

        let kind_ext = if is_dir {
            "folder".to_string()
        } else {
            path.extension()
                .and_then(|s| s.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default()
        };

        items.push(StackItem {
            display_name: middle_ellipsize(&name, DEFAULT_DISPLAY_MAX_CHARS),
            name,
            path,
            is_dir,
            size_bytes: if is_dir { 0 } else { meta.len() },
            modified_secs,
            added_ctime_secs,
            created_secs,
            kind_ext,
        });
    }

    items.sort_by(|a, b| compare_stack_items(a, b, sort_by));
    items.truncate(max_items);
    Ok(items)
}

fn compare_stack_items(a: &StackItem, b: &StackItem, sort_by: StackSortBy) -> Ordering {
    let name_cmp = || {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    };

    match sort_by {
        StackSortBy::Name => name_cmp(),
        StackSortBy::DateAdded => b
            .added_ctime_secs
            .cmp(&a.added_ctime_secs)
            .then_with(name_cmp),
        StackSortBy::DateModified => b.modified_secs.cmp(&a.modified_secs).then_with(name_cmp),
        StackSortBy::DateCreated => b.created_secs.cmp(&a.created_secs).then_with(name_cmp),
        StackSortBy::Kind => b
            .is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.kind_ext.cmp(&b.kind_ext))
            .then_with(name_cmp),
    }
}

/// Zero-polling `inotify` watcher over a Stack directory.
pub struct StackWatcher {
    inner: InotifyDirWatcher,
}

impl StackWatcher {
    pub fn start(dir: &Path, on_change: Arc<dyn Fn() + Send + Sync>) -> io::Result<Self> {
        let mask = libc::IN_CREATE
            | libc::IN_DELETE
            | libc::IN_MOVED_TO
            | libc::IN_MOVED_FROM
            | libc::IN_CLOSE_WRITE
            | libc::IN_DELETE_SELF
            | libc::IN_MOVE_SELF;
        let inner = InotifyDirWatcher::spawn(dir.to_path_buf(), mask, on_change)?;
        Ok(Self { inner })
    }

    pub fn stop(&mut self) {
        self.inner.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trash::tests::TempDir;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
    use std::thread;
    use std::time::{Duration, Instant};

    #[test]
    fn middle_ellipsize_preserves_extensions_and_utf8() {
        assert_eq!(middle_ellipsize("short.pdf", 20), "short.pdf");
        assert_eq!(
            middle_ellipsize("very_long_report_2026_final.pdf", 20),
            "very_long_...nal.pdf"
        );
        let utf8 = middle_ellipsize("résumé_détaillé_final_2026.docx", 18);
        assert!(utf8.ends_with(".docx"));
        assert!(utf8.chars().count() == 18);
        assert_eq!(middle_ellipsize("abcdef", 3), "...");
    }

    #[test]
    fn resolves_auto_stack_view_mode_thresholds() {
        assert_eq!(resolve_stack_view_mode(StackViewMode::Auto, 0), StackViewMode::Fan);
        assert_eq!(resolve_stack_view_mode(StackViewMode::Auto, 8), StackViewMode::Fan);
        assert_eq!(resolve_stack_view_mode(StackViewMode::Auto, 9), StackViewMode::Grid);
        assert_eq!(resolve_stack_view_mode(StackViewMode::Auto, 40), StackViewMode::Grid);
        assert_eq!(resolve_stack_view_mode(StackViewMode::Auto, 41), StackViewMode::List);
        assert_eq!(resolve_stack_view_mode(StackViewMode::List, 2), StackViewMode::List);
    }

    #[test]
    fn scans_all_five_sort_modes_and_skips_symlink_loops() {
        let tmp = TempDir::new("dock_xdg_stack");
        let dir = &tmp.0;

        fs::create_dir(dir.join("ZFolder")).unwrap();
        let a = dir.join("alpha.txt");
        let b = dir.join("beta.rs");
        fs::write(&a, b"1").unwrap();
        // Ensure distinct mtime/ctime for deterministic DateModified/DateAdded checks.
        thread::sleep(Duration::from_millis(1100));
        fs::write(&b, b"22").unwrap();
        // Hidden dotfile and self-referencing symlink loop must be skipped cleanly.
        fs::write(dir.join(".hidden"), b"x").unwrap();
        std::os::unix::fs::symlink(dir.join("loop"), dir.join("loop")).unwrap();

        let by_name = scan_stack_dir(dir, StackSortBy::Name, 10).unwrap();
        let names: Vec<&str> = by_name.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["alpha.txt", "beta.rs", "ZFolder"]);

        let by_mod = scan_stack_dir(dir, StackSortBy::DateModified, 10).unwrap();
        assert_eq!(by_mod[0].name, "beta.rs");

        let by_added = scan_stack_dir(dir, StackSortBy::DateAdded, 10).unwrap();
        assert_eq!(by_added[0].name, "beta.rs");

        let by_created = scan_stack_dir(dir, StackSortBy::DateCreated, 10).unwrap();
        assert_eq!(by_created.len(), 3);
        assert_eq!(by_created[0].name, "beta.rs");

        let by_kind = scan_stack_dir(dir, StackSortBy::Kind, 10).unwrap();
        let kind_names: Vec<&str> = by_kind.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(kind_names, vec!["ZFolder", "beta.rs", "alpha.txt"]);

        // Truncation respects sort order.
        let top1 = scan_stack_dir(dir, StackSortBy::DateModified, 1).unwrap();
        assert_eq!(top1.len(), 1);
        assert_eq!(top1[0].name, "beta.rs");

        // Non-directory rejected cleanly.
        assert!(scan_stack_dir(&a, StackSortBy::Name, 10).is_err());
    }

    #[test]
    fn stack_watcher_fires_on_new_file() {
        let tmp = TempDir::new("dock_xdg_stack_watch");
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_cb = Arc::clone(&hits);
        let mut watcher = StackWatcher::start(&tmp.0, Arc::new(move || {
            hits_cb.fetch_add(1, AtomicOrdering::SeqCst);
        }))
        .expect("start stack watcher");

        fs::write(tmp.0.join("download.bin"), b"data").unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while hits.load(AtomicOrdering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(hits.load(AtomicOrdering::SeqCst) >= 1);
        watcher.stop();
    }
}
