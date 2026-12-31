use hyprlithic_ui::*;

fn leaf(id: u64, w: Dim, h: Dim) -> LayoutNode {
    LayoutNode::new(
        NodeId(id),
        LayoutStyle {
            kind: LayoutKind::Leaf,
            width: w,
            height: h,
            ..Default::default()
        },
        vec![],
    )
}

#[test]
fn theme_formulas_and_smart_light_glass_contrast() {
    // Quadratic autoBackgroundTransparency exact checkpoints.
    let dark_0 = auto_background_transparency(0.0, true);
    assert!((dark_0 - 0.22).abs() < 1e-4, "expected clamp 0.22, got {dark_0}");
    let dark_mid = auto_background_transparency(0.5, true);
    let expected_mid = 0.5768 * 0.25 - 0.759 * 0.5 + 0.2896; // 0.0543
    assert!((dark_mid - expected_mid).abs() < 1e-4);
    let light_hi = auto_background_transparency(1.0, false);
    assert!(light_hi < 0.0, "light mode subtracts 0.12 and can go negative");

    // Active config.json defaults: SplitHug (6), Pills, Morph, glass enabled.
    let tokens = AppearanceTokens::default();
    assert_eq!(tokens.corner_style, CornerStyle::SplitHug);
    assert_eq!(tokens.borderless, BorderlessMode::Pills);
    assert_eq!(tokens.tooltip_style, TooltipStyle::Morph);
    assert_eq!(tokens.sizes.bar_height_for(CornerStyle::SplitHug), 44.0);
    assert_eq!(
        tokens
            .sizes
            .exclusive_zone_for(CornerStyle::SplitHug, false, false, false),
        44.0
    );
    // contentTransparency parity: max(0.6, 0.9) = 0.9 when automatic == true.
    assert!((tokens.content_transparency - 0.9).abs() < 1e-5);
    // Fixed Appearance.qml bug: colLayer0Hover/Active must NOT have alpha == 0.
    assert!(tokens.colors.layer0_hover.a > 0.05);
    assert!(tokens.colors.layer0_active.a > 0.05);

    // Light-mode smart glass bar text override -> #111111.
    let mut light_tokens = AppearanceTokens::build(
        M3Colors::light_default(),
        GlassConfig::default(),
        TransparencyConfig::default(),
        true,
        true,
        ThemeMode::Smart,
        UiBackground::Themed,
        CornerStyle::SplitHug,
        BorderlessMode::Pills,
        TooltipStyle::Morph,
        true,
        0.5,
        true,
    );
    let (bar_fg, bar_overridden) = light_tokens.resolve_bar_content_color(None);
    assert!(bar_overridden);
    assert_eq!(bar_fg.to_hex(), "#111111");

    // Popup contrast with captured window in light mode -> #FFFFFF / #D0D0D8.
    let (pop_fg, pop_var) = light_tokens.resolve_popup_text_colors(true);
    assert_eq!(pop_fg.to_hex(), "#ffffff");
    assert_eq!(pop_var.to_hex(), "#d0d0d8");

    // Per-widget override supersedes smart light-glass #111111.
    let (ov_fg, ov_flag) = light_tokens.resolve_bar_content_color(Some("primary"));
    assert!(ov_flag);
    assert_eq!(ov_fg, light_tokens.colors.on_primary);
    light_tokens.wallpaper_is_light = false;
    let (_, dark_wall_flag) = light_tokens.resolve_bar_content_color(None);
    assert!(!dark_wall_flag);
}

