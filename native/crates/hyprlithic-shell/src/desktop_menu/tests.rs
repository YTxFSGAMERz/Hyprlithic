use super::*;

#[test]
fn menu_bounds_clamping_all_edges() {
    let mut menu = DesktopMenuState::default();
    menu.open_at(-50.0, -30.0);
    let top_left = menu.build_layout(1920.0, 1080.0);
    assert_eq!(top_left.x, VIEWPORT_MARGIN);
    assert_eq!(top_left.y, VIEWPORT_MARGIN);

    menu.open_at(1900.0, 1060.0);
    let bottom_right = menu.build_layout(1920.0, 1080.0);
    assert!(bottom_right.x + bottom_right.width <= 1920.0 - VIEWPORT_MARGIN + 0.01);
    assert!(bottom_right.y + bottom_right.height <= 1080.0 - VIEWPORT_MARGIN + 0.01);
}

#[test]
fn submenu_flips_left_near_right_edge() {
    let mut menu = DesktopMenuState::default();
    menu.open_at(1600.0, 200.0);
    menu.toggle_submenu(320.0);
    let layout = menu.build_layout(1920.0, 1080.0);
    let (sx, _sy, sw, _sh) = layout.submenu_rect.expect("submenu open");
    assert!(sx < layout.x);
    assert_eq!(sw, SUBMENU_WIDTH);
}

#[test]
fn theme_label_badge_and_actions() {
    let mut menu = DesktopMenuState::default();
    menu.dropshelf_count = 3;
    let entries = menu.entries();
    let has_badge = entries.iter().any(|e| {
        matches!(
            e,
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::OpenDropShelf,
                badge_count: Some(3),
                ..
            }
        )
    });
    assert!(has_badge);

    assert_eq!(
        menu.activate(DesktopMenuItemKind::ToggleTheme),
        Some(DesktopMenuAction::ToggleTheme {
            target_dark_mode: false
        })
    );
    assert!(!menu.dark_mode);
    assert!(menu.entries().iter().any(|e| {
        matches!(
            e,
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::ToggleTheme,
                label,
                ..
            } if label == "Switch to Dark Mode"
        )
    }));
}
