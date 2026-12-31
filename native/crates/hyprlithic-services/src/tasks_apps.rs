use crate::util::xdg_data_home;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Origin directory precedence class for `.desktop` entries (`Local < Flatpak < Snap < System`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DesktopSource {
    Local = 0,
    Flatpak = 1,
    Snap = 2,
    System = 3,
}

/// Parsed `[Desktop Entry]` metadata for an XDG application launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopEntry {
    pub desktop_id: String,
    pub path: PathBuf,
    pub name: String,
    pub icon: Option<String>,
    pub exec: Option<String>,
    pub startup_wm_class: Option<String>,
    pub categories: Vec<String>,
    pub no_display: bool,
    pub terminal: bool,
    pub source: DesktopSource,
}

impl DesktopEntry {
    /// Splits `self.exec` into argv tokens stripping Freedesktop field codes (no shell).
    pub fn exec_argv(&self) -> Vec<String> {
        self.exec
            .as_deref()
            .map(parse_exec_argv)
            .unwrap_or_default()
    }
}

/// Indexed collection of `.desktop` entries ordered by `Local > Flatpak > Snap > System`.
#[derive(Debug, Clone, Default)]
pub struct DesktopIndex {
    entries: Vec<DesktopEntry>,
    by_id: HashMap<String, usize>,
    by_id_lower: HashMap<String, usize>,
    by_wm_class_lower: HashMap<String, usize>,
}

impl DesktopIndex {
    /// Default Ubuntu/XDG `.desktop` search directories in precedence order.
    pub fn default_search_dirs() -> Vec<(PathBuf, DesktopSource)> {
        let data_home = xdg_data_home();
        let mut dirs = vec![(data_home.join("applications"), DesktopSource::Local)];
        let user_flatpak = data_home.join("flatpak/exports/share/applications");
        if user_flatpak.is_dir() {
            dirs.push((user_flatpak, DesktopSource::Flatpak));
        }
        dirs.push((
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
            DesktopSource::Flatpak,
        ));
        dirs.push((
            PathBuf::from("/var/lib/snapd/desktop/applications"),
            DesktopSource::Snap,
        ));
        dirs.push((
            PathBuf::from("/usr/local/share/applications"),
            DesktopSource::System,
        ));
        dirs.push((
            PathBuf::from("/usr/share/applications"),
            DesktopSource::System,
        ));
        dirs
    }

    pub fn scan_default() -> Self {
        Self::scan_dirs(&Self::default_search_dirs())
    }

    pub fn scan_dirs(dirs: &[(PathBuf, DesktopSource)]) -> Self {
        let mut index = Self::default();
        for (dir, source) in dirs {
            index.scan_dir(dir, *source);
        }
        index
    }

    fn scan_dir(&mut self, dir: &Path, source: DesktopSource) {
        let Ok(read_dir) = fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = read_dir
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("desktop"))
            .collect();
        paths.sort();

        for path in paths {
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Some(entry) = parse_desktop_entry(id, &path, &text, source) {
                self.insert(entry);
            }
        }
    }

    pub fn insert(&mut self, entry: DesktopEntry) {
        let id_lower = entry.desktop_id.to_ascii_lowercase();
        if let Some(&existing_idx) = self.by_id_lower.get(&id_lower)
            && self.entries[existing_idx].source <= entry.source
        {
            return;
        }
        let idx = self.entries.len();
        self.by_id.insert(entry.desktop_id.clone(), idx);
        self.by_id_lower.insert(id_lower, idx);
        if let Some(ref wm) = entry.startup_wm_class {
            let wm_lower = wm.to_ascii_lowercase();
            let should_replace = self
                .by_wm_class_lower
                .get(&wm_lower)
                .map(|&prev| entry.source < self.entries[prev].source)
                .unwrap_or(true);
            if should_replace {
                self.by_wm_class_lower.insert(wm_lower, idx);
            }
        }
        self.entries.push(entry);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[DesktopEntry] {
        &self.entries
    }

    pub fn get_by_id(&self, desktop_id: &str) -> Option<&DesktopEntry> {
        let stem = desktop_id.strip_suffix(".desktop").unwrap_or(desktop_id);
        self.by_id
            .get(stem)
            .or_else(|| self.by_id_lower.get(&stem.to_ascii_lowercase()))
            .map(|&i| &self.entries[i])
    }

    pub fn get_by_wm_class(&self, wm_class: &str) -> Option<&DesktopEntry> {
        self.by_wm_class_lower
            .get(&wm_class.to_ascii_lowercase())
            .map(|&i| &self.entries[i])
    }
}

