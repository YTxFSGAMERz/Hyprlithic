use super::*;

fn sample_state() -> OverviewState {
    let mut state = OverviewState::default();
    state.windows = vec![
        OverviewWindow {
            address: "0xaaa".into(),
            workspace_id: 1,
            title: "Kitty".into(),
            class: "kitty".into(),
            x: 20.0,
            y: 60.0,
            w: 900.0,
            h: 980.0,
            floating: false,
            fullscreen: false,
            monitor_id: 0,
        },
        OverviewWindow {
            address: "0xbbb".into(),
            workspace_id: 2,
            title: "Firefox".into(),
            class: "firefox".into(),
            x: 0.0,
            y: 44.0,
            w: 1920.0,
            h: 1036.0,
            floating: false,
            fullscreen: false,
            monitor_id: 0,
        },
    ];
    state.search_index.apps = vec![
        AppEntry {
            desktop_id: "firefox".into(),
            name: "Firefox".into(),
            generic_name: "Web Browser".into(),
            comment: "Browse the Web".into(),
            exec: "firefox".into(),
            icon: "firefox".into(),
            keywords: vec!["browser".into(), "internet".into()],
            launch_count: 5,
        },
        AppEntry {
            desktop_id: "file-roller".into(),
            name: "File Roller".into(),
            generic_name: "Archive Manager".into(),
            comment: "Open archives".into(),
            exec: "file-roller".into(),
            icon: "archive".into(),
            keywords: vec!["zip".into()],
            launch_count: 0,
        },
    ];
    state.search_index.cliphist = vec![
        CliphistEntry::parse_line("42\thello world").unwrap(),
        CliphistEntry::parse_line("43\tfile:///home/user/Pictures/wall.png").unwrap(),
        CliphistEntry::parse_line("44\t[[ binary data 120 KiB png ]]").unwrap(),
    ];
    state.search_index.emojis = vec![
        EmojiEntry {
            glyph: "🔥".into(),
            name: "fire".into(),
            category: "Symbols".into(),
            keywords: vec!["hot".into(), "flame".into()],
        },
        EmojiEntry {
            glyph: "🚀".into(),
            name: "rocket".into(),
            category: "Travel".into(),
            keywords: vec!["launch".into(), "space".into()],
        },
    ];
    state.search_index.webapps = vec![WebappEntry {
        id: "github".into(),
        name: "GitHub".into(),
        url: "https://github.com".into(),
        icon: "code".into(),
        keywords: vec!["git".into()],
    }];
    state.search_index.symbols = vec![
        MaterialSymbolEntry {
            name: "wallpaper".into(),
            tags: vec!["background".into(), "image".into()],
        },
        MaterialSymbolEntry {
            name: "wifi".into(),
            tags: vec!["network".into()],
        },
    ];
    state
}

#[test]
fn workspace_grid_math_and_group_clamping() {
    let mut state = sample_state();
    assert_eq!(state.workspaces_shown(), 10);
    assert_eq!(state.workspace_in_cell(0, 0), 1);
    assert_eq!(state.workspace_in_cell(1, 4), 10);
    assert_eq!(state.workspace_row(7), 1);
    assert_eq!(state.workspace_col(7), 1);

    // Lock-screen temp workspace must clamp to 1..=100.
    state.active_workspace_id = 2_147_483_647;
    assert_eq!(state.effective_active_workspace_id(), 100);
    assert_eq!(state.workspace_group(), 9);
}

#[test]
fn drag_window_between_workspaces_emits_move() {
    let mut state = sample_state();
    assert!(state.begin_drag("0xaaa"));
    state.hover_drag_workspace(Some(4));
    let action = state.end_drag(false);
    assert_eq!(
        action,
        Some(OverviewAction::MoveWindow {
            address: "0xaaa".into(),
            target_workspace: 4,
            follow: false,
        })
    );
    assert_eq!(state.windows[0].workspace_id, 4);

    assert_eq!(
        state.close_window("0xbbb"),
        OverviewAction::CloseWindow {
            address: "0xbbb".into()
        }
    );
    assert_eq!(state.windows.len(), 1);
}

#[test]
fn app_search_ranking_prefers_prefix_and_recency() {
    let mut state = sample_state();
    state.set_query("fi");
    let app_titles: Vec<&str> = state
        .cached_results
        .iter()
        .filter_map(|r| match r.kind {
            SearchResultKind::App { .. } => Some(r.title.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(app_titles, vec!["Firefox", "File Roller"]);
}

#[test]
fn calculator_and_unit_conversions() {
    assert_eq!(eval_math("2 + 3 * 4"), Some(14.0));
    assert_eq!(eval_math("(2 + 3) ^ 2"), Some(25.0));
    assert_eq!(eval_math("sqrt(144) + abs(-3)"), Some(15.0));
    assert_eq!(eval_math("10 / 0"), None);

    assert_eq!(try_unit_conversion("0 c to f").as_deref(), Some("32 °F"));
    assert_eq!(try_unit_conversion("100 c in f").as_deref(), Some("212 °F"));
    assert_eq!(try_unit_conversion("2 gb to mb").as_deref(), Some("2000 MB"));
    assert_eq!(try_unit_conversion("1 km to m").as_deref(), Some("1000 m"));
}

#[test]
fn cliphist_emoji_symbol_and_webapp_filtering() {
    let mut state = sample_state();

    state.toggle_clipboard();
    assert!(state.open);
    assert_eq!(state.cached_results.len(), 3);
    state.set_query(";wall");
    assert_eq!(state.cached_results.len(), 1);
    assert!(matches!(
        state.cached_results[0].kind,
        SearchResultKind::Clipboard {
            is_file_uri: true,
            ..
        }
    ));

    state.toggle_emojis();
    state.set_query(":flame");
    assert_eq!(state.cached_results.len(), 1);
    assert_eq!(
        state.activate_selected(),
        Some(OverviewAction::CopyText { text: "🔥".into() })
    );
    assert_eq!(state.search_index.recent_emojis, vec!["🔥".to_string()]);

    state.toggle_symbols();
    state.set_query("!net");
    assert_eq!(state.cached_results.len(), 1);
    assert_eq!(
        state.activate_selected(),
        Some(OverviewAction::CopyText {
            text: "wifi".into()
        })
    );

    state.open = true;
    state.set_query("github");
    assert!(state
        .cached_results
        .iter()
        .any(|r| matches!(&r.kind, SearchResultKind::Webapp { id, .. } if id == "github")));
}
