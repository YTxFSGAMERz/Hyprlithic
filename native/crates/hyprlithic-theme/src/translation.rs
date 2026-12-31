//! Localization loader mirroring `services/Translation.qml`.

use hyprlithic_config::JsonValue;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Translation {
    language_code: String,
    entries: BTreeMap<String, String>,
    available: Vec<String>,
}

impl Translation {
    pub fn empty(language_code: &str) -> Self {
        Self {
            language_code: language_code.to_string(),
            entries: BTreeMap::new(),
            available: Vec::new(),
        }
    }

    /// Loads translations from bundled `translations/` and `$XDG_CONFIG_HOME/hyprlithic/translations/`.
    pub fn load(configured_lang: &str) -> Self {
        let mut dirs = Vec::new();
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        dirs.push(manifest.join("../../../config/quickshell/hyprlithic/translations"));
        if let Ok(home) = env::var("HOME") {
            dirs.push(PathBuf::from(&home).join(".config/quickshell/hyprlithic/translations"));
        }
        if let Ok(xdg) = env::var("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            dirs.push(PathBuf::from(xdg).join("hyprlithic/translations"));
        } else if let Ok(home) = env::var("HOME") {
            dirs.push(PathBuf::from(home).join(".config/hyprlithic/translations"));
        }
        Self::load_from_dirs(&dirs, configured_lang)
    }

    pub fn load_from_dirs(dirs: &[PathBuf], configured_lang: &str) -> Self {
        let mut lang_files: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        for dir in dirs {
            if let Ok(rd) = fs::read_dir(dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) == Some("json")
                        && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                    {
                        lang_files.entry(stem.to_string()).or_default().push(p);
                    }
                }
            }
        }
        let available: Vec<String> = lang_files.keys().cloned().collect();
        let requested = normalize_locale(configured_lang);
        let resolved = resolve_best_language(&requested, &available);

        let mut entries = BTreeMap::new();
        if let Some(files) = lang_files.get(&resolved) {
            for f in files {
                merge_translation_file(&mut entries, f);
            }
        }
        Self {
            language_code: resolved,
            entries,
            available,
        }
    }

    pub fn language_code(&self) -> &str {
        &self.language_code
    }

    pub fn available_languages(&self) -> &[String] {
        &self.available
    }

    /// Translates `text`, stripping trailing `"/*keep*/"` markers as in `Translation.qml`.
    pub fn tr(&self, text: &str) -> String {
        let cleaned = text.strip_suffix("/*keep*/").unwrap_or(text);
        if let Some(val) = self.entries.get(text).or_else(|| self.entries.get(cleaned)) {
            val.clone()
        } else {
            cleaned.to_string()
        }
    }
}

fn normalize_locale(configured: &str) -> String {
    let raw = if configured.trim().is_empty() || configured.eq_ignore_ascii_case("auto") {
        env::var("LC_ALL")
            .or_else(|_| env::var("LC_MESSAGES"))
            .or_else(|_| env::var("LANG"))
            .unwrap_or_else(|_| "en_US".to_string())
    } else {
        configured.trim().to_string()
    };
    let no_enc = raw.split('.').next().unwrap_or(&raw);
    let no_mod = no_enc.split('@').next().unwrap_or(no_enc).replace('-', "_");
    if no_mod.is_empty() || no_mod == "C" || no_mod == "POSIX" {
        "en_US".to_string()
    } else {
        no_mod
    }
}

fn resolve_best_language(requested: &str, available: &[String]) -> String {
    if available.iter().any(|l| l == requested) {
        return requested.to_string();
    }
    let prefix = requested.split('_').next().unwrap_or(requested);
    if let Some(found) = available
        .iter()
        .find(|l| l.starts_with(prefix) && (l.len() == prefix.len() || l.as_bytes().get(prefix.len()) == Some(&b'_')))
    {
        return found.clone();
    }
    if available.iter().any(|l| l == "en_US") {
        "en_US".to_string()
    } else {
        requested.to_string()
    }
}

fn merge_translation_file(out: &mut BTreeMap<String, String>, path: &Path) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let Ok(JsonValue::Object(entries)) = JsonValue::parse(&text) else {
        return;
    };
    for (k, v) in entries {
        if let Some(s) = v.as_str() {
            out.insert(k, s.to_string());
        }
    }
}
