use super::*;

#[test]
fn toggle_detach_pin_and_tab_navigation() {
    let mut s = SidebarLeftState::default();
    assert!(!s.open);
    s.sidebar_left_toggle();
    assert!(s.open);
    assert_eq!(s.active_tab, SidebarLeftTab::Home);

    s.sidebar_left_toggle_detach();
    assert!(s.detached);
    s.toggle_pin();
    assert!(s.pinned);

    s.go_to(SidebarLeftTab::AiChat);
    assert_eq!(s.active_tab, SidebarLeftTab::AiChat);
    assert_eq!(s.focus, FocusTarget::AiInput);

    // Ctrl+PageDown steps to Translator
    let acts = s.handle_key(
        SidebarLeftKey::PageDown,
        KeyModifiers { ctrl: true, ..Default::default() },
    );
    assert_eq!(s.active_tab, SidebarLeftTab::Translator);
    assert_eq!(acts, vec![SidebarLeftAction::SelectTab(SidebarLeftTab::Translator)]);

    // Ctrl+PageUp goes back to AiChat
    s.handle_key(
        SidebarLeftKey::PageUp,
        KeyModifiers { ctrl: true, ..Default::default() },
    );
    assert_eq!(s.active_tab, SidebarLeftTab::AiChat);

    // Escape closes dropdown first, then closes sidebar
    s.ai_chat.model_dropdown_open = true;
    let esc1 = s.handle_key(SidebarLeftKey::Escape, KeyModifiers::default());
    assert!(esc1.is_empty());
    assert!(!s.ai_chat.model_dropdown_open);
    assert!(s.open);

    let esc2 = s.handle_key(SidebarLeftKey::Escape, KeyModifiers::default());
    assert_eq!(esc2, vec![SidebarLeftAction::Close]);
    assert!(!s.open);
}

#[test]
fn ai_chat_model_stream_code_blocks_and_slash_commands() {
    let mut s = SidebarLeftState::default();
    s.open = true;
    s.go_to(SidebarLeftTab::AiChat);

    assert!(s.ai_chat.select_model("gpt-4.1"));
    assert_eq!(s.ai_chat.active_model_id, "gpt-4.1");

    let acts = s.ai_chat.submit_prompt("/attach file:///tmp/img.png");
    assert_eq!(acts.len(), 1);
    assert_eq!(s.ai_chat.attachments[0].display_name, "img.png");

    s.ai_chat.submit_prompt("Show rust hello world");
    s.ai_chat.start_assistant_stream();
    s.ai_chat.append_stream_delta("Sure:\n```rust\nfn main() {}\n```");
    assert!(s.ai_chat.streaming);
    s.ai_chat.finish_stream();
    assert!(!s.ai_chat.streaming);

    let assistant_msg = s.ai_chat.messages.last().unwrap();
    assert_eq!(assistant_msg.code_blocks.len(), 1);
    assert_eq!(assistant_msg.code_blocks[0].lang, "rust");
    assert!(s.ai_chat.export_markdown().contains("### Assistant"));

    let view = s.build_view(1920.0, 1080.0);
    assert!(view.visible);
    assert!(view.hits.iter().any(|h| h.id.starts_with("ai.copy_code.")));
    for node in &view.nodes {
        if let DrawNode::Text { text, .. } = node {
            assert!(!text.contains("```"), "raw code fence leaked into draw node: {text}");
        }
    }
    assert_eq!(SidebarLeftTab::AiChat.short_title(), "AI");
    assert_eq!(SidebarLeftTab::Translator.short_title(), "Lang");
}

#[test]
fn translator_dropdowns_swap_and_filter() {
    let mut s = SidebarLeftState::default();
    s.open = true;
    s.go_to(SidebarLeftTab::Translator);

    s.handle_action(&SidebarLeftAction::TranslatorToggleTargetDropdown);
    assert!(s.translator.target_dropdown_open);
    s.translator.language_filter = "jap".to_string();
    assert_eq!(s.translator.filtered_languages().len(), 1);
    assert_eq!(s.translator.filtered_languages()[0].code, "ja");

    s.handle_action(&SidebarLeftAction::TranslatorSetTarget("ja".to_string()));
    assert!(!s.translator.target_dropdown_open);
    s.translator.input_text = "Hello".to_string();
    s.translator.apply_result(Ok("こんにちは".to_string()));
    assert_eq!(s.translator.translated_text, "こんにちは");

    s.handle_action(&SidebarLeftAction::TranslatorSwapLanguages);
    assert_eq!(s.translator.source_language, "ja");
    assert_eq!(s.translator.target_language, "auto");
    assert_eq!(s.translator.input_text, "こんにちは");
    assert_eq!(s.translator.translated_text, "Hello");

    let view = s.build_view(1920.0, 1080.0);
    assert!(view.hits.iter().any(|h| h.id == "translator.swap"));
    assert!(view.hits.iter().any(|h| h.id == "translator.copy"));
}

#[test]
fn anime_booru_search_nsfw_filter_and_pagination() {
    let mut s = SidebarLeftState::default();
    s.open = true;
    s.go_to(SidebarLeftTab::Anime);

    s.anime_booru.push_response(BooruResponsePage {
        provider: BooruProvider::Danbooru,
        tags: vec!["landscape".to_string()],
        page: 1,
        items: vec![
            BooruItem {
                id: 1,
                provider: BooruProvider::Danbooru,
                tags: vec!["landscape".to_string()],
                preview_url: "https://example.com/1-thumb.jpg".to_string(),
                file_url: "https://example.com/1.jpg".to_string(),
                width: 1920,
                height: 1080,
                rating: BooruRating::Safe,
                score: 42,
                artist: "alice".to_string(),
                saved_path: None,
            },
            BooruItem {
                id: 2,
                provider: BooruProvider::Danbooru,
                tags: vec!["landscape".to_string()],
                preview_url: "https://example.com/2-thumb.jpg".to_string(),
                file_url: "https://example.com/2.jpg".to_string(),
                width: 1920,
                height: 1080,
                rating: BooruRating::Explicit,
                score: 10,
                artist: "bob".to_string(),
                saved_path: None,
            },
        ],
        system_message: None,
    });

    assert_eq!(s.anime_booru.visible_items().len(), 1);
    s.handle_action(&SidebarLeftAction::BooruToggleNsfw);
    assert_eq!(s.anime_booru.visible_items().len(), 2);

    // Safebooru forces NSFW off
    s.handle_action(&SidebarLeftAction::BooruSetProvider(BooruProvider::Safebooru));
    assert!(!s.anime_booru.allow_nsfw);

    let next_acts = s.handle_action(&SidebarLeftAction::BooruNextPage);
    assert_eq!(s.anime_booru.current_page, 2);
    assert!(matches!(next_acts.first(), Some(SidebarLeftAction::BooruSearch { page: 2, .. })));

    let view = s.build_view(1920.0, 1080.0);
    assert!(view.hits.iter().any(|h| h.id == "booru.save.1"));
    assert!(view.hits.iter().any(|h| h.id == "booru.wall.1"));
}

#[test]
fn anime_closet_policy_hides_anime_tab() {
    let cfg = SidebarLeftConfig {
        anime_closet: true,
        ..Default::default()
    };
    let s = SidebarLeftState::new(cfg, SidebarTheme::default());
    assert!(!s.enabled_tabs().contains(&SidebarLeftTab::Anime));
}
