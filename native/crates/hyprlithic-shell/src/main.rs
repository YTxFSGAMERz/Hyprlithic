//! `hyprlithic-shell` — Native Wayland shell daemon unifying `wave1-bar`, all 8 `wave1-bg-sys`
//! surface modules, `hyprlithic-ui`, `hyprlithic-services`, `hyprlithic-config`, `hyprlithic-theme`,
//! `hyprlithic-hypr`, and `native/render` ABI v1.

#![allow(dead_code)]

mod app;
mod background;
mod bar;
mod bar_adapter;
mod bg_adapter;
mod desktop_menu;
mod dropover;
mod equalizer;
mod ffi;
mod frame;
mod lock;
mod media_controls;
mod notifications;
mod osd;
mod osk;
mod overlay;
mod overview;
mod polkit;
mod region_selector;
mod scene_bridge;
mod screen_corners;
mod screen_translator;
mod session;
mod settings;
mod sidebar_left;
mod sidebar_right;
mod vertical_bar;
mod w2_adapter;
mod w2_scene;
mod w3_scene;
mod wallpaper_selector;

use std::env;
use std::path::PathBuf;

const MODULES: &[(&str, u8, &str)] = &[
    ("bar", 1, "wave1-live"),
    ("screenCorners", 1, "wave1-live"),
    ("frame", 1, "wave1-live"),
    ("background", 1, "wave1-live"),
    ("notificationPopup", 1, "wave1-live"),
    ("onScreenDisplay", 1, "wave1-live"),
    ("sessionScreen", 1, "wave1-live"),
    ("lock", 1, "wave1-live"),
    ("polkit", 1, "wave1-live"),
    ("desktopMenu", 2, "wave2-live"),
    ("dock", 2, "planned-wave2"),
    ("mediaControls", 2, "wave2-live"),
    ("overview", 2, "wave2-live"),
    ("wallpaperSelector", 2, "wave2-live"),
    ("sidebarLeft", 2, "wave2-live"),
    ("sidebarRight", 2, "wave2-live"),
    ("dropover", 2, "wave2-live"),
    ("overlay", 3, "planned-wave3"),
    ("settings", 3, "planned-wave3"),
    ("regionSelector", 3, "planned-wave3"),
    ("screenTranslator", 3, "planned-wave3"),
    ("equalizer", 2, "wave2-live"),
    ("onScreenKeyboard", 3, "planned-wave3"),
];

fn print_usage() {
    println!(
        "Usage: hyprlithic-shell [--dry-run-smoke | --render-preview <dir> | --max-seconds <n> | --list-modules | --help]"
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--dry-run-smoke") => {
            if let Err(e) = app::run_dry_run_smoke() {
                eprintln!("dry-run-smoke FAILED: {e}");
                std::process::exit(1);
            }
        }
        Some("--render-preview") => {
            let dir = args
                .get(2)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("./preview"));
            if let Err(e) = app::run_render_preview(&dir) {
                eprintln!("render-preview FAILED: {e}");
                std::process::exit(1);
            }
        }
        Some("--list-modules") => {
            for (name, wave, status) in MODULES {
                println!("{name:<20} wave={wave}  status={status}");
            }
        }
        Some("--help") | Some("-h") => {
            print_usage();
        }
        Some("--max-seconds") => {
            let secs = args.get(2).and_then(|s| s.parse().ok());
            if let Err(e) = app::run_live_daemon(secs) {
                eprintln!("hyprlithic-shell failed: {e}");
                std::process::exit(1);
            }
        }
        None => {
            if let Err(e) = app::run_live_daemon(None) {
                eprintln!("hyprlithic-shell failed: {e}");
                std::process::exit(1);
            }
        }
        Some(other) => {
            eprintln!("unknown argument: {other}");
            print_usage();
            std::process::exit(2);
        }
    }
}
