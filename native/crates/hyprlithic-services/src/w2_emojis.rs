use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::util::{atomic_write_file, xdg_cache_home, xdg_config_home};

pub const EMOJI_DATA_MARKER: &str = "### DATA ###";
pub const MAX_RECENT_EMOJIS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmojiEntry {
    pub raw: String,
    pub glyph: String,
    pub keywords: String,
}

impl EmojiEntry {
    pub fn parse_line(line: &str) -> Option<Self> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        let (glyph, keywords) = match trimmed.split_once(char::is_whitespace) {
            Some((g, rest)) => (g.trim().to_string(), rest.trim().to_string()),
            None => (trimmed.to_string(), String::new()),
        };
        Some(Self {
            raw: trimmed.to_string(),
            glyph,
            keywords,
        })
    }
}

/// Default path matching `Emojis.qml`.
pub fn default_emoji_script_path() -> PathBuf {
    xdg_config_home().join("hypr/hyprland/scripts/fuzzel-emoji.sh")
}

/// Default cache path for recently used emojis.
pub fn default_recent_path() -> PathBuf {
    xdg_cache_home().join("quickshell/emojis_recent.json")
}

/// Parses emoji entries after `### DATA ###` marker (matching `Emojis.qml`).
pub fn parse_emoji_dataset(content: &str) -> Vec<EmojiEntry> {
    let mut after_marker = false;
    let mut out = Vec::new();
    for line in content.lines() {
        if !after_marker {
            if line.trim() == EMOJI_DATA_MARKER {
                after_marker = true;
            }
            continue;
        }
        if let Some(entry) = EmojiEntry::parse_line(line) {
            out.push(entry);
        }
    }
    out
}

pub fn load_emoji_dataset(path: &Path) -> Result<Vec<EmojiEntry>, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("failed to read emoji dataset {}: {e}", path.display()))?;
    Ok(parse_emoji_dataset(&content))
}

/// Searches emoji entries by keyword/glyph (case-insensitive, prefix matches first).
pub fn search_emojis<'a>(entries: &'a [EmojiEntry], query: &str, limit: usize) -> Vec<&'a EmojiEntry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return entries.iter().take(limit).collect();
    }
    let mut scored: Vec<(u8, usize, &'a EmojiEntry)> = entries
        .iter()
        .enumerate()
        .filter_map(|(idx, e)| {
            if e.glyph == q {
                return Some((0, idx, e));
            }
            let kw = e.keywords.to_lowercase();
            if kw.starts_with(&q) {
                Some((1, idx, e))
            } else if kw.split_whitespace().any(|w| w.starts_with(&q)) {
                Some((2, idx, e))
            } else if kw.contains(&q) || e.raw.to_lowercase().contains(&q) {
                Some((3, idx, e))
            } else {
                None
            }
        })
        .collect();
    scored.sort_by_key(|(rank, idx, _)| (*rank, *idx));
    scored.into_iter().take(limit).map(|(_, _, e)| e).collect()
}

/// Persistent recent-emoji tracker.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RecentEmojis {
    pub items: Vec<String>,
}

impl RecentEmojis {
    pub fn load(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn record(&mut self, glyph: &str) {
        let g = glyph.trim();
        if g.is_empty() {
            return;
        }
        self.items.retain(|x| x != g);
        self.items.insert(0, g.to_string());
        self.items.truncate(MAX_RECENT_EMOJIS);
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        atomic_write_file(path, &bytes, 0o644).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestTempDir;

    #[test]
    fn parses_after_marker_and_searches() {
        let sample = "# header\nignored line\n### DATA ###\n😀 grinning face happy\n🚀 rocket launch\n";
        let entries = parse_emoji_dataset(sample);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].glyph, "😀");
        let hits = search_emojis(&entries, "rock", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].glyph, "🚀");
    }

    #[test]
    fn recent_emojis_dedupes_and_persists() {
        let dir = TestTempDir::new("hl-emojis");
        let path = dir.path.join("recent.json");
        let mut recent = RecentEmojis::default();
        recent.record("😀");
        recent.record("🚀");
        recent.record("😀");
        assert_eq!(recent.items, vec!["😀", "🚀"]);
        recent.save(&path).unwrap();
        let reloaded = RecentEmojis::load(&path);
        assert_eq!(reloaded.items, vec!["😀", "🚀"]);
    }
}
