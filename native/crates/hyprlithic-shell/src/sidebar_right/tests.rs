use super::*;

#[test]
fn sidebar_toggle_open_close_and_actions() {
    let mut state = SidebarRightState::new();
    assert!(!state.open);

    assert!(state.sidebar_right_toggle());
    assert!(state.open);
    assert_eq!(
        state.drain_actions(),
        vec![SidebarRightAction::VisibilityChanged(true)]
    );

    assert!(!state.sidebar_right_toggle());
    assert!(!state.open);
    assert_eq!(
        state.drain_actions(),
        vec![SidebarRightAction::VisibilityChanged(false)]
    );
}

#[test]
fn escape_closes_prompt_then_dialog_then_edit_mode_then_sidebar() {
    let mut state = SidebarRightState::new();
    state.open_panel();
    state.toggle_edit_mode();
    state.open_dialog(ActiveDialog::Wifi);
    state.connectivity.wifi.networks.push(WifiNetwork {
        ssid: "Corp".into(),
        bssid: "aa:bb:cc:dd:ee:ff".into(),
        signal: 75,
        security: WifiSecurity::Wpa2,
        connected: false,
        saved: false,
        frequency_mhz: Some(5180),
    });
    assert!(state.connectivity.wifi.request_connect("Corp").is_none());
    assert!(state.connectivity.wifi.password_prompt.is_some());

    // 1. Escape closes password prompt
    state.handle_key(SidebarKey::Escape);
    assert!(state.connectivity.wifi.password_prompt.is_none());
    assert_eq!(state.active_dialog, ActiveDialog::Wifi);

    // 2. Escape closes dialog
    state.handle_key(SidebarKey::Escape);
    assert_eq!(state.active_dialog, ActiveDialog::None);
    assert!(state.header.edit_mode);

    // 3. Escape exits edit mode
    state.handle_key(SidebarKey::Escape);
    assert!(!state.header.edit_mode);
    assert!(state.open);

    // 4. Escape closes sidebar
    state.handle_key(SidebarKey::Escape);
    assert!(!state.open);
}

#[test]
fn tab_cycling_and_header_actions() {
    let mut state = SidebarRightState::new();
    state.open_panel();
    state.drain_actions();

    state.handle_key(SidebarKey::Tab);
    assert_eq!(state.active_tab, SidebarRightTab::Notifications);
    state.handle_key(SidebarKey::BackTab);
    assert_eq!(state.active_tab, SidebarRightTab::Overview);
    state.handle_key(SidebarKey::PageUp);
    assert_eq!(state.active_tab, SidebarRightTab::Calendar);
    state.handle_key(SidebarKey::PageDown);
    assert_eq!(state.active_tab, SidebarRightTab::Overview);

    state.header.uptime_text = "3h 14m".into();
    state.header.battery_percent = Some(82);
    state.header.battery_charging = true;
    assert_eq!(state.header.uptime_badge(), "Up • 3h 14m");
    assert_eq!(state.header.battery_badge().as_deref(), Some("82% ⚡"));

    state.press_power();
    state.press_reload();
    state.press_settings();
    assert!(!state.open);
    let actions = state.drain_actions();
    assert!(actions.contains(&SidebarRightAction::OpenPowerSession));
    assert!(actions.contains(&SidebarRightAction::ReloadShell));
    assert!(actions.contains(&SidebarRightAction::OpenSettings));
}

#[test]
fn layout_descriptors_and_section_reorder() {
    let mut state = SidebarRightState::new();
    state.open_panel();
    state.sliders.enabled = true;
    state.media_active = true;
    assert!(state.reorder_section(2, 1));
    let layout = state.build_layout(1920.0, 1080.0);
    assert!(layout.visible);
    assert!(layout.panel_rect.x + layout.panel_rect.width <= 1920.0);
    assert!(layout.items.iter().any(|i| i.section == SidebarSectionKey::Media));
    assert_eq!(layout.items[0].section, SidebarSectionKey::Sliders);
    assert!(!layout.toggle_rows.is_empty());
}

