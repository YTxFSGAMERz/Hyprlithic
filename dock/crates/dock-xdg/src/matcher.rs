use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use crate::desktop::{DesktopEntry, DesktopIndex};

/// Resolution tier that matched an application window to a dock identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MatchTier {
    /// Tier 1: Explicit user `[app_overrides]` entry.
    Override,
    /// Tier 2: Direct normalized lowercase desktop ID stem match.
    DirectStem,
    /// Tier 3: Case-insensitive `StartupWMClass` exact match.
    StartupWmClass,
    /// Tier 4: Snap/Flatpak/channel namespace normalization.
    NormalizedNamespace,
    /// Tier 5: Process inspection via `/proc/<pid>/cgroup`, `.flatpak-info`, `/proc/<pid>/cmdline`.
    ProcessInspection,
    /// Tier 6: Deterministic monogram fallback descriptor.
    Monogram,
}

/// Deterministic fallback monogram descriptor when no `.desktop` entry matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monogram {
    pub initials: String,
    pub hue_deg: u16,
}

/// Output of `AppMatcher::resolve`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchResult {
    Matched {
        entry: DesktopEntry,
        tier: MatchTier,
    },
    Fallback(Monogram),
}

impl MatchResult {
    pub fn tier(&self) -> MatchTier {
        match self {
            Self::Matched { tier, .. } => *tier,
            Self::Fallback(_) => MatchTier::Monogram,
        }
    }

    pub fn desktop_id(&self) -> Option<&str> {
        match self {
            Self::Matched { entry, .. } => Some(&entry.desktop_id),
            Self::Fallback(_) => None,
        }
    }

    pub fn entry(&self) -> Option<&DesktopEntry> {
        match self {
            Self::Matched { entry, .. } => Some(entry),
            Self::Fallback(_) => None,
        }
    }

    pub fn monogram(&self) -> Option<&Monogram> {
        match self {
            Self::Matched { .. } => None,
            Self::Fallback(m) => Some(m),
        }
    }
}

/// Deterministic 6-tier Ubuntu Snap/Flatpak/PID App-ID resolver.
#[derive(Debug, Clone)]
pub struct AppMatcher {
    index: DesktopIndex,
    overrides_exact: BTreeMap<String, String>,
    overrides_lower: HashMap<String, String>,
}

impl AppMatcher {
    pub fn new(index: DesktopIndex, overrides: BTreeMap<String, String>) -> Self {
        let mut overrides_lower = HashMap::with_capacity(overrides.len());
        for (k, v) in &overrides {
            overrides_lower.insert(normalize_app_id(k), v.clone());
        }
        Self {
            index,
            overrides_exact: overrides,
            overrides_lower,
        }
    }

    pub fn index(&self) -> &DesktopIndex {
        &self.index
    }

    pub fn set_overrides(&mut self, overrides: BTreeMap<String, String>) {
        self.overrides_lower.clear();
        for (k, v) in &overrides {
            self.overrides_lower.insert(normalize_app_id(k), v.clone());
        }
        self.overrides_exact = overrides;
    }

    /// Resolves a Wayland/X11 `app_id` (and optional process ID) through all 6 tiers.
    pub fn resolve(&self, app_id: &str, pid: Option<u32>) -> MatchResult {
        let trimmed = app_id.trim();
        let norm = normalize_app_id(trimmed);

        // Tier 1: User [app_overrides] map.
        if let Some(target) = self
            .overrides_exact
            .get(trimmed)
            .or_else(|| self.overrides_lower.get(&norm))
        {
            let target_norm = normalize_app_id(target);
            if let Some(entry) = self
                .index
                .get(target.trim().strip_suffix(".desktop").unwrap_or(target.trim()))
                .or_else(|| self.index.get_lower(&target_norm))
            {
                return MatchResult::Matched {
                    entry: entry.clone(),
                    tier: MatchTier::Override,
                };
            }
        }

        // Tier 2: Direct normalized lowercase stem match.
        if !norm.is_empty()
            && let Some(entry) = self.index.get_lower(&norm)
        {
            return MatchResult::Matched {
                entry: entry.clone(),
                tier: MatchTier::DirectStem,
            };
        }

        // Tier 3: Case-insensitive StartupWMClass exact match.
        if !trimmed.is_empty()
            && let Some(entry) = self
                .index
                .find_by_wm_class(trimmed)
                .or_else(|| self.index.find_by_wm_class(&norm))
        {
            return MatchResult::Matched {
                entry: entry.clone(),
                tier: MatchTier::StartupWmClass,
            };
        }

        // Tier 4: Snap/Flatpak namespace normalization.
        if !norm.is_empty()
            && let Some(entry) = self.match_normalized_namespace(&norm)
        {
            return MatchResult::Matched {
                entry: entry.clone(),
                tier: MatchTier::NormalizedNamespace,
            };
        }

        // Tier 5: Process inspection via optional PID.
        if let Some(pid) = pid
            && let Some(entry) = self.inspect_pid(pid)
        {
            return MatchResult::Matched {
                entry: entry.clone(),
                tier: MatchTier::ProcessInspection,
            };
        }

        // Tier 6: Deterministic fallback monogram.
        MatchResult::Fallback(monogram_for_app_id(trimmed))
    }

