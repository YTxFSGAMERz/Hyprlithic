pub mod json;
pub mod schema;
pub mod watcher;

pub use json::{JsonNumber, JsonValue};
pub use schema::{
    AppearanceConfig, AppearanceFontsConfig, AppearanceIconsConfig, AppearancePaletteConfig,
    BackgroundConfig, BackgroundWidgetsConfig, BarAiUsageConfig, BarAutoHideConfig,
    BarBatteryConfig, BarConfig, BarDividerConfig, BarDynamicIslandConfig, BarIndicatorsConfig,
    BarLayoutsConfig, BarMediaConfig, BarResourcesConfig, BarTooltipsConfig, BarUtilButtonsConfig,
    BarWorkspacesConfig, BatteryConfig, CollageConfig, Config, ConfigDocument, GlassConfig,
    LanguageConfig, LightConfig, LightNightConfig, LiveWallpaperConfig, LockBlurConfig, LockConfig,
    LockSecurityConfig, NotificationsConfig, OsdConfig, ParallaxConfig, PoliciesConfig,
    PomodoroConfig, ProfileConfig, ResourcesConfig, SessionConfig, ShowWhenPressingSuperConfig,
    SidebarCornerOpenConfig, SoundsConfig, TerminalGenerationProps, TimeConfig, TransparencyConfig,
    TrayConfig, UpdatesConfig, WallpaperThemingConfig, WeatherConfig, WidgetPlacement,
    WidgetStyleOverride,
};
pub use watcher::{ConfigWatcher, InotifyWatcher, WatchEvent, WatchEventKind};

use hyprlithic_ipc::validate_json;
use std::env;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn default_config_path() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".config/hyprlithic/config.json")
}

pub fn default_snapshot_dir() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join("Backups/config-snapshots")
}