/// Parses a single `.desktop` file's `[Desktop Entry]` section.
pub fn parse_desktop_entry(
    desktop_id: &str,
    path: &Path,
    content: &str,
    source: DesktopSource,
) -> Option<DesktopEntry> {
    let mut in_main_section = false;
    let mut entry_type: Option<&str> = None;
    let mut name: Option<String> = None;
    let mut icon: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut startup_wm_class: Option<String> = None;
    let mut categories: Vec<String> = Vec::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut terminal = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_main_section = line == "[Desktop Entry]";
            continue;
        }
        if !in_main_section {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "Type" => entry_type = Some(val),
            "Name" if name.is_none() => name = Some(val.to_string()),
            "Icon" if !val.is_empty() => icon = Some(val.to_string()),
            "Exec" if !val.is_empty() => exec = Some(val.to_string()),
            "StartupWMClass" if !val.is_empty() => startup_wm_class = Some(val.to_string()),
            "Categories" => {
                categories = val
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .collect();
            }
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if entry_type != Some("Application") || hidden {
        return None;
    }

    Some(DesktopEntry {
        desktop_id: desktop_id.to_string(),
        path: path.to_path_buf(),
        name: name.unwrap_or_else(|| desktop_id.to_string()),
        icon,
        exec,
        startup_wm_class,
        categories,
        no_display,
        terminal,
        source,
    })
}

/// Splits a `.desktop` `Exec=` value into argv tokens, stripping `%f/%F/%u/%U/...` field codes.
pub fn parse_exec_argv(exec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = exec.chars().peekable();

    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == '\\' && q == '"' {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                } else if c == q {
                    quote = None;
                } else {
                    cur.push(c);
                }
            }
            None => match c {
                '"' | '\'' => quote = Some(c),
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                }
                c if c.is_ascii_whitespace() => {
                    if !cur.is_empty() {
                        tokens.push(std::mem::take(&mut cur));
                    }
                }
                _ => cur.push(c),
            },
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }

    tokens
        .into_iter()
        .filter_map(|tok| {
            if matches!(
                tok.as_str(),
                "%f" | "%F" | "%u" | "%U" | "%i" | "%c" | "%k" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m"
            ) {
                None
            } else {
                Some(tok.replace("%%", "%"))
            }
        })
        .collect()
}

/// Fallback monogram badge generated when no `.desktop` entry or icon matches.
#[derive(Debug, Clone, PartialEq)]
pub struct MonogramFallback {
    pub initials: String,
    pub hue_deg: f32,
}

/// Match tier returned by `AppMatcher::resolve`.
#[derive(Debug, Clone, PartialEq)]
pub enum AppMatch {
    Desktop(DesktopEntry),
    Monogram(MonogramFallback),
}

/// Deterministic 6-tier Ubuntu Snap/Flatpak/PID App-ID resolver matching `dock-xdg`.
#[derive(Debug, Clone)]
pub struct AppMatcher {
    index: DesktopIndex,
    overrides: BTreeMap<String, String>,
}

impl AppMatcher {
    pub fn new(index: DesktopIndex, overrides: BTreeMap<String, String>) -> Self {
        Self { index, overrides }
    }

    pub fn index(&self) -> &DesktopIndex {
        &self.index
    }

