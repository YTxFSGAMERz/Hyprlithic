use hyprlithic_ai::{build_openai_payload, list_ollama_models, list_vllm_models};
use hyprlithic_config::{
    default_config_path, default_snapshot_dir, render_foot_theme, render_fuzzel_theme,
    render_gtk_color_css, render_kitty_theme, snapshot_list, snapshot_prune, snapshot_restore,
    snapshot_save, validate_config_file,
};
use hyprlithic_hypr::{
    monitor_caps_json, parse_keybinds_file, query_ipc, run_floating_tracker,
};
use hyprlithic_ipc::send_command;
use hyprlithic_media::{dedupe_file, eq_presets, resolve_icon};
use hyprlithic_sys::SysMonitor;
use hyprlithic_sys::launch::exec_profile;
use hyprlithic_sys::reclaim::{ReclaimMode, run_reclaim};
use hyprlithic_theme::{
    classify_luminance, list_schemes, set_cursor_theme, set_gtk_theme, set_icon_theme,
};
use std::env;
use std::path::Path;

fn main() {
    let args: Vec<String> = env::args().collect();
    let invoked = args
        .first()
        .and_then(|s| Path::new(s).file_name())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    // Symlink multicall dispatch (replaces local/bin/* bash wrappers).
    match invoked.as_str() {
        "hyprlithic-mem-reclaim" => {
            cmd_mem_reclaim(&args[1..]);
            return;
        }
        "config-snapshot" => {
            cmd_snapshot(&args[1..]);
            return;
        }
        "floating-tracker" => {
            if let Err(e) = run_floating_tracker(8) {
                eprintln!("{e}");
                std::process::exit(1);
            }
            return;
        }
        "nvidia-offload" | "kitty" | "firefox" | "brave" | "google-chrome"
        | "google-chrome-stable" | "blender" | "antigravity" | "wine-launcher" => {
            if let Err(e) = exec_profile(&invoked, &args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
            return;
        }
        _ => {}
    }

    let sub = args.get(1).map(|s| s.as_str()).unwrap_or("help");
    let rest = if args.len() > 2 { &args[2..] } else { &[] };

    match sub {
        "ping" => match send_command("ping") {
            Ok(resp) => println!("{resp}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        "sys" => cmd_sys(rest),
        "mem-reclaim" => cmd_mem_reclaim(rest),
        "config" => cmd_config(rest),
        "snapshot" => cmd_snapshot(rest),
        "hypr" => cmd_hypr(rest),
        "theme" => cmd_theme(rest),
        "media" => cmd_media(rest),
        "ai" => cmd_ai(rest),
        "launch" => {
            let Some(profile) = rest.first() else {
                eprintln!("usage: hyprlithic-ctl launch <profile> [args...]");
                std::process::exit(2);
            };
            if let Err(e) = exec_profile(profile, &rest[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "shutdown" => match send_command("shutdown") {
            Ok(resp) => println!("{resp}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        _ => print_usage(),
    }
}

fn cmd_sys(args: &[String]) {
    let mode = args.first().map(|s| s.as_str()).unwrap_or("status");
    if mode == "json" {
        if let Ok(resp) = send_command("sys") {
            println!("{resp}");
            return;
        }
        let mut mon = SysMonitor::new();
        println!("{}", mon.sample().to_json());
        return;
    }

    // Human-readable live summary (direct sample if daemon isn't running).
    let mut mon = SysMonitor::new();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let s = mon.sample();
    println!(
        "CPU:     {:>3.0}%  ({:.1}°C, max {:.1} GHz)",
        s.cpu.usage_ratio * 100.0,
        s.cpu.temp_c,
        s.cpu.max_ghz
    );
    println!(
        "RAM:     {:>3.0}%  ({:.1} / {:.1} GB)",
        s.memory.used_ratio * 100.0,
        s.memory.used_kb as f64 / (1024.0 * 1024.0),
        s.memory.total_kb as f64 / (1024.0 * 1024.0),
    );
    println!(
        "Swap:    {:>3.0}%  ({:.1} / {:.1} GB)",
        s.memory.swap_used_ratio * 100.0,
        s.memory.swap_used_kb as f64 / (1024.0 * 1024.0),
        s.memory.swap_total_kb as f64 / (1024.0 * 1024.0),
    );
    println!(
        "Disk:    {:>3.0}%  ({:.1} / {:.1} GB)",
        s.disk.used_ratio * 100.0,
        s.disk.used_kb as f64 / (1024.0 * 1024.0),
        s.disk.total_kb as f64 / (1024.0 * 1024.0),
    );
    if s.igpu.available {
        println!(
            "iGPU:    {:>3.0}%  ({:.0}°C, {})",
            s.igpu.usage_ratio * 100.0,
            s.igpu.temp_c,
            s.igpu.label
        );
    }
    if s.dgpu.available {
        println!(
            "dGPU:    {}  ({})",
            if s.dgpu.suspended {
                "zzz ".to_string()
            } else {
                format!("{:>3.0}%", s.dgpu.usage_ratio * 100.0)
            },
            s.dgpu.sublabel
        );
    }
    if s.battery.available {
        println!(
            "Battery: {:>3.0}%  [{}] ({})",
            s.battery.percentage * 100.0,
            s.battery.severity.as_str(),
            s.battery.sublabel
        );
    }
    println!(
        "Network: {}  (↓ {} · ↑ {})",
        s.network.total_formatted, s.network.down_formatted, s.network.up_formatted
    );
}

fn cmd_mem_reclaim(args: &[String]) {
    let mut mode = ReclaimMode::Auto;
    let mut amount = "1536M".to_string();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--auto" | "auto" => mode = ReclaimMode::Auto,
            "--force" | "force" => {
                mode = ReclaimMode::Force;
                amount = "2G".to_string();
                if let Some(next) = args.get(i + 1)
                    && !next.starts_with('-')
                {
                    amount = next.clone();
                    i += 1;
                }
            }
            "-h" | "--help" => {
                println!("Usage: hyprlithic-mem-reclaim [--auto | --force [SIZE]]");
                return;
            }
            _ => {
                eprintln!("Usage: hyprlithic-mem-reclaim [--auto | --force [SIZE]]");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let out = run_reclaim(mode, &amount);
    if !out.message.is_empty() {
        println!("{}", out.message);
    }
}

fn cmd_config(args: &[String]) {
    let action = args.first().map(|s| s.as_str()).unwrap_or("validate");
    match action {
        "validate" => {
            let path = args
                .get(1)
                .map(|p| Path::new(p).to_path_buf())
                .unwrap_or_else(default_config_path);
            match validate_config_file(&path) {
                Ok(msg) => println!("{msg}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        "render" => {
            let target = args.get(1).map(|s| s.as_str()).unwrap_or("kitty");
            let bg = args.get(2).map(|s| s.as_str()).unwrap_or("#11111b");
            let fg = args.get(3).map(|s| s.as_str()).unwrap_or("#cdd6f4");
            let accent = args.get(4).map(|s| s.as_str()).unwrap_or("#89b4fa");
            let rendered = match target {
                "kitty" => render_kitty_theme(bg, fg, accent),
                "foot" => render_foot_theme(bg, fg, accent),
                "fuzzel" => render_fuzzel_theme(bg, fg, accent),
                "gtk" => render_gtk_color_css(bg, fg, accent),
                _ => {
                    eprintln!("Usage: hyprlithic-ctl config render <kitty|foot|fuzzel|gtk> [bg fg accent]");
                    std::process::exit(2);
                }
            };
            print!("{rendered}");
        }
        _ => {
            eprintln!("Usage: hyprlithic-ctl config <validate [path]|render <kitty|foot|fuzzel|gtk>>");
            std::process::exit(2);
        }
    }
}

fn cmd_snapshot(args: &[String]) {
    let snap_dir = default_snapshot_dir();
    let action = args.first().map(|s| s.as_str()).unwrap_or("list");
    match action {
        "save" => {
            let label = args.get(1).map(|s| s.as_str());
            match snapshot_save(&snap_dir, label) {
                Ok(p) => println!("Saved snapshot: {}", p.display()),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "list" => match snapshot_list(&snap_dir) {
            Ok(items) if items.is_empty() => println!("No snapshots in {}", snap_dir.display()),
            Ok(items) => {
                for item in items {
                    println!("{item}");
                }
            }
            Err(e) => {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
        },
        "restore" => {
            let Some(target) = args.get(1) else {
                eprintln!("Error: specify snapshot filename or path");
                std::process::exit(1);
            };
            match snapshot_restore(&snap_dir, target) {
                Ok(msg) => println!("{msg}"),
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "prune" => {
            let keep = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10);
            match snapshot_prune(&snap_dir, keep) {
                Ok(removed) => {
                    for p in removed {
                        println!("removed '{p}'");
                    }
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("Usage: config-snapshot <save [label]|list|restore <file>|prune [keep=10]>");
            std::process::exit(2);
        }
    }
}

fn cmd_hypr(args: &[String]) {
    let action = args.first().map(|s| s.as_str()).unwrap_or("help");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    match action {
        "query" => {
            let cmd = rest.first().map(|s| s.as_str()).unwrap_or("j/activewindow");
            match query_ipc(cmd) {
                Ok(out) => println!("{out}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        "track-floating" => {
            let interval_ms = rest.first().and_then(|s| s.parse().ok()).unwrap_or(8);
            if let Err(e) = run_floating_tracker(interval_ms) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "monitor-caps" => {
            if rest.is_empty() {
                eprintln!("usage: hyprlithic-ctl hypr monitor-caps <output...>");
                std::process::exit(2);
            }
            println!("{}", monitor_caps_json(rest));
        }
        "keybinds" => {
            let path = rest
                .first()
                .map(|p| Path::new(p).to_path_buf())
                .unwrap_or_else(|| {
                    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
                    Path::new(&home).join(".config/hypr/hyprland/keybinds.lua")
                });
            match parse_keybinds_file(&path) {
                Ok(binds) => {
                    let json = binds.iter().map(|b| b.to_json()).collect::<Vec<_>>().join(",");
                    println!("[{json}]");
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("Usage: hyprlithic-ctl hypr <query|track-floating|monitor-caps|keybinds>");
            std::process::exit(2);
        }
    }
}

fn cmd_theme(args: &[String]) {
    let action = args.first().map(|s| s.as_str()).unwrap_or("help");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    match action {
        "list-schemes" => {
            for s in list_schemes() {
                println!("{s}");
            }
        }
        "luminance" => {
            let Some(img) = rest.first() else {
                eprintln!("usage: hyprlithic-ctl theme luminance <image>");
                std::process::exit(2);
            };
            println!("{}", classify_luminance(Path::new(img)));
        }
        "set-gtk" => {
            let Some(name) = rest.first() else {
                eprintln!("usage: hyprlithic-ctl theme set-gtk <theme>");
                std::process::exit(2);
            };
            if let Err(e) = set_gtk_theme(name) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "set-cursor" => {
            let Some(name) = rest.first() else {
                eprintln!("usage: hyprlithic-ctl theme set-cursor <theme> [size]");
                std::process::exit(2);
            };
            let size = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(24);
            if let Err(e) = set_cursor_theme(name, size) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "set-icon" => {
            let Some(name) = rest.first() else {
                eprintln!("usage: hyprlithic-ctl theme set-icon <theme>");
                std::process::exit(2);
            };
            if let Err(e) = set_icon_theme(name) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("Usage: hyprlithic-ctl theme <list-schemes|luminance|set-gtk|set-cursor|set-icon>");
            std::process::exit(2);
        }
    }
}

fn cmd_media(args: &[String]) {
    let action = args.first().map(|s| s.as_str()).unwrap_or("help");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    match action {
        "icon" => {
            let Some(name) = rest.first() else {
                eprintln!("usage: hyprlithic-ctl media icon <name>");
                std::process::exit(2);
            };
            if let Some(p) = resolve_icon(name) {
                println!("{}", p.display());
            } else {
                std::process::exit(1);
            }
        }
        "dedupe" => {
            let Some(path) = rest.first() else {
                eprintln!("usage: hyprlithic-ctl media dedupe <file>");
                std::process::exit(2);
            };
            match dedupe_file(Path::new(path)) {
                Ok(lines) => {
                    for l in lines {
                        println!("{l}");
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        "eq-presets" => {
            for p in eq_presets() {
                println!("{p}");
            }
        }
        _ => {
            eprintln!("Usage: hyprlithic-ctl media <icon|dedupe|eq-presets>");
            std::process::exit(2);
        }
    }
}

fn cmd_ai(args: &[String]) {
    let action = args.first().map(|s| s.as_str()).unwrap_or("help");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    match action {
        "ollama-models" => match list_ollama_models() {
            Ok(body) => println!("{body}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        "vllm-models" => match list_vllm_models() {
            Ok(body) => println!("{body}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        "openai-payload" => {
            let model = rest.first().map(|s| s.as_str()).unwrap_or("gpt-5");
            let sys = rest.get(1).map(|s| s.as_str()).unwrap_or("You are helpful.");
            let user = rest.get(2).map(|s| s.as_str()).unwrap_or("");
            let tokens = rest.get(3).and_then(|s| s.parse().ok()).unwrap_or(512);
            println!("{}", build_openai_payload(model, sys, user, tokens));
        }
        _ => {
            eprintln!("Usage: hyprlithic-ctl ai <ollama-models|vllm-models|openai-payload>");
            std::process::exit(2);
        }
    }
}

fn print_usage() {
    println!(
        "hyprlithic-ctl — Native Rust CLI for Hyprlithic\n\n\
         Commands:\n  \
           ping                                   Check hyprlithic-daemon health\n  \
           sys [status|json]                      Show live CPU/RAM/Swap/Disk/GPU/Battery/Net telemetry\n  \
           mem-reclaim [--auto|--force]           Reclaim RAM into swap via cgroup v2\n  \
           config <validate|render>               Validate config or render kitty/foot/fuzzel/gtk theme\n  \
           snapshot <save|list|restore|prune>     Manage compressed config snapshots\n  \
           hypr <query|track-floating|monitor-caps|keybinds> Native Hyprland IPC & EDID helpers\n  \
           theme <list-schemes|luminance|set-gtk|set-cursor|set-icon> Native theming helpers\n  \
           media <icon|dedupe|eq-presets>         Icon lookup, clipboard dedupe, EQ presets\n  \
           ai <ollama-models|vllm-models|openai-payload> Local AI helpers\n  \
           launch <profile> [args...]             Exec app with iGPU/NVIDIA offload profile\n  \
           shutdown                               Stop hyprlithic-daemon cleanly"
    );
}
