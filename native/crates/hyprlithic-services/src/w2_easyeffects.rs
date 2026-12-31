use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use crate::util::{command_exists, run_cmd_timeout, xdg_config_home};

pub const EASYEFFECTS_FLATPAK_ID: &str = "com.github.wwmm.easyeffects";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresetKind {
    Output,
    Input,
}

impl PresetKind {
    pub fn dir_name(self) -> &'static str {
        match self {
            Self::Output => "output",
            Self::Input => "input",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EasyEffectsStatus {
    pub available: bool,
    pub active: bool,
    pub bypassed: bool,
    pub output_presets: Vec<String>,
    pub input_presets: Vec<String>,
}

pub fn is_available() -> bool {
    if command_exists("easyeffects") {
        return true;
    }
    command_exists("flatpak")
        && run_cmd_timeout(
            "flatpak",
            &["info", EASYEFFECTS_FLATPAK_ID],
            None,
            Duration::from_secs(3),
        )
        .map(|o| o.success)
        .unwrap_or(false)
}

pub fn is_active() -> bool {
    if run_cmd_timeout("pidof", &["easyeffects"], None, Duration::from_secs(2))
        .map(|o| o.success)
        .unwrap_or(false)
    {
        return true;
    }
    run_cmd_timeout("flatpak", &["ps"], None, Duration::from_secs(3))
        .map(|o| o.success && o.stdout.contains(EASYEFFECTS_FLATPAK_ID))
        .unwrap_or(false)
}

fn preset_dir(kind: PresetKind) -> PathBuf {
    xdg_config_home().join("easyeffects").join(kind.dir_name())
}

/// Lists saved EasyEffects JSON preset names (without `.json` extension).
pub fn list_presets(kind: PresetKind) -> Vec<String> {
    let dir = preset_dir(kind);
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("json") {
                p.file_stem().and_then(|s| s.to_str()).map(str::to_string)
            } else {
                None
            }
        })
        .collect();
    names.sort();
    names
}

pub fn load_preset(name: &str) -> Result<(), String> {
    let args = ["-l", name];
    if command_exists("easyeffects") {
        let out = run_cmd_timeout("easyeffects", &args, None, Duration::from_secs(5))?;
        return if out.success {
            Ok(())
        } else {
            Err(out.stderr.trim().to_string())
        };
    }
    let out = run_cmd_timeout(
        "flatpak",
        &["run", EASYEFFECTS_FLATPAK_ID, "-l", name],
        None,
        Duration::from_secs(5),
    )?;
    if out.success {
        Ok(())
    } else {
        Err(out.stderr.trim().to_string())
    }
}

/// Sets global bypass state (`1` = bypass on, `2` = bypass off).
pub fn set_bypass(bypass: bool) -> Result<(), String> {
    let flag = if bypass { "1" } else { "2" };
    if command_exists("easyeffects") {
        let out = run_cmd_timeout("easyeffects", &["-b", flag], None, Duration::from_secs(5))?;
        return if out.success {
            Ok(())
        } else {
            Err(out.stderr.trim().to_string())
        };
    }
    let out = run_cmd_timeout(
        "flatpak",
        &["run", EASYEFFECTS_FLATPAK_ID, "-b", flag],
        None,
        Duration::from_secs(5),
    )?;
    if out.success {
        Ok(())
    } else {
        Err(out.stderr.trim().to_string())
    }
}

pub fn disable() -> Result<(), String> {
    let _ = run_cmd_timeout("pkill", &["easyeffects"], None, Duration::from_secs(3));
    let _ = run_cmd_timeout(
        "flatpak",
        &["kill", EASYEFFECTS_FLATPAK_ID],
        None,
        Duration::from_secs(3),
    );
    Ok(())
}

pub fn query_status() -> EasyEffectsStatus {
    EasyEffectsStatus {
        available: is_available(),
        active: is_active(),
        bypassed: false,
        output_presets: list_presets(PresetKind::Output),
        input_presets: list_presets(PresetKind::Input),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_kind_dirs() {
        assert_eq!(PresetKind::Output.dir_name(), "output");
        assert_eq!(PresetKind::Input.dir_name(), "input");
    }
}