    fn match_normalized_namespace(&self, norm: &str) -> Option<&DesktopEntry> {
        let candidates = namespace_candidates(norm);
        let mut hidden_fallback: Option<&DesktopEntry> = None;

        for cand in &candidates {
            if let Some(entry) = self.index.get_lower(cand) {
                if !entry.no_display {
                    return Some(entry);
                }
                hidden_fallback.get_or_insert(entry);
            }
            if let Some(entry) = self.index.find_by_wm_class(cand) {
                if !entry.no_display {
                    return Some(entry);
                }
                hidden_fallback.get_or_insert(entry);
            }
            if !cand.contains('_') {
                let snap_pair = format!("{cand}_{cand}");
                if let Some(entry) = self.index.get_lower(&snap_pair) {
                    if !entry.no_display {
                        return Some(entry);
                    }
                    hidden_fallback.get_or_insert(entry);
                }
            }
        }

        // Match Snap `<snap>_<app>.desktop` where `<app>` equals a specific candidate.
        for cand in &candidates {
            if cand.len() < 3 || is_generic_token(cand) {
                continue;
            }
            let suffix = format!("_{cand}");
            if let Some(entry) = self
                .index
                .entries()
                .iter()
                .find(|e| !e.no_display && e.desktop_id.to_ascii_lowercase().ends_with(&suffix))
            {
                return Some(entry);
            }
            if hidden_fallback.is_none()
                && let Some(entry) = self
                    .index
                    .entries()
                    .iter()
                    .find(|e| e.desktop_id.to_ascii_lowercase().ends_with(&suffix))
            {
                hidden_fallback = Some(entry);
            }
        }

        // Match normalized `.desktop` `Name=` (resolves Electron/title-case classes
        // such as Hyprland's "GitHub Desktop" -> github-desktop.desktop).
        for cand in &candidates {
            if cand.len() < 3 {
                continue;
            }
            let cand_flat: String = cand
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect();
            if let Some(entry) = self.index.entries().iter().find(|e| {
                !e.no_display && {
                    let name_norm = normalize_app_id(&e.name);
                    let name_flat: String = name_norm
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .collect();
                    name_norm == *cand || (!cand_flat.is_empty() && name_flat == cand_flat)
                }
            }) {
                return Some(entry);
            }
        }

        hidden_fallback
    }