#[test]
fn quick_toggles_all_eleven_m3e_shapes_and_airplane_restore() {
    let mut qt = QuickTogglesState::default();
    assert_eq!(ToggleKind::ALL.len(), 11);

    // M3E Android: active = Pill, inactive = Squircle
    assert_eq!(qt.shape_for(true), QuickToggleShape::Pill);
    assert_eq!(qt.shape_for(false), QuickToggleShape::Squircle);
    assert!(QuickToggleShape::Pill.corner_radius_for(56.0) > QuickToggleShape::Squircle.corner_radius_for(56.0));

    // Airplane mode disables wifi & bt and restores them
    qt.wifi_enabled = true;
    qt.bluetooth_enabled = true;
    let on_actions = qt.click(ToggleKind::AirplaneMode);
    assert!(qt.airplane_mode_enabled);
    assert!(!qt.wifi_enabled);
    assert!(!qt.bluetooth_enabled);
    assert!(on_actions.contains(&QuickToggleAction::SetWifiEnabled(false)));
    assert!(on_actions.contains(&QuickToggleAction::SetBluetoothEnabled(false)));

    let off_actions = qt.click(ToggleKind::AirplaneMode);
    assert!(!qt.airplane_mode_enabled);
    assert!(qt.wifi_enabled);
    assert!(qt.bluetooth_enabled);
    assert!(off_actions.contains(&QuickToggleAction::SetWifiEnabled(true)));
    assert!(off_actions.contains(&QuickToggleAction::SetBluetoothEnabled(true)));

    // Power profile cycles Balanced -> Performance -> PowerSaver -> Balanced
    assert_eq!(qt.power_profile, PowerProfileKind::Balanced);
    qt.click(ToggleKind::PowerProfile);
    assert_eq!(qt.power_profile, PowerProfileKind::Performance);
    qt.click(ToggleKind::PowerProfile);
    assert_eq!(qt.power_profile, PowerProfileKind::PowerSaver);
    qt.click(ToggleKind::PowerProfile);
    assert_eq!(qt.power_profile, PowerProfileKind::Balanced);

    // Other toggles + edit mode
    assert_eq!(qt.click(ToggleKind::Dnd), vec![QuickToggleAction::SetDndEnabled(true)]);
    assert_eq!(
        qt.click(ToggleKind::IdleInhibitor),
        vec![QuickToggleAction::SetIdleInhibitorEnabled(true)]
    );
    assert_eq!(
        qt.click(ToggleKind::DarkMode),
        vec![QuickToggleAction::SetDarkModeEnabled(false)]
    );
    assert_eq!(
        qt.click(ToggleKind::GameMode),
        vec![QuickToggleAction::SetGameModeEnabled(true)]
    );
    assert_eq!(
        qt.click(ToggleKind::EasyEffects),
        vec![QuickToggleAction::SetEasyEffectsEnabled(true)]
    );
    assert_eq!(qt.click(ToggleKind::Vpn), vec![QuickToggleAction::SetVpnEnabled(true)]);
    assert_eq!(
        qt.click(ToggleKind::NightLight),
        vec![QuickToggleAction::SetNightLightEnabled(true)]
    );

    assert_eq!(qt.secondary_click(ToggleKind::Wifi), Some(QuickToggleAction::OpenWifiDialog));
    assert_eq!(
        qt.secondary_click(ToggleKind::Bluetooth),
        Some(QuickToggleAction::OpenBluetoothDialog)
    );
    assert_eq!(
        qt.secondary_click(ToggleKind::NightLight),
        Some(QuickToggleAction::OpenNightLightDialog)
    );
    assert_eq!(qt.secondary_click(ToggleKind::Vpn), Some(QuickToggleAction::OpenVpnDialog));

    assert!(qt.remove_slot(ToggleKind::EasyEffects));
    assert_eq!(qt.unused_toggles(), vec![ToggleKind::EasyEffects]);
    assert!(qt.add_slot(ToggleKind::EasyEffects, 2));
    assert_eq!(qt.toggle_slot_span(0), Some(2));
    assert!(qt.move_slot(0, 2));
    qt.set_columns(99);
    assert_eq!(qt.columns, 8);
    assert_eq!(qt.focus_next(), Some(0));
    assert_eq!(qt.focus_prev(), Some(qt.slots.len() - 1));
}

