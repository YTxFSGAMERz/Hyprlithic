use hyprlithic_config::atomic_write;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Deduplicates clipboard history entries while preserving order (replaces scripts/clipboard/dedupe.py).
pub fn dedupe_lines(lines: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Strip leading cliphist numeric ID if present ("1234\tcontent")
        let key = trimmed
            .split_once('\t')
            .map(|(_, body)| body)
            .unwrap_or(trimmed);
        if seen.insert(key.to_string()) {
            out.push(line.clone());
        }
    }
    out
}

/// Resolves an application icon name against XDG icon theme directories (replaces scripts/icon-resolve.py).
pub fn resolve_icon(name: &str) -> Option<PathBuf> {
    if name.trim().is_empty() {
        return None;
    }
    let as_path = Path::new(name);
    if as_path.is_absolute() && as_path.is_file() {
        return Some(as_path.to_path_buf());
    }

    let home = env::var("HOME").unwrap_or_default();
    let roots = [
        PathBuf::from(format!("{home}/.local/share/icons")),
        PathBuf::from("/usr/share/icons"),
        PathBuf::from("/usr/share/pixmaps"),
    ];
    let exts = ["svg", "png", "xpm"];

    // Fast path: direct file in pixmaps
    for ext in exts {
        let direct = PathBuf::from(format!("/usr/share/pixmaps/{name}.{ext}"));
        if direct.is_file() {
            return Some(direct);
        }
    }

    let preferred_subdirs = [
        "hicolor/scalable/apps",
        "hicolor/256x256/apps",
        "hicolor/128x128/apps",
        "hicolor/64x64/apps",
        "hicolor/48x48/apps",
        "Adwaita/scalable/apps",
        "Papirus/64x64/apps",
        "Papirus/48x48/apps",
    ];
    for root in &roots {
        for sub in preferred_subdirs {
            let dir = root.join(sub);
            for ext in exts {
                let candidate = dir.join(format!("{name}.{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// Writes a clean XDG `.desktop` webapp launcher atomically (replaces scripts/webapp/webapp.sh).
pub fn create_webapp_desktop(name: &str, url: &str, icon: &str, browser: &str) -> Result<PathBuf, String> {
    if name.trim().is_empty() || url.trim().is_empty() {
        return Err("webapp name and url are required".to_string());
    }
    let home = env::var("HOME").map_err(|_| "HOME not set".to_string())?;
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let path = PathBuf::from(home)
        .join(".local/share/applications")
        .join(format!("hyprlithic-webapp-{}.desktop", slug.trim_matches('-')));
    let content = format!(
        "[Desktop Entry]\nType=Application\nName={name}\nExec={browser} --app={url}\nIcon={icon}\nTerminal=false\nCategories=Network;WebBrowser;\n"
    );
    atomic_write(&path, content.as_bytes(), false)?;
    Ok(path)
}

/// Lists available equalizer presets (replaces scripts/eq/equalizer.sh list).
pub fn eq_presets() -> &'static [&'static str] {
    &[
        "Flat",
        "Bass Boost",
        "Vocal",
        "Treble Boost",
        "Night Mode",
        "Gaming",
        "Studio",
    ]
}

/// Validates and reads a text file line-by-line for clipboard deduplication.
pub fn dedupe_file(path: &Path) -> Result<Vec<String>, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let lines: Vec<String> = raw.lines().map(|s| s.to_string()).collect();
    Ok(dedupe_lines(&lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedupe_preserves_order_and_ignores_cliphist_ids() {
        let input = vec![
            "10\thello world".to_string(),
            "9\tfoo bar".to_string(),
            "8\thello world".to_string(),
            "".to_string(),
        ];
        assert_eq!(
            dedupe_lines(&input),
            vec!["10\thello world".to_string(), "9\tfoo bar".to_string()]
        );
    }

    #[test]
    fn eq_presets_non_empty() {
        assert!(eq_presets().contains(&"Flat"));
    }
}