    fn inspect_pid(&self, pid: u32) -> Option<&DesktopEntry> {
        let proc_dir = Path::new("/proc").join(pid.to_string());

        // 5a: /proc/<pid>/cgroup snap & flatpak & systemd scope unit names.
        if let Ok(cgroup) = fs::read_to_string(proc_dir.join("cgroup")) {
            for cand in parse_cgroup_candidates(&cgroup) {
                if let Some(entry) = self
                    .index
                    .get_lower(&cand)
                    .or_else(|| self.index.find_by_wm_class(&cand))
                    .or_else(|| self.match_normalized_namespace(&cand))
                {
                    return Some(entry);
                }
            }
        }

        // 5b: /proc/<pid>/root/.flatpak-info (and /.flatpak-info only for self if accessible).
        let flatpak_info = fs::read_to_string(proc_dir.join("root/.flatpak-info")).ok().or_else(
            || {
                if pid == std::process::id() {
                    fs::read_to_string("/.flatpak-info").ok()
                } else {
                    None
                }
            },
        );
        if let Some(info) = flatpak_info
            && let Some(app_id) = parse_flatpak_info_app_id(&info)
        {
            let norm = normalize_app_id(&app_id);
            if let Some(entry) = self
                .index
                .get_lower(&norm)
                .or_else(|| self.match_normalized_namespace(&norm))
            {
                return Some(entry);
            }
        }

        // 5c: /proc/<pid>/cmdline basename matching Exec= executable basename.
        if let Ok(cmdline) = fs::read(proc_dir.join("cmdline"))
            && let Some(target) = parse_cmdline_target(&cmdline)
            && let Some(entry) = match_exec_target(&self.index, &target)
        {
            return Some(entry);
        }

        None
    }
}

/// Normalizes an app ID by trimming, lowercasing, and stripping a trailing `.desktop`.
fn normalize_app_id(app_id: &str) -> String {
    let lower = app_id.trim().to_ascii_lowercase();
    lower
        .strip_suffix(".desktop")
        .unwrap_or(&lower)
        .trim()
        .to_string()
}

/// Generates ordered normalization candidates for Snap/Flatpak/channel App-IDs.
fn namespace_candidates(norm: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push_unique = |s: String| {
        if !s.is_empty() && s != norm && !out.contains(&s) {
            out.push(s);
        }
    };

    // Strip `snap.` prefix (e.g. `snap.firefox.firefox` -> `firefox_firefox`, `firefox`).
    if let Some(rest) = norm.strip_prefix("snap.") {
        let underscored = rest.replace('.', "_");
        push_unique(underscored);
        if let Some((snap, _)) = rest.split_once('.') {
            push_unique(snap.to_string());
        }
    }

    // Strip packaging/channel suffixes iteratively.
    let suffixes = [
        "-esr", "-bin", "-nightly", "-beta", "-canary", "-dev", "-git", "-app", "-gtk", "-qt",
        "-client",
    ];
    let mut seeds = vec![norm.to_string()];

    // Reverse-DNS stripping: `org.mozilla.thunderbird` -> `thunderbird` and `mozilla.thunderbird`.
    if norm.contains('.') {
        let parts: Vec<&str> = norm.split('.').filter(|p| !p.is_empty()).collect();
        if let Some(last) = parts.last()
            && !is_generic_token(last)
        {
            seeds.push((*last).to_string());
            push_unique((*last).to_string());
        }
        // Also consider stripping a reverse-DNS suffix like `.desktop` / `.app` / `.bin`.
        if parts.len() >= 2 {
            let first = parts[0];
            let last = parts[parts.len() - 1];
            if matches!(last, "app" | "bin" | "snap" | "flatpak") && !is_generic_token(first) {
                let without_last = parts[..parts.len() - 1].join(".");
                seeds.push(without_last.clone());
                push_unique(without_last);
            }
            // For `org.telegram.desktop`, combine penultimate if last is generic (`telegram-desktop`).
            if is_generic_token(last) && parts.len() >= 2 {
                let penult = parts[parts.len() - 2];
                if !is_generic_token(penult) {
                    let combined = format!("{penult}-{last}");
                    push_unique(combined.clone());
                    seeds.push(combined);
                    push_unique(penult.to_string());
                    seeds.push(penult.to_string());
                }
            }
        }
    }

    for seed in seeds {
        let mut cur = seed.as_str();
        let mut stripped_any = true;
        while stripped_any {
            stripped_any = false;
            for suf in suffixes {
                if let Some(next) = cur.strip_suffix(suf)
                    && !next.is_empty()
                {
                    cur = next;
                    push_unique(cur.to_string());
                    stripped_any = true;
                    break;
                }
            }
        }
    }

    // For spaced/hyphenated/dotted inputs (e.g. "github desktop", `a-b`, `a.b`),
    // emit hyphen, underscore, and collapsed variants.
    if norm.contains(' ') {
        push_unique(norm.replace(' ', "-"));
        push_unique(norm.replace(' ', "_"));
        push_unique(norm.replace(' ', ""));
    }
    if norm.contains('-') {
        push_unique(norm.replace('-', "_"));
    }
    if norm.contains('.') {
        push_unique(norm.replace('.', "_"));
    }
    // Also probe `<norm>_<norm>` as a direct candidate in case Tier 2 missed the bare stem.
    if !norm.contains('_') && !out.contains(&format!("{norm}_{norm}")) {
        out.push(format!("{norm}_{norm}"));
    }

    out
}

