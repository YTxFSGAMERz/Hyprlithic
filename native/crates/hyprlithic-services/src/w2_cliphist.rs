use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::util::{DEFAULT_MAX_OUTPUT_BYTES, run_cmd_timeout, run_cmd_timeout_capped};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliphistEntry {
    pub raw: String,
    pub id: String,
    pub text: String,
    pub is_image: bool,
}

impl CliphistEntry {
    pub fn parse(raw_line: &str) -> Self {
        let (id, text) = match raw_line.split_once('\t') {
            Some((i, rest)) => (i.trim().to_string(), rest.to_string()),
            None => (String::new(), raw_line.to_string()),
        };
        let is_image = is_binary_image_entry(raw_line);
        Self {
            raw: raw_line.to_string(),
            id,
            text,
            is_image,
        }
    }
}

/// Detects `cliphist` binary image preview lines matching `Cliphist.qml`.
pub fn is_binary_image_entry(entry: &str) -> bool {
    let Some((id, rest)) = entry.split_once('\t') else {
        return false;
    };
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    rest.starts_with("[[")
        && rest.ends_with("]]")
        && rest.contains("binary data")
        && rest.contains('x')
}

/// Lists clipboard entries using bounded `cliphist list`.
pub fn list_entries(binary: &str) -> Result<Vec<CliphistEntry>, String> {
    let out = run_cmd_timeout(binary, &["list"], None, Duration::from_secs(5))?;
    if !out.success {
        return Err(if out.timed_out {
            "cliphist list timed out".to_string()
        } else {
            out.stderr.trim().to_string()
        });
    }
    Ok(out
        .stdout
        .lines()
        .filter(|l| !l.is_empty())
        .map(CliphistEntry::parse)
        .collect())
}

/// Decodes a single cliphist entry (passing `raw` on stdin, matching classic `cliphist`).
pub fn decode_entry(binary: &str, raw_entry: &str, max_bytes: usize) -> Result<String, String> {
    let cap = max_bytes.clamp(1, DEFAULT_MAX_OUTPUT_BYTES);
    let out = run_cmd_timeout_capped(
        binary,
        &["decode"],
        Some(raw_entry.as_bytes()),
        Duration::from_secs(5),
        cap,
    )?;
    if !out.success {
        return Err(out.stderr.trim().to_string());
    }
    Ok(out.stdout)
}

/// Deletes a single cliphist entry via stdin.
pub fn delete_entry(binary: &str, raw_entry: &str) -> Result<(), String> {
    let out = run_cmd_timeout(
        binary,
        &["delete"],
        Some(raw_entry.as_bytes()),
        Duration::from_secs(5),
    )?;
    if !out.success {
        return Err(out.stderr.trim().to_string());
    }
    Ok(())
}

/// Wipes the cliphist database via `cliphist wipe`.
pub fn wipe(binary: &str) -> Result<(), String> {
    let out = run_cmd_timeout(binary, &["wipe"], None, Duration::from_secs(5))?;
    if !out.success {
        return Err(out.stderr.trim().to_string());
    }
    Ok(())
}

/// Copies a decoded cliphist entry to the Wayland clipboard via `wl-copy`.
pub fn copy_entry_to_wayland(binary: &str, raw_entry: &str) -> Result<(), String> {
    let decoded = decode_entry(binary, raw_entry, DEFAULT_MAX_OUTPUT_BYTES)?;
    let out = run_cmd_timeout(
        "wl-copy",
        &[],
        Some(decoded.as_bytes()),
        Duration::from_secs(3),
    )?;
    if !out.success {
        return Err(out.stderr.trim().to_string());
    }
    Ok(())
}

/// Case-insensitive substring/subsequence search across entries.
pub fn search_entries<'a>(entries: &'a [CliphistEntry], query: &str) -> Vec<&'a CliphistEntry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return entries.iter().collect();
    }
    let mut scored: Vec<(usize, &'a CliphistEntry)> = entries
        .iter()
        .filter_map(|e| {
            let hay = e.text.to_lowercase();
            if let Some(pos) = hay.find(&q) {
                Some((pos, e))
            } else {
                None
            }
        })
        .collect();
    scored.sort_by_key(|(pos, _)| *pos);
    scored.into_iter().map(|(_, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_text_and_image_entries() {
        let t = CliphistEntry::parse("42\thello world");
        assert_eq!(t.id, "42");
        assert_eq!(t.text, "hello world");
        assert!(!t.is_image);

        let img = CliphistEntry::parse("43\t[[ binary data 12 KiB png 1920x1080 ]]");
        assert_eq!(img.id, "43");
        assert!(img.is_image);
    }

    #[test]
    fn search_entries_ranks_earlier_matches() {
        let entries = vec![
            CliphistEntry::parse("1\tfoo bar rust"),
            CliphistEntry::parse("2\trustacean"),
            CliphistEntry::parse("3\tunrelated"),
        ];
        let hits = search_entries(&entries, "rust");
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].id, "2");
        assert_eq!(hits[1].id, "1");
    }
}
