pub mod matugen;
pub mod schema;
pub mod sounds;

pub use matugen::{
    MatugenColors, default_matugen_path, load_accent_rgb, load_default_accent_rgb, parse_hex_rgb,
};
pub use schema::{
    AccessibilityConfig, AnimationsConfig, AppearanceConfig, AutohideConfig, AutohideMode,
    ConfigManager, DockConfig, DockEdge, GlassConfig, GlassMaterial, IconStyle, IconsConfig,
    InteractionsConfig, LayoutConfig, MagnificationKernelConfig, MinimizeConfig, MinimizeEffect,
    PhysicsConfig, PinnedItem, PinnedItemKind, ScrollAction, SoundPlayer, SoundsConfig,
    StackConfig, StackDisplayAs, StackSortBy, StackViewAs, ZonesConfig, default_config_path,
    default_downloads_stack, expand_tilde, expand_tilde_path,
};
pub use sounds::{SoundEngine, SoundEvent, WAV_SAMPLE_RATE, default_sound_cache_dir, synthesize_wav};

use std::ffi::{CStr, CString, OsStr};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};

/// Notification emitted by [`DockConfigWatcher`] when `dock.toml` or Matugen
/// `colors.json` changes on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigEvent {
    ConfigChanged,
    MatugenChanged,
}

/// Zero-polling Linux `inotify` watcher for `dock.toml` and Matugen `colors.json`.
///
/// Watches parent directories (instead of individual inodes) so atomic
/// temp-file + rename saves continue to trigger notifications reliably.
/// When a target's parent directory does not yet exist, it watches the nearest
/// existing ancestor directory and upgrades automatically once created.
/// Dropping the watcher signals a shutdown pipe and joins the worker thread.
pub struct DockConfigWatcher {
    stop_tx: Option<OwnedFd>,
    thread: Option<JoinHandle<()>>,
}

impl DockConfigWatcher {
    /// Starts watching `config_path` and/or `matugen_path`, sending events on `tx`.
    pub fn start(
        config_path: Option<PathBuf>,
        matugen_path: Option<PathBuf>,
        tx: Sender<ConfigEvent>,
    ) -> io::Result<Self> {
        Self::start_with_wakeup(config_path, matugen_path, tx, None)
    }

