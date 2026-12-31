//! Unified launcher search engine for `overview/`.
//!
//! Pure Rust `std` implementation covering:
//! - Prefix routing (`AppSearch`, `LauncherSearch` calc/unit/shell/web/commands,
//!   `Cliphist`, `Emojis`, `Webapps`, `MaterialSymbolsSearch`).
//! - Safe recursive-descent arithmetic evaluator (no shell exec).
//! - Unit conversions (length, mass, temperature, data, volume).
//! - Fuzzy/subsequence ranking with prefix, word-boundary, and recency bonuses.

use std::collections::HashSet;

/// Configurable search prefixes matching `Config.options.search.prefix`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPrefixes {
    pub action: String,
    pub app: String,
    pub clipboard: String,
    pub emojis: String,
    pub math: String,
    pub shell: String,
    pub web: String,
    pub symbols: String,
}

impl Default for SearchPrefixes {
    fn default() -> Self {
        Self {
            action: "/".to_string(),
            app: String::new(),
            clipboard: ";".to_string(),
            emojis: ":".to_string(),
            math: "=".to_string(),
            shell: "$".to_string(),
            web: "?".to_string(),
            symbols: "!".to_string(),
        }
    }
}

/// Active search mode parsed from the query string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchMode {
    Unified,
    Action,
    Clipboard,
    Emojis,
    Math,
    Shell,
    Web,
    Symbols,
}

/// Category of a single search result row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchResultKind {
    App { desktop_id: String, exec: String },
    Calculator { expression: String, value: String },
    UnitConversion { expression: String, value: String },
    ShellCommand { command: String },
    WebSearch { query: String, url: String },
    Command { id: String },
    Clipboard { entry_id: String, is_file_uri: bool },
    Emoji { glyph: String, name: String },
    Webapp { id: String, url: String },
    MaterialSymbol { name: String },
}

/// Single ranked search result item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub score: i32,
    pub kind: SearchResultKind,
}

/// Indexed desktop application entry for `AppSearch`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    pub desktop_id: String,
    pub name: String,
    pub generic_name: String,
    pub comment: String,
    pub exec: String,
    pub icon: String,
    pub keywords: Vec<String>,
    pub launch_count: u32,
}

/// Clipboard entry from `cliphist list` (raw line: `"<id>\t<preview>"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliphistEntry {
    pub id: String,
    pub text: String,
    pub is_image: bool,
    pub is_file_uri: bool,
}

impl CliphistEntry {
    /// Parse a single `cliphist list` line (`"<id>\t<content>"`).
    pub fn parse_line(line: &str) -> Option<Self> {
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            return None;
        }
        let (id, text) = if let Some((id_part, rest)) = trimmed.split_once('\t') {
            (id_part.trim().to_string(), rest.to_string())
        } else {
            (String::new(), trimmed.to_string())
        };
        let is_image = text.starts_with("[[ binary data");
        let is_file_uri = text.starts_with("file://");
        Some(Self {
            id,
            text,
            is_image,
            is_file_uri,
        })
    }

    /// Clean preview text (strips `file://` prefix if present).
    pub fn clean_preview(&self) -> String {
        if self.is_file_uri {
            self.text
                .strip_prefix("file://")
                .unwrap_or(&self.text)
                .to_string()
        } else {
            self.text.clone()
        }
    }
}

/// Emoji entry for emoji picker search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiEntry {
    pub glyph: String,
    pub name: String,
    pub category: String,
    pub keywords: Vec<String>,
}

/// Webapp entry loaded from user webapps JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebappEntry {
    pub id: String,
    pub name: String,
    pub url: String,
    pub icon: String,
    pub keywords: Vec<String>,
}

/// Built-in launcher command entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandEntry {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub keywords: Vec<String>,
}

