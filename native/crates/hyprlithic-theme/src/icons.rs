//! XDG icon theme resolver honoring `dynamicColor`, `followScheme`, `preventBreezeOverride`,
//! `darkVariant`, and `lightVariant`.

use hyprlithic_config::{AppearanceIconsConfig, JsonValue};
use std::collections::{HashSet, VecDeque};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconStatus {
    pub state: String,
    pub active: String,
    pub base: String,
    pub mode: String,
    pub accent: String,
    pub capability: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveIconTheme {
    pub theme: String,
    pub base_theme: String,
    pub dynamic_applied: bool,
    pub prevented_breeze_override: bool,
}

pub fn default_icon_status_path() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_STATE_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("quickshell/user/generated/icons/status.json");
    }
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".local/state/quickshell/user/generated/icons/status.json")
}

pub fn load_icon_status(path: &Path) -> Option<IconStatus> {
    let text = fs::read_to_string(path).ok()?;
    let val = JsonValue::parse(&text).ok()?;
    Some(IconStatus {
        state: val.get_str("state").unwrap_or("").to_string(),
        active: val.get_str("active").unwrap_or("").to_string(),
        base: val.get_str("base").unwrap_or("").to_string(),
        mode: val.get_str("mode").unwrap_or("").to_string(),
        accent: val.get_str("accent").unwrap_or("").to_string(),
        capability: val.get_str("capability").unwrap_or("").to_string(),
    })
}

/// Computes the effective XDG icon theme name respecting Hyprlithic icon-theme policies.
pub fn select_effective_icon_theme(
    cfg: &AppearanceIconsConfig,
    darkmode: bool,
    status: Option<&IconStatus>,
) -> EffectiveIconTheme {
    let base = if darkmode && !cfg.dark_variant.trim().is_empty() {
        cfg.dark_variant.trim().to_string()
    } else if !darkmode && !cfg.light_variant.trim().is_empty() {
        cfg.light_variant.trim().to_string()
    } else if cfg.theme.trim().is_empty() {
        "Tela".to_string()
    } else {
        cfg.theme.trim().to_string()
    };

    let mut prevented_breeze_override = false;
    let is_breeze_family = base.to_ascii_lowercase().starts_with("breeze");
    if cfg.prevent_breeze_override && is_breeze_family {
        // Keep the user-selected base variant rather than letting KDE/kmyc swap it.
        prevented_breeze_override = true;
    }

    if cfg.dynamic_color
        && cfg.follow_scheme
        && let Some(st) = status
        && !st.active.trim().is_empty()
        && st.state != "unsupported"
        && st.state != "error"
    {
        if cfg.prevent_breeze_override
            && !is_breeze_family
            && st.active.to_ascii_lowercase().starts_with("breeze")
        {
            return EffectiveIconTheme {
                theme: base.clone(),
                base_theme: base,
                dynamic_applied: false,
                prevented_breeze_override: true,
            };
        }
        return EffectiveIconTheme {
            theme: st.active.clone(),
            base_theme: base,
            dynamic_applied: st.active != cfg.theme,
            prevented_breeze_override,
        };
    }

    EffectiveIconTheme {
        theme: base.clone(),
        base_theme: base,
        dynamic_applied: false,
        prevented_breeze_override,
    }
}

pub fn xdg_icon_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(xdg_data) = env::var("XDG_DATA_HOME")
        && !xdg_data.is_empty()
    {
        dirs.push(PathBuf::from(xdg_data).join("icons"));
    } else if let Ok(home) = env::var("HOME") {
        dirs.push(PathBuf::from(&home).join(".local/share/icons"));
    }
    if let Ok(home) = env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".icons"));
    }
    dirs.push(PathBuf::from("/usr/local/share/icons"));
    dirs.push(PathBuf::from("/usr/share/icons"));
    dirs
}

/// Resolves an icon name to an SVG or PNG path across `theme`, its `Inherits=` chain, `hicolor`,
/// and `/usr/share/pixmaps`.
pub fn resolve_icon_path(name: &str, theme: &str, target_px: u32) -> Option<PathBuf> {
    let search_dirs = xdg_icon_search_dirs();
    resolve_icon_path_in(name, theme, target_px, &search_dirs, Path::new("/usr/share/pixmaps"))
}

