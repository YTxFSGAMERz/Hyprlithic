use super::*;

fn default_snap() -> BarSnapshot {
    let mut s = BarSnapshot::default();
    s.globals.bar_open = true;
    s.globals.compositor_supports_bg_effect = true;
    s.globals.compositor_supports_screencopy = true;
    s.datetime.time_str = "11:42 PM".into();
    s.datetime.long_date = "Thu, Dec 31".into();
    s.datetime.month_name = "December".into();
    s.datetime.year = 2026;
    s.datetime.uptime = "2h 14m".into();
    s.resources.ram_used_kb = 8 * 1024 * 1024;
    s.resources.ram_total_kb = 16 * 1024 * 1024;
    s.resources.swap_used_kb = 1024 * 1024;
    s.resources.swap_total_kb = 8 * 1024 * 1024;
    s.resources.cpu_usage = 0.42;
    s.resources.cpu_temp_c = 58.0;
    s.resources.cpu_ghz = 3.8;
    s.resources.igpu_available = true;
    s.resources.igpu_usage = 0.15;
    s.resources.igpu_temp_c = 49.0;
    s.resources.igpu_mem_used_mb = 512.0;
    s.resources.igpu_mem_total_mb = 2048.0;
    s.resources.dgpu_available = true;
    s.resources.dgpu_suspended = true;
    s.battery.available = true;
    s.battery.percentage = 0.85;
    s.battery.is_full = false;
    s.battery.is_plugged_in = false;
    s.battery.energy_rate_w = 11.4;
    s.battery.time_to_empty_s = 7380;
    s
}

#[test]
fn split_hug_corner_style_6_has_3_tabs_height_44_and_tight_blur_regions() {
    let mut ctrl = BarController::default();
    let mut snap = default_snap();
    snap.tray_items.push(TrayItemSnapshot {
        id: "discord".into(),
        title: "Discord".into(),
        tooltip: "Discord".into(),
        icon: "discord".into(),
        pinned: true,
        ..TrayItemSnapshot::default()
    });
    let mon = MonitorLayout::default();
    let frame = ctrl.build_frame(&snap, &mon, 0);

    assert!(frame.visible);
    assert_eq!(ctrl.config.corner_style, CornerStyle::SplitHug);
    assert_eq!(frame.surface_spec.bar_height, 44.0);
    assert_eq!(frame.surface_spec.exclusive_zone, 44);
    assert!(frame.surface_spec.glass_tabs);
    assert_eq!(frame.surface_spec.glass_tier, GlassTier::Tier1ExtBackgroundEffect);
    assert_eq!(frame.surface_spec.blur_regions.len(), 3);
    assert!(frame.surface_spec.blur_regions[0].right() < frame.surface_spec.blur_regions[1].x);
    assert!(frame.surface_spec.blur_regions[1].right() < frame.surface_spec.blur_regions[2].x);
    assert_eq!(frame.surface_spec.namespace, "hyprlithic-bar");
    assert!(!frame.needs_animation_frame);
}

#[test]
fn glass_tier_fallback_order_1_to_2_to_3() {
    assert_eq!(select_glass_tier(true, true, true), GlassTier::Tier1ExtBackgroundEffect);
    assert_eq!(select_glass_tier(true, false, true), GlassTier::Tier2LiquidLensScreencopy);
    assert_eq!(select_glass_tier(true, false, false), GlassTier::Tier3Solid);
    assert_eq!(select_glass_tier(false, true, true), GlassTier::Tier3Solid);
}

#[test]
fn filter_layout_drops_dockto_panel_and_empty_systray() {
    let layout = vec![
        "utilButtons".to_string(),
        "docktoPanel".to_string(),
        "sysTray".to_string(),
        "powerButton".to_string(),
    ];
    assert_eq!(filter_layout(&layout, false), vec!["utilButtons", "powerButton"]);
    assert_eq!(filter_layout(&layout, true), vec!["utilButtons", "sysTray", "powerButton"]);
    assert!(WidgetId::parse("docktoPanel").is_none());
}