#[test]
fn m3_expressive_splines_and_zero_idle_settle() {
    // Expressive spatial curves MUST overshoot past 1.0 (characteristic M3 bounce).
    let peak_fast = (0..=100)
        .map(|i| EasingCurve::EXPRESSIVE_FAST_SPATIAL.eval(i as f32 / 100.0))
        .fold(0.0_f32, f32::max);
    assert!(peak_fast > 1.05, "expressiveFastSpatial must overshoot, got {peak_fast}");

    let peak_default = (0..=100)
        .map(|i| EasingCurve::EXPRESSIVE_DEFAULT_SPATIAL.eval(i as f32 / 100.0))
        .fold(0.0_f32, f32::max);
    assert!(peak_default > 1.01, "expressiveDefaultSpatial must overshoot, got {peak_default}");

    let peak_slow = (0..=100)
        .map(|i| EasingCurve::EXPRESSIVE_SLOW_SPATIAL.eval(i as f32 / 100.0))
        .fold(0.0_f32, f32::max);
    assert!(peak_slow > 1.01);

    // Exact endpoints across all curves.
    let all = [
        EasingCurve::EXPRESSIVE_FAST_SPATIAL,
        EasingCurve::EXPRESSIVE_DEFAULT_SPATIAL,
        EasingCurve::EXPRESSIVE_SLOW_SPATIAL,
        EasingCurve::EXPRESSIVE_EFFECTS,
        EasingCurve::Emphasized,
        EasingCurve::EmphasizedFirstHalf,
        EasingCurve::EmphasizedLastHalf,
        EasingCurve::EMPHASIZED_ACCEL,
        EasingCurve::EMPHASIZED_DECEL,
        EasingCurve::STANDARD,
        EasingCurve::STANDARD_ACCEL,
        EasingCurve::STANDARD_DECEL,
        EasingCurve::OutExpo,
    ];
    for c in all {
        assert_eq!(c.eval(0.0), 0.0);
        assert_eq!(c.eval(1.0), 1.0);
    }

    // Spring + SettleTracker stop requesting frames at rest (0 idle CPU ticks).
    let mut spring = Spring::new(0.0, SpringParams::EXPRESSIVE_FAST);
    let mut tracker = SettleTracker::new();
    spring.set_target(100.0, false);
    assert!(spring.is_active());

    let mut frames = 0;
    while frames < 240 {
        tracker.begin_frame();
        let active = spring.advance(1.0 / 60.0);
        tracker.record(active);
        if !tracker.maybe_schedule_frame() {
            break;
        }
        frames += 1;
    }
    assert!(spring.is_settled());
    assert!((spring.value - 100.0).abs() < 1e-3);
    assert!(!tracker.needs_frame());
    let emitted = tracker.frame_requests_emitted;
    tracker.begin_frame();
    tracker.record(spring.advance(1.0 / 60.0));
    assert!(!tracker.maybe_schedule_frame());
    assert_eq!(tracker.frame_requests_emitted, emitted, "zero extra ticks at rest");

    // ScalarTween respects reduce_motion instantaneously.
    let mut tw = ScalarTween::new(0.0, MotionPreset::EXPRESSIVE_DEFAULT_SPATIAL);
    tw.set_target(50.0, MotionPreset::EXPRESSIVE_DEFAULT_SPATIAL, true);
    assert!(!tw.is_active());
    assert_eq!(tw.value, 50.0);
}