#[test]
fn connectivity_wifi_bluetooth_vpn_flows() {
    let mut conn = ConnectivityState::default();

    // Wi-Fi
    conn.wifi.networks = vec![
        WifiNetwork {
            ssid: "WeakOpen".into(),
            bssid: "01".into(),
            signal: 25,
            security: WifiSecurity::Open,
            connected: false,
            saved: false,
            frequency_mhz: Some(2412),
        },
        WifiNetwork {
            ssid: "Home5G".into(),
            bssid: "02".into(),
            signal: 90,
            security: WifiSecurity::Wpa3,
            connected: true,
            saved: true,
            frequency_mhz: Some(5180),
        },
        WifiNetwork {
            ssid: "CafeGuest".into(),
            bssid: "03".into(),
            signal: 65,
            security: WifiSecurity::Wpa2,
            connected: false,
            saved: false,
            frequency_mhz: Some(2437),
        },
    ];
    let sorted = conn.wifi.sorted_networks();
    assert_eq!(sorted[0].ssid, "Home5G");
    assert_eq!(sorted[0].signal_bars(), 4);
    assert_eq!(sorted[0].lock_icon(), Some("lock"));
    assert_eq!(sorted[2].lock_icon(), None);
    assert_eq!(sorted[2].signal_bars(), 1);

    assert_eq!(conn.wifi.start_scan(), ConnectivityAction::WifiScan);
    assert!(conn.wifi.scanning);
    assert_eq!(
        conn.wifi.request_connect("Home5G"),
        Some(ConnectivityAction::WifiDisconnect("Home5G".into()))
    );
    assert_eq!(conn.wifi.request_connect("CafeGuest"), None);
    assert!(conn.wifi.submit_password().is_none()); // empty rejected
    conn.wifi.update_password("secret123");
    conn.wifi.toggle_show_password();
    assert!(conn.wifi.password_prompt.as_ref().unwrap().show_password);
    assert_eq!(
        conn.wifi.submit_password(),
        Some(ConnectivityAction::WifiConnect {
            ssid: "CafeGuest".into(),
            password: Some("secret123".into()),
        })
    );
    assert_eq!(
        conn.wifi.forget("Home5G"),
        Some(ConnectivityAction::WifiForget("Home5G".into()))
    );
    conn.wifi.set_filter("cafe");
    assert_eq!(conn.wifi.sorted_networks().len(), 1);

    // Bluetooth
    conn.bluetooth.available = true;
    conn.bluetooth.powered = true;
    conn.bluetooth.devices = vec![
        BluetoothDevice {
            address: "AA:11".into(),
            name: "Headphones".into(),
            icon: "headphones".into(),
            paired: true,
            connected: true,
            trusted: true,
            battery_percent: Some(74),
            rssi: Some(-50),
        },
        BluetoothDevice {
            address: "BB:22".into(),
            name: "Speaker".into(),
            icon: "speaker".into(),
            paired: false,
            connected: false,
            trusted: false,
            battery_percent: None,
            rssi: Some(-70),
        },
    ];
    assert_eq!(conn.bluetooth.paired_devices().len(), 1);
    assert_eq!(conn.bluetooth.available_devices().len(), 1);
    assert_eq!(
        conn.bluetooth.toggle_discovery(),
        ConnectivityAction::BluetoothSetDiscovery(true)
    );
    assert_eq!(
        conn.bluetooth.pair("BB:22"),
        Some(ConnectivityAction::BluetoothPair("BB:22".into()))
    );
    assert_eq!(
        conn.bluetooth.disconnect("AA:11"),
        Some(ConnectivityAction::BluetoothDisconnect("AA:11".into()))
    );
    assert_eq!(
        conn.bluetooth.remove("BB:22"),
        Some(ConnectivityAction::BluetoothRemove("BB:22".into()))
    );

    // VPN
    conn.vpn.profiles = vec![
        VpnProfile {
            id: "wg-home".into(),
            name: "Home WG".into(),
            protocol: VpnProtocol::WireGuard,
            server: Some("10.0.0.1".into()),
            connected: false,
            connecting: false,
        },
        VpnProfile {
            id: "ovpn-work".into(),
            name: "Work".into(),
            protocol: VpnProtocol::OpenVpn,
            server: None,
            connected: true,
            connecting: false,
        },
    ];
    assert_eq!(conn.vpn.active_profile().unwrap().id, "ovpn-work");
    assert_eq!(
        conn.vpn.toggle_profile("wg-home"),
        Some(ConnectivityAction::VpnConnect("wg-home".into()))
    );
    assert_eq!(
        conn.vpn.toggle_profile("ovpn-work"),
        Some(ConnectivityAction::VpnDisconnect("ovpn-work".into()))
    );
    assert_eq!(
        conn.vpn.remove_profile("ovpn-work"),
        Some(ConnectivityAction::VpnRemove("ovpn-work".into()))
    );
}

