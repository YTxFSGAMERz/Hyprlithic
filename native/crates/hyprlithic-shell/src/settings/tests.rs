use super::*;
use super::catalog::{ControlKind, SearchEntryKind};
use super::pages_core::DotsUpdateStatus;
use super::pages_desktop::{bar_widget_by_id, BarBorderlessStyle, BarCornerStyle, BarPosition, BAR_WIDGETS};
use super::welcome::{AiPolicy, BarPreset, GlassPreset, ThemePreset, WeebPolicy, WelcomeStep};

#[test]
fn search_ranking_exact_prefix_word_substring_and_boosts() {
    let state = SettingsState::default();

    // Empty and whitespace queries return nothing.
    assert!(state.search_index.search("", 10).is_empty());
    assert!(state.search_index.search("   ", 10).is_empty());
    assert!(state.search_index.search("blur", 0).is_empty());

    // Exact match scores higher than prefix, which scores higher than word boundary, than substring.
    let exact = SettingsSearchIndex::score_text("blur", &["blur".to_string()]);
    let prefix = SettingsSearchIndex::score_text("blur wall", &["blur".to_string()]);
    let word = SettingsSearchIndex::score_text("enable blur", &["blur".to_string()]);
    let sub = SettingsSearchIndex::score_text("noblur", &["blur".to_string()]);
    assert!(exact > prefix);
    assert!(prefix > word);
    assert!(word > sub);

    // Page name exact match gets +50 boost and ranks first.
    let bar_hits = state.search_index.search("bar", 10);
    assert!(!bar_hits.is_empty());
    assert_eq!(bar_hits[0].entry.kind, SearchEntryKind::Page);
    assert_eq!(bar_hits[0].entry.page_id, SettingsPageId::Bar);

    // Multi-token AND query matches config path + label/section.
    let glass_hits = state.search_index.search("glass rim", 5);
    assert!(!glass_hits.is_empty());
    assert_eq!(
        glass_hits[0].entry.config_path,
        "background.widgets.glass.rimWidth"
    );

    // Limit is respected.
    let capped = state.search_index.search("e", 3);
    assert_eq!(capped.len(), 3);
}

#[test]
fn catalog_and_quick_controls_index_real_paths_without_niri() {
    let state = SettingsState::default();
    assert!(!state.catalog.all().is_empty());
    assert!(!state.quick_controls.all().is_empty());

    // Niri is intentionally omitted (Hyprland-only).
    assert!(SettingsPageId::from_id("niri").is_none());
    assert!(!SettingsPageId::SIDEBAR_PAGES
        .iter()
        .any(|p| p.as_str() == "niri"));
    assert!(SettingsPageId::SIDEBAR_PAGES.contains(&SettingsPageId::Hyprland));

    // Quick controls exact lookup & fallback lookup.
    let found = state
        .quick_controls
        .find(SettingsPageId::Bar, "Tooltips", "", "Enable")
        .expect("bar tooltip enable control missing");
    assert_eq!(found.config_path, "bar.tooltips.enable");
    assert_eq!(found.kind, ControlKind::Switch);

    let glass_rim = state
        .quick_controls
        .by_config_path("background.widgets.glass.rimWidth")
        .expect("glass rimWidth control missing");
    assert_eq!(glass_rim.page_id, SettingsPageId::Desktop);

    // Catalog sections populated for major pages.
    assert!(state
        .catalog
        .sections_for_page(SettingsPageId::Desktop)
        .contains(&"Liquid Glass"));
    assert!(state
        .catalog
        .sections_for_page(SettingsPageId::Desktop)
        .contains(&"Collage"));
    assert!(state
        .catalog
        .sections_for_page(SettingsPageId::Hyprland)
        .contains(&"Animations"));
}

