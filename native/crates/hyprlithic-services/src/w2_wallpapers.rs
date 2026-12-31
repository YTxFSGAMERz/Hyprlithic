use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::util::{atomic_write_file, command_exists, run_cmd_timeout, xdg_cache_home, xdg_config_home};
use crate::weather::url_encode_component;

pub const WALLPAPER_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "avif", "bmp", "svg"];
pub const WALLHAVEN_API_BASE: &str = "https://wallhaven.cc/api/v1";
pub const PRESETS_ONLINE_INDEX_VERSION: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WallpaperEntry {
    pub path: String,
    pub file_name: String,
    pub thumbnail_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WallhavenQuery {
    pub query: String,
    pub categories: String,
    pub purity: String,
    pub sorting: String,
    pub order: String,
    pub top_range: String,
    pub ratios: String,
    pub colors: String,
    pub page: u32,
}

impl Default for WallhavenQuery {
    fn default() -> Self {
        Self {
            query: String::new(),
            categories: "111".to_string(),
            purity: "100".to_string(),
            sorting: "relevance".to_string(),
            order: "desc".to_string(),
            top_range: "1y".to_string(),
            ratios: String::new(),
            colors: String::new(),
            page: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WallhavenItem {
    pub id: String,
    pub path: String,
    pub resolution: String,
    pub thumb_small: String,
    pub thumb_large: String,
    pub category: String,
    pub purity: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WallhavenSearchResult {
    pub items: Vec<WallhavenItem>,
    pub current_page: u32,
    pub last_page: u32,
    pub seed: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorSchemeInfo {
    pub id: String,
    pub name: String,
    pub dark_accents: HashMap<String, String>,
    pub light_accents: HashMap<String, String>,
    pub default_primary: String,
    pub default_secondary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetOnlineEntry {
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub screenshot: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetsOnlineIndex {
    pub version: u32,
    pub time: i64,
    pub entries: Vec<PresetOnlineEntry>,
}

/// Default local wallpaper directory (`~/Pictures/Wallpapers`).
pub fn default_wallpapers_dir() -> PathBuf {
    std::env::var_os("XDG_PICTURES_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Pictures")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("Wallpapers")
}

/// Scans a directory for local wallpaper images matching `Wallpapers.qml::extensions`.
pub fn scan_local_wallpapers(dir: &Path, thumb_dir: Option<&Path>) -> Vec<WallpaperEntry> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !WALLPAPER_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let thumbnail_path = thumb_dir.and_then(|td| {
            let stem = path.file_stem()?.to_str()?;
            let candidate = td.join(format!("{stem}.jpg"));
            if candidate.exists() {
                Some(candidate.to_string_lossy().into_owned())
            } else {
                None
            }
        });
        out.push(WallpaperEntry {
            path: path.to_string_lossy().into_owned(),
            file_name,
            thumbnail_path,
        });
    }
    out.sort_by(|a, b| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()));
    out
}

/// Generates a cached JPEG thumbnail using ImageMagick `magick` if available.
pub fn generate_thumbnail(src: &Path, out_jpg: &Path, max_width: u32) -> Result<(), String> {
    if !command_exists("magick") {
        return Err("imagemagick 'magick' not installed".to_string());
    }
    if let Some(parent) = out_jpg.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let src_s = src.to_str().ok_or("invalid source path")?;
    let out_s = out_jpg.to_str().ok_or("invalid output path")?;
    let size = format!("{max_width}x");
    let out = run_cmd_timeout(
        "magick",
        &[src_s, "-auto-orient", "-resize", &size, "-quality", "82", out_s],
        None,
        Duration::from_secs(20),
    )?;
    if out.success {
        Ok(())
    } else {
        Err(out.stderr.trim().to_string())
    }
}

/// Builds a Wallhaven v1 search URL matching `WallhavenSearch.qml`.
/// API key must be supplied from user config/keyring (never hardcoded).
pub fn build_wallhaven_url(q: &WallhavenQuery, api_key: Option<&str>) -> String {
    let mut params = Vec::new();
    if !q.query.trim().is_empty() {
        params.push(format!("q={}", url_encode_component(q.query.trim())));
    }
    params.push(format!("categories={}", q.categories));
    let safe_purity = if q.purity == "000" { "100" } else { &q.purity };
    params.push(format!("purity={safe_purity}"));
    params.push(format!("sorting={}", q.sorting));
    params.push(format!("order={}", q.order));
    if q.sorting == "toplist" && !q.top_range.is_empty() {
        params.push(format!("topRange={}", q.top_range));
    }
    if !q.ratios.is_empty() {
        params.push(format!("ratios={}", q.ratios));
    }
    if !q.colors.is_empty() {
        params.push(format!("colors={}", q.colors));
    }
    if let Some(k) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
        params.push(format!("apikey={}", url_encode_component(k)));
    }
    params.push(format!("page={}", q.page.max(1)));
    format!("{WALLHAVEN_API_BASE}/search?{}", params.join("&"))
}

/// Parses a Wallhaven API v1 JSON response.
pub fn parse_wallhaven_response(raw: &str) -> Result<WallhavenSearchResult, String> {
    let v: Value = serde_json::from_str(raw).map_err(|e| format!("invalid wallhaven JSON: {e}"))?;
    let data = v
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing 'data' array in wallhaven response".to_string())?;
    let items = data
        .iter()
        .map(|it| {
            let thumbs = it.get("thumbs");
            WallhavenItem {
                id: it.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                path: it.get("path").and_then(Value::as_str).unwrap_or("").to_string(),
                resolution: it
                    .get("resolution")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                thumb_small: thumbs
                    .and_then(|t| t.get("small"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                thumb_large: thumbs
                    .and_then(|t| t.get("large"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                category: it
                    .get("category")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                purity: it
                    .get("purity")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            }
        })
        .collect();
    let meta = v.get("meta");
    Ok(WallhavenSearchResult {
        items,
        current_page: meta
            .and_then(|m| m.get("current_page"))
            .and_then(Value::as_u64)
            .unwrap_or(1) as u32,
        last_page: meta
            .and_then(|m| m.get("last_page"))
            .and_then(Value::as_u64)
            .unwrap_or(1) as u32,
        seed: meta
            .and_then(|m| m.get("seed"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    })
}

/// Parses `named_scheme.py --list` JSON output matching `ColorSchemes.qml`.
pub fn parse_color_schemes_json(raw: &str) -> Result<Vec<ColorSchemeInfo>, String> {
    let map: HashMap<String, Value> =
        serde_json::from_str(raw).map_err(|e| format!("invalid color schemes JSON: {e}"))?;
    let mut out = Vec::new();
    for (id, v) in map {
        let name = v
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&id)
            .to_string();
        let dark_accents = json_str_map(v.get("accents").and_then(|a| a.get("dark")));
        let light_accents = json_str_map(v.get("accents").and_then(|a| a.get("light")));
        let default_primary = v
            .get("defaults")
            .and_then(|d| d.get("primary"))
            .and_then(Value::as_str)
            .unwrap_or("primary")
            .to_string();
        let default_secondary = v
            .get("defaults")
            .and_then(|d| d.get("secondary"))
            .and_then(Value::as_str)
            .unwrap_or("secondary")
            .to_string();
        out.push(ColorSchemeInfo {
            id,
            name,
            dark_accents,
            light_accents,
            default_primary,
            default_secondary,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn json_str_map(val: Option<&Value>) -> HashMap<String, String> {
    val.and_then(Value::as_object)
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// Default local presets directory (`~/.config/quickshell/hyprlithic/presets`).
pub fn default_user_presets_dir() -> PathBuf {
    xdg_config_home().join("quickshell/hyprlithic/presets")
}

/// Default cached online presets index (`~/.cache/quickshell/presets_online_index.json`).
pub fn default_presets_online_index_path() -> PathBuf {
    xdg_cache_home().join("quickshell/presets_online_index.json")
}

/// Lists local JSON preset files in `dir`.
pub fn list_local_presets(dir: &Path) -> Vec<String> {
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

pub fn load_presets_online_index(path: &Path) -> Result<PresetsOnlineIndex, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let idx: PresetsOnlineIndex = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    if idx.version != PRESETS_ONLINE_INDEX_VERSION {
        return Err("stale preset index version".to_string());
    }
    Ok(idx)
}

pub fn save_presets_online_index(path: &Path, idx: &PresetsOnlineIndex) -> Result<(), String> {
    let bytes = serde_json::to_vec(idx).map_err(|e| e.to_string())?;
    atomic_write_file(path, &bytes, 0o644).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestTempDir;

    #[test]
    fn scans_local_wallpapers_and_thumbs() {
        let dir = TestTempDir::new("hl-walls");
        let thumbs = dir.path.join("thumbs");
        fs::create_dir_all(&thumbs).unwrap();
        fs::write(dir.path.join("alpha.png"), b"png").unwrap();
        fs::write(dir.path.join("notes.txt"), b"txt").unwrap();
        fs::write(thumbs.join("alpha.jpg"), b"jpg").unwrap();

        let found = scan_local_wallpapers(&dir.path, Some(&thumbs));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].file_name, "alpha.png");
        assert!(found[0].thumbnail_path.is_some());
    }

    #[test]
    fn wallhaven_url_and_response_parser() {
        let q = WallhavenQuery {
            query: "cyberpunk city".into(),
            purity: "000".into(), // coerced to 100 matching QML
            sorting: "toplist".into(),
            ..Default::default()
        };
        let url = build_wallhaven_url(&q, None);
        assert!(url.contains("purity=100"));
        assert!(url.contains("topRange=1y"));
        assert!(!url.contains("apikey="));

        let resp = r#"{"data":[{"id":"abc123","path":"https://w.wallhaven.cc/full/ab/wallhaven-abc123.jpg","resolution":"3840x2160","category":"general","purity":"sfw","thumbs":{"small":"s","large":"l"}}],"meta":{"current_page":1,"last_page":5,"seed":"xyz"}}"#;
        let parsed = parse_wallhaven_response(resp).unwrap();
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(parsed.last_page, 5);
        assert_eq!(parsed.seed, "xyz");
    }

    #[test]
    fn parses_color_schemes_and_online_presets() {
        let cs = r##"{"catppuccin":{"name":"Catppuccin","accents":{"dark":{"mauve":"#cba6f7"},"light":{"mauve":"#8839ef"}},"defaults":{"primary":"mauve","secondary":"mauve"}}}"##;
        let schemes = parse_color_schemes_json(cs).unwrap();
        assert_eq!(schemes.len(), 1);
        assert_eq!(schemes[0].dark_accents.get("mauve").map(String::as_str), Some("#cba6f7"));

        let dir = TestTempDir::new("hl-presets");
        let idx_path = dir.path.join("index.json");
        let idx = PresetsOnlineIndex {
            version: PRESETS_ONLINE_INDEX_VERSION,
            time: 123,
            entries: vec![PresetOnlineEntry {
                name: "mocha".into(),
                title: "Mocha".into(),
                author: "user".into(),
                repo: "repo".into(),
                screenshot: "https://example.com/s.png".into(),
            }],
        };
        save_presets_online_index(&idx_path, &idx).unwrap();
        let reloaded = load_presets_online_index(&idx_path).unwrap();
        assert_eq!(reloaded.entries.len(), 1);
    }
}