#[test]
fn audio_mixer_devices_streams_and_routing() {
    let mut mixer = AudioMixerState::default();
    mixer.sinks = vec![
        AudioDevice {
            id: 1,
            name: "speakers".into(),
            description: "Speakers".into(),
            is_sink: true,
            volume: 0.5,
            muted: false,
            is_default: true,
        },
        AudioDevice {
            id: 2,
            name: "headphones".into(),
            description: "Headphones".into(),
            is_sink: true,
            volume: 0.8,
            muted: false,
            is_default: false,
        },
    ];
    mixer.sources = vec![AudioDevice {
        id: 10,
        name: "mic".into(),
        description: "USB Mic".into(),
        is_sink: false,
        volume: 0.9,
        muted: false,
        is_default: true,
    }];
    mixer.streams = vec![
        AudioStream {
            id: 100,
            app_name: "Firefox".into(),
            binary: "firefox".into(),
            description: "Audio".into(),
            icon: "firefox".into(),
            is_output: true,
            volume: 0.7,
            muted: false,
            target_device_id: Some(1),
        },
        AudioStream {
            id: 200,
            app_name: "OBS".into(),
            binary: "obs".into(),
            description: "Mic capture".into(),
            icon: "obs".into(),
            is_output: false,
            volume: 1.0,
            muted: false,
            target_device_id: Some(10),
        },
    ];

    assert_eq!(
        mixer.set_default_volume(true, 9.0),
        Some(AudioMixerAction::SetDeviceVolume {
            device_id: 1,
            volume: 1.5
        })
    );
    assert_eq!(mixer.default_sink().unwrap().volume_percent(), 150);
    assert_eq!(
        mixer.toggle_default_mute(true),
        Some(AudioMixerAction::SetDeviceMuted {
            device_id: 1,
            muted: true
        })
    );
    assert_eq!(
        mixer.set_default_device(2, true),
        Some(AudioMixerAction::SetDefaultDevice {
            device_id: 2,
            is_sink: true
        })
    );
    assert_eq!(mixer.default_sink().unwrap().id, 2);

    // Output stream can only route to a sink, not a source
    assert!(mixer.route_stream(100, 10).is_none());
    assert_eq!(
        mixer.route_stream(100, 2),
        Some(AudioMixerAction::RouteStream {
            stream_id: 100,
            device_id: 2
        })
    );
    assert_eq!(
        mixer.toggle_stream_mute(100),
        Some(AudioMixerAction::SetStreamMuted {
            stream_id: 100,
            muted: true
        })
    );
    assert_eq!(mixer.streams_for_mode().len(), 1);
    mixer.set_mode(AudioMixerMode::Input);
    assert_eq!(mixer.streams_for_mode()[0].id, 200);
}