#[test]
fn page_switching_profile_escape_and_target_navigation() {
    let mut state = SettingsState::default();
    assert!(!state.open);
    assert_eq!(state.toggle(), SettingsAction::Open);
    assert!(state.open);

    // Tab wrapping forward and backward across sidebar pages.
    assert_eq!(state.current_page, SettingsPageId::Quick);
    assert_eq!(state.prev_page(), SettingsAction::SelectPage(SettingsPageId::About));
    assert_eq!(state.next_page(), SettingsAction::SelectPage(SettingsPageId::Quick));

    // Profile toggle overrides active sidebar view.
    state.toggle_profile();
    assert!(state.showing_profile);
    let view = state.build_view(1280.0, 800.0);
    assert!(view.showing_profile);
    assert!(view.nav_expanded);
    assert!(matches!(&view.content[0], DrawNode::Section { title, .. } if title == "Identity"));

    // Escape clears search first, then returns false when empty.
    state.set_search_query("collage");
    assert!(state.handle_escape());
    assert!(state.search_query.is_empty());
    assert!(!state.handle_escape());

    // Deep-link target navigation switches page, clears search, and records target.
    state.set_search_query("rim width");
    let target = SettingsTarget {
        page: SettingsPageId::Desktop,
        section: "Liquid Glass".to_string(),
        subsection: String::new(),
        label: "Rim width".to_string(),
    };
    let act = state.go_to_target(target.clone());
    assert_eq!(act, SettingsAction::NavigateToTarget(target.clone()));
    assert_eq!(state.current_page, SettingsPageId::Desktop);
    assert!(!state.showing_profile);
    assert!(state.search_query.is_empty());
    assert_eq!(state.active_target, Some(target));
}

#[test]
fn bar_widget_reordering_cross_zone_and_multiple_allowed() {
    let mut state = SettingsState::default();
    assert_eq!(BAR_WIDGETS.len(), 24);
    assert!(bar_widget_by_id("visualizer").unwrap().multiple_allowed);
    assert!(bar_widget_by_id("divisor").unwrap().multiple_allowed);
    assert!(!bar_widget_by_id("clockWidget").unwrap().multiple_allowed);

    let layout = &mut state.desktop.bar.layout;

    // Duplicate non-repeatable widget is rejected.
    assert!(layout.add(BarZone::Left, "clockWidget").is_none());

    // Repeatable widgets can be added multiple times.
    assert!(layout.add(BarZone::Left, "divisor").is_some());
    assert!(layout.add(BarZone::Right, "divisor").is_some());
    assert!(layout.add(BarZone::Middle, "visualizer").is_some());

    // Unknown widget id is rejected.
    assert!(layout.add(BarZone::Left, "nonexistent").is_none());

    // Reorder within a zone.
    let first = layout.left[0].clone();
    let act = layout.reorder(BarZone::Left, 0, 2);
    assert!(matches!(
        act,
        Some(SettingsAction::ReorderBarWidgets { zone: BarZone::Left, .. })
    ));
    assert_eq!(layout.left[2], first);
    assert!(layout.reorder(BarZone::Left, 1, 1).is_none());
    assert!(layout.reorder(BarZone::Left, 0, 99).is_none());

    // Move across zones.
    let moved = layout.middle[0].clone();
    let mv_act = layout.move_widget(BarZone::Middle, 0, BarZone::Right, 0);
    assert_eq!(
        mv_act,
        Some(SettingsAction::MoveBarWidget {
            from_zone: BarZone::Middle,
            from_index: 0,
            to_zone: BarZone::Right,
            to_index: 0,
        })
    );
    assert_eq!(layout.right[0], moved);

    // Remove widget.
    let before = layout.right.len();
    assert!(layout.remove(BarZone::Right, 0).is_some());
    assert_eq!(layout.right.len(), before - 1);
    assert!(layout.remove(BarZone::Right, 99).is_none());
}