#[test]
fn layout_flexbox_stack_grid_scroll_and_text() {
    let measurer = MockTextMeasurer::default();

    // Flexbox row with grow + shrink + gap + padding.
    let mut a = leaf(2, Dim::Px(40.0), Dim::Px(20.0));
    let mut b = leaf(3, Dim::Px(40.0), Dim::Px(20.0));
    b.style.flex_grow = 1.0;
    let mut c = leaf(4, Dim::Px(40.0), Dim::Px(20.0));
    c.style.flex_grow = 2.0;
    let row = LayoutNode::new(
        NodeId(1),
        LayoutStyle {
            kind: LayoutKind::Flex(FlexStyle {
                direction: FlexDirection::Row,
                align: AlignItems::Center,
                gap: 10.0,
                ..Default::default()
            }),
            width: Dim::Px(260.0),
            height: Dim::Px(44.0),
            padding: Edges::xy(10.0, 0.0),
            ..Default::default()
        },
        vec![a, b, c],
    );
    let tree = compute_layout(&row, 0.0, 0.0, Constraints::tight(260.0, 44.0), &measurer);
    // inner_w = 240; gaps = 20; base = 120; remaining = 100 -> b += 33.33, c += 66.67.
    let rb = tree.get(NodeId(3)).unwrap();
    let rc = tree.get(NodeId(4)).unwrap();
    assert!((rb.w - (40.0 + 100.0 / 3.0)).abs() < 0.1);
    assert!((rc.w - (40.0 + 200.0 / 3.0)).abs() < 0.1);
    assert!((rb.center_y() - 22.0).abs() < 0.1);

    // Flex wrap wraps third item onto a second row.
    a = leaf(11, Dim::Px(80.0), Dim::Px(20.0));
    let wrap_row = LayoutNode::new(
        NodeId(10),
        LayoutStyle {
            kind: LayoutKind::Flex(FlexStyle {
                direction: FlexDirection::Row,
                wrap: FlexWrap::Wrap,
                gap: 8.0,
                row_gap: 6.0,
                ..Default::default()
            }),
            width: Dim::Px(170.0),
            ..Default::default()
        },
        vec![a, leaf(12, Dim::Px(80.0), Dim::Px(20.0)), leaf(13, Dim::Px(80.0), Dim::Px(20.0))],
    );
    let wt = compute_layout(&wrap_row, 0.0, 0.0, Constraints::loose(170.0, 200.0), &measurer);
    assert!((wt.get(NodeId(13)).unwrap().y - 26.0).abs() < 0.1);

    // Grid 2x3 (WeatherPopup card grid) + Stack anchor fill/center.
    let grid = LayoutNode::new(
        NodeId(20),
        LayoutStyle {
            kind: LayoutKind::Grid(GridStyle {
                columns: 2,
                column_gap: 8.0,
                row_gap: 8.0,
                fixed_row_height: Some(50.0),
            }),
            width: Dim::Px(308.0),
            ..Default::default()
        },
        (21..=26).map(|id| leaf(id, Dim::Auto, Dim::Px(50.0))).collect(),
    );
    let gt = compute_layout(&grid, 0.0, 0.0, Constraints::loose(308.0, 400.0), &measurer);
    assert!((gt.get(NodeId(21)).unwrap().w - 150.0).abs() < 0.1);
    assert!((gt.get(NodeId(22)).unwrap().x - 158.0).abs() < 0.1);
    assert!((gt.get(NodeId(23)).unwrap().y - 58.0).abs() < 0.1);

    let mut centered = leaf(31, Dim::Px(40.0), Dim::Px(20.0));
    centered.style.anchor = Some(Anchor::CENTER);
    let mut filled = leaf(32, Dim::Auto, Dim::Auto);
    filled.style.anchor = Some(Anchor::FILL);
    let stack = LayoutNode::new(
        NodeId(30),
        LayoutStyle {
            kind: LayoutKind::Stack,
            width: Dim::Px(100.0),
            height: Dim::Px(60.0),
            ..Default::default()
        },
        vec![filled, centered],
    );
    let st = compute_layout(&stack, 0.0, 0.0, Constraints::tight(100.0, 60.0), &measurer);
    assert_eq!(st.get(NodeId(32)).unwrap(), Rect::new(0.0, 0.0, 100.0, 60.0));
    assert_eq!(st.get(NodeId(31)).unwrap(), Rect::new(30.0, 20.0, 40.0, 20.0));

    // ScrollView viewport offset & content height + wrapped text measurement.
    let scroll = LayoutNode::new(
        NodeId(40),
        LayoutStyle {
            kind: LayoutKind::Scroll(ScrollViewport {
                scroll_y: 25.0,
                vertical: true,
                ..Default::default()
            }),
            width: Dim::Px(120.0),
            height: Dim::Px(60.0),
            ..Default::default()
        },
        vec![
            leaf(41, Dim::Auto, Dim::Px(50.0)),
            leaf(42, Dim::Auto, Dim::Px(50.0)),
        ],
    );
    let sct = compute_layout(&scroll, 0.0, 0.0, Constraints::tight(120.0, 60.0), &measurer);
    assert_eq!(sct.content_size(NodeId(40)).unwrap().h, 100.0);
    assert_eq!(sct.get(NodeId(41)).unwrap().y, -25.0);
    assert_eq!(sct.get(NodeId(42)).unwrap().y, 25.0);

    let txt = TextMeasureRequest::new("hello world hello world", "Google Sans Flex", 14.0);
    let mut wrapped_req = txt.clone();
    wrapped_req.max_width = Some(60.0);
    assert!(measurer.measure(&wrapped_req).h > measurer.measure(&txt).h);
}

