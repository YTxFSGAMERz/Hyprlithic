//! Claude & Codex usage parsers matching `scripts/ai/claude-usage.py`,
//! `scripts/ai/codex-usage.py`, `services/ClaudeUsage.qml`, and `services/CodexUsage.qml`.

use crate::json::parse_json;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const CLAUDE_WINDOW_SECONDS: i64 = 5 * 3600;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClaudeSession {
    pub name: String,
    pub status: String,
    pub cwd: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClaudeUsageSnapshot {
    pub sessions: Vec<ClaudeSession>,
    pub tokens: u64,
    pub resets_at: i64,
    pub token_limit: u64,
}

impl ClaudeUsageSnapshot {
    pub fn percentage(&self) -> f64 {
        if self.token_limit == 0 {
            0.0
        } else {
            (self.tokens as f64 / self.token_limit as f64).min(1.0)
        }
    }

    pub fn active_sessions(&self) -> usize {
        self.sessions.len()
    }
}

pub fn parse_claude_usage_json(raw: &str, token_limit: u64) -> Result<ClaudeUsageSnapshot, String> {
    let val = parse_json(raw)?;
    let mut sessions = Vec::new();
    if let Some(arr) = val.get("sessions").and_then(|x| x.as_array()) {
        for s in arr {
            sessions.push(ClaudeSession {
                name: s.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                status: s
                    .get("status")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                cwd: s.get("cwd").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            });
        }
    }
    let tokens = val.get("tokens").and_then(|x| x.as_u64()).unwrap_or(0);
    let resets_at = val.get("resetsAt").and_then(|x| x.as_i64()).unwrap_or(0);
    Ok(ClaudeUsageSnapshot {
        sessions,
        tokens,
        resets_at,
        token_limit,
    })
}

pub fn read_claude_usage_from_dir(
    claude_home: &Path,
    now_epoch_s: i64,
    token_limit: u64,
) -> ClaudeUsageSnapshot {
    let mut sessions = Vec::new();
    if let Ok(entries) = fs::read_dir(claude_home.join("sessions")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(val) = parse_json(&text) else {
                continue;
            };
            let pid_alive = val
                .get("pid")
                .and_then(|x| x.as_i64())
                .map(|pid| Path::new(&format!("/proc/{pid}")).exists())
                .unwrap_or(false);
            if pid_alive {
                sessions.push(ClaudeSession {
                    name: val.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    status: val
                        .get("status")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    cwd: val.get("cwd").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                });
            }
        }
    }

    let mut dedup: BTreeMap<(String, String), (i64, u64)> = BTreeMap::new();
    if let Ok(projects) = fs::read_dir(claude_home.join("projects")) {
        for proj in projects.flatten() {
            let Ok(files) = fs::read_dir(proj.path()) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                    continue;
                }
                let Ok(content) = fs::read_to_string(&path) else {
                    continue;
                };
                for line in content.lines() {
                    if !line.contains("\"usage\"") {
                        continue;
                    }
                    let Ok(val) = parse_json(line) else {
                        continue;
                    };
                    let Some(ts_str) = val.get("timestamp").and_then(|x| x.as_str()) else {
                        continue;
                    };
                    let Some(ts) = parse_iso8601_utc_seconds(ts_str) else {
                        continue;
                    };
                    if now_epoch_s - ts > CLAUDE_WINDOW_SECONDS * 2 {
                        continue;
                    }
                    let Some(msg) = val.get("message") else {
                        continue;
                    };
                    let Some(usage) = msg.get("usage") else {
                        continue;
                    };
                    let count = usage.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0)
                        + usage.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0)
                        + usage
                            .get("cache_creation_input_tokens")
                            .and_then(|x| x.as_u64())
                            .unwrap_or(0);
                    let msg_id = msg.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let req_id = val
                        .get("requestId")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    dedup.insert((msg_id, req_id), (ts, count));
                }
            }
        }
    }

    let mut samples: Vec<(i64, u64)> = dedup.into_values().collect();
    samples.sort_by_key(|(ts, _)| *ts);

    let mut tokens: u64 = 0;
    let mut start: Option<i64> = None;
    for (ts, count) in samples {
        if start.is_none_or(|s| ts >= s + CLAUDE_WINDOW_SECONDS) {
            start = Some(ts - ts.rem_euclid(3600));
            tokens = 0;
        }
        tokens += count;
    }
    if start.is_none_or(|s| now_epoch_s >= s + CLAUDE_WINDOW_SECONDS) {
        tokens = 0;
        start = None;
    }

    ClaudeUsageSnapshot {
        sessions,
        tokens,
        resets_at: start.map(|s| s + CLAUDE_WINDOW_SECONDS).unwrap_or(0),
        token_limit,
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CodexUsageSnapshot {
    pub available: bool,
    pub percentage: f64,
    pub resets_at: i64,
    pub weekly_percentage: f64,
    pub weekly_resets_at: i64,
}

pub fn parse_codex_usage_json(raw: &str) -> Result<CodexUsageSnapshot, String> {
    let val = parse_json(raw)?;
    let available = val.get("available").and_then(|x| x.as_bool()).unwrap_or(false);
    if !available {
        return Ok(CodexUsageSnapshot::default());
    }
    Ok(CodexUsageSnapshot {
        available: true,
        percentage: val.get("percentage").and_then(|x| x.as_f64()).unwrap_or(0.0),
        resets_at: val.get("resetsAt").and_then(|x| x.as_i64()).unwrap_or(0),
        weekly_percentage: val
            .get("weeklyPercentage")
            .and_then(|x| x.as_f64())
            .unwrap_or(0.0),
        weekly_resets_at: val
            .get("weeklyResetsAt")
            .and_then(|x| x.as_i64())
            .unwrap_or(0),
    })
}

pub fn parse_codex_event_line(line: &str) -> Option<(String, CodexUsageSnapshot)> {
    let event = parse_json(line).ok()?;
    if event.get("type").and_then(|x| x.as_str()) != Some("event_msg") {
        return None;
    }
    let payload = event.get("payload")?;
    if payload.get("type").and_then(|x| x.as_str()) != Some("token_count") {
        return None;
    }
    let limits = payload.get("rate_limits")?;
    match limits.get("limit_id").and_then(|x| x.as_str()) {
        None | Some("codex") => {}
        _ => return None,
    }
    let primary = limits.get("primary")?;
    let secondary = limits.get("secondary");
    let ts = event
        .get("timestamp")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let snap = CodexUsageSnapshot {
        available: true,
        percentage: primary
            .get("used_percent")
            .and_then(|x| x.as_f64())
            .unwrap_or(0.0)
            / 100.0,
        resets_at: primary.get("resets_at").and_then(|x| x.as_i64()).unwrap_or(0),
        weekly_percentage: secondary
            .and_then(|s| s.get("used_percent"))
            .and_then(|x| x.as_f64())
            .unwrap_or(0.0)
            / 100.0,
        weekly_resets_at: secondary
            .and_then(|s| s.get("resets_at"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0),
    };
    Some((ts, snap))
}

pub fn parse_iso8601_utc_seconds(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.len() < 19 {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: i64 = s.get(5..7)?.parse().ok()?;
    let day: i64 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let min: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = s.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3_600 + min * 60 + sec)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