impl CommandEntry {
    pub fn defaults() -> Vec<Self> {
        let mk = |id: &str, title: &str, subtitle: &str, icon: &str, kws: &[&str]| Self {
            id: id.to_string(),
            title: title.to_string(),
            subtitle: subtitle.to_string(),
            icon: icon.to_string(),
            keywords: kws.iter().map(|s| (*s).to_string()).collect(),
        };
        vec![
            mk("lock", "Lock Screen", "Lock the current session", "lock", &["lock", "screen"]),
            mk("logout", "Log Out", "End the Hyprland session", "logout", &["exit", "session", "logout"]),
            mk("reboot", "Reboot", "Restart the system", "restart_alt", &["restart", "reboot"]),
            mk("shutdown", "Shutdown", "Power off the system", "power_settings_new", &["poweroff", "shutdown"]),
            mk("settings", "Settings", "Open Hyprlithic settings", "settings", &["config", "preferences"]),
            mk("wallpaper", "Wallpaper Selector", "Pick a wallpaper or scheme", "wallpaper", &["theme", "bg"]),
            mk("dark", "Switch to Dark Mode", "Enable dark color scheme", "dark_mode", &["theme", "night"]),
            mk("light", "Switch to Light Mode", "Enable light color scheme", "light_mode", &["theme", "day"]),
            mk("clipwipe", "Clear Clipboard History", "Wipe all saved clipboard entries", "delete_sweep", &["clipboard", "wipe"]),
        ]
    }
}

/// Material symbol metadata entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialSymbolEntry {
    pub name: String,
    pub tags: Vec<String>,
}

/// Complete searchable dataset held in memory by the overview launcher.
#[derive(Debug, Clone, Default)]
pub struct SearchIndex {
    pub prefixes: SearchPrefixes,
    pub apps: Vec<AppEntry>,
    pub cliphist: Vec<CliphistEntry>,
    pub emojis: Vec<EmojiEntry>,
    pub recent_emojis: Vec<String>,
    pub webapps: Vec<WebappEntry>,
    pub commands: Vec<CommandEntry>,
    pub symbols: Vec<MaterialSymbolEntry>,
    pub web_search_url_template: String,
}

impl SearchIndex {
    pub fn with_defaults() -> Self {
        Self {
            prefixes: SearchPrefixes::default(),
            apps: Vec::new(),
            cliphist: Vec::new(),
            emojis: Vec::new(),
            recent_emojis: Vec::new(),
            webapps: Vec::new(),
            commands: CommandEntry::defaults(),
            symbols: Vec::new(),
            web_search_url_template: "https://duckduckgo.com/?q=%s".to_string(),
        }
    }