#[test]
fn corner_style_6_split_hug_tabs_and_glass_mask_regions() {
    let tokens = AppearanceTokens::default();
    let tabs = SplitHugTabs::compute(&tokens, 1920.0, 300.0, 240.0, 320.0, Edge::Top);
    assert_eq!(tabs.bar_height, 44.0);
    assert_eq!(tabs.exclusive_zone, 44.0);
    assert_eq!(tabs.screen_rounding, 23.0);

    let left = tabs.left.unwrap();
    let center = tabs.center.unwrap();
    let right = tabs.right.unwrap();
    assert_eq!(left.rect, Rect::new(0.0, 0.0, 316.0, 44.0));
    assert_eq!(left.radii, CornerRadii::new(0.0, 0.0, 23.0, 0.0));
    assert_eq!(left.fillets.flares, [0.0, 23.0]);
    assert_eq!(left.fillets.hangs, [23.0, 0.0]);

    assert_eq!(center.rect.w, 256.0);
    assert!((center.rect.center_x() - 960.0).abs() < 1e-3);
    assert_eq!(center.radii, CornerRadii::new(0.0, 0.0, 23.0, 23.0));
    assert_eq!(center.fillets.flares, [23.0, 23.0]);

    assert_eq!(right.rect.x, 1920.0 - 336.0);
    assert_eq!(right.radii, CornerRadii::new(0.0, 0.0, 0.0, 23.0));
    assert_eq!(right.fillets.flares, [23.0, 0.0]);

    // Glass regions MUST cover ONLY the 3 tabs (no empty gap blurring across 1920 px).
    let mut b = SceneBuilder::new(Rect::new(0.0, 0.0, 1920.0, 1080.0));
    tabs.emit(&mut b, &tokens, GlassTier::ExtBackgroundEffect);
    let scene = b.build();
    assert_eq!(scene.glass_regions.len(), 3);
    assert!(!scene.glass_regions[0].rect.contains_point(600.0, 10.0));
    assert!(!scene.glass_regions[1].rect.contains_point(600.0, 10.0));
    assert!(!scene.glass_regions[2].rect.contains_point(600.0, 10.0));
    assert_eq!(scene.blur_region_rects().len(), 3);

    // borderless: "pills" radii inside a 3-widget section.
    let g0 = BarGroup::new(NodeId(1), "launcherButton", 0, 3);
    let g1 = BarGroup::new(NodeId(2), "workspaces", 1, 3);
    let g2 = BarGroup::new(NodeId(3), "activeWindow", 2, 3);
    assert_eq!(g0.compute_radii(&tokens, 40.0), CornerRadii::new(20.0, 6.0, 6.0, 20.0));
    assert_eq!(g1.compute_radii(&tokens, 40.0), CornerRadii::uniform(6.0));
    assert_eq!(g2.compute_radii(&tokens, 40.0), CornerRadii::new(6.0, 20.0, 20.0, 6.0));
    assert_eq!(BarGroup::section_spacing(CornerStyle::SplitHug, BorderlessMode::Pills), 2.0);
    assert_eq!(BarGroup::section_spacing(CornerStyle::SplitHug, BorderlessMode::Segmented), -1.0);
    assert_eq!(BarGroup::section_spacing(CornerStyle::SplitHug, BorderlessMode::Transparent), -7.0);

    // Scene damage diff returns empty when unchanged.
    assert!(scene.diff_damage(&scene).is_empty());
}

