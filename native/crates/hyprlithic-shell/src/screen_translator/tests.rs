use super::*;

#[test]
fn full_ocr_translate_swap_copy_dismiss_flow() {
    let mut st = ScreenTranslatorState::default();
    st.source_lang = "ja".to_string();
    st.target_lang = "en".to_string();

    match st.start_translate() {
        ScreenTranslatorAction::RunOcr {
            capture_argv,
            ocr_argv,
        } => {
            assert_eq!(capture_argv[0], "grim");
            assert_eq!(ocr_argv[0], "tesseract");
        }
        other => panic!("unexpected action: {other:?}"),
    }
    assert!(st.open);
    assert_eq!(st.status, TranslationStatus::Capturing);

    let req = st.on_ocr_complete("こんにちは").expect("translation request");
    assert!(matches!(
        req,
        ScreenTranslatorAction::RequestTranslation { .. }
    ));
    assert_eq!(st.status, TranslationStatus::Translating);

    st.on_translation_complete("Hello");
    assert_eq!(st.status, TranslationStatus::Ready);
    assert_eq!(
        st.copy_translation(),
        Some(ScreenTranslatorAction::CopyToClipboard {
            text: "Hello".to_string()
        })
    );

    let swap_req = st.swap_languages().expect("re-translate on swap");
    assert_eq!(st.source_lang, "en");
    assert_eq!(st.target_lang, "ja");
    assert_eq!(st.source_text, "Hello");
    assert!(matches!(
        swap_req,
        ScreenTranslatorAction::RequestTranslation { .. }
    ));

    assert_eq!(st.dismiss(), ScreenTranslatorAction::Dismiss);
    assert!(!st.open);
}

#[test]
fn zoom_and_pan_preserve_cursor_anchor() {
    let mut st = ScreenTranslatorState::default();
    st.start_translate();
    st.pan(20.0, 10.0);
    let local_x = (120.0 - st.content_x) / st.scale;
    st.zoom_at(120.0, 110.0, 120.0);
    let new_local_x = (120.0 - st.content_x) / st.scale;
    assert!((local_x - new_local_x).abs() < 1e-4);

    for _ in 0..100 {
        st.zoom_at(0.0, 0.0, 120.0);
    }
    assert_eq!(st.scale, MAX_SCALE);
    for _ in 0..200 {
        st.zoom_at(0.0, 0.0, -120.0);
    }
    assert_eq!(st.scale, MIN_SCALE);
}