    /// Parse raw query into `(SearchMode, stripped_query)`.
    pub fn parse_query<'a>(&self, raw: &'a str) -> (SearchMode, &'a str) {
        let trimmed = raw.trim_start();
        if let Some(rest) = strip_nonempty_prefix(trimmed, &self.prefixes.clipboard) {
            return (SearchMode::Clipboard, rest.trim_start());
        }
        if let Some(rest) = strip_nonempty_prefix(trimmed, &self.prefixes.emojis) {
            return (SearchMode::Emojis, rest.trim_start());
        }
        if let Some(rest) = strip_nonempty_prefix(trimmed, &self.prefixes.symbols) {
            return (SearchMode::Symbols, rest.trim_start());
        }
        if let Some(rest) = strip_nonempty_prefix(trimmed, &self.prefixes.math) {
            return (SearchMode::Math, rest.trim_start());
        }
        if let Some(rest) = strip_nonempty_prefix(trimmed, &self.prefixes.shell) {
            return (SearchMode::Shell, rest.trim_start());
        }
        if let Some(rest) = strip_nonempty_prefix(trimmed, &self.prefixes.web) {
            return (SearchMode::Web, rest.trim_start());
        }
        if let Some(rest) = strip_nonempty_prefix(trimmed, &self.prefixes.action) {
            return (SearchMode::Action, rest.trim_start());
        }
        (SearchMode::Unified, trimmed)
    }

    /// Execute a unified search and return up to `limit` ranked results.
    pub fn search(&self, raw_query: &str, limit: usize) -> Vec<SearchResult> {
        let (mode, query) = self.parse_query(raw_query);
        let mut results = Vec::new();

        match mode {
            SearchMode::Clipboard => self.search_cliphist(query, &mut results),
            SearchMode::Emojis => self.search_emojis(query, &mut results),
            SearchMode::Symbols => self.search_symbols(query, &mut results),
            SearchMode::Math => {
                if !query.is_empty() {
                    if let Some(val) = try_unit_conversion(query) {
                        results.push(SearchResult {
                            key: format!("unit:{query}"),
                            title: val.clone(),
                            subtitle: format!("Unit conversion: {query}"),
                            icon: "swap_horiz".to_string(),
                            score: 2000,
                            kind: SearchResultKind::UnitConversion {
                                expression: query.to_string(),
                                value: val,
                            },
                        });
                    } else if let Some(val) = eval_math(query) {
                        let formatted = format_number(val);
                        results.push(SearchResult {
                            key: format!("calc:{query}"),
                            title: formatted.clone(),
                            subtitle: format!("= {query}"),
                            icon: "calculate".to_string(),
                            score: 2000,
                            kind: SearchResultKind::Calculator {
                                expression: query.to_string(),
                                value: formatted,
                            },
                        });
                    }
                }
            }
            SearchMode::Shell => {
                if !query.is_empty() {
                    results.push(SearchResult {
                        key: format!("shell:{query}"),
                        title: query.to_string(),
                        subtitle: "Run shell command".to_string(),
                        icon: "terminal".to_string(),
                        score: 1800,
                        kind: SearchResultKind::ShellCommand {
                            command: query.to_string(),
                        },
                    });
                }
            }
            SearchMode::Web => {
                if !query.is_empty() {
                    let url = build_web_search_url(&self.web_search_url_template, query);
                    results.push(SearchResult {
                        key: format!("web:{query}"),
                        title: format!("Search web for \"{query}\""),
                        subtitle: url.clone(),
                        icon: "travel_explore".to_string(),
                        score: 1500,
                        kind: SearchResultKind::WebSearch {
                            query: query.to_string(),
                            url,
                        },
                    });
                }
            }
            SearchMode::Action => self.search_commands(query, &mut results),
            SearchMode::Unified => {
                if query.is_empty() {
                    return results;
                }
                if let Some(val) = try_unit_conversion(query) {
                    results.push(SearchResult {
                        key: format!("unit:{query}"),
                        title: val.clone(),
                        subtitle: format!("Unit conversion: {query}"),
                        icon: "swap_horiz".to_string(),
                        score: 2200,
                        kind: SearchResultKind::UnitConversion {
                            expression: query.to_string(),
                            value: val,
                        },
                    });
                } else if looks_like_math(query)
                    && let Some(val) = eval_math(query)
                {
                    let formatted = format_number(val);
                    results.push(SearchResult {
                        key: format!("calc:{query}"),
                        title: formatted.clone(),
                        subtitle: format!("= {query}"),
                        icon: "calculate".to_string(),
                        score: 2100,
                        kind: SearchResultKind::Calculator {
                            expression: query.to_string(),
                            value: formatted,
                        },
                    });
                }

                self.search_apps(query, &mut results);
                self.search_webapps(query, &mut results);
                self.search_commands(query, &mut results);

                let url = build_web_search_url(&self.web_search_url_template, query);
                results.push(SearchResult {
                    key: format!("web:{query}"),
                    title: format!("Search web for \"{query}\""),
                    subtitle: url.clone(),
                    icon: "travel_explore".to_string(),
                    score: 50,
                    kind: SearchResultKind::WebSearch {
                        query: query.to_string(),
                        url,
                    },
                });
            }
        }

        results.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
        results.truncate(limit);
        results
    }

    fn search_apps(&self, query: &str, out: &mut Vec<SearchResult>) {
        for app in &self.apps {
            let mut best = fuzzy_score(&app.name, query);
            if let Some(s) = fuzzy_score(&app.generic_name, query) {
                let s = s - 40;
                best = Some(best.map_or(s, |b| b.max(s)));
            }
            for kw in &app.keywords {
                if let Some(s) = fuzzy_score(kw, query) {
                    let s = s - 60;
                    best = Some(best.map_or(s, |b| b.max(s)));
                }
            }
            if let Some(s) = fuzzy_score(&app.comment, query) {
                let s = s - 120;
                best = Some(best.map_or(s, |b| b.max(s)));
            }
            if let Some(score) = best {
                let recency = (app.launch_count.min(20) as i32) * 8;
                out.push(SearchResult {
                    key: format!("app:{}", app.desktop_id),
                    title: app.name.clone(),
                    subtitle: if app.comment.is_empty() {
                        app.generic_name.clone()
                    } else {
                        app.comment.clone()
                    },
                    icon: app.icon.clone(),
                    score: score + 200 + recency,
                    kind: SearchResultKind::App {
                        desktop_id: app.desktop_id.clone(),
                        exec: app.exec.clone(),
                    },
                });
            }
        }
    }

    fn search_webapps(&self, query: &str, out: &mut Vec<SearchResult>) {
        for app in &self.webapps {
            let mut best = fuzzy_score(&app.name, query);
            for kw in &app.keywords {
                if let Some(s) = fuzzy_score(kw, query) {
                    let s = s - 50;
                    best = Some(best.map_or(s, |b| b.max(s)));
                }
            }
            if let Some(score) = best {
                out.push(SearchResult {
                    key: format!("webapp:{}", app.id),
                    title: app.name.clone(),
                    subtitle: app.url.clone(),
                    icon: if app.icon.is_empty() {
                        "public".to_string()
                    } else {
                        app.icon.clone()
                    },
                    score: score + 150,
                    kind: SearchResultKind::Webapp {
                        id: app.id.clone(),
                        url: app.url.clone(),
                    },
                });
            }
        }
    }

    fn search_commands(&self, query: &str, out: &mut Vec<SearchResult>) {
        for (idx, cmd) in self.commands.iter().enumerate() {
            let score = if query.is_empty() {
                Some(500 - idx as i32)
            } else {
                let mut best = fuzzy_score(&cmd.title, query);
                for kw in &cmd.keywords {
                    if let Some(s) = fuzzy_score(kw, query) {
                        let s = s - 40;
                        best = Some(best.map_or(s, |b| b.max(s)));
                    }
                }
                best.map(|s| s + 120)
            };
            if let Some(score) = score {
                out.push(SearchResult {
                    key: format!("cmd:{}", cmd.id),
                    title: cmd.title.clone(),
                    subtitle: cmd.subtitle.clone(),
                    icon: cmd.icon.clone(),
                    score,
                    kind: SearchResultKind::Command { id: cmd.id.clone() },
                });
            }
        }
    }

    fn search_cliphist(&self, query: &str, out: &mut Vec<SearchResult>) {
        let q_lower = query.to_lowercase();
        for (idx, entry) in self.cliphist.iter().enumerate() {
            let preview = entry.clean_preview();
            let score = if query.is_empty() {
                Some(1000 - (idx as i32).min(900))
            } else if preview.to_lowercase().contains(&q_lower) {
                fuzzy_score(&preview, query).or(Some(100))
            } else {
                None
            };
            if let Some(score) = score {
                let icon = if entry.is_image {
                    "image"
                } else if entry.is_file_uri {
                    "folder"
                } else {
                    "content_paste"
                };
                out.push(SearchResult {
                    key: format!("clip:{}:{}", entry.id, idx),
                    title: preview,
                    subtitle: format!("Clipboard #{}", entry.id),
                    icon: icon.to_string(),
                    score,
                    kind: SearchResultKind::Clipboard {
                        entry_id: entry.id.clone(),
                        is_file_uri: entry.is_file_uri,
                    },
                });
            }
        }
    }

    fn search_emojis(&self, query: &str, out: &mut Vec<SearchResult>) {
        let recent_set: HashSet<&str> = self.recent_emojis.iter().map(String::as_str).collect();
        for (idx, emoji) in self.emojis.iter().enumerate() {
            let is_recent = recent_set.contains(emoji.glyph.as_str());
            let score = if query.is_empty() {
                let base = if is_recent { 1200 } else { 500 };
                Some(base - (idx as i32).min(450))
            } else {
                let mut best = fuzzy_score(&emoji.name, query);
                for kw in &emoji.keywords {
                    if let Some(s) = fuzzy_score(kw, query) {
                        let s = s - 30;
                        best = Some(best.map_or(s, |b| b.max(s)));
                    }
                }
                if let Some(s) = fuzzy_score(&emoji.category, query) {
                    let s = s - 120;
                    best = Some(best.map_or(s, |b| b.max(s)));
                }
                best.map(|s| s + if is_recent { 100 } else { 0 })
            };
            if let Some(score) = score {
                out.push(SearchResult {
                    key: format!("emoji:{}", emoji.name),
                    title: format!("{}  {}", emoji.glyph, emoji.name),
                    subtitle: emoji.category.clone(),
                    icon: emoji.glyph.clone(),
                    score,
                    kind: SearchResultKind::Emoji {
                        glyph: emoji.glyph.clone(),
                        name: emoji.name.clone(),
                    },
                });
            }
        }
    }

    fn search_symbols(&self, query: &str, out: &mut Vec<SearchResult>) {
        for (idx, sym) in self.symbols.iter().enumerate() {
            let score = if query.is_empty() {
                Some(800 - (idx as i32).min(750))
            } else {
                let mut best = fuzzy_score(&sym.name, query);
                for tag in &sym.tags {
                    if let Some(s) = fuzzy_score(tag, query) {
                        let s = s - 40;
                        best = Some(best.map_or(s, |b| b.max(s)));
                    }
                }
                best
            };
            if let Some(score) = score {
                out.push(SearchResult {
                    key: format!("symbol:{}", sym.name),
                    title: sym.name.clone(),
                    subtitle: if sym.tags.is_empty() {
                        "Material Symbol".to_string()
                    } else {
                        sym.tags.join(", ")
                    },
                    icon: sym.name.clone(),
                    score,
                    kind: SearchResultKind::MaterialSymbol {
                        name: sym.name.clone(),
                    },
                });
            }
        }
    }

    /// Record a recently used emoji (most recent first, deduped, capped at 24).
    pub fn record_recent_emoji(&mut self, glyph: &str) {
        self.recent_emojis.retain(|g| g != glyph);
        self.recent_emojis.insert(0, glyph.to_string());
        self.recent_emojis.truncate(24);
    }
}

