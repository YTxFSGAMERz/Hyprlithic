use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::util::{atomic_write_file, now_unix_ms, xdg_cache_home};

pub const STALE_AFTER_MS: i64 = 6 * 60 * 60 * 1000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootballTeam {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub score: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FootballProbs {
    #[serde(default)]
    pub home: f64,
    #[serde(default)]
    pub draw: f64,
    #[serde(default)]
    pub away: f64,
    #[serde(default)]
    pub o15: f64,
    #[serde(default)]
    pub o25: f64,
    #[serde(default)]
    pub c85: f64,
    #[serde(default)]
    pub c95: f64,
    #[serde(default)]
    pub c105: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FootballMatch {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub league: String,
    #[serde(default)]
    pub home: FootballTeam,
    #[serde(default)]
    pub away: FootballTeam,
    #[serde(default)]
    pub probs: Option<FootballProbs>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FootballCache {
    #[serde(default)]
    pub generated: String,
    #[serde(default)]
    pub generated_ms: i64,
    #[serde(default)]
    pub matches: Vec<FootballMatch>,
}

impl FootballCache {
    pub fn is_stale(&self) -> bool {
        now_unix_ms().saturating_sub(self.generated_ms) > STALE_AFTER_MS
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveCorners {
    #[serde(default)]
    pub home: Option<u32>,
    #[serde(default)]
    pub away: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootballLiveUpdate {
    pub id: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub home: FootballTeam,
    #[serde(default)]
    pub away: FootballTeam,
    #[serde(default)]
    pub corners: LiveCorners,
}

/// Default cache path matching `Football.qml`.
pub fn default_cache_path() -> PathBuf {
    xdg_cache_home().join("quickshell/football/matches.json")
}

/// Parses `matches.json` payload matching `Football.qml::apply`.
pub fn parse_matches_json(raw: &str) -> Result<FootballCache, String> {
    let mut cache: FootballCache =
        serde_json::from_str(raw).map_err(|e| format!("invalid football JSON: {e}"))?;
    if cache.generated_ms == 0 && !cache.generated.is_empty()
        && let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&cache.generated)
    {
        cache.generated_ms = dt.timestamp_millis();
    }
    Ok(cache)
}

pub fn load_cache(path: &Path) -> Result<FootballCache, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("failed to read football cache {}: {e}", path.display()))?;
    parse_matches_json(&raw)
}

pub fn save_cache(path: &Path, cache: &FootballCache) -> Result<(), String> {
    let bytes = serde_json::to_vec(cache).map_err(|e| e.to_string())?;
    atomic_write_file(path, &bytes, 0o644).map_err(|e| e.to_string())
}

/// Merges live updates into cached matches, returning the count of updated fixtures.
pub fn apply_live_updates(matches: &mut [FootballMatch], updates: &[FootballLiveUpdate]) -> usize {
    let mut count = 0;
    for upd in updates {
        if let Some(m) = matches.iter_mut().find(|m| m.id == upd.id) {
            m.state = upd.state.clone();
            m.detail = upd.detail.clone();
            m.home.score = upd.home.score.clone();
            m.away.score = upd.away.score.clone();
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestTempDir;

    #[test]
    fn parses_caches_and_applies_live_updates() {
        let dir = TestTempDir::new("hl-football");
        let path = dir.path.join("matches.json");
        let json = r#"{
            "generated": "2026-12-31T12:00:00Z",
            "matches": [
                {"id":"m1","date":"2026-12-31T15:00:00Z","state":"pre","detail":"","league":"eng.1","home":{"id":"1","name":"Arsenal","score":"0"},"away":{"id":"2","name":"Chelsea","score":"0"}}
            ]
        }"#;
        let mut cache = parse_matches_json(json).unwrap();
        assert_eq!(cache.matches.len(), 1);
        assert!(cache.generated_ms > 0);
        save_cache(&path, &cache).unwrap();

        let updates = vec![FootballLiveUpdate {
            id: "m1".into(),
            state: "in".into(),
            detail: "34'".into(),
            home: FootballTeam {
                id: "1".into(),
                name: "Arsenal".into(),
                score: "2".into(),
            },
            away: FootballTeam {
                id: "2".into(),
                name: "Chelsea".into(),
                score: "1".into(),
            },
            corners: LiveCorners {
                home: Some(3),
                away: Some(1),
            },
        }];
        let n = apply_live_updates(&mut cache.matches, &updates);
        assert_eq!(n, 1);
        assert_eq!(cache.matches[0].home.score, "2");
        assert_eq!(cache.matches[0].state, "in");
    }
}
