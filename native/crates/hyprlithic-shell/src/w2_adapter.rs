//! Coordinates all 8 Wave 2 shell modules (`sidebar_left`, `sidebar_right`, `overview`,
//! `wallpaper_selector`, `media_controls`, `equalizer`, `desktop_menu`, `dropover`) and bridges
//! them to `hyprlithic_services::w2_*`, `hyprlithic_ai::*`, and `hyprlithic_hypr::ShortcutAction`.

#![allow(dead_code)]

use crate::desktop_menu::DesktopMenuState;
use crate::dropover::DropShelfState;
use crate::equalizer::{EqualizerPreset, EqualizerState};
use crate::media_controls::{LoopStatus, LrcLyrics, MediaControlsState, MprisPlayerState};
use crate::overview::{OverviewState, OverviewWindow};
use crate::sidebar_left::ai_chat::ChatRole;
use crate::sidebar_left::{SidebarLeftConfig, SidebarLeftState, SidebarLeftTab, SidebarTheme};
use crate::sidebar_right::SidebarRightState;
use crate::wallpaper_selector::{WallpaperItem, WallpaperSelectorState};
use hyprlithic_hypr::ShortcutAction;
use hyprlithic_services::w2_wallpapers;
use std::env;
use std::path::Path;

/// Runtime container for all 8 Wave 2 shell surfaces.
pub struct Wave2Runtime {
    pub sidebar_left: SidebarLeftState,
    pub sidebar_right: SidebarRightState,
    pub overview: OverviewState,
    pub wallpaper_selector: WallpaperSelectorState,
    pub media_controls: MediaControlsState,
    pub equalizer: EqualizerState,
    pub desktop_menu: DesktopMenuState,
    pub dropover: DropShelfState,
}

impl Default for Wave2Runtime {
    fn default() -> Self {
        Self::new()
    }
}

impl Wave2Runtime {
    pub fn new() -> Self {
        let mut sl = SidebarLeftState::new(SidebarLeftConfig::default(), SidebarTheme::default());
        sl.open = false;
        let mut sr = SidebarRightState::new();
        sr.open = false;
        let mut eq = EqualizerState::default();
        eq.presets = EqualizerPreset::builtins();
        Self {
            sidebar_left: sl,
            sidebar_right: sr,
            overview: OverviewState::default(),
            wallpaper_selector: WallpaperSelectorState::default(),
            media_controls: MediaControlsState::default(),
            equalizer: eq,
            desktop_menu: DesktopMenuState::default(),
            dropover: DropShelfState::default(),
        }
    }

    /// Dispatches Wave 2/3 shortcut toggles onto the matching runtime state.
    pub fn dispatch_shortcut(&mut self, action: ShortcutAction, screen_w: f32, screen_h: f32) -> bool {
        match action {
            ShortcutAction::SidebarLeftToggle => {
                let _ = self.sidebar_left.sidebar_left_toggle();
                true
            }
            ShortcutAction::SidebarLeftOpen => {
                self.sidebar_left.open = true;
                true
            }
            ShortcutAction::SidebarLeftClose => {
                self.sidebar_left.open = false;
                true
            }
            ShortcutAction::SidebarLeftToggleDetach => {
                let _ = self.sidebar_left.sidebar_left_toggle_detach();
                true
            }
            ShortcutAction::SidebarRightToggle => {
                let _ = self.sidebar_right.sidebar_right_toggle();
                true
            }
            ShortcutAction::SidebarRightOpen => {
                self.sidebar_right.open_panel();
                true
            }
            ShortcutAction::SidebarRightClose => {
                self.sidebar_right.close();
                true
            }
            ShortcutAction::MediaControlsToggle => {
                self.media_controls.open = !self.media_controls.open;
                true
            }
            ShortcutAction::MediaControlsOpen => {
                self.media_controls.open = true;
                true
            }
            ShortcutAction::MediaControlsClose => {
                self.media_controls.open = false;
                true
            }
            ShortcutAction::WallpaperSelectorToggle => {
                self.wallpaper_selector.open = !self.wallpaper_selector.open;
                true
            }
            ShortcutAction::WallpaperSelectorRandom => {
                let _ = self.wallpaper_selector.select_random();
                true
            }
            ShortcutAction::OverviewWorkspacesToggle => {
                self.overview.toggle_workspaces();
                true
            }
            ShortcutAction::OverviewWorkspacesClose => {
                self.overview.close();
                true
            }
            ShortcutAction::OverviewClipboardToggle => {
                self.overview.toggle_clipboard();
                true
            }
            ShortcutAction::OverviewEmojiToggle => {
                self.overview.toggle_emojis();
                true
            }
            ShortcutAction::OverviewSymbolsToggle => {
                self.overview.toggle_symbols();
                true
            }
            ShortcutAction::ToggleLightDark => {
                self.wallpaper_selector.dark_mode = !self.wallpaper_selector.dark_mode;
                true
            }
            ShortcutAction::SettingsToggle => {
                self.desktop_menu.toggle_centered(screen_w, screen_h);
                true
            }
            _ => false,
        }
    }