fn strip_nonempty_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix.is_empty() {
        return None;
    }
    text.strip_prefix(prefix)
}

/// Build a web search URL with minimal percent-encoding for the query.
pub fn build_web_search_url(template: &str, query: &str) -> String {
    let mut encoded = String::with_capacity(query.len());
    for b in query.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(b as char);
            }
            b' ' => encoded.push('+'),
            other => {
                encoded.push('%');
                let hex = b"0123456789ABCDEF";
                encoded.push(hex[(other >> 4) as usize] as char);
                encoded.push(hex[(other & 0x0F) as usize] as char);
            }
        }
    }
    if template.contains("%s") {
        template.replace("%s", &encoded)
    } else {
        format!("{template}{encoded}")
    }
}

/// Case-insensitive subsequence fuzzy scorer.
/// Higher is better; returns `None` if `query` is not a subsequence of `candidate`.
pub fn fuzzy_score(candidate: &str, query: &str) -> Option<i32> {
    if candidate.is_empty() || query.is_empty() {
        return None;
    }
    let c_lower: Vec<char> = candidate.to_lowercase().chars().collect();
    let q_lower: Vec<char> = query.to_lowercase().chars().collect();

    if c_lower == q_lower {
        return Some(1000);
    }
    if c_lower.starts_with(&q_lower) {
        let len_penalty = (c_lower.len() - q_lower.len()) as i32;
        return Some(850 - len_penalty.min(200));
    }

    let mut qi = 0usize;
    let mut score = 0i32;
    let mut prev_match: Option<usize> = None;

    for (ci, &ch) in c_lower.iter().enumerate() {
        if qi < q_lower.len() && ch == q_lower[qi] {
            score += 20;
            if ci == 0 {
                score += 40;
            } else if matches!(c_lower[ci - 1], ' ' | '-' | '_' | '/' | '.') {
                score += 35;
            }
            if let Some(prev) = prev_match {
                if ci == prev + 1 {
                    score += 30;
                } else {
                    score -= ((ci - prev - 1) as i32).min(15);
                }
            }
            prev_match = Some(ci);
            qi += 1;
        }
    }

    if qi == q_lower.len() {
        let len_penalty = (c_lower.len() - q_lower.len()) as i32;
        Some(score - len_penalty.min(100))
    } else {
        None
    }
}