#[test]
fn borderless_pills_radii_and_smart_light_glass_ink() {
    let cfg = BarConfig::default();
    let theme = BarTheme::default();
    let r = Rect::new(0.0, 0.0, 100.0, 40.0);
    let first = compute_bar_group_style(&cfg, &theme, "launcherButton", r, 0, 3, false, false, None, None);
    let mid = compute_bar_group_style(&cfg, &theme, "workspaces", r, 1, 3, false, false, None, None);
    let last = compute_bar_group_style(&cfg, &theme, "activeWindow", r, 2, 3, false, false, None, None);
    assert_eq!(first.radii.tl, 16.0);
    assert_eq!(first.radii.tr, 6.0);
    assert_eq!(mid.radii.tl, 6.0);
    assert_eq!(mid.radii.tr, 6.0);
    assert_eq!(last.radii.tl, 6.0);
    assert_eq!(last.radii.tr, 16.0);

    let light = compute_bar_group_style(&cfg, &theme, "clockWidget", r, 0, 1, false, true, None, None);
    assert!(light.content_color_overridden);
    assert_eq!(light.content_color, Rgba::from_hex("#111111").unwrap());
}

#[test]
fn appearance_transparency_formulas_and_hover_fix() {
    let theme = BarTheme::default();
    // Fixed from Appearance.qml bug where colLayer0Hover/Active had alpha=0.
    assert!(theme.col_layer0_hover.a > 0.0);
    assert!(theme.col_layer0_active.a > 0.0);
    assert_eq!(content_transparency(true, 0.57, true), 0.9);
    assert_eq!(content_transparency(false, 0.40, true), 0.6);
    assert_eq!(content_transparency(false, 0.40, false), 0.4);
    assert!(auto_background_transparency(0.65, false) < 0.0);
}

#[test]
fn overlay_layer_carves_corner_open_zones_from_input_mask() {
    let cfg = BarConfig::default();
    let theme = BarTheme::default();
    let mon = MonitorLayout {
        has_fullscreen: true,
        has_special_open: true,
        ..MonitorLayout::default()
    };
    let auto = BarAutoHideState::default();
    let layout = compute_bar_layout(
        &cfg, &theme, &mon, false, false, false, &auto, true, true,
        &[200.0], &[150.0], &[200.0], 0.0, 0.0, None, None,
    );
    assert_eq!(layout.surface_spec.layer, BarLayer::Overlay);
    assert!(layout.surface_spec.input_mask.iter().all(|r| r.x >= cfg.corner_open_width || r.right() <= mon.width - cfg.corner_open_width));
}

#[test]
fn dynamic_island_fixes_all_spec_bar_traps() {
    // 1. Enabled in middleLayout and rightLayout (not just leftLayout).
    let mut cfg = BarConfig::default();
    cfg.layouts.left_layout = vec!["workspaces".into()];
    cfg.layouts.middle_layout = vec!["dynamicIsland".into()];
    assert!(is_dynamic_island_enabled(&cfg));

    let mut di = DynamicIslandState::default();
    let mut snap = default_snap();
    let theme = BarTheme::default();

    // 2. recording_width is explicitly defined & non-zero.
    snap.globals.is_recording = true;
    assert_eq!(
        di.provider_target_width(Some(DiProviderId::Recording), &cfg, &theme, &snap, 0),
        DI_RECORDING_WIDTH
    );
    assert!(DI_RECORDING_WIDTH >= 100.0);

    // 3. Session preempts notification/battery/osd.
    snap.notifications.popups.push(NotificationItem {
        id: 7,
        app_icon: String::new(),
        summary: "Ping".into(),
        body: "Hello".into(),
    });
    di.trigger_battery_alert(BatteryAlertKind::Low, 0);
    snap.globals.osd_open = true;
    snap.globals.di_session_open = true;
    assert_eq!(di.resolve_active_provider(&snap), Some(DiProviderId::Session));
    assert!(di.badge_providers(&snap).is_empty());

    // 4. DiSession keyboard handlers work (Right/Enter/Escape).
    let (acts, close) = di.on_session_key(KeySym::Right, &snap).unwrap();
    assert!(acts.is_empty() && !close);
    assert_eq!(di.session_focused_index, 1);
    let (acts2, close2) = di.on_session_key(KeySym::Enter, &snap).unwrap();
    assert_eq!(acts2, vec![BarAction::SessionSuspend]);
    assert!(close2);

    // 5. DiIdle uses avatar_picture (not avatarPath) with $HOME/.face fallback.
    snap.profile.home_dir = "/home/alex".into();
    assert_eq!(DynamicIslandState::resolved_avatar_source(&snap), "/home/alex/.face");
    snap.profile.avatar_picture = "/home/alex/pic.png".into();
    assert_eq!(DynamicIslandState::resolved_avatar_source(&snap), "/home/alex/pic.png");

    // 6. DiNotifs anchors text right of visible Cookie12Sided fallback badge (no overlap!).
    snap.globals.di_session_open = false;
    let mut nodes = Vec::new();
    let mut hits = Vec::new();
    di.emit(Rect::new(0.0, 0.0, 220.0, 44.0), &cfg, &theme, &snap, false, 0, &mut nodes, &mut hits);
    let badge_right = nodes.iter().find_map(|n| match n {
        DrawNode::MaterialShape { rect, shape: MaterialShapeKind::Cookie12Sided, .. } => Some(rect.right()),
        _ => None,
    }).expect("fallback Cookie12Sided icon");
    let summary_x = nodes.iter().find_map(|n| match n {
        DrawNode::Text { rect, text, .. } if text == "Ping" => Some(rect.x),
        _ => None,
    }).expect("notif summary text");
    assert!(summary_x >= badge_right + 4.0);

    // 7. Notification clock stays wide enough for single-line "11:42 PM" without wrapping.
    assert!(DI_NOTIFICATION_WIDTH >= 260.0);
    let time_rect = nodes.iter().find_map(|n| match n {
        DrawNode::Text { rect, text, .. } if text == "11:42 PM" => Some(*rect),
        _ => None,
    }).expect("notif clock text");
    assert!(time_rect.w >= 64.0, "clock width too narrow: {}", time_rect.w);
}