/// Atomically writes `content` to `path` (temp file -> fsync -> optional backup -> rename).
pub fn atomic_write(path: &Path, content: &[u8], backup_existing: bool) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("no parent directory for {}", path.display()))?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;

    if backup_existing && path.is_file() {
        let backup_dir = default_snapshot_dir().join("atomic");
        let _ = fs::create_dir_all(&backup_dir);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let fname = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "config".to_string());
        let backup_path = backup_dir.join(format!("{ts}_{fname}.bak"));
        let _ = fs::copy(path, backup_path);
    }

    let pid = std::process::id();
    let tmp_name = format!(
        ".{}.hyprlithic-tmp-{pid}",
        path.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".to_string())
    );
    let tmp_path = parent.join(tmp_name);
    {
        let mut f = File::create(&tmp_path)
            .map_err(|e| format!("failed to create temp file {}: {e}", tmp_path.display()))?;
        f.write_all(content)
            .map_err(|e| format!("failed to write temp file: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("failed to fsync temp file: {e}"))?;
    }
    fs::rename(&tmp_path, path)
        .map_err(|e| format!("failed to rename {} -> {}: {e}", tmp_path.display(), path.display()))?;
    Ok(())
}

/// Validates Hyprlithic's main JSON config file syntax and expected top-level sections.
pub fn validate_config_file(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    validate_json(&text).map_err(|e| format!("invalid JSON in {}: {e}", path.display()))?;

    let mut missing = Vec::new();
    for key in ["\"bar\"", "\"background\"", "\"battery\""] {
        if !text.contains(key) {
            missing.push(key.trim_matches('"'));
        }
    }
    if missing.is_empty() {
        Ok(format!(
            "OK: {} ({} bytes, valid JSON & core sections present)",
            path.display(),
            text.len()
        ))
    } else {
        Ok(format!(
            "WARN: {} valid JSON, missing sections: {}",
            path.display(),
            missing.join(", ")
        ))
    }
}

pub fn sanitize_label(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut prev_dash = false;
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

pub fn snapshot_list(snap_dir: &Path) -> Result<Vec<String>, String> {
    if !snap_dir.exists() {
        return Ok(Vec::new());
    }
    let mut items: Vec<(SystemTime, PathBuf, u64)> = Vec::new();
    let entries =
        fs::read_dir(snap_dir).map_err(|e| format!("read_dir {}: {e}", snap_dir.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("zst") {
            let meta = fs::metadata(&p).ok();
            let mtime = meta.as_ref().and_then(|m| m.modified().ok()).unwrap_or(UNIX_EPOCH);
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            items.push((mtime, p, size));
        }
    }
    items.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(items
        .into_iter()
        .map(|(_, p, size)| {
            let mb = size as f64 / (1024.0 * 1024.0);
            format!(
                "{} ({:.1} MB)",
                p.file_name().unwrap_or_default().to_string_lossy(),
                mb
            )
        })
        .collect())
}

pub fn snapshot_save(snap_dir: &Path, label: Option<&str>) -> Result<PathBuf, String> {
    fs::create_dir_all(snap_dir)
        .map_err(|e| format!("failed to create {}: {e}", snap_dir.display()))?;
    let home = env::var("HOME").map_err(|_| "HOME not set".to_string())?;
    let home_path = PathBuf::from(&home);

    let ts = format_utc_timestamp();
    let safe = label.map(sanitize_label).unwrap_or_default();
    let filename = if safe.is_empty() {
        format!("{ts}.tar.zst")
    } else {
        format!("{ts}_{safe}.tar.zst")
    };
    let out_path = snap_dir.join(filename);

    let staging = env::temp_dir().join(format!("hyprlithic-snap-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    let meta_dir = staging.join("meta");
    fs::create_dir_all(&meta_dir).map_err(|e| format!("create staging failed: {e}"))?;

    if let Ok(out) = Command::new("dconf").args(["dump", "/"]).output()
        && out.status.success()
    {
        let _ = fs::write(meta_dir.join("dconf-settings.ini"), out.stdout);
    }
    if let Ok(out) = Command::new("dpkg-query")
        .args(["-f", "${binary:Package}\n", "-W"])
        .output()
        && out.status.success()
    {
        let mut pkgs: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|s| s.to_string())
            .collect();
        pkgs.sort();
        let _ = fs::write(meta_dir.join("packages.txt"), pkgs.join("\n") + "\n");
    }

    let mut tar_cmd = Command::new("tar");
    tar_cmd
        .arg("--zstd")
        .arg("-cf")
        .arg(&out_path)
        .args([
            "--exclude=.config/Antigravity/Cache*",
            "--exclude=.config/Antigravity/CachedData",
            "--exclude=.config/Antigravity/GPUCache",
            "--exclude=.config/Antigravity/Service Worker",
            "--exclude=.config/backup_*",
            "--exclude=*/Cache*",
            "--exclude=*/Code Cache*",
            "--exclude=*/GPUCache*",
            "--exclude=.local/state/quickshell/.venv",
        ])
        .arg("-C")
        .arg(&home_path);

    for rel in [
        ".config",
        ".local/share/themes",
        ".local/share/icons",
        ".local/state/quickshell/user",
        ".local/state/quickshell/.firstrun",
        ".zshrc",
        ".bashrc",
    ] {
        if home_path.join(rel).exists() {
            tar_cmd.arg(rel);
        }
    }
    tar_cmd.arg("-C").arg(&staging).arg("meta");

    let status = tar_cmd
        .status()
        .map_err(|e| format!("failed to run tar: {e}"))?;
    let _ = fs::remove_dir_all(&staging);
    if !status.success() {
        return Err(format!("tar exited with status {status}"));
    }
    Ok(out_path)
}

pub fn snapshot_prune(snap_dir: &Path, keep: usize) -> Result<Vec<String>, String> {
    if !snap_dir.exists() {
        return Ok(Vec::new());
    }
    let mut items: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in fs::read_dir(snap_dir)
        .map_err(|e| format!("read_dir {}: {e}", snap_dir.display()))?
        .flatten()
    {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("zst") {
            let mtime = fs::metadata(&p)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            items.push((mtime, p));
        }
    }
    items.sort_by(|a, b| b.0.cmp(&a.0));
    let mut removed = Vec::new();
    for (_, p) in items.into_iter().skip(keep) {
        if fs::remove_file(&p).is_ok() {
            removed.push(p.to_string_lossy().to_string());
        }
    }
    Ok(removed)
}

pub fn snapshot_restore(snap_dir: &Path, target: &str) -> Result<String, String> {
    let mut path = PathBuf::from(target);
    if !path.is_file() {
        path = snap_dir.join(target);
    }
    if !path.is_file() {
        return Err(format!("snapshot not found: {target}"));
    }
    let home = env::var("HOME").map_err(|_| "HOME not set".to_string())?;
    let tmp = env::temp_dir().join(format!("hyprlithic-restore-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| format!("mkdir failed: {e}"))?;

    let status = Command::new("tar")
        .arg("--zstd")
        .arg("-xf")
        .arg(&path)
        .arg("-C")
        .arg(&tmp)
        .status()
        .map_err(|e| format!("tar extract failed: {e}"))?;
    if !status.success() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(format!("tar extract exited with {status}"));
    }

    for dir in [".config", ".local"] {
        let src = tmp.join(dir);
        if src.is_dir() {
            let dst = PathBuf::from(&home).join(dir);
            let _ = Command::new("rsync")
                .arg("-a")
                .arg(format!("{}/", src.display()))
                .arg(format!("{}/", dst.display()))
                .status();
        }
    }
    for rc in [".zshrc", ".bashrc"] {
        let src = tmp.join(rc);
        if src.is_file() {
            let _ = fs::copy(&src, PathBuf::from(&home).join(rc));
        }
    }
    let dconf_file = tmp.join("meta/dconf-settings.ini");
    if dconf_file.is_file()
        && let Ok(bytes) = fs::read(&dconf_file)
        && !bytes.is_empty()
        && let Ok(mut child) = Command::new("dconf")
            .args(["load", "/"])
            .stdin(std::process::Stdio::piped())
            .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&bytes);
        }
        let _ = child.wait();
    }
    let _ = fs::remove_dir_all(&tmp);
    Ok(format!("Restored user configs & dconf from {}", path.display()))
}

fn format_utc_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&secs, &mut tm);
    }
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