fn looks_like_math(q: &str) -> bool {
    let trimmed = q.trim();
    if trimmed.is_empty() {
        return false;
    }
    let has_digit = trimmed.chars().any(|c| c.is_ascii_digit());
    let has_op = trimmed
        .chars()
        .any(|c| matches!(c, '+' | '-' | '*' | '/' | '%' | '^' | '(' | ')'));
    has_digit && has_op
}

/// Format a floating-point number cleanly without trailing `.0`.
pub fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    if (value - value.round()).abs() < 1e-10 && value.abs() < 1e15 {
        return format!("{}", value.round() as i64);
    }
    let s = format!("{value:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Evaluate common unit conversions such as `"10 km to mi"`, `"72 f in c"`, `"2 gb to mb"`.
pub fn try_unit_conversion(input: &str) -> Option<String> {
    let lower = input.trim().to_lowercase();
    let sep = if lower.contains(" to ") {
        " to "
    } else if lower.contains(" in ") {
        " in "
    } else {
        return None;
    };
    let (left, to_unit_raw) = lower.split_once(sep)?;
    let to_unit = to_unit_raw.trim();
    let left = left.trim();

    let split_idx = left
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_digit() || *c == '.' || *c == '-' || *c == '+'))
        .map(|(i, _)| i)?;
    let value: f64 = left[..split_idx].trim().parse().ok()?;
    let from_unit = left[split_idx..].trim();

    let (converted, canonical_to) = convert_unit(value, from_unit, to_unit)?;
    Some(format!("{} {canonical_to}", format_number(converted)))
}