    pub fn resolve(&self, app_id: &str, pid: Option<u32>) -> AppMatch {
        let cleaned = app_id.trim().strip_suffix(".desktop").unwrap_or(app_id.trim());
        let lower = cleaned.to_ascii_lowercase();

        if let Some(target) = self
            .overrides
            .get(cleaned)
            .or_else(|| self.overrides.get(&lower))
            && let Some(entry) = self.index.get_by_id(target)
        {
            return AppMatch::Desktop(entry.clone());
        }

        if let Some(entry) = self.index.get_by_id(cleaned) {
            return AppMatch::Desktop(entry.clone());
        }

        if let Some(entry) = self.index.get_by_wm_class(cleaned) {
            return AppMatch::Desktop(entry.clone());
        }

        for candidate in normalized_candidates(&lower) {
            if let Some(entry) = self
                .index
                .get_by_id(&candidate)
                .or_else(|| self.index.get_by_wm_class(&candidate))
            {
                return AppMatch::Desktop(entry.clone());
            }
        }

        if let Some(pid) = pid
            && let Some(entry) = self.resolve_from_pid(pid)
        {
            return AppMatch::Desktop(entry.clone());
        }

        AppMatch::Monogram(monogram_for_app_id(cleaned))
    }

    fn resolve_from_pid(&self, pid: u32) -> Option<&DesktopEntry> {
        if let Ok(cgroup) = fs::read_to_string(format!("/proc/{pid}/cgroup")) {
            for candidate in parse_snap_flatpak_cgroup(&cgroup) {
                if let Some(e) = self.index.get_by_id(&candidate) {
                    return Some(e);
                }
            }
        }
        if let Ok(raw) = fs::read(format!("/proc/{pid}/cmdline"))
            && let Some(first) = raw.split(|&b| b == 0).next()
            && let Ok(argv0) = std::str::from_utf8(first)
            && let Some(base) = Path::new(argv0).file_name().and_then(|s| s.to_str())
        {
            let base_lower = base.to_ascii_lowercase();
            for entry in self.index.entries() {
                if let Some(exec0) = entry.exec_argv().into_iter().next()
                    && let Some(exec_base) = Path::new(&exec0).file_name().and_then(|s| s.to_str())
                    && exec_base.eq_ignore_ascii_case(&base_lower)
                {
                    return Some(entry);
                }
            }
        }
        None
    }
}

fn normalized_candidates(lower: &str) -> Vec<String> {
    let mut out = Vec::new();
    let stripped = lower
        .strip_suffix("-esr")
        .or_else(|| lower.strip_suffix("-bin"))
        .or_else(|| lower.strip_suffix("-wayland"))
        .unwrap_or(lower);
    if stripped != lower {
        out.push(stripped.to_string());
    }
    out.push(format!("{stripped}_{stripped}"));
    if let Some((_, tail)) = stripped.rsplit_once('.') {
        out.push(tail.to_string());
        out.push(format!("{tail}_{tail}"));
    }
    if let Some((head, _)) = stripped.split_once('-') {
        out.push(head.to_string());
        out.push(format!("{head}_{head}"));
    }
    out
}