#[test]
fn config_diff_tracking_revert_and_glass_reset() {
    let mut state = SettingsState::default();
    assert!(!state.is_dirty());

    // Corner style, borderless, tooltips, and collage updates.
    state.set_config(
        "bar.cornerStyle",
        ConfigValue::Int(6),
        Some(ConfigValue::Int(0)),
    );
    assert_eq!(state.desktop.bar.corner_style, BarCornerStyle::SplitHug);

    state.set_config(
        "bar.borderless",
        ConfigValue::Str("segmented".to_string()),
        Some(ConfigValue::Str("pills".to_string())),
    );
    assert_eq!(state.desktop.bar.borderless, BarBorderlessStyle::Segmented);

    state.set_config(
        "bar.tooltips.clickToShow",
        ConfigValue::Bool(true),
        Some(ConfigValue::Bool(false)),
    );
    assert!(state.desktop.bar.tooltips.click_to_show);

    state.set_config(
        "bar.bottom",
        ConfigValue::Bool(true),
        Some(ConfigValue::Bool(false)),
    );
    state.set_config(
        "bar.vertical",
        ConfigValue::Bool(true),
        Some(ConfigValue::Bool(false)),
    );
    assert_eq!(state.desktop.bar.position, BarPosition::Right);

    state.set_config(
        "background.collage.enable",
        ConfigValue::Bool(true),
        Some(ConfigValue::Bool(false)),
    );
    assert!(state.desktop.background.collage.enable);
    assert_eq!(state.diff_summary().len(), 6);

    // Updating the same path overwrites value while preserving original previous value.
    state.set_config(
        "bar.cornerStyle",
        ConfigValue::Int(3),
        Some(ConfigValue::Int(6)),
    );
    assert_eq!(state.desktop.bar.corner_style, BarCornerStyle::M3);
    assert_eq!(
        state.dirty.get("bar.cornerStyle").unwrap().previous,
        Some(ConfigValue::Int(0))
    );

    // Revert restores original previous value and removes from dirty map.
    let reverted = state.revert_config("bar.cornerStyle");
    assert_eq!(
        reverted,
        Some(SettingsAction::SetConfig {
            path: "bar.cornerStyle".to_string(),
            value: ConfigValue::Int(0),
        })
    );
    assert_eq!(state.desktop.bar.corner_style, BarCornerStyle::Hug);
    assert!(!state.dirty.contains_key("bar.cornerStyle"));

    // Reset glass defaults restores canonical shader params and tracks dirty entries.
    state.set_config(
        "background.widgets.glass.haze",
        ConfigValue::Float(14.0),
        Some(ConfigValue::Float(2.0)),
    );
    assert_eq!(state.desktop.background.glass.haze, 14.0);
    assert_eq!(state.reset_glass_defaults(), SettingsAction::ResetGlassDefaults);
    assert_eq!(state.desktop.background.glass.haze, 2.0);
    assert_eq!(state.desktop.background.glass.rim_width, 18.0);
    assert_eq!(state.desktop.background.glass.pull, 32.0);

    // Minimal style scales window dimensions and collapses nav rail.
    state.set_config(
        "settings.style",
        ConfigValue::Str("minimal".to_string()),
        Some(ConfigValue::Str("default".to_string())),
    );
    let minimal_view = state.build_view(1280.0, 800.0);
    assert!(!minimal_view.nav_expanded);
    assert_eq!(minimal_view.width, WINDOW_WIDTH * MINIMAL_SCALE);

    state.clear_dirty();
    assert!(!state.is_dirty());
}