fn convert_unit(value: f64, from: &str, to: &str) -> Option<(f64, &'static str)> {
    let temp = match (from, to) {
        ("c" | "celsius", "f" | "fahrenheit") => Some((value * 9.0 / 5.0 + 32.0, "°F")),
        ("f" | "fahrenheit", "c" | "celsius") => Some(((value - 32.0) * 5.0 / 9.0, "°C")),
        ("c" | "celsius", "k" | "kelvin") => Some((value + 273.15, "K")),
        ("k" | "kelvin", "c" | "celsius") => Some((value - 273.15, "°C")),
        _ => None,
    };
    if temp.is_some() {
        return temp;
    }

    if let (Some(f), Some((t, label))) = (length_to_m(from), length_factor(to)) {
        return Some((value * f / t, label));
    }
    if let (Some(f), Some((t, label))) = (mass_to_kg(from), mass_factor(to)) {
        return Some((value * f / t, label));
    }
    if let (Some(f), Some((t, label))) = (data_to_bytes(from), data_factor(to)) {
        return Some((value * f / t, label));
    }
    if let (Some(f), Some((t, label))) = (vol_to_l(from), vol_factor(to)) {
        return Some((value * f / t, label));
    }
    None
}

fn length_factor(u: &str) -> Option<(f64, &'static str)> {
    match u {
        "mm" => Some((0.001, "mm")),
        "cm" => Some((0.01, "cm")),
        "m" | "meter" | "meters" => Some((1.0, "m")),
        "km" | "kilometer" | "kilometers" => Some((1000.0, "km")),
        "in" | "inch" | "inches" => Some((0.0254, "in")),
        "ft" | "foot" | "feet" => Some((0.3048, "ft")),
        "mi" | "mile" | "miles" => Some((1609.344, "mi")),
        _ => None,
    }
}
fn length_to_m(u: &str) -> Option<f64> {
    length_factor(u).map(|(f, _)| f)
}

fn mass_factor(u: &str) -> Option<(f64, &'static str)> {
    match u {
        "g" | "gram" | "grams" => Some((0.001, "g")),
        "kg" | "kilogram" | "kilograms" => Some((1.0, "kg")),
        "oz" | "ounce" | "ounces" => Some((0.028349523125, "oz")),
        "lb" | "lbs" | "pound" | "pounds" => Some((0.45359237, "lb")),
        _ => None,
    }
}
fn mass_to_kg(u: &str) -> Option<f64> {
    mass_factor(u).map(|(f, _)| f)
}