#[test]
fn preview_fixes_workspaces_snap_systray_fallback_and_clock_padding() {
    let mut ctrl = BarController::default();
    let mut snap = default_snap();
    snap.hypr.active_workspace_id = 4;
    snap.tray_items.push(TrayItemSnapshot {
        id: "discord".into(),
        title: "Discord".into(),
        tooltip: "Discord".into(),
        icon: "discord".into(),
        pinned: true,
        ..TrayItemSnapshot::default()
    });
    let mon = MonitorLayout::default();
    let frame = ctrl.build_frame(&snap, &mon, 0);

    // First frame snaps indicator pill directly onto workspace 4 (no dark-on-dark lag!).
    assert_eq!(ctrl.workspaces.active_index, 3);
    assert_eq!(ctrl.workspaces.indicator_idx1.current, 3.0);
    assert_eq!(ctrl.workspaces.indicator_idx2.current, 3.0);
    let ws4_color = frame.bar_nodes.iter().find_map(|n| match n {
        DrawNode::Text { text, style, .. } if text == "4" => Some(style.color),
        _ => None,
    }).expect("ws 4 text");
    assert_eq!(ws4_color, ctrl.theme.col_on_primary);

    // Unresolved tray icon "discord" emits muted monogram ("D"), never an unresolved Image quad.
    assert!(frame.bar_nodes.iter().any(|n| matches!(n, DrawNode::Text { text, .. } if text == "D")));
    assert!(!frame.bar_nodes.iter().any(|n| matches!(n, DrawNode::Image { source, .. } if source == "discord")));

    // Clock popup header has extra top padding below card inner margin.
    let clock_anchor = ctrl.popup_anchor_for(PopupKind::Clock).expect("clock anchor");
    let group_rect = ctrl.group_rect_for("clockWidget");
    ctrl.tooltip_morph.on_press(&ctrl.config, false, "clock", clock_anchor, group_rect, 10);
    let pf = ctrl.build_frame(&snap, &mon, 20).popup_frame.expect("clock popup");
    let header_y = pf.nodes.iter().find_map(|n| match n {
        DrawNode::Text { rect, text, .. } if text == "December 2026" => Some(rect.y),
        _ => None,
    }).expect("December 2026 header");
    assert!(header_y >= pf.card_rect.y + POPUP_INNER_MARGIN + 5.0);
}