pub fn render_kitty_theme(bg: &str, fg: &str, accent: &str) -> String {
    format!(
        "# Generated by hyprlithic-config\n\
         background {bg}\n\
         foreground {fg}\n\
         cursor {accent}\n\
         selection_background {accent}\n\
         selection_foreground {bg}\n"
    )
}

pub fn render_foot_theme(bg: &str, fg: &str, accent: &str) -> String {
    format!(
        "# Generated by hyprlithic-config\n\
         [colors]\n\
         background={}\n\
         foreground={}\n\
         selection-background={}\n\
         selection-foreground={}\n",
        bg.trim_start_matches('#'),
        fg.trim_start_matches('#'),
        accent.trim_start_matches('#'),
        bg.trim_start_matches('#'),
    )
}

pub fn render_fuzzel_theme(bg: &str, fg: &str, accent: &str) -> String {
    format!(
        "# Generated by hyprlithic-config\n\
         [colors]\n\
         background={}dd\n\
         text={}ff\n\
         match={}ff\n\
         selection={}44\n\
         selection-text={}ff\n\
         border={}88\n",
        bg.trim_start_matches('#'),
        fg.trim_start_matches('#'),
        accent.trim_start_matches('#'),
        accent.trim_start_matches('#'),
        fg.trim_start_matches('#'),
        accent.trim_start_matches('#'),
    )
}

