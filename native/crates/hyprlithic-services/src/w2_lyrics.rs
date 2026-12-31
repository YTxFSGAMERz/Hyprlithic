use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::util::run_cmd_timeout;
use crate::weather::url_encode_component;

pub const DEFAULT_LEAD_SECONDS: f64 = 0.15;
pub const WINDOW_BEFORE: usize = 3;
pub const WINDOW_AFTER: usize = 3;
pub const WINDOW_TOTAL: usize = WINDOW_BEFORE + WINDOW_AFTER + 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    pub time_secs: f64,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LyricsStatus {
    Loading,
    Ok,
    NotFound,
    NoInfo,
}

/// Parses standard synced LRC text (`[mm:ss.xx] line`).
pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let mut rest = line.trim();
        let mut timestamps = Vec::new();
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some((tag, after_close)) = after_open.split_once(']') else {
                break;
            };
            if let Some(secs) = parse_lrc_timestamp(tag) {
                timestamps.push(secs);
                rest = after_close;
            } else {
                break;
            }
        }
        let text = rest.trim().to_string();
        for time_secs in timestamps {
            lines.push(LyricLine {
                time_secs,
                text: text.clone(),
            });
        }
    }
    lines.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<f64> {
    let (mins_s, secs_s) = tag.split_once(':')?;
    let mins: f64 = mins_s.trim().parse().ok()?;
    let secs: f64 = secs_s.trim().parse().ok()?;
    if mins.is_finite() && secs.is_finite() && mins >= 0.0 && secs >= 0.0 {
        Some(mins * 60.0 + secs)
    } else {
        None
    }
}

/// Parses `lyrics.py` `§`-delimited output matching `LyricsService.qml`.
pub fn parse_section_format(line: &str) -> Result<Vec<LyricLine>, LyricsStatus> {
    let trimmed = line.trim();
    if trimmed == "not_found" {
        return Err(LyricsStatus::NotFound);
    }
    if trimmed == "no_info" {
        return Err(LyricsStatus::NoInfo);
    }
    let parts: Vec<&str> = trimmed.split('§').collect();
    if parts.len() < 3 || parts.last().map(|s| s.trim()) != Some("ok") {
        return Err(LyricsStatus::NotFound);
    }
    let mut lines = Vec::new();
    let mut i = 0;
    while i + 1 < parts.len() - 1 {
        if let Ok(t) = parts[i].parse::<f64>() {
            lines.push(LyricLine {
                time_secs: t,
                text: parts[i + 1].to_string(),
            });
        }
        i += 2;
    }
    if lines.is_empty() {
        Err(LyricsStatus::NotFound)
    } else {
        Ok(lines)
    }
}

/// Parses LRCLIB JSON response (`syncedLyrics` or `plainLyrics`).
pub fn parse_lrclib_json(raw: &str) -> Result<Vec<LyricLine>, String> {
    let v: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("invalid LRCLIB JSON: {e}"))?;
    if let Some(synced) = v.get("syncedLyrics").and_then(|s| s.as_str())
        && !synced.trim().is_empty()
    {
        return Ok(parse_lrc(synced));
    }
    if let Some(plain) = v.get("plainLyrics").and_then(|s| s.as_str())
        && !plain.trim().is_empty()
    {
        return Ok(plain
            .lines()
            .enumerate()
            .map(|(i, l)| LyricLine {
                time_secs: i as f64 * 4.0,
                text: l.to_string(),
            })
            .collect());
    }
    Ok(Vec::new())
}

/// Fetches synced lyrics from `lrclib.net/api/get` via bounded `curl`.
pub fn fetch_lrclib(title: &str, artist: &str, duration_secs: u64) -> Result<Vec<LyricLine>, String> {
    let title = title.trim();
    let artist = artist.trim();
    if title.is_empty() || artist.is_empty() {
        return Err("title and artist required".to_string());
    }
    let url = format!(
        "https://lrclib.net/api/get?track_name={}&artist_name={}&duration={duration_secs}",
        url_encode_component(title),
        url_encode_component(artist),
    );
    let out = run_cmd_timeout(
        "curl",
        &["-fsSL", "--max-time", "8", "-A", "Hyprlithic/0.1", &url],
        None,
        Duration::from_secs(10),
    )?;
    if !out.success {
        return Err(out.stderr.trim().to_string());
    }
    parse_lrclib_json(&out.stdout)
}

/// Binary-search lookup matching `LyricsService.qml::indexAt`.
pub fn index_at(lines: &[LyricLine], position_secs: f64) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    let mut low: usize = 0;
    let mut high: isize = (lines.len() as isize) - 1;
    let mut result: Option<usize> = None;
    while (low as isize) <= high {
        let mid = ((low as isize + high) / 2) as usize;
        if lines[mid].time_secs <= position_secs {
            result = Some(mid);
            low = mid + 1;
        } else {
            high = mid as isize - 1;
        }
    }
    result
}

/// Builds the 7-slot rolling lyric window matching `LyricsService.qml::buildSlots`.
pub fn build_slots(lines: &[LyricLine], active_idx: Option<usize>) -> [String; WINDOW_TOTAL] {
    let mut slots: [String; WINDOW_TOTAL] = Default::default();
    let center = active_idx.map(|i| i as isize).unwrap_or(-1);
    for (i, slot) in slots.iter_mut().enumerate() {
        let line_idx = center - (WINDOW_BEFORE as isize) + (i as isize);
        if line_idx >= 0 && (line_idx as usize) < lines.len() {
            let txt = &lines[line_idx as usize].text;
            *slot = if txt.is_empty() {
                "♪".to_string()
            } else {
                txt.clone()
            };
        }
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc_and_builds_window() {
        let lrc = "[00:01.00]First\n[00:05.50]Second\n[00:10.00]Third\n[00:15.00]Fourth\n";
        let lines = parse_lrc(lrc);
        assert_eq!(lines.len(), 4);
        assert_eq!(index_at(&lines, 0.5), None);
        assert_eq!(index_at(&lines, 6.0), Some(1));
        let slots = build_slots(&lines, Some(1));
        assert_eq!(slots[WINDOW_BEFORE], "Second");
        assert_eq!(slots[WINDOW_BEFORE - 1], "First");
        assert_eq!(slots[WINDOW_BEFORE + 1], "Third");
    }

    #[test]
    fn parses_section_and_lrclib_json() {
        let sec = parse_section_format("0.5§Hello§3.2§World§ok").unwrap();
        assert_eq!(sec.len(), 2);
        assert_eq!(parse_section_format("not_found"), Err(LyricsStatus::NotFound));

        let json = r#"{"syncedLyrics":"[00:02.00]Alpha\n[00:04.00]Beta"}"#;
        let parsed = parse_lrclib_json(json).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[1].text, "Beta");
    }
}
