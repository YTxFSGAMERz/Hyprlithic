use super::*;

#[test]
fn overlay_toggle_and_pin_visibility() {
    let mut state = OverlayState::new(1920.0, 1080.0);
    assert!(!state.layout().window_active);

    assert_eq!(state.toggle_overlay(), OverlayAction::UpdateInputMask);
    assert!(state.overlay_open);
    assert!(state.layout().exclusive_keyboard);

    state.open_widget(OverlayToolId::Notes);
    state.toggle_pin(OverlayToolId::Notes);
    assert!(state.has_pinned_widgets());

    state.toggle_overlay();
    let layout = state.layout();
    assert!(layout.window_active);
    assert!(!layout.exclusive_keyboard);
    assert!(layout.on_demand_keyboard);
    assert_eq!(layout.widgets.len(), 1);
    assert_eq!(layout.widgets[0].id, OverlayToolId::Notes);
    assert!(!layout.widgets[0].show_chrome);
}

#[test]
fn drag_resize_center_and_clickthrough_opacity() {
    let mut state = OverlayState::new(1280.0, 720.0);
    state.open_widget(OverlayToolId::Resources);
    state.set_clickthrough_opacity(0.35);

    state.drag_widget(OverlayToolId::Resources, 5000.0, -500.0);
    let f = state.frame(OverlayToolId::Resources);
    assert_eq!(f.y, 0.0);
    assert_eq!(f.x, (1280.0 - f.total_width()).round());

    let orig_w = f.width;
    state.resize_widget(OverlayToolId::Resources, 1, 1, 100.0, 50.0);
    assert_eq!(state.frame(OverlayToolId::Resources).width, orig_w + 100.0);

    state.resize_widget(OverlayToolId::Resources, 1, 1, -9999.0, -9999.0);
    assert_eq!(state.frame(OverlayToolId::Resources).width, 300.0);
    assert_eq!(state.frame(OverlayToolId::Resources).height, 200.0);

    state.center_widget(OverlayToolId::Resources);
    let f = state.frame(OverlayToolId::Resources);
    assert!((f.x - (1280.0 - f.total_width()) / 2.0).abs() <= 1.0);

    state.toggle_pin(OverlayToolId::Resources);
    state.toggle_clickthrough(OverlayToolId::Resources);
    assert_eq!(
        state
            .frame(OverlayToolId::Resources)
            .effective_opacity(false, 0.35),
        0.35
    );
    assert_eq!(
        state
            .frame(OverlayToolId::Resources)
            .effective_opacity(true, 0.35),
        1.0
    );
}

#[test]
fn crosshair_parses_code_and_builds_geometry() {
    let cs = CrosshairState::from_code("c;8;u;00ff88;d;1;z;4;0l;8;0v;4;0g;1;1b;0");
    assert_eq!(cs.resolved_color(), "#00FF88");
    assert!(cs.center_dot);
    assert_eq!(cs.inner_line_length, 8);
    assert_eq!(cs.inner_line_vertical_length, 4);
    assert!(!cs.outer_lines);
    let rects = cs.build_rects();
    assert_eq!(rects.len(), 5);
}

#[test]
fn fps_limiter_validates_and_updates_mangohud_config() {
    let mut fps = FpsLimiterState::default();
    fps.set_input("abc");
    assert!(fps.apply().is_err());
    assert_eq!(fps.status, FpsLimiterStatus::Error);
    assert_eq!(fps.icon_name(), "close");

    fps.set_input("144");
    let (val, argv) = fps.apply().unwrap();
    assert_eq!(val, 144);
    assert_eq!(argv, vec!["pkill", "-SIGUSR2", "mangohud"]);
    assert_eq!(fps.status, FpsLimiterStatus::Success);

    let updated = FpsLimiterState::update_mangohud_config("legacy_layout=0\nfps_limit=60\n", 144);
    assert!(updated.contains("fps_limit=144"));
    assert!(!updated.contains("fps_limit=60"));

    let appended = FpsLimiterState::update_mangohud_config("gpu_stats\n", 120);
    assert_eq!(appended, "gpu_stats\nfps_limit=120\n");
}

#[test]
fn floating_image_clamps_scale_and_computes_size() {
    let mut img = FloatingImageState::default();
    img.set_loaded_dimensions(400, 200);
    img.set_scale(10.0);
    assert_eq!(img.scale_factor, 5.0);
    img.set_scale(0.01);
    assert_eq!(img.scale_factor, 0.1);
    img.set_scale(1.0);
    img.wheel_zoom(120.0);
    assert_eq!(img.scaled_size(), (440.0, 220.0));
}

#[test]
fn notes_extracts_copyable_bullets_and_hides_selected_line() {
    let mut notes = NotesState::default();
    notes.load_content("Todo\n- 4x Slab\n- 1x Boat\nDone");
    let entries = notes.copy_list_entries();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].content, "4x Slab");
    assert_eq!(entries[1].content, "1x Boat");

    notes.set_selection(6, 10);
    let filtered = notes.copy_list_entries();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].content, "1x Boat");
    assert_eq!(notes.copy_entry(2), Some("1x Boat".to_string()));
    assert_eq!(notes.just_copied_line, Some(2));
}

#[test]
fn recorder_builds_shell_free_argv() {
    let mut state = OverlayState::new(1920.0, 1080.0);
    state.toggle_overlay();
    let actions = state.trigger_recorder(RecorderCommand::RecordScreen);
    assert!(!state.overlay_open);
    assert_eq!(actions[0], OverlayAction::CloseOverlay);
    match &actions[1] {
        OverlayAction::RunArgv { argv } => {
            assert_eq!(argv, &vec!["record.sh", "--fullscreen", "--sound"]);
        }
        other => panic!("unexpected action: {other:?}"),
    }
    assert_eq!(
        state
            .recorder
            .build_command_argv(RecorderCommand::ScreenshotFullscreen),
        vec!["grim", "-"]
    );
}

#[test]
fn resources_and_volume_mixer_state() {
    let mut res = ResourcesToolState::default();
    res.push_sample(ResourceTab::Cpu, 0.425);
    assert_eq!(res.active_series().latest_text(), "42.5%");
    res.series[ResourceTab::Dgpu.index()].suspended = true;
    res.select_tab(ResourceTab::Dgpu);
    assert_eq!(res.active_series().max_label(), "Sleeping");
    assert_eq!(ResourcesToolState::format_speed(2_500_000.0), "2.5 MB/s");

    let mut mixer = VolumeMixerState::default();
    mixer.channels.push(AudioChannel {
        id: 42,
        name: "Speakers".to_string(),
        app_name: "Firefox".to_string(),
        is_sink: true,
        volume: 0.5,
        muted: false,
    });
    mixer.channels.push(AudioChannel {
        id: 99,
        name: "Mic".to_string(),
        app_name: "Discord".to_string(),
        is_sink: false,
        volume: 0.8,
        muted: false,
    });
    assert_eq!(mixer.visible_channels().len(), 1);
    assert_eq!(mixer.set_volume(42, 2.0), Some(1.5));
    assert_eq!(mixer.toggle_mute(42), Some(true));
    assert_eq!(
        VolumeMixerState::set_volume_argv(42, 0.75),
        vec!["wpctl", "set-volume", "42", "0.75"]
    );
    assert_eq!(
        VolumeMixerState::toggle_mute_argv(42),
        vec!["wpctl", "set-mute", "42", "toggle"]
    );
}