#[test]
fn hit_testing_ripple_tooltip_morph_and_extra_visible_fix() {
    let tokens = AppearanceTokens::default();
    let mut b = SceneBuilder::new(Rect::new(0.0, 0.0, 800.0, 600.0));

    // Rounded button at (100, 100, 80, 40) with 20 px radius.
    let btn = RippleButton::new(NodeId(10), "OK", &tokens);
    let mut btn_pill = btn.clone();
    btn_pill.button_radius = 20.0;
    btn_pill.emit(&mut b, &tokens, Rect::new(100.0, 100.0, 80.0, 40.0), GlassTier::Solid);

    // Higher z-layer overlay covers (140, 120) only.
    b.set_layer(ZLayer::Overlay);
    b.push_node(
        Some(NodeId(20)),
        Rect::new(135.0, 115.0, 15.0, 15.0),
        Primitive::SolidRect {
            radii: CornerRadii::ZERO,
            color: Color::WHITE,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            fillets: ConcaveFillets::default(),
        },
        Some(HitMeta {
            id: NodeId(20),
            radii: CornerRadii::ZERO,
            cursor: CursorShape::Pointer,
            focusable: true,
            consumes_pointer: true,
            accepts_wheel: false,
        }),
    );
    let scene = b.build();

    // Rounded corner exterior misses!
    assert!(hit_test(&scene, Point::new(101.0, 101.0)).is_none());
    // Center of overlay wins over underlying button.
    assert_eq!(hit_test(&scene, Point::new(140.0, 120.0)).unwrap().node_id, NodeId(20));
    // Left side of button hits button.
    assert_eq!(hit_test(&scene, Point::new(120.0, 120.0)).unwrap().node_id, NodeId(10));

    // Ripple expands and settles cleanly to inactive after release.
    let mut tracker = InteractionTracker::new();
    let press = InputEvent::PointerButton {
        pos: Point::new(120.0, 120.0),
        button: PointerButton::Left,
        pressed: true,
    };
    let release = InputEvent::PointerButton {
        pos: Point::new(120.0, 120.0),
        button: PointerButton::Left,
        pressed: false,
    };
    tracker.handle_event(&scene, &press);
    assert!(tracker.ripple.is_some());
    assert!(tracker.advance(0.1, false));
    let r_mid = tracker.ripple.unwrap().1.radius;
    assert!(r_mid > 0.0);
    let actions = tracker.handle_event(&scene, &release);
    assert!(actions.contains(&UiAction::Clicked {
        id: NodeId(10),
        button: PointerButton::Left,
        local_pos: Point::new(20.0, 20.0),
    }));
    // Advance past 2 * 1.2s fade duration -> ripple removed (0 idle ticks).
    for _ in 0..30 {
        tracker.advance(0.1, false);
    }
    assert!(tracker.ripple.is_none());

    // Keyboard focus ring visible only via Tab, not mouse click.
    tracker.handle_event(
        &scene,
        &InputEvent::KeyPress {
            keysym: keysym::TAB,
            text: String::new(),
            mods: Modifiers::default(),
        },
    );
    assert!(tracker.focus.ring_visible);

    // StyledToolTip morph geometry & extraVisibleCondition trap fix.
    let mut popup = TooltipMorph::new(NodeId(99), TooltipStyle::Morph, false);
    // Not hovering -> MUST stay hidden (fixes Quickshell MouseArea trap!).
    assert!(!popup.state.should_show());
    popup.state.on_target_hover(true, false);
    assert!(popup.state.should_show());
    popup.state.set_extra_visible(false, false);
    assert!(!popup.state.should_show());
    popup.state.set_extra_visible(true, false);
    popup.state.on_target_hover(true, false);

    // Advance past 90ms content delay and 50ms group sync.
    for _ in 0..40 {
        popup.state.advance(1.0 / 60.0, false);
    }
    assert!(popup.state.is_group_synced());
    assert!((popup.state.content_opacity.value - 1.0).abs() < 0.02);

    let mut pb = SceneBuilder::new(Rect::new(0.0, 0.0, 1920.0, 1080.0));
    let morph = popup
        .emit(
            &mut pb,
            &tokens,
            Edge::Top,
            Rect::new(800.0, 0.0, 100.0, 40.0),
            260.0,
            180.0,
            GlassTier::ExtBackgroundEffect,
        )
        .expect("morph geometry must exist");
    // Card (276) wider than BarGroup (100): BarGroup bottom corners flatten, card keeps rounded corners + 2x 10 px concave fillets.
    assert!(!morph.flat_tl && !morph.flat_tr);
    assert!(morph.group_start_flat && morph.group_end_flat);
    assert_eq!(morph.start_fillet.r, 10.0);
    assert_eq!(morph.end_fillet.r, 10.0);
    assert_eq!(morph.group_morph_edge, Edge::Bottom);
    let ps = pb.build();
    let fillet_count = ps
        .nodes
        .iter()
        .filter(|n| matches!(n.primitive, Primitive::PathFillet { radius, .. } if (radius - 10.0).abs() < 1e-4))
        .count();
    assert_eq!(fillet_count, 2);

    // Group flattens touching bottom corners while morphing.
    let mut g = BarGroup::new(NodeId(50), "resources", 0, 1);
    g.morph_edge = Some(morph.group_morph_edge);
    g.morph_start_flat = morph.group_start_flat;
    g.morph_end_flat = morph.group_end_flat;
    let gr = g.compute_radii(&tokens, 40.0);
    assert_eq!(gr.bl, 0.0);
    assert_eq!(gr.br, 0.0);

    // Inverse case: BarGroup (340) wider than card (276) -> card top corners flatten instead.
    let wide_morph = MorphGeometry::compute(
        Edge::Top,
        Rect::new(700.0, 0.0, 340.0, 40.0),
        276.0,
        196.0,
        1920.0,
        1080.0,
        10.0,
    );
    assert!(wide_morph.flat_tl && wide_morph.flat_tr);
    assert!(!wide_morph.group_start_flat && !wide_morph.group_end_flat);
    assert_eq!(wide_morph.start_fillet.r, 10.0);
    assert_eq!(wide_morph.end_fillet.r, 10.0);
}

