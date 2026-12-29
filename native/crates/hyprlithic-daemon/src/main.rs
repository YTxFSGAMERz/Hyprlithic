mod fan;

use fan::FanController;
use hyprlithic_config::{
    default_config_path, default_snapshot_dir, snapshot_list, snapshot_prune, snapshot_save,
    validate_config_file,
};
use hyprlithic_hypr::monitor_caps_json;
use hyprlithic_ipc::{TelemetrySnapshot, json_escape, socket_path};
use hyprlithic_sys::SysMonitor;
use hyprlithic_sys::reclaim::{ReclaimMode, run_reclaim};
use hyprlithic_theme::list_schemes;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

static SHUTDOWN: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_signal(_sig: libc::c_int) {
    SHUTDOWN.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    unsafe {
        libc::signal(libc::SIGINT, handle_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handle_signal as *const () as libc::sighandler_t);
    }
}

fn main() {
    install_signal_handlers();

    let sock_path = socket_path();
    if let Some(parent) = sock_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::remove_file(&sock_path);

    let listener = match UnixListener::bind(&sock_path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("hyprlithic-daemon: failed to bind {}: {e}", sock_path.display());
            std::process::exit(1);
        }
    };
    let _ = listener.set_nonblocking(true);

    let poll_ms: u64 = env::var("HYPRLITHIC_POLL_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&ms| (250..=60_000).contains(&ms))
        .unwrap_or(1500);

    let mut monitor = SysMonitor::new();
    let initial = monitor.sample();
    let mut fan_ctl = FanController::new();
    fan_ctl.update(&initial);
    let shared_snap = Arc::new(Mutex::new(initial));

    // Dedicated telemetry thread: zero subprocess spawns while dGPU is suspended.
    let sampler_snap = Arc::clone(&shared_snap);
    let sampler_handle = thread::Builder::new()
        .name("sys-sampler".to_string())
        .spawn(move || {
            while !SHUTDOWN.load(Ordering::Relaxed) {
                let res = catch_unwind(AssertUnwindSafe(|| {
                    let snap = monitor.sample();
                    fan_ctl.update(&snap);
                    snap
                }));
                if let Ok(snap) = res
                    && let Ok(mut guard) = sampler_snap.lock()
                {
                    *guard = snap;
                }
                let mut waited = 0u64;
                while waited < poll_ms && !SHUTDOWN.load(Ordering::Relaxed) {
                    let step = (poll_ms - waited).min(100);
                    thread::sleep(Duration::from_millis(step));
                    waited += step;
                }
            }
        })
        .expect("failed to spawn sampler thread");

    eprintln!(
        "hyprlithic-daemon: listening on {} (poll {} ms)",
        sock_path.display(),
        poll_ms
    );

    while !SHUTDOWN.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let snap = Arc::clone(&shared_snap);
                let _ = catch_unwind(AssertUnwindSafe(|| handle_client(stream, &snap)));
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                eprintln!("hyprlithic-daemon: accept error: {e}");
                thread::sleep(Duration::from_millis(50));
            }
        }
    }

    let _ = sampler_handle.join();
    let _ = fs::remove_file(&sock_path);
}

fn handle_client(mut stream: UnixStream, shared: &Arc<Mutex<TelemetrySnapshot>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return;
    }

    let mut parts = trimmed.split_whitespace();
    let cmd = parts.next().unwrap_or("");
    let response = match cmd {
        "ping" => "{\"ok\":true,\"pong\":\"hyprlithic-daemon\"}".to_string(),
        "sys" | "sys-json" => match shared.lock() {
            Ok(guard) => guard.to_json(),
            Err(_) => "{\"ok\":false,\"error\":\"telemetry lock poisoned\"}".to_string(),
        },
        "mem-reclaim" => {
            let mode_str = parts.next().unwrap_or("auto");
            let (mode, amount) = if mode_str == "force" || mode_str == "--force" {
                (ReclaimMode::Force, parts.next().unwrap_or("2G"))
            } else {
                (ReclaimMode::Auto, "1536M")
            };
            let out = run_reclaim(mode, amount);
            format!(
                "{{\"ok\":true,\"triggered\":{},\"message\":\"{}\"}}",
                out.triggered,
                json_escape(&out.message)
            )
        }
        "config-validate" => {
            let path = parts
                .next()
                .map(Path::new)
                .map(|p| p.to_path_buf())
                .unwrap_or_else(default_config_path);
            match validate_config_file(&path) {
                Ok(msg) => format!("{{\"ok\":true,\"message\":\"{}\"}}", json_escape(&msg)),
                Err(err) => format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(&err)),
            }
        }
        "snapshot-list" => match snapshot_list(&default_snapshot_dir()) {
            Ok(items) => {
                let joined = items
                    .iter()
                    .map(|s| format!("\"{}\"", json_escape(s)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{{\"ok\":true,\"snapshots\":[{joined}]}}")
            }
            Err(err) => format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(&err)),
        },
        "snapshot-save" => {
            let label = parts.next();
            match snapshot_save(&default_snapshot_dir(), label) {
                Ok(path) => format!(
                    "{{\"ok\":true,\"path\":\"{}\"}}",
                    json_escape(&path.to_string_lossy())
                ),
                Err(err) => format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(&err)),
            }
        }
        "snapshot-prune" => {
            let keep = parts
                .next()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(10);
            match snapshot_prune(&default_snapshot_dir(), keep) {
                Ok(removed) => format!("{{\"ok\":true,\"removedCount\":{}}}", removed.len()),
                Err(err) => format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(&err)),
            }
        }
        "monitor-caps" => {
            let outputs: Vec<String> = parts.map(|s| s.to_string()).collect();
            if outputs.is_empty() {
                "{\"ok\":false,\"error\":\"missing output name\"}".to_string()
            } else {
                monitor_caps_json(&outputs)
            }
        }
        "list-schemes" => {
            let joined = list_schemes()
                .iter()
                .map(|s| format!("\"{}\"", json_escape(s)))
                .collect::<Vec<_>>()
                .join(",");
            format!("{{\"ok\":true,\"schemes\":[{joined}]}}")
        }
        "shutdown" => {
            SHUTDOWN.store(true, Ordering::SeqCst);
            "{\"ok\":true,\"message\":\"shutting down\"}".to_string()
        }
        other => format!(
            "{{\"ok\":false,\"error\":\"unknown command: {}\"}}",
            json_escape(other)
        ),
    };

    let _ = stream.write_all(format!("{response}\n").as_bytes());
    let _ = stream.flush();
}
