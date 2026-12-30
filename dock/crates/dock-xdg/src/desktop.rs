use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Origin directory class for a `.desktop` entry, ordered from highest to lowest precedence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DesktopSource {
    Local = 0,
    Flatpak = 1,
    Snap = 2,
    System = 3,
}

/// Parsed `[Desktop Entry]` metadata for an `Application` desktop file.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// Splits `self.exec` into argv tokens with Freedesktop field codes stripped (no shell).
    pub fn exec_argv(&self) -> Vec<String> {
        self.exec
            .as_deref()
            .map(parse_exec_argv)
            .unwrap_or_default()
    }
}

/// Indexed collection of `.desktop` application entries ordered by precedence:
/// `Local > Flatpak > Snap > System`.
#[derive(Debug, Clone, Default)]
pub struct DesktopIndex {
    entries: Vec<DesktopEntry>,
    by_id: HashMap<String, usize>,
    by_id_lower: HashMap<String, usize>,
    by_wm_class_lower: HashMap<String, usize>,
}

impl DesktopIndex {
    /// Returns the default Ubuntu/XDG application search directories in precedence order.
    pub fn default_search_dirs() -> Vec<(PathBuf, DesktopSource)> {
        let mut dirs = Vec::with_capacity(6);

        let data_home = env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));

        if let Some(ref home) = data_home {
            dirs.push((home.join("applications"), DesktopSource::Local));
            let user_flatpak = home.join("flatpak/exports/share/applications");
            if user_flatpak.is_dir() {
                dirs.push((user_flatpak, DesktopSource::Flatpak));
            }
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

    /// Scans the default XDG/Flatpak/Snap/System application directories.
    pub fn load_default() -> Self {
        Self::load_from_dirs(&Self::default_search_dirs())
    }

    /// Scans `dirs` in the provided precedence order (earlier directories win on ID conflicts).
    pub fn load_from_dirs(dirs: &[(PathBuf, DesktopSource)]) -> Self {
        let mut entries = Vec::new();
        for (dir, source) in dirs {
            let Ok(read_dir) = fs::read_dir(dir) else {
                continue;
            };
            let mut paths: Vec<PathBuf> = read_dir
                .filter_map(|res| res.ok().map(|e| e.path()))
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("desktop"))
                .collect();
            paths.sort();

            for path in paths {
                if let Some(entry) = parse_desktop_file(&path, *source) {
                    entries.push(entry);
                }
            }
        }
        Self::from_entries(entries)
    }

    /// Builds an index from parsed entries, enforcing `Local > Flatpak > Snap > System`.
    pub fn from_entries(mut entries: Vec<DesktopEntry>) -> Self {
        entries.sort_by(|a, b| {
            a.source
                .cmp(&b.source)
                .then_with(|| a.no_display.cmp(&b.no_display))
                .then_with(|| a.desktop_id.cmp(&b.desktop_id))
        });

        let mut deduped: Vec<DesktopEntry> = Vec::with_capacity(entries.len());
        let mut by_id = HashMap::with_capacity(entries.len());
        let mut by_id_lower = HashMap::with_capacity(entries.len());
        let mut by_wm_class_lower = HashMap::with_capacity(entries.len());

        for entry in entries {
            if by_id.contains_key(&entry.desktop_id) {
                continue;
            }
            let idx = deduped.len();
            by_id.insert(entry.desktop_id.clone(), idx);
            by_id_lower
                .entry(entry.desktop_id.to_ascii_lowercase())
                .or_insert(idx);
            if let Some(ref wm_class) = entry.startup_wm_class {
                let key = wm_class.trim().to_ascii_lowercase();
                if !key.is_empty() {
                    by_wm_class_lower.entry(key).or_insert(idx);
                }
            }
            deduped.push(entry);
        }

        Self {
            entries: deduped,
            by_id,
            by_id_lower,
            by_wm_class_lower,
        }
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

    pub fn visible_entries(&self) -> impl Iterator<Item = &DesktopEntry> {
        self.entries.iter().filter(|e| !e.no_display)
    }

    pub fn get(&self, desktop_id: &str) -> Option<&DesktopEntry> {
        self.by_id.get(desktop_id).map(|&idx| &self.entries[idx])
    }

    pub fn get_lower(&self, id_lower: &str) -> Option<&DesktopEntry> {
        self.by_id_lower
            .get(id_lower)
            .map(|&idx| &self.entries[idx])
    }

    pub fn find_by_wm_class(&self, wm_class: &str) -> Option<&DesktopEntry> {
        let key = wm_class.trim().to_ascii_lowercase();
        if key.is_empty() {
            return None;
        }
        self.by_wm_class_lower
            .get(&key)
            .map(|&idx| &self.entries[idx])
    }
}

/// Reads and strictly parses a `.desktop` file into a `DesktopEntry`.
pub fn parse_desktop_file(path: &Path, source: DesktopSource) -> Option<DesktopEntry> {
    let content = fs::read_to_string(path).ok()?;
    parse_desktop_str(&content, path, source)
}