pub fn resolve_icon_path_in(
    name: &str,
    theme: &str,
    target_px: u32,
    icon_dirs: &[PathBuf],
    pixmaps_dir: &Path,
) -> Option<PathBuf> {
    if name.trim().is_empty() {
        return None;
    }
    let direct = Path::new(name);
    if direct.is_absolute() && direct.is_file() {
        return Some(direct.to_path_buf());
    }

    let mut queue = VecDeque::new();
    let mut visited = HashSet::new();
    queue.push_back(theme.to_string());
    if theme != "hicolor" {
        queue.push_back("hicolor".to_string());
    }

    let mut name_candidates = vec![name.to_string()];
    if !name.ends_with("-symbolic") {
        name_candidates.push(format!("{name}-symbolic"));
    }

    let mut best: Option<(i64, PathBuf)> = None;

    while let Some(cur_theme) = queue.pop_front() {
        if !visited.insert(cur_theme.clone()) {
            continue;
        }
        for base in icon_dirs {
            let theme_root = base.join(&cur_theme);
            if !theme_root.is_dir() {
                continue;
            }
            let index_path = theme_root.join("index.theme");
            if let Ok(index_text) = fs::read_to_string(&index_path) {
                let (inherits, subdirs) = parse_index_theme(&index_text);
                for parent in inherits {
                    if !visited.contains(&parent) {
                        queue.push_back(parent);
                    }
                }
                for (subdir, size, is_scalable) in subdirs {
                    let sub_path = theme_root.join(&subdir);
                    if !sub_path.is_dir() {
                        continue;
                    }
                    for cand in &name_candidates {
                        for (ext, ext_bonus) in [("svg", 100i64), ("png", 0i64)] {
                            let file = sub_path.join(format!("{cand}.{ext}"));
                            if file.is_file() {
                                let symbolic_penalty = if cand == name { 0 } else { -500 };
                                let size_score = if is_scalable {
                                    50
                                } else if size >= target_px {
                                    40 - (size - target_px).min(300) as i64 / 10
                                } else {
                                    -((target_px - size) as i64)
                                };
                                let score = ext_bonus + size_score + symbolic_penalty;
                                if best.as_ref().is_none_or(|(b, _)| score > *b) {
                                    best = Some((score, file));
                                }
                            }
                        }
                    }
                }
            }
        }
        if best.as_ref().is_some_and(|(s, _)| *s >= 100) {
            break;
        }
    }

    if let Some((_, p)) = best {
        return Some(p);
    }

    for ext in ["svg", "png", "xpm"] {
        let pix = pixmaps_dir.join(format!("{name}.{ext}"));
        if pix.is_file() {
            return Some(pix);
        }
    }
    None
}

fn parse_index_theme(text: &str) -> (Vec<String>, Vec<(String, u32, bool)>) {
    let mut inherits = Vec::new();
    let mut subdirs = Vec::new();
    let mut section = String::new();
    let mut cur_size = 0u32;
    let mut cur_scalable = false;

    let flush = |sec: &str, size: u32, scalable: bool, out: &mut Vec<(String, u32, bool)>| {
        if !sec.is_empty() && sec != "Icon Theme" && sec.contains('/') {
            out.push((sec.to_string(), size, scalable));
        }
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            flush(&section, cur_size, cur_scalable, &mut subdirs);
            section = line[1..line.len() - 1].to_string();
            cur_size = 0;
            cur_scalable = section.to_ascii_lowercase().contains("scalable");
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if section == "Icon Theme" && key == "Inherits" {
                for parent in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    inherits.push(parent.to_string());
                }
            } else if key == "Size" {
                if let Ok(sz) = val.parse::<u32>() {
                    cur_size = sz;
                }
            } else if key == "Type" && val.eq_ignore_ascii_case("Scalable") {
                cur_scalable = true;
            }
        }
    }
    flush(&section, cur_size, cur_scalable, &mut subdirs);
    (inherits, subdirs)
}