    /// Populates realistic rich states across all 8 Wave 2 modules for `--render-preview`.
    pub fn populate_preview_states(&mut self) {
        // 1. Sidebar Left (AI Chat tab open with conversation + code block)
        self.sidebar_left.open = true;
        self.sidebar_left.active_tab = SidebarLeftTab::AiChat;
        self.sidebar_left.ai_chat.push_message(
            ChatRole::User,
            "How does Hyprlithic keep idle CPU at 0%?",
        );
        self.sidebar_left.ai_chat.push_message(
            ChatRole::Assistant,
            "It gates wl_surface.frame on animating and computes exact libc::poll() deadlines:\n```rust\nlet timeout = compute_poll_timeout_ms(now, animating, &deadlines);\n```\nAt rest, poll sleeps with -1 until an event arrives.",
        );
        self.sidebar_left.ai_chat.prompt_input = "Summarize Wave 2 modules".into();

        // 2. Sidebar Right (Quick header + toggles)
        self.sidebar_right.open_panel();
        self.sidebar_right.header.uptime_text = "41m".into();
        self.sidebar_right.header.battery_percent = Some(100);
        self.sidebar_right.header.battery_charging = true;
        self.sidebar_right.quick_toggles.wifi_enabled = true;
        self.sidebar_right.quick_toggles.bluetooth_enabled = true;
        self.sidebar_right.quick_toggles.night_light_enabled = true;
        self.sidebar_right.quick_toggles.easyeffects_enabled = true;
        self.sidebar_right.quick_toggles.dark_mode_enabled = true;

        // 3. Overview & Launcher (2x5 grid with sample windows)
        self.overview.open = true;
        self.overview.active_workspace_id = 4;
        self.overview.set_query("hypr");
        self.overview.windows = vec![
            OverviewWindow {
                address: "0x1".into(),
                workspace_id: 1,
                class: "kitty".into(),
                title: "cargo test --offline".into(),
                x: 0.0,
                y: 0.0,
                w: 1920.0,
                h: 1080.0,
                floating: false,
                fullscreen: false,
                monitor_id: 0,
            },
            OverviewWindow {
                address: "0x2".into(),
                workspace_id: 4,
                class: "antigravity-app".into(),
                title: "Hyprlithic Rewrite".into(),
                x: 0.0,
                y: 0.0,
                w: 1200.0,
                h: 1080.0,
                floating: false,
                fullscreen: false,
                monitor_id: 0,
            },
            OverviewWindow {
                address: "0x3".into(),
                workspace_id: 4,
                class: "firefox".into(),
                title: "Wayland Protocols".into(),
                x: 1200.0,
                y: 0.0,
                w: 720.0,
                h: 1080.0,
                floating: false,
                fullscreen: false,
                monitor_id: 0,
            },
            OverviewWindow {
                address: "0x4".into(),
                workspace_id: 2,
                class: "spotify".into(),
                title: "Midnight City".into(),
                x: 0.0,
                y: 0.0,
                w: 1920.0,
                h: 1080.0,
                floating: false,
                fullscreen: false,
                monitor_id: 0,
            },
        ];

        // 4. Wallpaper Selector (real local scan when present + curated fallback labels)
        self.wallpaper_selector.open = true;
        let home = env::var("HOME").unwrap_or_else(|_| "/home/user".into());
        let wp_dir = format!("{home}/Pictures/Wallpapers");
        if Path::new(&wp_dir).is_dir() {
            let found = w2_wallpapers::scan_local_wallpapers(Path::new(&wp_dir), None);
            if !found.is_empty() {
                self.wallpaper_selector.current_dir = wp_dir.clone();
                self.wallpaper_selector.local_items = found
                    .into_iter()
                    .take(16)
                    .enumerate()
                    .map(|(i, w)| WallpaperItem {
                        id: w.path.clone(),
                        name: w.file_name,
                        path: w.path,
                        thumbnail_path: w.thumbnail_path,
                        resolution: String::new(),
                        modified_epoch_secs: i as u64,
                        is_dir: false,
                    })
                    .collect();
            }
        }
        if self.wallpaper_selector.local_items.is_empty() {
            for (i, label) in [
                "Amber Peaks",
                "Neon Rain",
                "Nordic Dusk",
                "Solaris Grid",
                "Alpine Mist",
                "Emerald Forest",
                "Cosmic Drift",
                "Midnight Tokyo",
            ]
            .iter()
            .enumerate()
            {
                self.wallpaper_selector.local_items.push(WallpaperItem {
                    id: format!("wall-{i}"),
                    name: (*label).into(),
                    path: format!("{wp_dir}/{i}.png"),
                    thumbnail_path: None,
                    resolution: "1920x1080".into(),
                    modified_epoch_secs: i as u64,
                    is_dir: false,
                });
            }
        }

        // 5. Media Controls (synced LRC lyrics active!)
        self.media_controls.open = true;
        self.media_controls.show_lyrics = true;
        self.media_controls.players = vec![MprisPlayerState {
            id: "spotify".into(),
            identity: "Spotify".into(),
            desktop_entry: "spotify".into(),
            title: "Midnight City".into(),
            artist: "M83".into(),
            album: "Hurry Up, We're Dreaming".into(),
            art_url: String::new(),
            is_playing: true,
            position_secs: 64.0,
            length_secs: 243.0,
            volume: 0.78,
            shuffle: true,
            loop_status: LoopStatus::Playlist,
            can_seek: true,
        }];
        self.media_controls.active_player_id = Some("spotify".into());
        self.media_controls.lyrics = LrcLyrics::parse(
            "[00:52.00]Waiting in a car\n[01:02.00]Waiting for a ride in the dark\n[01:12.00]The night city grows\n[01:22.00]Look at the horizon glow\n",
        );

        // 6. Equalizer (Bass Boost preset curve)
        self.equalizer.open = true;
        let _ = self.equalizer.select_preset("Bass Boost");

        // 7. Desktop Menu (centered with Widgets submenu open)
        self.desktop_menu.open_centered(1280.0, 720.0);
        self.desktop_menu.toggle_submenu(310.0);

        // 8. Dropover Shelf (3 pinned/dropped files)
        self.dropover.open_at(880.0, 220.0);
        self.dropover.add_uri_list(
            "file:///home/fsociety/Pictures/amber-peaks.png\nfile:///home/fsociety/Documents/spec-bar.md\nfile:///home/fsociety/Downloads/hyprlithic-release.tar.zst\n",
        );
        self.dropover.toggle_pin("/home/fsociety/Documents/spec-bar.md");
    }
}