/// Strictly parses `.desktop` file text, reading only the `[Desktop Entry]` group.
pub fn parse_desktop_str(content: &str, path: &Path, source: DesktopSource) -> Option<DesktopEntry> {
    let desktop_id = path.file_stem()?.to_str()?.trim().to_string();
    if desktop_id.is_empty() {
        return None;
    }

    let mut in_desktop_entry = false;
    let mut saw_desktop_entry = false;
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
            let group = &line[1..line.len() - 1];
            if group == "Desktop Entry" {
                in_desktop_entry = true;
                saw_desktop_entry = true;
            } else {
                in_desktop_entry = false;
            }
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        let Some((raw_key, raw_val)) = line.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        // Skip localized keys like Name[fr] so unlocalized canonical fields win.
        if key.contains('[') {
            continue;
        }
        let val = raw_val.trim();

        match key {
            "Type" => entry_type = Some(val),
            "Name" => {
                let unescaped = unescape_desktop_string(val);
                if !unescaped.is_empty() {
                    name = Some(unescaped);
                }
            }
            "Icon" => {
                let unescaped = unescape_desktop_string(val);
                if !unescaped.is_empty() {
                    icon = Some(unescaped);
                }
            }
            "Exec" => {
                if !val.is_empty() {
                    exec = Some(val.to_string());
                }
            }
            "StartupWMClass" => {
                let unescaped = unescape_desktop_string(val);
                if !unescaped.is_empty() {
                    startup_wm_class = Some(unescaped);
                }
            }
            "Categories" => {
                categories = unescape_desktop_string(val)
                    .split(';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            "NoDisplay" => no_display = parse_desktop_bool(val),
            "Hidden" => hidden = parse_desktop_bool(val),
            "Terminal" => terminal = parse_desktop_bool(val),
            _ => {}
        }
    }

    if !saw_desktop_entry || hidden {
        return None;
    }
    if let Some(ty) = entry_type
        && ty != "Application"
    {
        return None;
    }
    let name = name?;

    Some(DesktopEntry {
        desktop_id,
        path: path.to_path_buf(),
        name,
        icon,
        exec,
        startup_wm_class,
        categories,
        no_display,
        terminal,
        source,
    })
}

fn parse_desktop_bool(val: &str) -> bool {
    val.eq_ignore_ascii_case("true")
}

/// Applies Freedesktop `.desktop` string value unescaping (`\s`, `\n`, `\t`, `\r`, `\\`).
/// Unknown escapes keep their backslash intact so `Exec=` quoting escapes survive tokenization.
fn unescape_desktop_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('s') => out.push(' '),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Safely splits a `.desktop` `Exec=` value into argv tokens without invoking a shell.
///
/// Handles desktop string unescaping, double/single quoting, backslash escapes, `%%` -> `%`,
/// and strips Freedesktop field codes (`%f`, `%F`, `%u`, `%U`, `%i`, `%c`, `%k`, and deprecated
/// `%d`, `%D`, `%n`, `%N`, `%v`, `%m`).
pub fn parse_exec_argv(exec: &str) -> Vec<String> {
    let unescaped = unescape_desktop_string(exec.trim());
    let mut argv = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = unescaped.chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            Some('"') => match ch {
                '"' => quote = None,
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                        in_token = true;
                    }
                }
                '%' => handle_percent(&mut chars, &mut current, &mut in_token),
                other => {
                    current.push(other);
                    in_token = true;
                }
            },
            Some('\'') => match ch {
                '\'' => quote = None,
                '%' => handle_percent(&mut chars, &mut current, &mut in_token),
                other => {
                    current.push(other);
                    in_token = true;
                }
            },
            Some(_) => unreachable!(),
            None => match ch {
                c if c.is_whitespace() => {
                    if in_token {
                        argv.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                }
                '"' | '\'' => {
                    quote = Some(ch);
                    // Preserve intentionally empty quoted arguments (e.g. `""`).
                    in_token = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                        in_token = true;
                    }
                }
                '%' => handle_percent(&mut chars, &mut current, &mut in_token),
                other => {
                    current.push(other);
                    in_token = true;
                }
            },
        }
    }

    if in_token {
        argv.push(current);
    }

    argv
}

