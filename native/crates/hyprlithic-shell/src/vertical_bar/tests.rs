use super::*;

#[test]
fn filters_empty_tray_and_computes_vertical_layout() {
    let mut vb = VerticalBarState::default();
    let layout = vb.layout(1080.0);
    assert_eq!(layout.edge, VerticalBarEdge::Left);
    assert!(layout.visible);
    assert!(!layout.center_only);
    assert!(layout.has_power_button);
    // sysTray hidden when tray_count == 0
    assert!(layout.bottom_slots.iter().all(|s| s.name != "sysTray"));

    vb.tray_count = 3;
    let layout2 = vb.layout(1080.0);
    assert!(layout2.bottom_slots.iter().any(|s| s.name == "sysTray"));
    assert_eq!(layout2.workspaces.len(), 5);
    assert_eq!(layout2.resources.len(), 2);
}

#[test]
fn right_edge_material_pills_and_autohide_exclusive_zone() {
    let mut vb = VerticalBarState {
        edge: VerticalBarEdge::Right,
        corner_style: VerticalCornerStyle::Material,
        auto_hide: true,
        push_windows: true,
        ..Default::default()
    };
    assert_eq!(vb.exclusive_zone(), 0.0);
    vb.hovered = true;
    assert_eq!(vb.exclusive_zone(), DEFAULT_BAR_WIDTH + DEFAULT_GAPS_OUT);

    assert!(vb.should_paint_material_pill("resources"));
    assert!(!vb.should_paint_material_pill("workspaces"));
    assert!(!vb.should_paint_material_pill("powerButton"));

    vb.top_widgets.clear();
    vb.bottom_widgets.clear();
    vb.corner_style = VerticalCornerStyle::Hug;
    assert!(vb.layout(1080.0).center_only);
}