#[test]
fn calendar_world_clock_timer_todo_notes() {
    let mut cal = CalendarState::new(CalendarDate::new(2024, 2, 29));
    assert!(CalendarDate::is_leap_year(2024));
    assert!(!CalendarDate::is_leap_year(2026));
    assert_eq!(CalendarDate::days_in_month(2024, 2), 29);
    assert_eq!(CalendarDate::days_in_month(2026, 2), 28);

    // 2024-02-01 is Thursday -> index 3 in Monday-first
    assert_eq!(CalendarDate::new(2024, 2, 1).weekday_monday_first(), 3);
    let grid = cal.grid();
    assert_eq!(grid.len(), 6);
    assert_eq!(grid[0][3].date, CalendarDate::new(2024, 2, 1));
    assert!(grid[0][3].in_current_month);
    assert!(!grid[0][0].in_current_month);
    assert_eq!(cal.month_title(), "February 2024");

    cal.next_month();
    assert_eq!(cal.month_title(), "March 2024");
    cal.jump_today();
    assert_eq!(cal.selected, CalendarDate::new(2024, 2, 29));
    cal.move_selected_days(2);
    assert_eq!(cal.selected, CalendarDate::new(2024, 3, 2));

    // World clock formatting with day shift
    let wc = WorldClockEntry {
        id: 1,
        city: "Tokyo".into(),
        tz_label: "JST".into(),
        utc_offset_minutes: 9 * 60,
    };
    let (formatted, shift) = wc.format_time(20 * 60); // 20:00 UTC -> 05:00 +1
    assert_eq!(formatted, "05:00");
    assert_eq!(shift, 1);

    // Pomodoro cycle
    let mut pomo = PomodoroState::default();
    pomo.set_focus_minutes(2);
    pomo.toggle();
    assert_eq!(pomo.tick(120), Some(PomodoroPhase::Focus));
    assert_eq!(pomo.phase, PomodoroPhase::ShortBreak);
    pomo.completed_cycles = 3;
    pomo.phase = PomodoroPhase::Focus;
    assert_eq!(pomo.skip_phase(), PomodoroPhase::LongBreak);

    // Stopwatch laps
    let mut sw = StopwatchState::default();
    sw.toggle();
    sw.tick_cs(1234);
    sw.record_lap();
    sw.tick_cs(567);
    sw.record_lap();
    assert_eq!(StopwatchState::format_elapsed(1234), "00:12.34");
    let laps = sw.formatted_laps();
    assert_eq!(laps[0], (2, 1801, 567));
    assert_eq!(laps[1], (1, 1234, 1234));

    // Countdown timer
    let mut cd = CountdownTimerState::default();
    cd.set_duration_secs(10);
    cd.toggle();
    assert!(!cd.tick(4));
    assert!(cd.tick(10));
    assert_eq!(cd.remaining_secs, 0);
    assert!(!cd.running);

    // Todo add/filter/priority/toggle/delete
    let mut todo = TodoState::default();
    let low = todo.add_task("Low task", TodoPriority::Low).unwrap();
    let high = todo.add_task("High task", TodoPriority::High).unwrap();
    assert_eq!(todo.visible_items()[0].id, high); // sorted high priority first
    todo.toggle_done(low);
    assert_eq!(todo.remaining_count(), 1);
    assert_eq!(todo.done_count(), 1);
    todo.set_filter(TodoFilter::Done);
    assert_eq!(todo.visible_items()[0].id, low);
    assert_eq!(todo.clear_completed(), 1);
    assert!(todo.delete(high));

    // Notes
    let mut notes = NotesState::default();
    notes.set_title("Scratch");
    notes.set_body("hello world");
    notes.append_line("again");
    assert_eq!(notes.word_count(), 3);
    assert!(notes.dirty);
    notes.mark_saved();
    assert!(!notes.dirty);
    notes.clear();
    assert!(notes.body.is_empty());
    assert!(notes.undo_clear());
    assert_eq!(notes.title, "Scratch");
}

