use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::util::{run_cmd_timeout, xdg_config_home};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebappItem {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub icon: String,
}

/// Default `webapp.sh` helper path matching `Webapps.qml`.
pub fn default_webapp_script_path() -> PathBuf {
    xdg_config_home().join("quickshell/hyprlithic/scripts/webapp/webapp.sh")
}

/// Splits user input containing whitespace/commas/newlines into URLs (matching `Webapps.qml::parseUrls`).
pub fn parse_urls(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Parses a JSON array of webapp items.
pub fn parse_webapps_json(raw: &str) -> Result<Vec<WebappItem>, String> {
    serde_json::from_str(raw).map_err(|e| format!("invalid webapps JSON: {e}"))
}

/// Loads configured webapps from a JSON file on disk.
pub fn load_webapps_file(path: &Path) -> Result<Vec<WebappItem>, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("failed to read webapps file {}: {e}", path.display()))?;
    parse_webapps_json(&raw)
}

/// Lists configured webapps by invoking `webapp.sh list`.
pub fn list_webapps(script_path: &Path) -> Result<Vec<WebappItem>, String> {
    let s = script_path.to_str().ok_or("invalid script path")?;
    let out = run_cmd_timeout("bash", &[s, "list"], None, Duration::from_secs(5))?;
    if !out.success {
        return Err(out.stderr.trim().to_string());
    }
    parse_webapps_json(&out.stdout)
}

/// Creates one or more webapps via `webapp.sh create <urls...>`.
pub fn create_webapps(script_path: &Path, input: &str) -> Result<(), String> {
    let urls = parse_urls(input);
    if urls.is_empty() {
        return Err("no URLs provided".to_string());
    }
    let s = script_path.to_str().ok_or("invalid script path")?;
    let mut args = vec![s, "create"];
    for u in &urls {
        args.push(u.as_str());
    }
    let out = run_cmd_timeout("bash", &args, None, Duration::from_secs(15))?;
    let failures: Vec<&str> = out
        .stdout
        .lines()
        .filter(|l| l.starts_with("ERR"))
        .map(|l| l.trim_start_matches("ERR").trim())
        .collect();
    if !failures.is_empty() {
        return Err(failures.join(", "));
    }
    if !out.success {
        return Err(out.stderr.trim().to_string());
    }
    Ok(())
}

/// Removes a webapp by id via `webapp.sh remove <id>`.
pub fn remove_webapp(script_path: &Path, id: &str) -> Result<(), String> {
    let s = script_path.to_str().ok_or("invalid script path")?;
    let out = run_cmd_timeout("bash", &[s, "remove", id], None, Duration::from_secs(5))?;
    if !out.success {
        return Err(out.stderr.trim().to_string());
    }
    Ok(())
}

/// Opens a webapp by id via `webapp.sh open <id>`.
pub fn open_webapp(script_path: &Path, id: &str) -> Result<(), String> {
    let s = script_path.to_str().ok_or("invalid script path")?;
    let out = run_cmd_timeout("bash", &[s, "open", id], None, Duration::from_secs(5))?;
    if !out.success {
        return Err(out.stderr.trim().to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_urls_and_json() {
        assert_eq!(
            parse_urls("https://a.example, https://b.example\nhttps://c.example"),
            vec!["https://a.example", "https://b.example", "https://c.example"]
        );
        let json = r#"[{"id":"gh","name":"GitHub","url":"https://github.com","icon":"github"}]"#;
        let items = parse_webapps_json(json).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "GitHub");
    }
}