#[test]
fn tooltip_morph_click_to_show_snaps_group_and_fixes_permanent_tooltip() {
    let cfg = BarConfig::default();
    let theme = BarTheme::default();
    let mut tm = TooltipMorphController::default();
    let anchor = Rect::new(800.0, 4.0, 120.0, 36.0);
    let group = Rect::new(792.0, 4.0, 136.0, 36.0);

    // clickToShow: true ignores hover.
    tm.on_hover(&cfg, false, Some("clock"), anchor, Some(group), 10);
    assert!(!tm.is_visible());

    // Pressing opens morph popup and snaps edges + emits 10px concave fillets.
    tm.on_press(&cfg, false, "clock", anchor, Some(group), 20);
    assert!(tm.is_visible());
    let frame = tm
        .compute_surface_geometry(&cfg, &theme, 1920.0, 1080.0, 340.0, 228.0, false, GlassTier::Tier1ExtBackgroundEffect)
        .unwrap();
    assert_eq!(frame.namespace, "hyprlithic-popup-morph");
    assert_eq!(frame.border_width, 0.0);
    assert_eq!(frame.radii.tl, 28.0); // > 30px away from narrow group -> not flattened
    assert!(frame.morph.is_some());

    // Wide group matching card width snaps both sides flat and emits 2x 10px fillets.
    let wide_group = Rect::new(frame.card_rect.x - 12.0, 4.0, frame.card_rect.w + 24.0, 36.0);
    tm.group_rect = Some(wide_group);
    let snapped = tm
        .compute_surface_geometry(&cfg, &theme, 1920.0, 1080.0, 340.0, 228.0, false, GlassTier::Tier1ExtBackgroundEffect)
        .unwrap();
    assert_eq!(snapped.radii.tl, 0.0);
    assert_eq!(snapped.radii.tr, 0.0);
    let fillets = snapped.nodes.iter().filter(|n| matches!(n, DrawNode::ConcaveFillet { .. })).count();
    assert_eq!(fillets, 2);

    // Tooltip fix: hovered alone without extra_visible_condition stays hidden.
    let tip = PopupToolTipState {
        text: "Test".into(),
        hovered: true,
        extra_visible_condition: false,
    };
    assert!(!tip.is_visible());
}

#[test]
fn widget_formatting_and_resources_battery_is_full_fix() {
    let mut snap = default_snap();
    assert_eq!(cpu_sublabel(&snap), "3.8 GHz · 58°C");
    assert_eq!(igpu_sublabel(&snap), "0.5 / 2.0 GB · 49°C");
    assert_eq!(dgpu_sublabel(&snap), "Sleeping");
    assert_eq!(resources_battery_sublabel(&snap), "2h 3m left · 11.4W out");

    snap.battery.is_full = true;
    snap.battery.is_plugged_in = true;
    assert_eq!(resources_battery_sublabel(&snap), "Full · Plugged in");

    assert_eq!(format_bytes(1536.0, "/s"), "1.5 KB/s");
    assert_eq!(format_rate(1536.0, true), "1.5K");
    assert_eq!(format_duration_hm_comma(3720), "1h, 2m");
    assert_eq!(format_duration_mmss(125), "02:05");
    assert_eq!(format_tokens(1_250_000), "1.2M");
    assert_eq!(format_tokens(45_200), "45k");
    assert_eq!(format_kb_as_gb(4 * 1024 * 1024), "4.0 GB");
    assert_eq!(format_ai_reset(3900, 0), "Resets in 1h 5m");
    assert_eq!(humanize_widget_name("networkSpeed"), "Network Speed");
}

#[test]
fn proc_net_dev_sampler_excludes_loopback() {
    let sample1 = "Inter-|   Receive\n lo: 100000 0 0 0 0 0 0 0 100000 0 0 0 0 0 0 0\n wlan0: 1000 0 0 0 0 0 0 0 500 0 0 0 0 0 0 0\n";
    let sample2 = "Inter-|   Receive\n lo: 999999 0 0 0 0 0 0 0 999999 0 0 0 0 0 0 0\n wlan0: 3048 0 0 0 0 0 0 0 1524 0 0 0 0 0 0 0\n";
    let mut s = NetworkSpeedSampler::default();
    s.update_from_proc_net_dev(sample1, 1000);
    s.update_from_proc_net_dev(sample2, 2000);
    assert!((s.download_bps - 2048.0).abs() < 0.01);
    assert!((s.upload_bps - 1024.0).abs() < 0.01);
    assert_eq!(s.downloaded_bytes, 2048.0);
    assert_eq!(s.uploaded_bytes, 1024.0);
}