    /// Same as [`Self::start`], plus an optional wakeup callback invoked after
    /// enqueueing an event (e.g. to ping a Wayland `calloop` event loop).
    pub fn start_with_wakeup(
        config_path: Option<PathBuf>,
        matugen_path: Option<PathBuf>,
        tx: Sender<ConfigEvent>,
        wakeup: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> io::Result<Self> {
        let inotify_fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if inotify_fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let inotify_fd = unsafe { OwnedFd::from_raw_fd(inotify_fd) };

        let mut pipe_fds = [0 as libc::c_int; 2];
        if unsafe { libc::pipe2(pipe_fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let stop_rx = unsafe { OwnedFd::from_raw_fd(pipe_fds[0]) };
        let stop_tx = unsafe { OwnedFd::from_raw_fd(pipe_fds[1]) };

        let mut targets = Vec::new();
        if let Some(path) = config_path {
            targets.push(WatchTarget::new(path, ConfigEvent::ConfigChanged));
        }
        if let Some(path) = matugen_path {
            targets.push(WatchTarget::new(path, ConfigEvent::MatugenChanged));
        }
        // Attach watches synchronously before spawning so callers never race initial writes.
        for target in &mut targets {
            target.attach(inotify_fd.as_raw_fd());
        }

        let thread = thread::Builder::new()
            .name("dock-cfg-watch".into())
            .spawn(move || watcher_loop(inotify_fd, stop_rx, targets, tx, wakeup))?;

        Ok(Self {
            stop_tx: Some(stop_tx),
            thread: Some(thread),
        })
    }

    /// Stops the watcher thread immediately and waits for it to exit.
    pub fn stop(&mut self) {
        if let Some(stop_tx) = self.stop_tx.take() {
            let byte: u8 = 1;
            let _ = unsafe { libc::write(stop_tx.as_raw_fd(), &byte as *const u8 as *const _, 1) };
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for DockConfigWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

const WATCH_MASK: u32 =
    libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_MOVE_SELF | libc::IN_DELETE_SELF;

struct WatchTarget {
    full_path: PathBuf,
    event: ConfigEvent,
    wd: Option<libc::c_int>,
    /// True when `wd` is attached to the target's actual parent directory.
    at_parent: bool,
    /// When `at_parent` is false, the child component we expect inside `watched_dir`.
    pending_child: Option<Vec<u8>>,
}

impl WatchTarget {
    fn new(full_path: PathBuf, event: ConfigEvent) -> Self {
        Self {
            full_path,
            event,
            wd: None,
            at_parent: false,
            pending_child: None,
        }
    }

    fn parent_dir(&self) -> &Path {
        self.full_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    }

    fn file_name_bytes(&self) -> Option<&[u8]> {
        self.full_path.file_name().map(OsStr::as_bytes)
    }

    fn attach(&mut self, inotify_fd: libc::c_int) {
        self.wd = None;
        let parent = self.parent_dir();
        if parent.is_dir() {
            if let Some(wd) = add_watch(inotify_fd, parent, WATCH_MASK) {
                self.wd = Some(wd);
                self.at_parent = true;
                self.pending_child = None;
            }
            return;
        }
        // Parent doesn't exist yet: watch nearest existing ancestor for the next missing dir.
        let mut cursor = parent.to_path_buf();
        let mut child_name: Option<Vec<u8>> = None;
        while !cursor.is_dir() {
            child_name = cursor.file_name().map(|s| s.as_bytes().to_vec());
            if !cursor.pop() || cursor.as_os_str().is_empty() {
                cursor = if parent.is_absolute() {
                    PathBuf::from("/")
                } else {
                    PathBuf::from(".")
                };
                break;
            }
        }
        if let Some(wd) = add_watch(
            inotify_fd,
            &cursor,
            libc::IN_CREATE | libc::IN_MOVED_TO | libc::IN_MOVE_SELF | libc::IN_DELETE_SELF,
        ) {
            self.wd = Some(wd);
            self.at_parent = false;
            self.pending_child = child_name;
        }
    }
}

fn add_watch(inotify_fd: libc::c_int, dir: &Path, mask: u32) -> Option<libc::c_int> {
    let c_path = CString::new(dir.as_os_str().as_bytes()).ok()?;
    let wd = unsafe { libc::inotify_add_watch(inotify_fd, c_path.as_ptr(), mask | libc::IN_MASK_ADD) };
    (wd >= 0).then_some(wd)
}

fn reattach_target(inotify_fd: libc::c_int, targets: &mut [WatchTarget], idx: usize) {
    let old_wd = targets[idx].wd.take();
    targets[idx].attach(inotify_fd);
    if let Some(wd) = old_wd
        && !targets.iter().any(|t| t.wd == Some(wd))
    {
        unsafe {
            libc::inotify_rm_watch(inotify_fd, wd);
        }
    }
}

fn watcher_loop(
    inotify_fd: OwnedFd,
    stop_rx: OwnedFd,
    mut targets: Vec<WatchTarget>,
    tx: Sender<ConfigEvent>,
    wakeup: Option<Arc<dyn Fn() + Send + Sync>>,
) {
    let mut buf = [0u8; 4096];
    let mut poll_fds = [
        libc::pollfd {
            fd: inotify_fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: stop_rx.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
    ];

    loop {
        poll_fds[0].revents = 0;
        poll_fds[1].revents = 0;
        let rc = unsafe { libc::poll(poll_fds.as_mut_ptr(), poll_fds.len() as _, -1) };
        if rc < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if (poll_fds[1].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR)) != 0 {
            break;
        }
        if (poll_fds[0].revents & libc::POLLIN) == 0 {
            continue;
        }

        let mut emit_config = false;
        let mut emit_matugen = false;
        let mut reattach_indices = Vec::new();

        loop {
            let n = unsafe {
                libc::read(
                    inotify_fd.as_raw_fd(),
                    buf.as_mut_ptr() as *mut _,
                    buf.len(),
                )
            };
            if n <= 0 {
                break;
            }
            let n = n as usize;
            let mut offset = 0usize;
            while offset + std::mem::size_of::<libc::inotify_event>() <= n {
                // SAFETY: inotify_event may be unaligned in the byte buffer, so read_unaligned.
                let ev = unsafe {
                    (buf.as_ptr().add(offset) as *const libc::inotify_event).read_unaligned()
                };
                let name_start = offset + std::mem::size_of::<libc::inotify_event>();
                let name_end = (name_start + ev.len as usize).min(n);
                let name_bytes = if ev.len > 0 && name_end > name_start {
                    CStr::from_bytes_until_nul(&buf[name_start..name_end])
                        .ok()
                        .map(CStr::to_bytes)
                } else {
                    None
                };

                for (idx, target) in targets.iter().enumerate() {
                    if target.wd != Some(ev.wd) {
                        continue;
                    }
                    if (ev.mask & (libc::IN_IGNORED | libc::IN_MOVE_SELF | libc::IN_DELETE_SELF)) != 0
                    {
                        reattach_indices.push(idx);
                        continue;
                    }
                    if target.at_parent {
                        if let (Some(got), Some(want)) = (name_bytes, target.file_name_bytes())
                            && got == want
                        {
                            match target.event {
                                ConfigEvent::ConfigChanged => emit_config = true,
                                ConfigEvent::MatugenChanged => emit_matugen = true,
                            }
                        }
                    } else if let (Some(got), Some(want)) =
                        (name_bytes, target.pending_child.as_deref())
                        && got == want
                    {
                        reattach_indices.push(idx);
                        if target.full_path.is_file() {
                            match target.event {
                                ConfigEvent::ConfigChanged => emit_config = true,
                                ConfigEvent::MatugenChanged => emit_matugen = true,
                            }
                        }
                    }
                }

                offset = name_end;
            }
        }

        reattach_indices.sort_unstable();
        reattach_indices.dedup();
        for idx in reattach_indices {
            reattach_target(inotify_fd.as_raw_fd(), &mut targets, idx);
            if targets[idx].at_parent && targets[idx].full_path.is_file() {
                match targets[idx].event {
                    ConfigEvent::ConfigChanged => emit_config = true,
                    ConfigEvent::MatugenChanged => emit_matugen = true,
                }
            }
        }

        let mut sent_any = false;
        if emit_config {
            if tx.send(ConfigEvent::ConfigChanged).is_err() {
                break;
            }
            sent_any = true;
        }
        if emit_matugen {
            if tx.send(ConfigEvent::MatugenChanged).is_err() {
                break;
            }
            sent_any = true;
        }
        if sent_any && let Some(cb) = &wakeup {
            cb();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::mpsc;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock before epoch")
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "hyprlithic_dock_cfg_{label}_{}_{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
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
    fn defaults_match_spec() {
        let cfg = DockConfig::default();
        assert_eq!(cfg.layout.edge, DockEdge::Bottom);
        assert_eq!(cfg.layout.tile_size, 48);
        assert_eq!(cfg.layout.gap, 6);
        assert_eq!(cfg.layout.pad_main, 8);
        assert_eq!(cfg.layout.pad_cross, 6);

        assert!(cfg.physics.magnification);
        assert_eq!(cfg.physics.large_size, 78);
        assert_eq!(cfg.physics.kernel, MagnificationKernelConfig::Quintic);
        assert_eq!(cfg.physics.influence_radius_tiles, 3.0);

        assert_eq!(cfg.autohide.mode, AutohideMode::Always);
        assert_eq!(cfg.autohide.delay_ms, 120);
        assert_eq!(cfg.autohide.hide_delay_ms, 220);
        assert_eq!(cfg.autohide.duration_ms, 280);
        assert!(cfg.autohide.hide_in_fullscreen);

        assert_eq!(cfg.glass.material, GlassMaterial::Clear);
        assert_eq!(cfg.icons.style, IconStyle::Default);
        assert!(cfg.icons.tint_hex.is_none());
        assert!(cfg.icons.sync_matugen);

        assert!(cfg.appearance.show_indicators);
        assert!(cfg.appearance.dim_minimized);
        assert!(cfg.animations.launch_bounce);
        assert!(!cfg.zones.show_recents);
        assert_eq!(cfg.zones.max_recents, 3);
        assert!(!cfg.zones.running_only);
        assert_eq!(cfg.minimize.effect, MinimizeEffect::Genie);
        assert!(!cfg.minimize.into_app_icon);
        assert_eq!(cfg.interactions.scroll_action, ScrollAction::Preview);
        assert!(!cfg.accessibility.reduce_transparency);
        assert!(!cfg.accessibility.reduce_motion);
        assert!(!cfg.accessibility.increase_contrast);

        assert!(cfg.sounds.enabled);
        assert!((cfg.sounds.volume - 0.65).abs() < 1e-6);
        assert_eq!(cfg.sounds.player, SoundPlayer::Auto);
        assert!(cfg.sounds.poof.is_none());
    }

    #[test]
    fn malformed_toml_retains_last_good_config() {
        let dir = TempDir::new("malformed");
        let path = dir.path().join("dock.toml");
        fs::write(
            &path,
            r#"
[glass]
material = "tinted"

[autohide]
mode = "dodge_active"
"#,
        )
        .unwrap();

        let (mut mgr, warn) = ConfigManager::load_or_default(&path);
        assert!(warn.is_none(), "unexpected warning: {warn:?}");
        assert_eq!(mgr.config().glass.material, GlassMaterial::Tinted);
        assert_eq!(mgr.config().autohide.mode, AutohideMode::DodgeActive);

        fs::write(&path, "[glass]\nmaterial = not_valid_toml = [\n").unwrap();
        let warn = mgr.load();
        assert!(warn.is_some(), "expected warning for malformed TOML");
        assert_eq!(mgr.config().glass.material, GlassMaterial::Tinted);
        assert_eq!(mgr.config().autohide.mode, AutohideMode::DodgeActive);
    }

    #[test]
    fn validation_clamps_ranges_and_drops_bad_entries() {
        let mut mgr = ConfigManager::new("/nonexistent/dock.toml");
        let warn = mgr.load_from_str(
            r#"
[layout]
tile_size = 500
gap = 999

[physics]
large_size = 10
influence_radius_tiles = 99.0

[icons]
tint_hex = "not-a-color"

[zones]
max_recents = 100

[sounds]
volume = 2.5

[[pinned_apps]]
type = "app"

[[pinned_apps]]
type = "spacer"
"#,
        );
        assert!(warn.is_some());
        let cfg = mgr.config();
        assert_eq!(cfg.layout.tile_size, 128);
        assert_eq!(cfg.layout.gap, 48);
        assert_eq!(cfg.physics.large_size, 128);
        assert_eq!(cfg.physics.influence_radius_tiles, 10.0);
        assert!(cfg.icons.tint_hex.is_none());
        assert_eq!(cfg.zones.max_recents, 20);
        assert!((cfg.sounds.volume - 1.0).abs() < 1e-6);
        assert_eq!(cfg.pinned_apps, vec![PinnedItem::spacer()]);
    }

    #[test]
    fn atomic_save_round_trip() {
        let dir = TempDir::new("atomic");
        let path = dir.path().join("nested").join("dock.toml");
        let mut mgr = ConfigManager::new(&path);

        let mut cfg = DockConfig::default();
        cfg.layout.edge = DockEdge::Left;
        cfg.glass.material = GlassMaterial::Regular;
        cfg.icons.style = IconStyle::Tinted;
        cfg.icons.tint_hex = Some("#FFBCB3".into());
        cfg.app_overrides
            .insert("thunderbird-esr".into(), "thunderbird_thunderbird".into());
        cfg.pinned_apps = vec![
            PinnedItem::app("firefox_firefox"),
            PinnedItem::spacer(),
            PinnedItem::small_spacer(),
        ];
        cfg.stacks = vec![StackConfig {
            path: "~/Downloads".into(),
            display_as: StackDisplayAs::Folder,
            view_as: StackViewAs::Grid,
            sort_by: StackSortBy::DateAdded,
        }];
        cfg.sounds.player = SoundPlayer::Paplay;
        cfg.sounds.poof = Some(PathBuf::from("/tmp/custom-poof.wav"));

        assert!(mgr.update(cfg.clone()).is_none());
        mgr.save_atomic().expect("save_atomic");

        let (reloaded, warn) = ConfigManager::load_or_default(&path);
        assert!(warn.is_none(), "unexpected warning: {warn:?}");
        assert_eq!(reloaded.config(), &cfg);

        // No leftover temp files in directory.
        let entries: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["dock.toml".to_string()]);
    }

    #[test]
    fn matugen_json_parsing_and_invalid_handling() {
        let sample = r##"{
  "background": "#5E3300",
  "primary": "#FFBCB3",
  "surface": "#121212",
  "nested": {"ignored": [1, 2, true, null, false]},
  "bad_color": "#ZZZZZZ",
  "on_surface": "#FFFFFF"
}"##;
        let colors = MatugenColors::parse_json(sample).expect("parse valid matugen JSON");
        let accent = colors.accent_rgb().expect("accent RGB");
        assert!((accent[0] - 1.0).abs() < 1e-4);
        assert!((accent[1] - 0xBC as f32 / 255.0).abs() < 1e-4);
        assert!((accent[2] - 0xB3 as f32 / 255.0).abs() < 1e-4);
        assert_eq!(colors.on_surface, Some([1.0, 1.0, 1.0]));

        assert_eq!(parse_hex_rgb("#fff"), Some([1.0, 1.0, 1.0]));
        assert_eq!(parse_hex_rgb("#12345"), None);
        assert!(MatugenColors::parse_json("not json").is_none());
        assert!(MatugenColors::parse_json("{}").is_none());
        assert!(MatugenColors::parse_json(r##"{"primary":"#FFBCB3",}"##).is_none());
        assert!(MatugenColors::load(Path::new("/does/not/exist/colors.json")).is_none());
    }

    #[test]
    fn wav_header_synthesis_and_custom_override_resolution() {
        for event in SoundEvent::ALL {
            let wav = synthesize_wav(event);
            assert!(wav.len() > 44, "WAV too short for {event:?}");
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[12..16], b"fmt ");
            assert_eq!(u32::from_le_bytes(wav[16..20].try_into().unwrap()), 16);
            assert_eq!(u16::from_le_bytes(wav[20..22].try_into().unwrap()), 1);
            assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
            assert_eq!(
                u32::from_le_bytes(wav[24..28].try_into().unwrap()),
                WAV_SAMPLE_RATE
            );
            assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
            assert_eq!(&wav[36..40], b"data");
            let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
            assert_eq!(data_len, wav.len() - 44);
            let riff_size = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
            assert_eq!(riff_size, wav.len() - 8);
            assert!(
                wav[44..].iter().any(|&b| b != 0),
                "synthesized audio for {event:?} should be non-silent"
            );
        }

        let dir = TempDir::new("sounds");
        let cache = dir.path().join("cache");
        let engine = SoundEngine::new(&cache);
        // Construction must be lazy (no directory created yet).
        assert!(!cache.exists());

        let custom_file = dir.path().join("custom_poof.wav");
        fs::write(&custom_file, b"RIFFcustom").unwrap();

        let mut cfg = SoundsConfig::default();
        cfg.poof = Some(custom_file.clone());
        cfg.bounce = Some(dir.path().join("missing_bounce.wav"));

        // Existing custom override wins and does NOT materialize default cache.
        let resolved_poof = engine.resolve_path(SoundEvent::Poof, &cfg).unwrap();
        assert_eq!(resolved_poof, custom_file);
        assert!(!cache.exists());

        // Missing custom override falls back to lazily generated default WAV.
        let resolved_bounce = engine.resolve_path(SoundEvent::Bounce, &cfg).unwrap();
        assert_eq!(resolved_bounce, cache.join("bounce.wav"));
        assert!(resolved_bounce.is_file());
    }

    #[test]
    fn watcher_detects_atomic_config_and_matugen_updates() {
        let dir = TempDir::new("watch");
        let cfg_path = dir.path().join("dock.toml");
        let mat_path = dir.path().join("colors.json");
        let (tx, rx) = mpsc::channel();
        let watcher = DockConfigWatcher::start(Some(cfg_path.clone()), Some(mat_path.clone()), tx)
            .expect("start watcher");

        // Atomic write for config.
        let tmp = dir.path().join(".dock.tmp");
        fs::write(&tmp, "[glass]\nmaterial = \"clear\"\n").unwrap();
        fs::rename(&tmp, &cfg_path).unwrap();

        let ev = rx.recv_timeout(Duration::from_secs(2)).expect("config event");
        assert_eq!(ev, ConfigEvent::ConfigChanged);

        fs::write(&mat_path, r##"{"primary":"#FFBCB3"}"##).unwrap();
        let ev = rx.recv_timeout(Duration::from_secs(2)).expect("matugen event");
        assert_eq!(ev, ConfigEvent::MatugenChanged);

        drop(watcher);
    }

    #[test]
    fn watcher_detects_dir_created_after_start() {
        let dir = TempDir::new("watch_late_dir");
        let nested = dir.path().join("hyprlithic");
        let cfg_path = nested.join("dock.toml");
        let (tx, rx) = mpsc::channel();
        let watcher = DockConfigWatcher::start(Some(cfg_path.clone()), None, tx)
            .expect("start watcher on missing parent");

        fs::create_dir_all(&nested).unwrap();
        // Give the watcher a brief moment to upgrade onto the new directory.
        std::thread::sleep(Duration::from_millis(25));
        let tmp = nested.join(".dock.tmp");
        fs::write(&tmp, "[glass]\nmaterial = \"solid\"\n").unwrap();
        fs::rename(&tmp, &cfg_path).unwrap();

        let ev = rx.recv_timeout(Duration::from_secs(2)).expect("late config event");
        assert_eq!(ev, ConfigEvent::ConfigChanged);

        drop(watcher);
    }

    #[test]
    fn watcher_recovers_after_parent_dir_moved_and_recreated() {
        let dir = TempDir::new("watch_move_parent");
        let parent = dir.path().join("hyprlithic");
        let backup = dir.path().join("hyprlithic.bak");
        let cfg_path = parent.join("dock.toml");
        fs::create_dir_all(&parent).unwrap();
        fs::write(&cfg_path, "[glass]\nmaterial = \"clear\"\n").unwrap();

        let (tx, rx) = mpsc::channel();
        let watcher = DockConfigWatcher::start(Some(cfg_path.clone()), None, tx)
            .expect("start watcher");

        fs::rename(&parent, &backup).unwrap();
        fs::create_dir_all(&parent).unwrap();
        std::thread::sleep(Duration::from_millis(25));
        let tmp = parent.join(".dock.tmp");
        fs::write(&tmp, "[glass]\nmaterial = \"regular\"\n").unwrap();
        fs::rename(&tmp, &cfg_path).unwrap();

        let ev = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("config event after parent move+recreate");
        assert_eq!(ev, ConfigEvent::ConfigChanged);

        drop(watcher);
    }

    #[test]
    fn phase4_mutations_and_atomic_persistence() {
        let dir = TempDir::new("phase4_mutations");
        let path = dir.path().join("dock.toml");
        let mut mgr = ConfigManager::new(&path);

        // pin / is_pinned / unpin / whitespace & idempotency
        assert!(!mgr.pin_app("   "));
        assert!(!mgr.is_pinned(""));
        assert!(mgr.pin_app("firefox_firefox"));
        assert!(!mgr.pin_app(" firefox_firefox "));
        assert!(mgr.is_pinned("firefox_firefox"));
        assert!(mgr.pin_app("kitty"));
        assert!(mgr.pin_app("thunderbird_thunderbird"));

        // reorder_pinned
        assert!(!mgr.reorder_pinned(1, 1));
        assert!(!mgr.reorder_pinned(0, 99));
        assert!(mgr.reorder_pinned(0, 2));
        assert_eq!(
            mgr.config()
                .pinned_apps
                .iter()
                .filter_map(|p| p.desktop_id.as_deref())
                .collect::<Vec<_>>(),
            vec!["kitty", "thunderbird_thunderbird", "firefox_firefox"]
        );
        assert!(mgr.reorder_pinned(2, 0));
        assert_eq!(
            mgr.config()
                .pinned_apps
                .iter()
                .filter_map(|p| p.desktop_id.as_deref())
                .collect::<Vec<_>>(),
            vec!["firefox_firefox", "kitty", "thunderbird_thunderbird"]
        );
        assert!(mgr.unpin_app("kitty"));
        assert!(!mgr.unpin_app("kitty"));
        assert!(!mgr.is_pinned("kitty"));

        // set_tile_size clamping & large_size floor
        assert!(mgr.set_tile_size(8));
        assert_eq!(mgr.config().layout.tile_size, 16);
        assert!(!mgr.set_tile_size(16));
        assert_eq!(mgr.config().physics.large_size, 78);
        assert!(mgr.set_tile_size(96));
        assert_eq!(mgr.config().layout.tile_size, 96);
        assert_eq!(mgr.config().physics.large_size, 96);
        assert!(mgr.set_tile_size(500));
        assert_eq!(mgr.config().layout.tile_size, 128);
        assert_eq!(mgr.config().physics.large_size, 128);

        // stacks: add (with dedup), update, remove, default_downloads_stack
        assert!(mgr.config().stacks.is_empty());
        let dl = default_downloads_stack();
        assert_eq!(dl.path, "~/Downloads");
        assert_eq!(dl.sort_by, StackSortBy::DateAdded);

        assert!(!mgr.add_stack("   "));
        assert!(mgr.add_stack("~/Downloads/"));
        assert!(!mgr.add_stack("~/Downloads"));
        assert!(!mgr.add_stack(expand_tilde("~/Downloads/")));
        let docs = dir.path().join("docs");
        assert!(mgr.add_stack(docs.join("sub/..")));
        assert!(!mgr.add_stack(&docs));

        assert!(!mgr.update_stack(
            Path::new("/nonexistent/stack"),
            Some(StackDisplayAs::Folder),
            None,
            None,
        ));
        assert!(mgr.update_stack(
            &expand_tilde("~/Downloads"),
            Some(StackDisplayAs::Folder),
            Some(StackViewAs::Grid),
            Some(StackSortBy::DateModified),
        ));
        assert!(!mgr.update_stack(
            Path::new("~/Downloads/"),
            Some(StackDisplayAs::Folder),
            None,
            None,
        ));
        assert_eq!(mgr.config().stacks[0].display_as, StackDisplayAs::Folder);
        assert_eq!(mgr.config().stacks[0].view_as, StackViewAs::Grid);
        assert_eq!(mgr.config().stacks[0].sort_by, StackSortBy::DateModified);
        assert!(mgr.remove_stack(&docs));
        assert!(!mgr.remove_stack(&docs));
        assert_eq!(mgr.config().stacks.len(), 1);

        // glass material & icon style
        mgr.set_glass_material(GlassMaterial::Tinted);
        mgr.set_icon_style(IconStyle::Clear);

        mgr.save_atomic().expect("save mutated config");
        let (reloaded, warn) = ConfigManager::load_or_default(&path);
        assert!(warn.is_none(), "unexpected warning: {warn:?}");
        assert_eq!(reloaded.config(), mgr.config());
    }

    #[test]
    fn all_six_sound_events_are_distinct_and_non_clipping() {
        let wavs: Vec<_> = SoundEvent::ALL
            .iter()
            .map(|&ev| (ev, synthesize_wav(ev)))
            .collect();
        for (i, (ev_a, wav_a)) in wavs.iter().enumerate() {
            assert_eq!(
                u32::from_le_bytes(wav_a[28..32].try_into().unwrap()),
                WAV_SAMPLE_RATE * 2
            );
            assert_eq!(u16::from_le_bytes(wav_a[32..34].try_into().unwrap()), 2);

            let mut peak = 0i32;
            for chunk in wav_a[44..].chunks_exact(2) {
                let s = i16::from_le_bytes([chunk[0], chunk[1]]) as i32;
                assert!(
                    s.abs() < i16::MAX as i32,
                    "sample clipped for {ev_a:?}: {s}"
                );
                peak = peak.max(s.abs());
            }
            assert!(peak > 500, "peak too quiet for {ev_a:?}: {peak}");

            for (ev_b, wav_b) in &wavs[i + 1..] {
                assert_ne!(
                    wav_a, wav_b,
                    "sound events {ev_a:?} and {ev_b:?} produced identical WAVs"
                );
            }
        }
    }
}
