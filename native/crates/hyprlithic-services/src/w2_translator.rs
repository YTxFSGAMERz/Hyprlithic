use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::util::{command_exists, run_cmd_timeout};
use crate::weather::url_encode_component;

pub const TRANSLATION_KEEP_SUFFIX: &str = "/*keep*/";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageOption {
    pub code: String,
    pub name: String,
}

/// Curated target language list for UI translation pickers.
pub fn supported_languages() -> &'static [(&'static str, &'static str)] {
    &[
        ("auto", "Auto-detect"),
        ("en", "English"),
        ("es", "Spanish"),
        ("fr", "French"),
        ("de", "German"),
        ("it", "Italian"),
        ("pt", "Portuguese"),
        ("ru", "Russian"),
        ("ja", "Japanese"),
        ("ko", "Korean"),
        ("zh-CN", "Chinese (Simplified)"),
        ("zh-TW", "Chinese (Traditional)"),
        ("ar", "Arabic"),
        ("hi", "Hindi"),
        ("nl", "Dutch"),
        ("pl", "Polish"),
        ("sv", "Swedish"),
        ("tr", "Turkish"),
        ("uk", "Ukrainian"),
        ("vi", "Vietnamese"),
    ]
}

/// Resolves a wanted locale code against available translation files (matching `Translation.qml`).
pub fn resolve_language<'a>(wanted: &'a str, available: &[String]) -> String {
    if available.iter().any(|l| l == wanted) {
        return wanted.to_string();
    }
    if wanted.is_empty() || wanted == "C" || wanted == "POSIX" {
        return "en_US".to_string();
    }
    let prefix = wanted.split(['_', '.', '@', '-']).next().unwrap_or(wanted);
    if let Some(found) = available
        .iter()
        .find(|l| l.split('_').next() == Some(prefix))
    {
        return found.clone();
    }
    wanted.to_string()
}

/// Scans a directory for `<lang>.json` translation packs.
pub fn scan_language_dir(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut langs: Vec<String> = entries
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
    langs.sort();
    langs
}

/// Loads a JSON translation dictionary (`{ "source": "translated" }`).
pub fn load_translation_file(path: &Path) -> HashMap<String, String> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Translates a UI string using loaded dicts (matching `Translation.qml::tr`).
pub fn tr<'a>(
    key: &'a str,
    primary: &'a HashMap<String, String>,
    generated: &'a HashMap<String, String>,
) -> String {
    if key.is_empty() {
        return String::new();
    }
    let val = primary
        .get(key)
        .filter(|s| !s.is_empty())
        .or_else(|| generated.get(key).filter(|s| !s.is_empty()))
        .map(String::as_str)
        .unwrap_or(key);
    val.strip_suffix(TRANSLATION_KEEP_SUFFIX)
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| val.to_string())
}

/// Parses a LibreTranslate / MyMemory / Google-GTX style JSON response.
pub fn parse_translate_response(raw: &str) -> Result<String, String> {
    let v: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("invalid translate JSON: {e}"))?;
    if let Some(s) = v.get("translatedText").and_then(|x| x.as_str()) {
        return Ok(s.to_string());
    }
    if let Some(s) = v
        .get("responseData")
        .and_then(|d| d.get("translatedText"))
        .and_then(|x| x.as_str())
    {
        return Ok(s.to_string());
    }
    if let Some(arr) = v.get(0).and_then(|x| x.as_array()) {
        let mut combined = String::new();
        for seg in arr {
            if let Some(piece) = seg.get(0).and_then(|x| x.as_str()) {
                combined.push_str(piece);
            }
        }
        if !combined.is_empty() {
            return Ok(combined);
        }
    }
    Err("unrecognized translation response format".to_string())
}

/// Translates text using `trans` (translate-shell CLI) if available, otherwise Google GTX HTTP via `curl`.
pub fn translate_text(text: &str, source: &str, target: &str) -> Result<String, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if command_exists("trans") {
        let pair = if source == "auto" || source.is_empty() {
            format!(":{target}")
        } else {
            format!("{source}:{target}")
        };
        let out = run_cmd_timeout(
            "trans",
            &["-b", &pair, trimmed],
            None,
            Duration::from_secs(10),
        )?;
        if out.success && !out.stdout.trim().is_empty() {
            return Ok(out.stdout.trim().to_string());
        }
    }
    let sl = if source.is_empty() { "auto" } else { source };
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl={}&tl={}&dt=t&q={}",
        url_encode_component(sl),
        url_encode_component(target),
        url_encode_component(trimmed),
    );
    let out = run_cmd_timeout(
        "curl",
        &["-fsSL", "--max-time", "8", &url],
        None,
        Duration::from_secs(10),
    )?;
    if !out.success {
        return Err(out.stderr.trim().to_string());
    }
    parse_translate_response(&out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_and_tr_match_qml() {
        let avail = vec!["en_US".to_string(), "fr_FR".to_string()];
        assert_eq!(resolve_language("fr_CA", &avail), "fr_FR");
        assert_eq!(resolve_language("C", &avail), "en_US");

        let mut primary = HashMap::new();
        primary.insert("Hello".to_string(), "Bonjour /*keep*/".to_string());
        let empty = HashMap::new();
        assert_eq!(tr("Hello", &primary, &empty), "Bonjour");
        assert_eq!(tr("Missing", &primary, &empty), "Missing");
    }

    #[test]
    fn parses_translation_json_variants() {
        assert_eq!(
            parse_translate_response(r#"{"translatedText":"Hola"}"#).unwrap(),
            "Hola"
        );
        assert_eq!(
            parse_translate_response(r#"{"responseData":{"translatedText":"Ciao"}}"#).unwrap(),
            "Ciao"
        );
        assert_eq!(
            parse_translate_response(r#"[[["Hello ","Hola"],["world","mundo"]]]"#).unwrap(),
            "Hello world"
        );
    }
}
