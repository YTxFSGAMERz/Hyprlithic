use super::*;

fn sample_state() -> WallpaperSelectorState {
    let mut s = WallpaperSelectorState::default();
    s.columns = 2;
    s.page_size = 4;
    s.local_items = (0..6)
        .map(|i| WallpaperItem {
            id: format!("w{i}"),
            name: format!("wall_{i}.png"),
            path: format!("/walls/wall_{i}.png"),
            thumbnail_path: None,
            resolution: "1920x1080".into(),
            modified_epoch_secs: 1000 + i as u64,
            is_dir: false,
        })
        .collect();
    s.local_items.push(WallpaperItem {
        id: "dir_a".into(),
        name: "Nature".into(),
        path: "/walls/Nature".into(),
        thumbnail_path: None,
        resolution: String::new(),
        modified_epoch_secs: 500,
        is_dir: true,
    });
    s.color_schemes = vec![
        ColorSchemeItem {
            id: "catppuccin".into(),
            name: "Catppuccin".into(),
            palette_hex: vec!["#cba6f7".into(), "#1e1e2e".into()],
            is_dark: true,
        },
        ColorSchemeItem {
            id: "gruvbox".into(),
            name: "Gruvbox".into(),
            palette_hex: vec!["#fabd2f".into(), "#282828".into()],
            is_dark: true,
        },
    ];
    s.presets = vec![PresetItem {
        id: "tahoe".into(),
        name: "Tahoe Glass".into(),
        author: "hyprlithic".into(),
        thumbnail_path: None,
    }];
    s
}

#[test]
fn grid_pagination_and_dirs_first() {
    let mut s = sample_state();
    // 7 items total (1 dir + 6 files), page_size = 4 -> 2 pages.
    assert_eq!(s.total_pages(), 2);
    let page0 = s.build_layout(500.0);
    assert_eq!(page0.cells.len(), 4);
    assert!(page0.cells[0].is_dir);
    assert_eq!(page0.cells[0].label, "Nature");

    s.next_page();
    let page1 = s.build_layout(500.0);
    assert_eq!(page1.page, 1);
    assert_eq!(page1.cells.len(), 3);
}

#[test]
fn directory_history_navigation() {
    let mut s = sample_state();
    s.current_dir = "/walls".into();
    s.navigate_to("/walls/Nature");
    assert_eq!(s.current_dir, "/walls/Nature");
    assert_eq!(s.back_stack, vec!["/walls".to_string()]);

    assert_eq!(
        s.navigate_back(),
        Some(WallpaperSelectorAction::SetDirectory {
            path: "/walls".into()
        })
    );
    assert_eq!(
        s.navigate_forward(),
        Some(WallpaperSelectorAction::SetDirectory {
            path: "/walls/Nature".into()
        })
    );
    assert_eq!(
        s.navigate_up(),
        Some(WallpaperSelectorAction::SetDirectory {
            path: "/walls".into()
        })
    );
}

#[test]
fn sort_filter_dark_mode_and_lock_target() {
    let mut s = sample_state();
    s.set_sort_order(WallpaperSortOrder::Newest);
    let sorted = s.filtered_local_items();
    assert!(sorted[0].is_dir);
    assert_eq!(sorted[1].name, "wall_5.png");

    s.set_filter("wall_3");
    assert_eq!(s.active_item_count(), 1);
    s.target = WallpaperTarget::LockWall;
    assert_eq!(
        s.toggle_dark_mode(),
        WallpaperSelectorAction::SetDarkMode { dark_mode: false }
    );
    assert_eq!(
        s.activate_current(),
        Some(WallpaperSelectorAction::SetWallpaper {
            path: "/walls/wall_3.png".into(),
            dark_mode: false,
            target: WallpaperTarget::LockWall,
        })
    );
    assert_eq!(s.target, WallpaperTarget::Wallpaper);
}

#[test]
fn wallhaven_colors_random_schemes_and_presets() {
    let mut s = sample_state();
    let act = s.select_wallhaven_color("0066cc");
    assert!(matches!(
        act,
        WallpaperSelectorAction::SearchWallhaven { color_group, .. }
        if color_group == "0066cc,0099cc,333399"
    ));

    let rnd = s.select_random();
    assert!(matches!(rnd, Some(WallpaperSelectorAction::SetWallpaper { .. })));

    s.set_source(WallpaperSource::ColorSchemes);
    assert_eq!(
        s.activate_current(),
        Some(WallpaperSelectorAction::ApplyColorScheme {
            id: "catppuccin".into(),
            dark_mode: true,
        })
    );

    s.set_source(WallpaperSource::Presets);
    assert_eq!(
        s.activate_current(),
        Some(WallpaperSelectorAction::ApplyPreset { id: "tahoe".into() })
    );
}