#[test]
fn notifications_center_grouping_actions_dnd_and_reply() {
    let mut nc = NotificationsCenterState::default();
    nc.push(NotificationItem {
        id: 1,
        app_name: "Chat".into(),
        app_icon: "chat".into(),
        summary: "Alice".into(),
        body: "Hey".into(),
        urgency: NotificationUrgency::Normal,
        timestamp_ms: 1000,
        read: false,
        actions: vec![NotificationActionButton {
            id: "open".into(),
            label: "Open".into(),
        }],
        supports_inline_reply: true,
        reply_placeholder: Some("Reply...".into()),
    });
    nc.push(NotificationItem {
        id: 2,
        app_name: "Chat".into(),
        app_icon: "chat".into(),
        summary: "Bob".into(),
        body: "Hi".into(),
        urgency: NotificationUrgency::Normal,
        timestamp_ms: 2000,
        read: false,
        actions: vec![],
        supports_inline_reply: false,
        reply_placeholder: None,
    });
    nc.push(NotificationItem {
        id: 3,
        app_name: "System".into(),
        app_icon: "info".into(),
        summary: "Update".into(),
        body: "Ready".into(),
        urgency: NotificationUrgency::Low,
        timestamp_ms: 1500,
        read: true,
        actions: vec![],
        supports_inline_reply: false,
        reply_placeholder: None,
    });

    assert_eq!(nc.unread_total(), 2);
    let groups = nc.groups();
    assert_eq!(groups[0].app_name, "Chat");
    assert_eq!(groups[0].unread_count, 2);
    assert_eq!(groups[0].items[0].id, 2); // newest first
    assert_eq!(groups[1].app_name, "System");

    assert!(nc.toggle_group_expand("Chat"));
    assert_eq!(
        nc.trigger_action(1, "open"),
        Some(NotificationsCenterAction::InvokeAction {
            notification_id: 1,
            action_id: "open".into(),
        })
    );
    assert_eq!(nc.unread_total(), 1);

    assert!(nc.open_inline_reply(1));
    nc.update_inline_reply_draft("On my way!");
    assert_eq!(
        nc.submit_inline_reply(),
        Some(NotificationsCenterAction::SendInlineReply {
            notification_id: 1,
            text: "On my way!".into(),
        })
    );
    assert_eq!(nc.toggle_dnd(), NotificationsCenterAction::SetDnd(true));
    assert_eq!(nc.clear_all(), NotificationsCenterAction::ClearAll);
    assert_eq!(nc.total_count(), 0);
}

#[test]
fn night_light_schedule_and_icon_picker_grid_nav() {
    let mut nl = NightLightState::default();
    assert_eq!(nl.set_temperature_k(500), NightLightAction::SetTemperatureK(1200));
    assert_eq!(nl.set_temperature_k(9000), NightLightAction::SetTemperatureK(6500));
    assert_eq!(nl.set_gamma_percent(10), NightLightAction::SetGammaPercent(20));
    assert_eq!(nl.set_brightness(0.0), NightLightAction::SetBrightness(0.05));
    assert_eq!(nl.toggle_auto_schedule(), NightLightAction::SetAutoSchedule(nl.auto_schedule));
    nl.set_schedule_window(20, 0, 6, 0);
    assert!(nl.auto_schedule.is_active_at(22, 30));
    assert!(nl.auto_schedule.is_active_at(5, 59));
    assert!(!nl.auto_schedule.is_active_at(12, 0));
    assert_eq!(
        nl.toggle_anti_flashbang_shader(),
        NightLightAction::SetAntiFlashbangShader(true)
    );
    assert_eq!(
        nl.toggle_anti_flashbang_brightness(),
        NightLightAction::SetAntiFlashbangBrightness(true)
    );

    let mut ip = IconPickerState::default();
    ip.grid_cols = 2;
    ip.icons = vec![
        IconEntry {
            name: "arch".into(),
            filename: "arch.svg".into(),
            category: "linux".into(),
            tags: vec!["btw".into()],
        },
        IconEntry {
            name: "fedora".into(),
            filename: "fedora.svg".into(),
            category: "linux".into(),
            tags: vec!["rpm".into()],
        },
        IconEntry {
            name: "nixos".into(),
            filename: "nixos.svg".into(),
            category: "linux".into(),
            tags: vec!["flake".into()],
        },
    ];
    ip.move_focus_vertical(1);
    assert_eq!(ip.focused_index, 2);
    assert_eq!(
        ip.confirm_focused(),
        Some(IconPickerAction::SelectIcon("nixos".into()))
    );
    ip.set_query("btw");
    assert_eq!(ip.filtered_icons().len(), 1);
    assert_eq!(ip.filtered_icons()[0].name, "arch");
    assert_eq!(ip.toggle_colorize(), IconPickerAction::SetColorize(false));
    assert_eq!(ip.reset(), IconPickerAction::ResetIcon);
    assert!(ip.selected_icon.is_none());
}