#[test]
fn text_input_utf8_selection_masking_and_zeroize() {
    let mut input = TextInputState::new(true);
    input.focused = true;
    input.insert_text("héllo world");
    assert_eq!(input.text(), "héllo world");
    assert_eq!(input.display_text(), "•••••••••••");

    // Ctrl+Left moves to start of "world"; Shift+End selects "world".
    input.move_left(false, true);
    input.move_end(true);
    assert_eq!(input.selected_text(), "world");

    // Typing replaces selection cleanly on UTF-8 boundaries.
    input.insert_text("🔐!");
    assert_eq!(input.text(), "héllo 🔐!");
    input.backspace(false);
    input.backspace(false);
    assert_eq!(input.text(), "héllo ");

    // Enter submits, Ctrl+A selects all, clear_and_zeroize wipes secret.
    assert!(input.handle_key(keysym::RETURN, "\n", Modifiers::default()));
    input.handle_key(
        keysym::LOWER_A,
        "",
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    );
    assert_eq!(input.selected_text(), "héllo ");
    input.clear_and_zeroize();
    assert!(input.text().is_empty());
    assert_eq!(input.cursor, 0);

    // Unfocused caret stops ticking (0 idle ticks).
    input.focused = false;
    assert!(!input.advance_blink(0.6));
}

#[test]
fn widgets_material_cookie_symbol_toggle_slider_progress() {
    let tokens = AppearanceTokens::default();
    let cookie7 = MaterialCookie {
        sides: 7,
        ..Default::default()
    };
    assert_eq!(cookie7.preset_shape(), Some(M3ShapeId::Cookie7Sided));
    let cookie15 = MaterialCookie {
        sides: 15,
        ..Default::default()
    };
    assert_eq!(cookie15.preset_shape(), None);
    assert!((cookie15.corner_rounding() - 0.1).abs() < 1e-5);
    assert_eq!(cookie15.star_contour().len(), 30);

    let sym_on = MaterialSymbol::new("wifi", 20.0, 0.7, Color::WHITE);
    assert_eq!(sym_on.resolved_fill(), 1.0);
    assert_eq!(sym_on.resolved_weight(), 600);
    let sym_off = MaterialSymbol::new("wifi", 20.0, 0.4, Color::WHITE);
    assert_eq!(sym_off.resolved_fill(), 0.0);
    assert_eq!(sym_off.resolved_weight(), 400);

    let mut toggle = Toggle::new(NodeId(1), false);
    toggle.set_checked(true, false);
    assert!(toggle.advance(0.016));
    while toggle.advance(0.016) {}
    assert!((toggle.thumb_pos.value - 1.0).abs() < 1e-4);
    assert!((toggle.thumb_size.value - 24.0).abs() < 1e-4);

    let mut slider = Slider::new(NodeId(2), 0.5);
    slider.set_from_pointer_x(150.0, 200.0);
    assert!((slider.value - 0.75).abs() < 1e-5);
    slider.step_delta(10.0);
    assert_eq!(slider.value, 1.0);

    let mut b = SceneBuilder::new(Rect::new(0.0, 0.0, 200.0, 100.0));
    toggle.emit(&mut b, &tokens, Rect::new(10.0, 10.0, 52.0, 32.0));
    slider.emit(&mut b, &tokens, Rect::new(10.0, 50.0, 180.0, 28.0));
    ProgressRing::filled(0.6, &tokens).emit(&mut b, None, Rect::new(80.0, 10.0, 20.0, 20.0));
    let mut shape = MaterialShape::new(M3ShapeId::Clover4Leaf, tokens.colors.primary);
    shape.set_shape(M3ShapeId::Cookie12Sided, false);
    shape.emit(&mut b, None, Rect::new(110.0, 10.0, 32.0, 32.0));
    let sc = b.build();
    assert!(!sc.nodes.is_empty());

    // ScrollInertia coasts and settles to zero.
    let mut inertia = ScrollInertia::new(500.0);
    inertia.impulse(600.0);
    let mut coast_frames = 0;
    while inertia.advance(1.0 / 60.0) && coast_frames < 240 {
        coast_frames += 1;
    }
    assert_eq!(inertia.velocity, 0.0);
    assert!(inertia.offset > 0.0 && inertia.offset <= 500.0);
}

