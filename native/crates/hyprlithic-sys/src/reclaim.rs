use crate::read_memory_snapshot;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReclaimMode {
    Auto,
    Force,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReclaimOutcome {
    pub triggered: bool,
    pub message: String,
}

pub fn run_reclaim(mode: ReclaimMode, amount: &str) -> ReclaimOutcome {
    let uid = unsafe { libc::getuid() };
    let reclaim_path = PathBuf::from(format!(
        "/sys/fs/cgroup/user.slice/user-{uid}.slice/user@{uid}.service/app.slice/memory.reclaim"
    ));
    if !reclaim_path.exists() {
        return ReclaimOutcome {
            triggered: false,
            message: format!("memory.reclaim unavailable at {}", reclaim_path.display()),
        };
    }

    let runtime_dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    let lock_path = PathBuf::from(runtime_dir).join("hyprlithic-mem-reclaim.lock");
    let Ok(lock_file) = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
    else {
        return ReclaimOutcome {
            triggered: false,
            message: "failed to open reclaim lock file".to_string(),
        };
    };

    let rc = unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        return ReclaimOutcome {
            triggered: false,
            message: "reclaim already running".to_string(),
        };
    }

    let mem = read_memory_snapshot();
    if mem.total_kb == 0 || mem.swap_total_kb == 0 {
        return ReclaimOutcome {
            triggered: false,
            message: "memory or swap total is zero".to_string(),
        };
    }

    let ram_pct = (mem.used_ratio * 100.0).floor() as u64;
    let swap_pct = (mem.swap_used_ratio * 100.0).floor() as u64;

    match mode {
        ReclaimMode::Auto => {
            if ram_pct < 80 || swap_pct >= 80 {
                return ReclaimOutcome {
                    triggered: false,
                    message: format!("skipped auto reclaim (RAM {ram_pct}%, Swap {swap_pct}%)"),
                };
            }
        }
        ReclaimMode::Force => {
            if swap_pct >= 90 {
                return ReclaimOutcome {
                    triggered: false,
                    message: format!("Swap usage is already {swap_pct}%; skipping reclaim."),
                };
            }
        }
    }

    // Kernel may return EAGAIN if fewer bytes are reclaimable in one pass.
    let _ = OpenOptions::new()
        .write(true)
        .open(&reclaim_path)
        .and_then(|mut f| f.write_all(amount.as_bytes()));

    let _ = fs::read_to_string(&lock_path); // keeps lock_file alive until drop
    ReclaimOutcome {
        triggered: true,
        message: format!("requested reclaim of {amount} (RAM {ram_pct}%, Swap {swap_pct}%)"),
    }
}
