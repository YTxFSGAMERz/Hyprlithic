//! Adapter bridging `SessionAction` to `hyprlithic_hypr::HyprlandBackend` and `hyprlithic_ui::theme`.

use super::SessionAction;
use hyprlithic_hypr::WmBackend;
use std::process::{Command, Stdio};

/// Closes all open client windows gracefully via `WmBackend` before destructive power actions.
pub fn close_all_windows<B: WmBackend>(wm: &B) -> Result<usize, String> {
    let windows = wm.windows()?;
    let mut closed = 0usize;
    for win in windows {
        if wm.close_window(&win.address).is_ok() {
            closed += 1;
        }
    }
    Ok(closed)
}

/// Executes a `SessionAction` without invoking a shell (tries primary then fallback argv).
pub fn execute_session_action<B: WmBackend>(
    wm: &B,
    action: SessionAction,
    task_manager_argv: &[String],
) -> Result<(), String> {
    if action == SessionAction::Lock {
        return Ok(());
    }
    if action.kills_clients_first() {
        let _ = close_all_windows(wm);
    }
    let candidates = action.command_candidates(task_manager_argv);
    let mut last_err = String::from("no command candidate");
    for argv in candidates {
        let Some((prog, args)) = argv.split_first() else {
            continue;
        };
        match Command::new(prog)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => return Ok(()),
            Err(e) => last_err = format!("{prog}: {e}"),
        }
    }
    Err(last_err)
}