fn parse_snap_flatpak_cgroup(cgroup: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in cgroup.lines() {
        if let Some(idx) = line.find("snap.") {
            let tail = &line[idx + 5..];
            let name = tail.split(['.', '/', ':']).next().unwrap_or_default();
            if !name.is_empty() {
                out.push(format!("{name}_{name}"));
                out.push(name.to_string());
            }
        }
        if let Some(idx) = line.find("app-flatpak-") {
            let tail = &line[idx + 12..];
            let name = tail.split(['-', '/']).next().unwrap_or_default();
            if !name.is_empty() {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// Generates deterministic monogram initials and hue from an app identifier.
pub fn monogram_for_app_id(app_id: &str) -> MonogramFallback {
    let parts: Vec<&str> = app_id
        .split(['.', '-', '_', ' '])
        .filter(|s| !s.is_empty())
        .collect();
    let initials = if parts.len() >= 2 {
        let a = parts[0].chars().next().unwrap_or('?');
        let b = parts[1].chars().next().unwrap_or('?');
        format!("{a}{b}").to_uppercase()
    } else {
        app_id
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect::<String>()
            .to_uppercase()
    };
    let mut hash: u32 = 2166136261;
    for b in app_id.to_ascii_lowercase().bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    MonogramFallback {
        initials: if initials.is_empty() { "?".into() } else { initials },
        hue_deg: (hash % 360) as f32,
    }
}

/// Resolves an icon name or absolute path across XDG icon themes, Snap/Flatpak exports, and pixmaps.
pub fn resolve_icon_path(icon: &str, preferred_theme: Option<&str>) -> Option<PathBuf> {
    let name = icon.trim();
    if name.is_empty() {
        return None;
    }
    let as_path = Path::new(name);
    if as_path.is_absolute() && as_path.is_file() {
        return Some(as_path.to_path_buf());
    }

    let roots = icon_search_roots();
    let mut themes = Vec::new();
    if let Some(t) = preferred_theme.filter(|s| !s.trim().is_empty()) {
        themes.push(t.trim().to_string());
    }
    for fallback in ["breeze-dark", "Papirus", "Tela", "Adwaita", "hicolor"] {
        if !themes.iter().any(|t| t == fallback) {
            themes.push(fallback.to_string());
        }
    }

    let subdirs = [
        "scalable/apps",
        "scalable/status",
        "256x256/apps",
        "128x128/apps",
        "96x96/apps",
        "64x64/apps",
        "48x48/apps",
        "32x32/apps",
        "24x24/apps",
        "22x22/status",
        "16x16/status",
        "apps/scalable",
        "apps/64",
        "apps/48",
    ];
    let exts = ["svg", "png", "xpm"];

    for theme in &themes {
        for root in &roots {
            for sub in subdirs {
                let dir = root.join(theme).join(sub);
                for ext in exts {
                    let p = dir.join(format!("{name}.{ext}"));
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
    }

    for ext in exts {
        let pix = PathBuf::from(format!("/usr/share/pixmaps/{name}.{ext}"));
        if pix.is_file() {
            return Some(pix);
        }
    }
    None
}

fn icon_search_roots() -> Vec<PathBuf> {
    let mut roots = vec![xdg_data_home().join("icons")];
    if let Some(home) = env::var_os("HOME") {
        roots.push(PathBuf::from(home).join(".icons"));
    }
    roots.push(PathBuf::from("/var/lib/flatpak/exports/share/icons"));
    roots.push(PathBuf::from("/usr/local/share/icons"));
    roots.push(PathBuf::from("/usr/share/icons"));
    roots
}

/// Active application group matching `TaskbarApps` contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskbarAppEntry {
    pub app_id: String,
    pub window_ids: Vec<String>,
    pub pinned: bool,
    pub desktop_name: Option<String>,
    pub icon: Option<String>,
}

/// Builds pinned + unpinned taskbar app rows filtering ignored substrings.
pub fn build_taskbar_apps(
    active_windows: &[(String, String)],
    pinned_apps: &[String],
    ignored_patterns: &[String],
    matcher: Option<&AppMatcher>,
) -> Vec<TaskbarAppEntry> {
    let is_ignored = |id: &str| {
        let low = id.to_ascii_lowercase();
        ignored_patterns
            .iter()
            .any(|p| !p.is_empty() && low.contains(&p.to_ascii_lowercase()))
    };

    let mut by_app: HashMap<String, Vec<String>> = HashMap::new();
    let mut unpinned_order: Vec<String> = Vec::new();
    for (win_id, app_id) in active_windows {
        if app_id.is_empty() || is_ignored(app_id) {
            continue;
        }
        let key = app_id.to_ascii_lowercase();
        if !by_app.contains_key(&key) && !pinned_apps.iter().any(|p| p.eq_ignore_ascii_case(&key)) {
            unpinned_order.push(app_id.clone());
        }
        by_app.entry(key).or_default().push(win_id.clone());
    }

    let make_entry = |app_id: String, pinned: bool, windows: Vec<String>| {
        let (desktop_name, icon) = match matcher.map(|m| m.resolve(&app_id, None)) {
            Some(AppMatch::Desktop(d)) => (Some(d.name), d.icon),
            _ => (None, None),
        };
        TaskbarAppEntry {
            app_id,
            window_ids: windows,
            pinned,
            desktop_name,
            icon,
        }
    };

    let mut result = Vec::new();
    for pin in pinned_apps {
        let wins = by_app
            .remove(&pin.to_ascii_lowercase())
            .unwrap_or_default();
        result.push(make_entry(pin.clone(), true, wins));
    }
    for app_id in unpinned_order {
        let wins = by_app
            .remove(&app_id.to_ascii_lowercase())
            .unwrap_or_default();
        result.push(make_entry(app_id, false, wins));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestTempDir;

    #[test]
    fn desktop_parser_and_exec_stripping() {
        let content = r#"
[Desktop Entry]
Type=Application
Name=Thunderbird
Exec=/snap/bin/thunderbird --name="Mail App" %u %%done
Icon=thunderbird
StartupWMClass=thunderbird
Categories=Network;Email;
Terminal=false
[Desktop Action Compose]
Name=Compose
Exec=thunderbird -compose
"#;
        let entry = parse_desktop_entry(
            "thunderbird_thunderbird",
            Path::new("/var/lib/snapd/desktop/applications/thunderbird_thunderbird.desktop"),
            content,
            DesktopSource::Snap,
        )
        .expect("parse desktop");
        assert_eq!(entry.name, "Thunderbird");
        assert_eq!(
            entry.exec_argv(),
            vec!["/snap/bin/thunderbird", "--name=Mail App", "%done"]
        );
    }

    #[test]
    fn matcher_resolves_ubuntu_thunderbird_esr_snap() {
        let mut idx = DesktopIndex::default();
        idx.insert(DesktopEntry {
            desktop_id: "thunderbird_thunderbird".into(),
            path: PathBuf::from("/var/lib/snapd/desktop/applications/thunderbird_thunderbird.desktop"),
            name: "Thunderbird".into(),
            icon: Some("thunderbird".into()),
            exec: Some("thunderbird %u".into()),
            startup_wm_class: None,
            categories: vec![],
            no_display: false,
            terminal: false,
            source: DesktopSource::Snap,
        });
        let matcher = AppMatcher::new(idx, BTreeMap::new());
        match matcher.resolve("thunderbird-esr", None) {
            AppMatch::Desktop(d) => assert_eq!(d.desktop_id, "thunderbird_thunderbird"),
            other => panic!("expected desktop match, got {other:?}"),
        }
    }

    #[test]
    fn icon_resolution_and_precedence_scan() {
        let dir = TestTempDir::new("hl-xdg");
        let local = dir.path.join("local");
        let sys = dir.path.join("sys");
        fs::create_dir_all(&local).unwrap();
        fs::create_dir_all(&sys).unwrap();
        fs::write(
            local.join("demo.desktop"),
            "[Desktop Entry]\nType=Application\nName=LocalApp\nExec=app\n",
        )
        .unwrap();
        fs::write(
            sys.join("demo.desktop"),
            "[Desktop Entry]\nType=Application\nName=SystemApp\nExec=app\n",
        )
        .unwrap();

        let idx = DesktopIndex::scan_dirs(&[
            (local, DesktopSource::Local),
            (sys, DesktopSource::System),
        ]);
        assert_eq!(idx.get_by_id("demo").unwrap().name, "LocalApp");

        let m1 = monogram_for_app_id("org.example.MyApp");
        let m2 = monogram_for_app_id("org.example.MyApp");
        assert_eq!(m1, m2);
        assert_eq!(m1.initials, "OE");
    }
}