#[test]
fn systray_menu_submenu_stack_and_workspaces_alt_hit_mapping() {
    let item = TrayItemSnapshot {
        id: "app".into(),
        title: "App".into(),
        tooltip: "App".into(),
        icon: "app".into(),
        pinned: true,
        ..TrayItemSnapshot::default()
    };
    let mut item = item;
    item.menu = vec![TrayMenuNode {
            id: 1,
            label: "More".into(),
            icon: String::new(),
            enabled: true,
            is_separator: false,
            toggle_type: None,
            checked: false,
            children: vec![TrayMenuNode {
                id: 2,
                label: "Nested".into(),
                icon: String::new(),
                enabled: true,
                is_separator: false,
                toggle_type: Some(TrayToggleType::Checkmark),
                checked: true,
                children: vec![],
            }],
        },
    ];
    let mut menu = SysTrayMenuState::default();
    menu.open("app".into(), Rect::new(100.0, 0.0, 20.0, 44.0));
    assert_eq!(menu.current_entries(&item).len(), 1);
    menu.push_submenu(1);
    assert_eq!(menu.current_entries(&item)[0].label, "Nested");
    assert!(menu.pop_submenu());
    assert_eq!(menu.current_entries(&item)[0].label, "More");

    let mut cfg = BarConfig::default();
    cfg.workspaces.style = WorkspaceStyle::Gnome;
    let mut ws = WorkspacesState::default();
    ws.active_index = 1; // slot 1 spans [16..48) with gnomeExtra=16
    assert_eq!(ws.index_at(10.0, &cfg), Some(0));
    assert_eq!(ws.index_at(40.0, &cfg), Some(1));
    assert_eq!(ws.index_at(50.0, &cfg), Some(2));
}

#[test]
fn systray_texture_id_slot_emits_image_and_falls_back_to_monogram() {
    let mut ctrl = BarController::default();
    let mut snap = default_snap();
    snap.tray_items.push(TrayItemSnapshot {
        id: "uploaded".into(),
        title: "Uploaded".into(),
        icon: "unresolved-name".into(),
        icon_rgba: Some(TrayIconRgba { width: 2, height: 2, rgba: vec![255; 16] }),
        texture_id: Some(42),
        pinned: true,
        ..TrayItemSnapshot::default()
    });
    snap.tray_items.push(TrayItemSnapshot {
        id: "zero-tex".into(),
        title: "Zero".into(),
        icon: "unresolved-zero".into(),
        texture_id: Some(0),
        pinned: true,
        ..TrayItemSnapshot::default()
    });
    snap.tray_items.push(TrayItemSnapshot {
        id: "overflow-tex".into(),
        title: "Overflow".into(),
        icon: "unresolved-ov".into(),
        texture_id: Some(99),
        pinned: false,
        ..TrayItemSnapshot::default()
    });

    assert!(snap.tray_items[0].icon_rgba.as_ref().unwrap().is_valid());
    assert!(!TrayIconRgba { width: 2, height: 2, rgba: vec![0; 15] }.is_valid());
    assert!(!TrayIconRgba { width: 0, height: 2, rgba: vec![] }.is_valid());
    assert_eq!(parse_texture_id_source("tex:42"), Some(42));
    assert_eq!(parse_texture_id_source("tex:0"), None);
    assert_eq!(parse_texture_id_source("tex:abc"), None);
    assert_eq!(parse_texture_id_source("discord"), None);
    assert!(is_resolved_image_source("tex:42"));
    assert!(!is_resolved_image_source("tex:0"));

    let mon = MonitorLayout::default();
    let frame = ctrl.build_frame(&snap, &mon, 0);
    // Uploaded texture_id=42 emits DrawNode::Image with "tex:42" (not monogram).
    assert!(frame.bar_nodes.iter().any(|n| matches!(n, DrawNode::Image { source, .. } if source == "tex:42")));
    // texture_id=Some(0) falls back to monogram "Z" (no "tex:0" Image).
    assert!(frame.bar_nodes.iter().any(|n| matches!(n, DrawNode::Text { text, .. } if text == "Z")));
    assert!(!frame.bar_nodes.iter().any(|n| matches!(n, DrawNode::Image { source, .. } if source == "tex:0")));

    // Overflow popup also emits DrawNode::Image with "tex:99".
    let mut ov_nodes = Vec::new();
    let mut ov_hits = Vec::new();
    popups::emit_systray_overflow_popup(
        Rect::new(0.0, 0.0, 68.0, 68.0),
        &ctrl.config,
        &ctrl.theme,
        &snap,
        ctrl.theme.col_on_layer1,
        &mut ov_nodes,
        &mut ov_hits,
    );
    assert!(ov_nodes.iter().any(|n| matches!(n, DrawNode::Image { source, .. } if source == "tex:99")));
}