fn handle_percent<I>(chars: &mut std::iter::Peekable<I>, current: &mut String, in_token: &mut bool)
where
    I: Iterator<Item = char>,
{
    match chars.peek().copied() {
        Some('%') => {
            chars.next();
            current.push('%');
            *in_token = true;
        }
        Some('f' | 'F' | 'u' | 'U' | 'i' | 'c' | 'k' | 'd' | 'D' | 'n' | 'N' | 'v' | 'm') => {
            chars.next();
        }
        _ => {
            current.push('%');
            *in_token = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desktop_entry_and_ignores_actions() {
        let content = r#"
# Comment line
[Desktop Entry]
Type=Application
Name=Thunderbird Mail
Name[fr]=Courrier Thunderbird
Exec=/snap/bin/thunderbird %u
Icon=/snap/thunderbird/current/meta/gui/thunderbird.png
Terminal=false
NoDisplay=false
Categories=Application;Network;Email;
StartupWMClass=thunderbird

[Desktop Action Compose]
Name=Compose New Message
Exec=/snap/bin/thunderbird -compose
Icon=compose-icon
"#;
        let path = Path::new("/var/lib/snapd/desktop/applications/thunderbird_thunderbird.desktop");
        let entry = parse_desktop_str(content, path, DesktopSource::Snap).expect("valid entry");

        assert_eq!(entry.desktop_id, "thunderbird_thunderbird");
        assert_eq!(entry.name, "Thunderbird Mail");
        assert_eq!(
            entry.icon.as_deref(),
            Some("/snap/thunderbird/current/meta/gui/thunderbird.png")
        );
        assert_eq!(entry.exec.as_deref(), Some("/snap/bin/thunderbird %u"));
        assert_eq!(entry.startup_wm_class.as_deref(), Some("thunderbird"));
        assert_eq!(entry.categories, vec!["Application", "Network", "Email"]);
        assert!(!entry.no_display);
        assert!(!entry.terminal);
        assert_eq!(entry.source, DesktopSource::Snap);
    }

    #[test]
    fn rejects_non_application_hidden_and_missing_name() {
        let link = "[Desktop Entry]\nType=Link\nName=Docs\nURL=https://example.com\n";
        assert!(parse_desktop_str(link, Path::new("/tmp/a.desktop"), DesktopSource::System).is_none());

        let hidden = "[Desktop Entry]\nType=Application\nName=Hidden\nHidden=true\n";
        assert!(
            parse_desktop_str(hidden, Path::new("/tmp/b.desktop"), DesktopSource::System).is_none()
        );

        let no_name = "[Desktop Entry]\nType=Application\nExec=foo\n";
        assert!(
            parse_desktop_str(no_name, Path::new("/tmp/c.desktop"), DesktopSource::System).is_none()
        );
    }

    #[test]
    fn enforces_local_flatpak_snap_system_precedence() {
        let make = |id: &str, name: &str, source: DesktopSource| DesktopEntry {
            desktop_id: id.to_string(),
            path: PathBuf::from(format!("/{name}.desktop")),
            name: name.to_string(),
            icon: None,
            exec: None,
            startup_wm_class: Some("SameClass".to_string()),
            categories: Vec::new(),
            no_display: false,
            terminal: false,
            source,
        };

        let index = DesktopIndex::from_entries(vec![
            make("app", "system", DesktopSource::System),
            make("app", "snap", DesktopSource::Snap),
            make("app", "flatpak", DesktopSource::Flatpak),
            make("app", "local", DesktopSource::Local),
            make("pkg", "system-pkg", DesktopSource::System),
            make("pkg", "snap-pkg", DesktopSource::Snap),
            make("flp", "system-flp", DesktopSource::System),
            make("flp", "flatpak-flp", DesktopSource::Flatpak),
        ]);

        assert_eq!(index.get("app").unwrap().name, "local");
        assert_eq!(index.get("app").unwrap().source, DesktopSource::Local);
        assert_eq!(index.get("flp").unwrap().name, "flatpak-flp");
        assert_eq!(index.get("pkg").unwrap().name, "snap-pkg");
        assert_eq!(index.find_by_wm_class("sameclass").unwrap().name, "local");
    }

    #[test]
    fn strips_all_exec_field_codes_and_respects_quotes() {
        let argv = parse_exec_argv(
            r#"/usr/bin/my\ app --flag="hello \"world\"" --pct=100%% %f %F %u %U %i %c %k %d %D %n %N %v %m --url=%u --tail"#,
        );
        assert_eq!(
            argv,
            vec![
                "/usr/bin/my app",
                "--flag=hello \"world\"",
                "--pct=100%",
                "--url=",
                "--tail",
            ]
        );
    }

    #[test]
    fn parses_real_world_snap_and_flatpak_exec_lines() {
        assert_eq!(
            parse_exec_argv("/snap/bin/discord --url -- %u"),
            vec!["/snap/bin/discord", "--url", "--"]
        );
        assert_eq!(
            parse_exec_argv(
                "/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=missioncenter io.missioncenter.MissionCenter"
            ),
            vec![
                "/usr/bin/flatpak",
                "run",
                "--branch=stable",
                "--arch=x86_64",
                "--command=missioncenter",
                "io.missioncenter.MissionCenter",
            ]
        );
        assert_eq!(
            parse_exec_argv("/home/user/.local/bin/app 'single quoted' %U"),
            vec!["/home/user/.local/bin/app", "single quoted"]
        );
    }
}