pub fn render_gtk_color_css(bg: &str, fg: &str, accent: &str) -> String {
    format!(
        "/* Generated by hyprlithic-config */\n\
         @define-color hyprlithic_bg {bg};\n\
         @define-color hyprlithic_fg {fg};\n\
         @define-color hyprlithic_accent {accent};\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_label_strips_unsafe_chars() {
        assert_eq!(sanitize_label("before / upgrade!!"), "before-upgrade");
        assert_eq!(sanitize_label("v1.2_ok"), "v1.2_ok");
    }

    #[test]
    fn atomic_write_round_trips() {
        let dir = env::temp_dir().join(format!("hyprlithic-cfg-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let p = dir.join("test.json");
        atomic_write(&p, br#"{"bar":{},"background":{},"battery":{}}"#, false).unwrap();
        let res = validate_config_file(&p).unwrap();
        assert!(res.starts_with("OK:"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn external_app_theme_generators_format_cleanly() {
        assert!(render_kitty_theme("#11111b", "#cdd6f4", "#89b4fa").contains("background #11111b"));
        assert!(render_foot_theme("#11111b", "#cdd6f4", "#89b4fa").contains("background=11111b"));
        assert!(render_fuzzel_theme("#11111b", "#cdd6f4", "#89b4fa").contains("border=89b4fa88"));
        assert!(render_gtk_color_css("#11111b", "#cdd6f4", "#89b4fa").contains("@define-color hyprlithic_accent #89b4fa;"));
    }

    #[test]
    fn default_schema_has_exact_appearance_and_bar_leaf_counts() {
        let doc = ConfigDocument::default();
        assert_eq!(doc.raw().get("appearance").unwrap().count_leaves(), 36);
        assert_eq!(doc.raw().get("bar").unwrap().count_leaves(), 84);
        assert_eq!(doc.config.bar.corner_style, 6);
        assert_eq!(doc.config.bar.borderless, "pills");
        assert_eq!(doc.config.bar.tooltips.style, "morph");
        assert!(doc.config.bar.tooltips.click_to_show);
        assert_eq!(doc.config.appearance.fake_screen_rounding, 1);
        assert_eq!(doc.config.appearance.icons.theme, "breeze-dark");
        assert!(doc.config.background.widgets.glass.enable);
    }

    #[test]
    fn preserves_unknown_keys_and_numeric_precision_on_atomic_save() {
        let dir = env::temp_dir().join(format!("hyprlithic-cfg-preserve-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let p = dir.join("config.json");
        let seed = r#"{
  "customTop": { "flag": true, "items": [1, "two", 3] },
  "appearance": {
    "extraUnknown": "keep-me",
    "transparency": { "backgroundTransparency": 0.11589095744680851 }
  },
  "bar": {
    "cornerStyle": 6,
    "unknownBarSetting": 42
  },
  "session": {
    "confirmActions": true,
    "customSessionNote": "preserve"
  }
}"#;
        fs::create_dir_all(&dir).unwrap();
        fs::write(&p, seed).unwrap();

        let mut doc = ConfigDocument::load(&p).unwrap();
        assert!(doc.config.session.present);
        assert!(doc.config.session.confirm_actions);
        doc.config.bar.frame_thickness = 12.0;
        doc.save_atomic(&p, false).unwrap();

        let saved = fs::read_to_string(&p).unwrap();
        let reparsed = ConfigDocument::parse(&saved).unwrap();
        assert_eq!(reparsed.config.bar.frame_thickness, 12.0);
        assert_eq!(
            reparsed.get_raw("customTop.items").unwrap().as_array().unwrap().len(),
            3
        );
        assert_eq!(
            reparsed.get_raw("appearance.extraUnknown").and_then(JsonValue::as_str),
            Some("keep-me")
        );
        assert_eq!(
            reparsed.get_raw("bar.unknownBarSetting").and_then(JsonValue::as_i64),
            Some(42)
        );
        assert_eq!(
            reparsed.get_raw("session.customSessionNote").and_then(JsonValue::as_str),
            Some("preserve")
        );
        assert!(saved.contains("0.11589095744680851"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_repo_config_json_cleanly() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo_cfg = manifest_dir.join("../../../config/hyprlithic/config.json");
        if repo_cfg.is_file() {
            let doc = ConfigDocument::load(&repo_cfg).unwrap();
            assert_eq!(doc.config.bar.corner_style, 6);
            assert_eq!(doc.config.bar.frame_thickness, 10.0);
            assert_eq!(doc.config.notifications.position, "bottom_right");
            assert_eq!(doc.config.notifications.timeout, 7000);
            assert_eq!(doc.config.osd.timeout, 1000);
            assert_eq!(doc.config.policies.ai, 1);
            assert_eq!(doc.config.policies.weeb, 1);
            assert!(doc.get_raw("search.prefix.action").is_some());
            assert!(doc.get_raw("workSafety.triggerCondition.fileKeywords").is_some());
        }
    }

    #[test]
    fn malformed_json_falls_back_with_warning() {
        let dir = env::temp_dir().join(format!("hyprlithic-cfg-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config.json");
        fs::write(&p, b"{ broken json").unwrap();
        let (doc, warn) = ConfigDocument::load_or_default(&p);
        assert!(warn.is_some());
        assert_eq!(doc.config.bar.corner_style, 6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn inotify_watcher_detects_atomic_rename_and_retains_last_good() {
        let dir = env::temp_dir().join(format!("hyprlithic-cfg-watch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config.json");
        let mut initial = ConfigDocument::default();
        initial.save_atomic(&p, false).unwrap();

        let (mut watcher, warn) = ConfigWatcher::open(p.clone()).unwrap();
        assert!(warn.is_none());
        assert!(watcher.fd() >= 0);

        // Valid atomic update
        initial.config.osd.timeout = 2500;
        initial.save_atomic(&p, false).unwrap();
        let reloaded = watcher.poll_reload(250).expect("expected reload event").unwrap();
        assert_eq!(reloaded.config.osd.timeout, 2500);

        // Corrupt edit retains last-good config
        atomic_write(&p, b"{ not valid", false).unwrap();
        let err = watcher.poll_reload(250).expect("expected error event");
        assert!(err.is_err());
        assert_eq!(watcher.current().config.osd.timeout, 2500);

        let _ = fs::remove_dir_all(&dir);
    }
}