fn is_generic_token(token: &str) -> bool {
    matches!(
        token,
        "app" | "bin" | "client" | "desktop" | "gui" | "main" | "window" | "gtk" | "qt"
    )
}

/// Extracts normalized Snap/Flatpak/systemd app-ID candidates from `/proc/<pid>/cgroup`.
pub(crate) fn parse_cgroup_candidates(cgroup_text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push_unique = |s: String| {
        let norm = normalize_app_id(&s);
        if !norm.is_empty() && !out.contains(&norm) {
            out.push(norm);
        }
    };

    for line in cgroup_text.lines() {
        let path = line.rsplit(':').next().unwrap_or("");
        for segment in path.split('/').rev() {
            let unit = segment
                .trim()
                .strip_suffix(".scope")
                .or_else(|| segment.trim().strip_suffix(".service"));
            let Some(unit) = unit else {
                continue;
            };
            let unescaped = unit.replace("\\x2d", "-");

            // Ubuntu Snap unit: `snap.<snap>.<app>-<uuid>.scope` or `snap.<snap>.<app>.service`.
            if let Some(rest) = unescaped.strip_prefix("snap.")
                && let Some((snap, app_and_uuid)) = rest.split_once('.')
            {
                let app = strip_unit_instance_suffix(app_and_uuid);
                if !snap.is_empty() && !app.is_empty() {
                    push_unique(format!("{snap}_{app}"));
                }
                if !snap.is_empty() {
                    push_unique(snap.to_string());
                }
                if !app.is_empty() && !is_generic_token(app) {
                    push_unique(app.to_string());
                }
            }

            // Flatpak unit: `app-flatpak-<app.id>-<pid_or_uuid>.scope`.
            if let Some(rest) = unescaped.strip_prefix("app-flatpak-") {
                let app_id = strip_unit_instance_suffix(rest);
                if !app_id.is_empty() {
                    push_unique(app_id.to_string());
                }
            }

            // Generic desktop/systemd scope: `app-gnome-<id>-<pid>.scope` or `app-<id>-<pid>.scope`.
            if let Some(rest) = unescaped
                .strip_prefix("app-gnome-")
                .or_else(|| unescaped.strip_prefix("app-"))
                && !rest.starts_with("flatpak-")
            {
                let app_id = strip_unit_instance_suffix(rest);
                if !app_id.is_empty() {
                    push_unique(app_id.to_string());
                }
            }
        }
    }

    out
}

/// Strips trailing systemd random UUID (`-c092186c-7f41-43cc-a023-adf613060d64`) or numeric PID (`-12345`).
fn strip_unit_instance_suffix(s: &str) -> &str {
    // Match 8-4-4-4-12 UUID tail preceded by `-`.
    if s.len() > 37 {
        let split_at = s.len() - 37;
        let tail = &s[split_at..];
        if tail.starts_with('-') && is_uuid_like(&tail[1..]) {
            return &s[..split_at];
        }
    }
    // Match numeric PID or hex instance suffix after final `-`.
    if let Some((prefix, last)) = s.rsplit_once('-')
        && !prefix.is_empty()
        && !last.is_empty()
        && last.chars().all(|c| c.is_ascii_digit())
    {
        return prefix;
    }
    s
}