fn data_factor(u: &str) -> Option<(f64, &'static str)> {
    match u {
        "b" | "byte" | "bytes" => Some((1.0, "B")),
        "kb" => Some((1_000.0, "KB")),
        "mb" => Some((1_000_000.0, "MB")),
        "gb" => Some((1_000_000_000.0, "GB")),
        "tb" => Some((1_000_000_000_000.0, "TB")),
        "kib" => Some((1024.0, "KiB")),
        "mib" => Some((1024.0 * 1024.0, "MiB")),
        "gib" => Some((1024.0 * 1024.0 * 1024.0, "GiB")),
        _ => None,
    }
}
fn data_to_bytes(u: &str) -> Option<f64> {
    data_factor(u).map(|(f, _)| f)
}

fn vol_factor(u: &str) -> Option<(f64, &'static str)> {
    match u {
        "ml" => Some((0.001, "mL")),
        "l" | "liter" | "liters" => Some((1.0, "L")),
        "gal" | "gallon" | "gallons" => Some((3.785411784, "gal")),
        _ => None,
    }
}
fn vol_to_l(u: &str) -> Option<f64> {
    vol_factor(u).map(|(f, _)| f)
}

/// Safe recursive-descent arithmetic evaluator.
/// Supports `+ - * / % ^`, parentheses, unary `+/-`, `pi`, `e`, `sqrt(...)`, `abs(...)`.
pub fn eval_math(expr: &str) -> Option<f64> {
    let mut parser = MathParser {
        bytes: expr.as_bytes(),
        pos: 0,
    };
    let val = parser.parse_expr()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() || !val.is_finite() {
        return None;
    }
    Some(val)
}

struct MathParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> MathParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut lhs = self.parse_term()?;
        while let Some(op) = self.peek() {
            match op {
                b'+' => {
                    self.pos += 1;
                    lhs += self.parse_term()?;
                }
                b'-' => {
                    self.pos += 1;
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_power()?;
        while let Some(op) = self.peek() {
            match op {
                b'*' => {
                    self.pos += 1;
                    lhs *= self.parse_power()?;
                }
                b'/' => {
                    self.pos += 1;
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs /= rhs;
                }
                b'%' => {
                    self.pos += 1;
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exp = self.parse_power()?;
            return Some(base.powf(exp));
        }
        Some(base)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(b'-') => {
                self.pos += 1;
                self.parse_unary().map(|v| -v)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        self.skip_ws();
        let ch = *self.bytes.get(self.pos)?;
        if ch == b'(' {
            self.pos += 1;
            let val = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return None;
            }
            self.pos += 1;
            return Some(val);
        }
        if ch.is_ascii_digit() || ch == b'.' {
            let start = self.pos;
            while self.pos < self.bytes.len()
                && (self.bytes[self.pos].is_ascii_digit() || self.bytes[self.pos] == b'.')
            {
                self.pos += 1;
            }
            let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
            return s.parse::<f64>().ok();
        }
        if ch.is_ascii_alphabetic() {
            let start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_alphabetic() {
                self.pos += 1;
            }
            let ident = std::str::from_utf8(&self.bytes[start..self.pos])
                .ok()?
                .to_ascii_lowercase();
            match ident.as_str() {
                "pi" => return Some(std::f64::consts::PI),
                "e" => return Some(std::f64::consts::E),
                "sqrt" => {
                    let arg = self.parse_call_arg()?;
                    return if arg >= 0.0 { Some(arg.sqrt()) } else { None };
                }
                "abs" => {
                    let arg = self.parse_call_arg()?;
                    return Some(arg.abs());
                }
                _ => return None,
            }
        }
        None
    }

    fn parse_call_arg(&mut self) -> Option<f64> {
        if self.peek() != Some(b'(') {
            return None;
        }
        self.pos += 1;
        let val = self.parse_expr()?;
        if self.peek() != Some(b')') {
            return None;
        }
        self.pos += 1;
        Some(val)
    }
}
