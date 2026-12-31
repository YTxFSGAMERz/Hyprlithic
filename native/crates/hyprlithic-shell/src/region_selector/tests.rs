use super::*;

#[test]
fn drag_normalizes_and_formats_slurp_geometry() {
    let mut rs = RegionSelectorState::default();
    rs.region_screenshot();
    assert!(rs.open);
    rs.begin_drag(500.0, 400.0);
    rs.update_pointer(100.0, 150.0);
    rs.end_drag(100.0, 150.0);

    let sel = rs.selection.expect("selection should be set");
    assert_eq!(sel.to_slurp_geometry(), "100,150 400x250");
    assert_eq!(
        rs.confirm(),
        RegionSelectorAction::RunPipeline {
            steps: vec![
                vec!["grim", "-g", "100,150 400x250", "-"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                vec!["wl-copy", "--type", "image/png"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
            ]
        }
    );
    assert!(!rs.open);
}

#[test]
fn window_snap_prefers_window_over_output() {
    let mut rs = RegionSelectorState::default();
    rs.set_snap_targets(vec![
        SnapTarget {
            label: "DP-1".to_string(),
            is_output: true,
            rect: RegionRect { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 },
        },
        SnapTarget {
            label: "kitty".to_string(),
            is_output: false,
            rect: RegionRect { x: 100.0, y: 100.0, width: 800.0, height: 600.0 },
        },
    ]);
    rs.region_ocr();
    rs.update_pointer(200.0, 200.0);
    assert_eq!(rs.hovered_target.as_ref().unwrap().label, "kitty");
    rs.begin_drag(200.0, 200.0);
    rs.end_drag(200.0, 200.0);

    match rs.confirm() {
        RegionSelectorAction::RunPipeline { steps } => {
            assert_eq!(steps[0][0], "grim");
            assert_eq!(steps[1][0], "tesseract");
            assert_eq!(steps[1][2], "stdout");
            assert_eq!(steps[1][3], "-l");
            assert_eq!(steps[1][4], "eng");
        }
        other => panic!("unexpected action: {other:?}"),
    }
}

#[test]
fn search_record_and_cancel_entrypoints() {
    let mut rs = RegionSelectorState::default();
    rs.use_circle_for_search = true;
    rs.region_search();
    assert_eq!(rs.action, SnipAction::Search);
    assert_eq!(rs.mode, SelectionMode::Circle);
    rs.begin_drag(10.0, 20.0);
    rs.end_drag(210.0, 220.0);
    assert!(matches!(
        rs.confirm(),
        RegionSelectorAction::OpenGoogleLens { .. }
    ));

    rs.region_record_with_sound();
    assert!(rs.system_audio);
    assert_eq!(rs.mode, SelectionMode::RectCorners);
    rs.set_mode(SelectionMode::Circle);
    assert_eq!(rs.mode, SelectionMode::RectCorners);
    rs.begin_drag(0.0, 0.0);
    rs.end_drag(640.0, 480.0);
    match rs.confirm() {
        RegionSelectorAction::RunPipeline { steps } => {
            assert_eq!(steps[0][0], "wf-recorder");
            assert!(steps[0].contains(&"--audio".to_string()));
        }
        other => panic!("unexpected action: {other:?}"),
    }

    rs.region_screenshot();
    assert_eq!(rs.cancel(), RegionSelectorAction::Cancel);
    assert!(!rs.open);
    assert_eq!(slurp_argv(Some("%x,%y %wx%h")), vec!["slurp", "-f", "%x,%y %wx%h"]);
}