#[test]
fn split_hug_glass_rects_expand_outward_by_fillets_for_full_44px_body() {
    let base = Rect::new(100.0, 0.0, 200.0, 44.0);
    assert_eq!(
        expand_rect_for_fillets(base, GlassFillets { flare_left: 0.0, flare_right: 23.0, hang_left: 23.0, hang_right: 0.0, edge: Edge::Top }),
        Rect::new(100.0, 0.0, 223.0, 67.0)
    );
    assert_eq!(
        expand_rect_for_fillets(base, GlassFillets { flare_left: 23.0, flare_right: 23.0, hang_left: 0.0, hang_right: 0.0, edge: Edge::Top }),
        Rect::new(77.0, 0.0, 246.0, 44.0)
    );
    assert_eq!(
        expand_rect_for_fillets(base, GlassFillets { flare_left: 23.0, flare_right: 0.0, hang_left: 0.0, hang_right: 23.0, edge: Edge::Bottom }),
        Rect::new(77.0, -23.0, 223.0, 67.0)
    );
    assert_eq!(
        expand_rect_for_fillets(base, GlassFillets { flare_left: 10.0, flare_right: 12.0, hang_left: 8.0, hang_right: 0.0, edge: Edge::Left }),
        Rect::new(100.0, -10.0, 208.0, 66.0)
    );
    assert_eq!(
        expand_rect_for_fillets(base, GlassFillets { flare_left: 10.0, flare_right: 12.0, hang_left: 0.0, hang_right: 8.0, edge: Edge::Right }),
        Rect::new(92.0, -10.0, 208.0, 66.0)
    );

    let mut ctrl = BarController::default();
    let snap = default_snap();
    let mon = MonitorLayout::default();
    let frame = ctrl.build_frame(&snap, &mon, 0);
    let tab_glass: Vec<(Rect, GlassFillets)> = frame
        .bar_nodes
        .iter()
        .filter_map(|n| match n {
            DrawNode::GlassRect { rect, params } if params.fillets.flare_left > 0.0 || params.fillets.flare_right > 0.0 => {
                Some((*rect, params.fillets))
            }
            _ => None,
        })
        .collect();
    assert_eq!(tab_glass.len(), 3);
    // Left tab: full 44px body + 23px hang = 67px height; right flare expands width by 23px.
    let (lr, lf) = tab_glass[0];
    assert_eq!(lf.hang_left, 23.0);
    assert_eq!(lf.flare_right, 23.0);
    assert_eq!(lr.h, 67.0);
    assert_eq!(lr.w, frame.surface_spec.blur_regions[0].w + 23.0);
    // Center tab: flares on both sides, zero hang -> 44px height, +46px width.
    let (cr, cf) = tab_glass[1];
    assert_eq!(cf.flare_left, 23.0);
    assert_eq!(cf.flare_right, 23.0);
    assert_eq!(cr.h, 44.0);
    assert_eq!(cr.x, frame.surface_spec.blur_regions[1].x - 23.0);
    assert_eq!(cr.w, frame.surface_spec.blur_regions[1].w + 46.0);
    // Right tab: left flare + right hang -> 67px height, +23px width.
    let (rr, rf) = tab_glass[2];
    assert_eq!(rf.flare_left, 23.0);
    assert_eq!(rf.hang_right, 23.0);
    assert_eq!(rr.h, 67.0);
    assert_eq!(rr.x, frame.surface_spec.blur_regions[2].x - 23.0);
    assert_eq!(rr.w, frame.surface_spec.blur_regions[2].w + 23.0);
    // HitRegion for BarBackground stays on exact unexpanded pill_rect.
    let bg_hits: Vec<Rect> = frame
        .hits
        .iter()
        .filter(|h| h.target == HitTarget::BarBackground)
        .map(|h| h.rect)
        .collect();
    assert_eq!(bg_hits, frame.surface_spec.blur_regions);
}