#[test]
fn about_dots_updater_and_restart_actions() {
    let mut state = SettingsState::default();
    let about = &mut state.core.about;

    assert_eq!(about.updater_status, DotsUpdateStatus::Idle);
    assert_eq!(about.begin_check(), SettingsAction::CheckUpdates);
    assert_eq!(about.updater_status, DotsUpdateStatus::Checking);

    about.finish_check(0, 100);
    assert_eq!(about.updater_status, DotsUpdateStatus::UpToDate);
    assert_eq!(about.last_check_epoch_s, Some(100));

    about.finish_check(4, 200);
    assert_eq!(
        about.updater_status,
        DotsUpdateStatus::UpdatesAvailable { count: 4 }
    );
    assert_eq!(about.updater_status.display_text(), "4 updates available");

    assert_eq!(about.start_dots_update(), SettingsAction::RunUpdateDots);
    assert_eq!(about.updater_status, DotsUpdateStatus::UpdatingDots);

    assert_eq!(about.start_system_update(), SettingsAction::RunSystemUpdate);
    assert_eq!(about.updater_status, DotsUpdateStatus::UpdatingSystem);

    about.fail_check("offline");
    assert_eq!(
        about.updater_status,
        DotsUpdateStatus::Error("offline".to_string())
    );
    assert_eq!(about.restart_shell(), SettingsAction::RestartShell);

    let about_nodes = state.core.build_about_view();
    assert!(about_nodes.iter().any(|n| matches!(
        n,
        DrawNode::Button {
            action: SettingsAction::RunUpdateDots,
            ..
        }
    )));
    assert!(about_nodes.iter().any(|n| matches!(
        n,
        DrawNode::Button {
            action: SettingsAction::RestartShell,
            ..
        }
    )));
}

#[test]
fn welcome_wizard_navigation_presets_and_completion() {
    let mut w = welcome::WelcomeState::default();
    w.open();
    assert!(w.open);
    assert_eq!(w.step, WelcomeStep::Language);
    assert!(!w.can_go_back());
    assert!(!w.prev_step());
    assert!(w.can_go_next());

    // Step through to Bar and apply preset.
    assert!(w.next_step());
    assert_eq!(w.step, WelcomeStep::Bar);
    let bar_actions = w.select_bar_preset(BarPreset::BottomFloat);
    assert!(bar_actions.contains(&SettingsAction::SetConfig {
        path: "bar.bottom".to_string(),
        value: ConfigValue::Bool(true),
    }));
    assert!(bar_actions.contains(&SettingsAction::SetConfig {
        path: "bar.cornerStyle".to_string(),
        value: ConfigValue::Int(BarCornerStyle::Float as i64),
    }));

    // Theme & Glass preset interaction.
    assert!(w.next_step());
    assert_eq!(w.step, WelcomeStep::ThemeAndWallpaper);
    let light_actions = w.select_theme_preset(ThemePreset::Light);
    assert!(light_actions.contains(&SettingsAction::SetThemeMode { dark: false }));
    assert_eq!(w.glass_preset, GlassPreset::Off);

    let glass_actions = w.select_glass_preset(GlassPreset::Frosted);
    assert!(glass_actions.contains(&SettingsAction::SetConfig {
        path: "background.widgets.glass.haze".to_string(),
        value: ConfigValue::Float(8.0),
    }));
    // Restore GlassDark so complete() preserves glass preset.
    w.select_theme_preset(ThemePreset::GlassDark);

    // Policies.
    assert!(w.next_step());
    assert_eq!(w.step, WelcomeStep::Policies);
    w.weeb_policy = WeebPolicy::Closet;
    w.ai_policy = AiPolicy::LocalOnly;

    // Finish step bounds check.
    assert!(w.next_step());
    assert_eq!(w.step, WelcomeStep::Finish);
    assert!(!w.can_go_next());
    assert!(!w.next_step());
    w.first_run.show_next_time = true;

    let nodes = w.build_view();
    assert!(matches!(
        &nodes[0],
        DrawNode::ProgressStep { current: 4, total: 5, .. }
    ));

    let done_actions = w.complete();
    assert!(w.first_run.completed);
    assert!(!w.open);
    assert!(done_actions.contains(&SettingsAction::CompleteWelcome {
        show_next_time: true,
    }));
    assert!(done_actions.contains(&SettingsAction::SetConfig {
        path: "policies.weeb".to_string(),
        value: ConfigValue::Int(2),
    }));
    assert!(done_actions.contains(&SettingsAction::SetConfig {
        path: "policies.ai".to_string(),
        value: ConfigValue::Int(2),
    }));
}