fn is_uuid_like(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts[0].len() == 8
        && parts[1].len() == 4
        && parts[2].len() == 4
        && parts[3].len() == 4
        && parts[4].len() == 12
        && parts
            .iter()
            .all(|p| p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Extracts `[Application] name=...` from `.flatpak-info`.
pub(crate) fn parse_flatpak_info_app_id(ini_text: &str) -> Option<String> {
    let mut in_application = false;
    for raw_line in ini_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_application = &line[1..line.len() - 1] == "Application";
            continue;
        }
        if in_application
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == "name"
        {
            let val = v.trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

/// Extracts the primary executable basename (lower-cased) from NUL-delimited `/proc/<pid>/cmdline`.
pub(crate) fn parse_cmdline_target(cmdline_bytes: &[u8]) -> Option<String> {
    let args: Vec<String> = cmdline_bytes
        .split(|&b| b == 0)
        .filter(|slice| !slice.is_empty())
        .map(|slice| String::from_utf8_lossy(slice).into_owned())
        .collect();
    let first = args.first()?;
    let base = Path::new(first)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(first)
        .to_ascii_lowercase();

    // If launched via a generic interpreter/wrapper, peek at the first non-flag script/binary arg.
    if matches!(
        base.as_str(),
        "env" | "sh" | "bash" | "dash" | "python" | "python3" | "node"
    ) {
        for arg in args.iter().skip(1) {
            if arg.starts_with('-') || arg.contains('=') {
                continue;
            }
            let arg_base = Path::new(arg)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(arg)
                .to_ascii_lowercase();
            if !arg_base.is_empty() {
                return Some(arg_base);
            }
        }
    }

    if base.is_empty() { None } else { Some(base) }
}

fn match_exec_target<'a>(index: &'a DesktopIndex, target_base: &str) -> Option<&'a DesktopEntry> {
    if matches!(target_base, "false" | "true" | "env" | "sh" | "bash") {
        return None;
    }

    index.entries().iter().find(|entry| {
        let argv = entry.exec_argv();
        let Some(first) = argv.first() else {
            return false;
        };
        let exec_base = Path::new(first)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(first)
            .to_ascii_lowercase();
        if exec_base == "false" || exec_base.is_empty() {
            return false;
        }
        if exec_base == target_base {
            return true;
        }
        // Handle wrapper invocations such as `nvidia-offload /usr/bin/google-chrome-stable %U`
        // or `flatpak run ... --command=missioncenter io.missioncenter.MissionCenter`.
        if exec_base == "flatpak" {
            return argv.iter().skip(1).any(|arg| {
                if let Some(cmd) = arg.strip_prefix("--command=") {
                    cmd.to_ascii_lowercase() == target_base
                } else {
                    !arg.starts_with('-') && arg.to_ascii_lowercase() == target_base
                }
            });
        }
        if matches!(
            exec_base.as_str(),
            "env" | "nvidia-offload" | "prime-run" | "gamemoderun"
        ) {
            return argv.iter().skip(1).any(|arg| {
                if arg.starts_with('-') || arg.contains('=') {
                    return false;
                }
                let b = Path::new(arg)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(arg)
                    .to_ascii_lowercase();
                b == target_base
            });
        }
        false
    })
}

/// Computes a deterministic monogram (1-2 uppercase initials + FNV-1a hue in `[0, 360)`).
pub fn monogram_for_app_id(app_id: &str) -> Monogram {
    let trimmed = app_id.trim();
    let stripped = trimmed
        .strip_suffix(".desktop")
        .or_else(|| trimmed.strip_suffix(".DESKTOP"))
        .unwrap_or(trimmed);

    // Use FNV-1a 64-bit so hues are stable across runs, Rust versions, and platforms.
    let hash = fnv1a_64(stripped.to_ascii_lowercase().as_bytes());
    let hue_deg = (hash % 360) as u16;

    // For reverse-DNS IDs with >= 2 dots (e.g. `org.example.MyApp`), favor the app segment.
    let display_part = if stripped.matches('.').count() >= 2 {
        stripped
            .rsplit('.')
            .find(|seg| !seg.is_empty() && !is_generic_token(&seg.to_ascii_lowercase()))
            .unwrap_or(stripped)
    } else {
        stripped
    };

    let words: Vec<&str> = display_part
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();

    let initials = match words.as_slice() {
        [] => "?".to_string(),
        [single] => initials_from_word(single),
        [first, second, ..] => {
            let mut s = String::with_capacity(2);
            if let Some(c) = first.chars().next() {
                s.extend(c.to_uppercase());
            }
            if let Some(c) = second.chars().next() {
                s.extend(c.to_uppercase());
            }
            s
        }
    };

    Monogram { initials, hue_deg }
}

fn initials_from_word(word: &str) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return "?".to_string();
    };
    let mut out = String::with_capacity(2);
    out.extend(first.to_uppercase());

    let rest: Vec<char> = chars.collect();
    if let Some(&first_next) = rest.first() {
        let mut prev = first;
        for &c in &rest {
            if c.is_uppercase() && prev.is_lowercase() {
                out.push(c);
                return out;
            }
            prev = c;
        }
        out.extend(first_next.to_uppercase());
    }
    out
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::DesktopSource;
    use std::path::PathBuf;

    fn sample_entry(
        id: &str,
        wm_class: Option<&str>,
        exec: Option<&str>,
        source: DesktopSource,
    ) -> DesktopEntry {
        DesktopEntry {
            desktop_id: id.to_string(),
            path: PathBuf::from(format!("/apps/{id}.desktop")),
            name: id.to_string(),
            icon: Some(id.to_string()),
            exec: exec.map(str::to_string),
            startup_wm_class: wm_class.map(str::to_string),
            categories: Vec::new(),
            no_display: false,
            terminal: false,
            source,
        }
    }

    fn test_matcher() -> AppMatcher {
        let entries = vec![
            sample_entry(
                "thunderbird_thunderbird",
                None,
                Some("/snap/bin/thunderbird %u"),
                DesktopSource::Snap,
            ),
            DesktopEntry {
                no_display: true,
                ..sample_entry(
                    "thunderbird",
                    None,
                    Some("thunderbird %u"),
                    DesktopSource::System,
                )
            },
            sample_entry(
                "firefox_firefox",
                Some("firefox_firefox"),
                Some("/snap/bin/firefox %u"),
                DesktopSource::Snap,
            ),
            sample_entry(
                "brave_brave",
                Some("brave-browser"),
                Some("/snap/bin/brave %U"),
                DesktopSource::Snap,
            ),
            sample_entry(
                "telegram-desktop_telegram-desktop",
                Some("TelegramDesktop"),
                Some("/snap/bin/telegram-desktop -- %U"),
                DesktopSource::Snap,
            ),
            sample_entry(
                "antigravity_antigravity",
                Some("Antigravity"),
                Some("/snap/bin/antigravity %U"),
                DesktopSource::Snap,
            ),
            sample_entry(
                "io.missioncenter.MissionCenter",
                None,
                Some(
                    "/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=missioncenter io.missioncenter.MissionCenter",
                ),
                DesktopSource::Flatpak,
            ),
            sample_entry("kitty", None, Some("/usr/bin/kitty"), DesktopSource::Local),
            sample_entry(
                "custom-editor",
                Some("CustomEditorWin"),
                Some("/opt/custom/my-editor-bin %F"),
                DesktopSource::System,
            ),
        ];
        let mut overrides = BTreeMap::new();
        overrides.insert("MySpecialWindow".to_string(), "kitty.desktop".to_string());
        AppMatcher::new(DesktopIndex::from_entries(entries), overrides)
    }

    #[test]
    fn tier1_user_override_wins() {
        let m = test_matcher();
        let res = m.resolve("MySpecialWindow", None);
        assert_eq!(res.tier(), MatchTier::Override);
        assert_eq!(res.desktop_id(), Some("kitty"));

        let res_ci = m.resolve("myspecialwindow", None);
        assert_eq!(res_ci.tier(), MatchTier::Override);
        assert_eq!(res_ci.desktop_id(), Some("kitty"));
    }

    #[test]
    fn tier2_direct_normalized_stem() {
        let m = test_matcher();
        let res = m.resolve("IO.MissionCenter.MissionCenter.desktop", None);
        assert_eq!(res.tier(), MatchTier::DirectStem);
        assert_eq!(res.desktop_id(), Some("io.missioncenter.MissionCenter"));
    }

    #[test]
    fn tier3_startup_wm_class_case_insensitive() {
        let m = test_matcher();
        let res = m.resolve("telegramdesktop", None);
        assert_eq!(res.tier(), MatchTier::StartupWmClass);
        assert_eq!(res.desktop_id(), Some("telegram-desktop_telegram-desktop"));
    }

    #[test]
    fn tier4_resolves_ubuntu_thunderbird_esr_and_namespaces() {
        let m = test_matcher();

        let tb = m.resolve("thunderbird-esr", None);
        assert_eq!(tb.tier(), MatchTier::NormalizedNamespace);
        assert_eq!(tb.desktop_id(), Some("thunderbird_thunderbird"));

        let ff = m.resolve("org.mozilla.firefox", None);
        assert_eq!(ff.tier(), MatchTier::NormalizedNamespace);
        assert_eq!(ff.desktop_id(), Some("firefox_firefox"));

        let brave = m.resolve("brave-browser-bin", None);
        assert_eq!(brave.tier(), MatchTier::NormalizedNamespace);
        assert_eq!(brave.desktop_id(), Some("brave_brave"));

        let tg = m.resolve("telegram-desktop", None);
        assert_eq!(tg.tier(), MatchTier::NormalizedNamespace);
        assert_eq!(tg.desktop_id(), Some("telegram-desktop_telegram-desktop"));
    }

    #[test]
    fn tier5_parsers_and_live_pid_inspection() {
        // Real Ubuntu snap cgroup line format.
        let snap_cg = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/snap.antigravity.antigravity-c092186c-7f41-43cc-a023-adf613060d64.scope\n";
        assert_eq!(
            parse_cgroup_candidates(snap_cg),
            vec!["antigravity_antigravity", "antigravity"]
        );

        let flatpak_cg = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-flatpak-io.missioncenter.MissionCenter-12345.scope\n";
        assert_eq!(
            parse_cgroup_candidates(flatpak_cg),
            vec!["io.missioncenter.missioncenter"]
        );

        let fp_info = "[Application]\nname=io.missioncenter.MissionCenter\nruntime=runtime/org.gnome.Platform/x86_64/47\n";
        assert_eq!(
            parse_flatpak_info_app_id(fp_info).as_deref(),
            Some("io.missioncenter.MissionCenter")
        );

        assert_eq!(
            parse_cmdline_target(b"/opt/custom/my-editor-bin\0--new-window\0").as_deref(),
            Some("my-editor-bin")
        );

        let m = test_matcher();
        // Verify Exec= target matching against desktop index (used by Tier 5 cmdline branch).
        assert_eq!(
            match_exec_target(m.index(), "my-editor-bin").map(|e| e.desktop_id.as_str()),
            Some("custom-editor")
        );
        assert_eq!(
            match_exec_target(m.index(), "missioncenter").map(|e| e.desktop_id.as_str()),
            Some("io.missioncenter.MissionCenter")
        );

        // Verify live Tier 5 resolution against self PID using an entry matching our test binary basename.
        let self_pid = std::process::id();
        let self_exe = std::env::current_exe().unwrap();
        let self_base = self_exe.file_name().unwrap().to_str().unwrap().to_string();
        let self_matcher = AppMatcher::new(
            DesktopIndex::from_entries(vec![sample_entry(
                "unit-self-entry",
                None,
                Some(&format!("/usr/local/bin/{self_base} %F")),
                DesktopSource::Local,
            )]),
            BTreeMap::new(),
        );
        let res = self_matcher.resolve("completely-unrelated-class", Some(self_pid));
        assert_eq!(res.tier(), MatchTier::ProcessInspection);
        assert_eq!(res.desktop_id(), Some("unit-self-entry"));
    }

    #[test]
    fn tier6_monogram_fallback_is_deterministic() {
        let m = test_matcher();
        let r1 = m.resolve("UnknownFancyApp", None);
        let r2 = m.resolve("UnknownFancyApp", None);
        let r3 = m.resolve("unknownfancyapp", None);

        assert_eq!(r1.tier(), MatchTier::Monogram);
        assert_eq!(r1, r2);
        let m1 = r1.monogram().unwrap();
        let m3 = r3.monogram().unwrap();
        assert_eq!(m1.hue_deg, m3.hue_deg);
        assert!(m1.hue_deg < 360);
        assert_eq!(m1.initials, "UF");
        assert_eq!(monogram_for_app_id("org.example.MyApp").initials, "MA");
        assert_eq!(monogram_for_app_id("kitty").initials, "KI");
        assert_eq!(monogram_for_app_id("").initials, "?");
    }
}