#[test]
fn resources_spacing_leaves_split_hug_clearance_and_symbolic_tray_tints() {
    let mut ctrl = BarController::default();
    let snap = default_snap();
    let mon = MonitorLayout::default();
    let frame = ctrl.build_frame(&snap, &mon, 0);

    // Tightened 9-chip Resources keeps clear gap between all 3 Split Hug flare tips at 1920px.
    let tab_glass: Vec<Rect> = frame
        .bar_nodes
        .iter()
        .filter_map(|n| match n {
            DrawNode::GlassRect { rect, params }
                if params.fillets.flare_left > 0.0 || params.fillets.flare_right > 0.0 =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .collect();
    assert_eq!(tab_glass.len(), 3);
    assert!(
        tab_glass[1].x - tab_glass[0].right() >= 40.0,
        "left-center flare gap too tight: {}",
        tab_glass[1].x - tab_glass[0].right()
    );
    assert!(
        tab_glass[2].x - tab_glass[1].right() >= 40.0,
        "center-right flare gap too tight: {}",
        tab_glass[2].x - tab_glass[1].right()
    );
    assert!(resource_value_width(&ctrl.theme) >= 26.0);

    // Symbolic tray icons always emit foreground tint even when `tray.monochrome_icons` is false.
    assert!(is_symbolic_icon_name("/usr/share/icons/breeze/status/22/org.telegram.desktop-symbolic.svg"));
    assert!(is_symbolic_icon_name("network-wired-symbolic"));
    assert!(!is_symbolic_icon_name("discord.png"));
    let tg = TrayItemSnapshot {
        id: "telegram".into(),
        title: "Telegram".into(),
        icon: "/usr/share/icons/breeze/status/22/org.telegram.desktop-symbolic.svg".into(),
        texture_id: Some(77),
        pinned: true,
        ..TrayItemSnapshot::default()
    };
    let mut nodes = Vec::new();
    let fg = ctrl.theme.col_on_layer1;
    widgets_status::emit_systray_icon(Rect::new(0.0, 0.0, 20.0, 20.0), &tg, false, &ctrl.theme, fg, &mut nodes);
    assert!(nodes.iter().any(|n| matches!(
        n,
        DrawNode::Image { source, monochrome: true, tint: Some(c), .. }
            if source == "tex:77" && *c == fg
    )));
}

#[test]
fn controller_click_routes_launcher_power_and_style_editor() {
    let mut ctrl = BarController::default();
    let snap = default_snap();
    let mon = MonitorLayout::default();
    let frame = ctrl.build_frame(&snap, &mon, 0);

    let launcher = frame.hits.iter().find(|h| h.target == HitTarget::LauncherButton).unwrap().rect;
    let acts = ctrl.handle_event(
        BarInputEvent::PointerButton { x: launcher.center_x(), y: launcher.center_y(), button: MouseButton::Left, pressed: true },
        &snap, 10,
    );
    assert_eq!(acts, vec![BarAction::ToggleOverview]);

    let power = frame.hits.iter().find(|h| h.target == HitTarget::PowerButton).unwrap().rect;
    let acts2 = ctrl.handle_event(
        BarInputEvent::PointerButton { x: power.center_x(), y: power.center_y(), button: MouseButton::Left, pressed: true },
        &snap, 20,
    );
    assert_eq!(acts2, vec![BarAction::ToggleSessionScreen]);

    let clock = frame.hits.iter().find(|h| h.target == HitTarget::ClockWidget).unwrap().rect;
    let _ = ctrl.handle_event(
        BarInputEvent::PointerButton { x: clock.center_x(), y: clock.center_y(), button: MouseButton::Right, pressed: true },
        &snap, 30,
    );
    assert!(ctrl.style_editor.open);
    assert_eq!(ctrl.style_editor.widget_name, "clockWidget");
    let frame2 = ctrl.build_frame(&snap, &mon, 35);
    assert!(!frame2.overlay_nodes.is_empty());
}