#[test]
fn render_batch_abi_v1_round_trip_and_glass_masks() {
    let tokens = AppearanceTokens::default();
    let tabs = SplitHugTabs::compute(&tokens, 1920.0, 260.0, 200.0, 280.0, Edge::Top);
    let mut b = SceneBuilder::new(Rect::new(0.0, 0.0, 1920.0, 44.0));
    tabs.emit(&mut b, &tokens, GlassTier::ExtBackgroundEffect);
    MaterialSymbol::new("wifi", 18.0, 1.0, Color::WHITE).emit(
        &mut b,
        &tokens,
        None,
        Rect::new(10.0, 10.0, 20.0, 20.0),
    );
    let scene = b.build();

    let batch = scene_to_render_batch(&scene, 1.0, false, &[]);
    let cbatch = batch.as_ffi_batch();
    assert_eq!(cbatch.width, 1920);
    assert_eq!(cbatch.height, 44);
    assert_eq!(cbatch.glass_region_count, 3);
    assert_eq!(cbatch.glass_mask_rect_count, 3);
    assert_eq!(cbatch.flags & SCENE_FLAG_ANIMATING, 0);
    assert_ne!(cbatch.flags & SCENE_FLAG_EMPTY_INPUT_MASK, 0);
    assert_eq!(cbatch.text_style_count, 1);
    let st = batch.text_styles[0];
    assert_eq!(st.axis_count, 2);
    assert_eq!(&st.axes[0].tag, b"FILL");
    assert_eq!(st.axes[0].value, 1.0);
    assert_eq!(&st.axes[1].tag, b"opsz");
    assert_eq!(st.axes[1].value, 18.0);
    assert_ne!(st.flags & TEXT_FLAG_NO_HINTING, 0);

    // Ensure Rust POD sizes are identical to C header structs (cross-checked via cc).
    assert_eq!(std::mem::size_of::<IntRect>(), 16);
    assert_eq!(std::mem::size_of::<Rect>(), 16);
    assert_eq!(std::mem::size_of::<Color>(), 16);
    assert_eq!(std::mem::size_of::<GlassParams>(), 88);
    assert_eq!(std::mem::size_of::<CGlassRegion>(), 120);
    assert_eq!(std::mem::size_of::<CFontAxis>(), 8);
    assert_eq!(std::mem::size_of::<CGradientStop>(), 20);
    assert_eq!(std::mem::size_of::<CGradient>(), 188);
    assert_eq!(std::mem::size_of::<CTextStyle>(), 160);
    assert_eq!(std::mem::size_of::<CDrawCmd>(), 208);
    assert_eq!(std::mem::size_of::<CSceneBatch>(), 184);
    assert_eq!(std::mem::size_of::<CShaderParams>(), 624);
    assert_eq!(std::mem::size_of::<CEvent>(), 392);
}
