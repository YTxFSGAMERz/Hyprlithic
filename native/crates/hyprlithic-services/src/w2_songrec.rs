use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::util::{command_exists, run_cmd_timeout};
use crate::weather::url_encode_component;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MonitorSource {
    #[default]
    Monitor,
    Input,
}

impl MonitorSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Monitor => "monitor",
            Self::Input => "input",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecognizedTrack {
    pub title: String,
    pub subtitle: String,
    pub url: String,
}

impl RecognizedTrack {
    pub fn youtube_search_url(&self) -> String {
        let q = format!("{} - {}", self.title, self.subtitle);
        format!(
            "https://www.youtube.com/results?search_query={}",
            url_encode_component(&q)
        )
    }
}

pub fn is_available() -> bool {
    command_exists("songrec")
}

/// Parses `songrec` JSON output matching `SongRec.qml::handleRecognition`.
pub fn parse_songrec_json(raw: &str) -> Result<RecognizedTrack, String> {
    let v: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("invalid songrec JSON: {e}"))?;
    let track = v
        .get("track")
        .ok_or_else(|| "missing 'track' object in songrec output".to_string())?;
    let title = track
        .get("title")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let subtitle = track
        .get("subtitle")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let url = track
        .get("url")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if title.is_empty() && subtitle.is_empty() {
        return Err("track title and subtitle empty".to_string());
    }
    Ok(RecognizedTrack {
        title,
        subtitle,
        url,
    })
}

/// Recognizes audio from an existing file using `songrec audio-file-to-recognized-song`.
pub fn recognize_audio_file(path: &str, timeout_secs: u64) -> Result<RecognizedTrack, String> {
    let out = run_cmd_timeout(
        "songrec",
        &["audio-file-to-recognized-song", path],
        None,
        Duration::from_secs(timeout_secs.clamp(5, 60)),
    )?;
    if !out.success {
        return Err(if out.timed_out {
            "songrec timed out".to_string()
        } else {
            out.stderr.trim().to_string()
        });
    }
    parse_songrec_json(&out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_songrec_payload() {
        let json = r#"{"track":{"title":"Midnight City","subtitle":"M83","url":"https://shazam.com/t/1"}}"#;
        let t = parse_songrec_json(json).unwrap();
        assert_eq!(t.title, "Midnight City");
        assert_eq!(t.subtitle, "M83");
        assert!(t.youtube_search_url().contains("Midnight%20City"));
    }
}
