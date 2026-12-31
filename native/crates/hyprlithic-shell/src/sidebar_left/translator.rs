//! Translator panel state (source/target dropdowns, swap, input/output, copy).

use super::{
    Corners, DrawNode, HitRegion, KeyModifiers, Rect, SidebarLeftAction, SidebarLeftKey,
    SidebarTheme, TextAlign,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageOption {
    pub code: String,
    pub name: String,
}

impl LanguageOption {
    pub fn new(code: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            name: name.into(),
        }
    }
}

pub fn default_languages() -> Vec<LanguageOption> {
    vec![
        LanguageOption::new("auto", "Auto"),
        LanguageOption::new("en", "English"),
        LanguageOption::new("es", "Spanish"),
        LanguageOption::new("fr", "French"),
        LanguageOption::new("de", "German"),
        LanguageOption::new("it", "Italian"),
        LanguageOption::new("pt", "Portuguese"),
        LanguageOption::new("ja", "Japanese"),
        LanguageOption::new("zh", "Chinese"),
        LanguageOption::new("ko", "Korean"),
        LanguageOption::new("ru", "Russian"),
        LanguageOption::new("ar", "Arabic"),
        LanguageOption::new("hi", "Hindi"),
    ]
}

#[derive(Debug, Clone)]
pub struct TranslatorState {
    pub source_language: String,
    pub target_language: String,
    pub engine: String,
    pub input_text: String,
    pub translated_text: String,
    pub languages: Vec<LanguageOption>,
    pub language_filter: String,
    pub source_dropdown_open: bool,
    pub target_dropdown_open: bool,
    pub translating: bool,
    pub failed: bool,
}

impl Default for TranslatorState {
    fn default() -> Self {
        Self {
            source_language: "auto".to_string(),
            target_language: "en".to_string(),
            engine: "bing".to_string(),
            input_text: String::new(),
            translated_text: String::new(),
            languages: default_languages(),
            language_filter: String::new(),
            source_dropdown_open: false,
            target_dropdown_open: false,
            translating: false,
            failed: false,
        }
    }
}

impl TranslatorState {
    pub fn set_source_language(&mut self, code: &str) {
        self.source_language = code.to_string();
        self.source_dropdown_open = false;
        self.language_filter.clear();
    }

    pub fn set_target_language(&mut self, code: &str) {
        self.target_language = code.to_string();
        self.target_dropdown_open = false;
        self.language_filter.clear();
    }

    pub fn toggle_source_dropdown(&mut self) {
        let next = !self.source_dropdown_open;
        self.source_dropdown_open = next;
        self.target_dropdown_open = false;
        self.language_filter.clear();
    }

    pub fn toggle_target_dropdown(&mut self) {
        let next = !self.target_dropdown_open;
        self.target_dropdown_open = next;
        self.source_dropdown_open = false;
        self.language_filter.clear();
    }

    pub fn swap_languages(&mut self) {
        std::mem::swap(&mut self.source_language, &mut self.target_language);
        if !self.translated_text.is_empty() {
            std::mem::swap(&mut self.input_text, &mut self.translated_text);
        }
    }

    pub fn clear_input(&mut self) {
        self.input_text.clear();
        self.translated_text.clear();
        self.failed = false;
        self.translating = false;
    }

    pub fn filtered_languages(&self) -> Vec<&LanguageOption> {
        let q = self.language_filter.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.languages.iter().collect();
        }
        self.languages
            .iter()
            .filter(|l| {
                l.code.to_ascii_lowercase().contains(&q)
                    || l.name.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn build_translate_action(&mut self) -> Option<SidebarLeftAction> {
        let text = self.input_text.trim();
        if text.is_empty() {
            self.translated_text.clear();
            self.translating = false;
            return None;
        }
        self.translating = true;
        self.failed = false;
        Some(SidebarLeftAction::TranslatorRequestTranslate {
            text: text.to_string(),
            source: self.source_language.clone(),
            target: self.target_language.clone(),
            engine: self.engine.clone(),
        })
    }

    pub fn apply_result(&mut self, output: Result<String, String>) {
        self.translating = false;
        match output {
            Ok(text) if !text.trim().is_empty() => {
                self.translated_text = text.trim().to_string();
                self.failed = false;
            }
            _ => {
                self.translated_text.clear();
                self.failed = true;
            }
        }
    }

    pub fn language_label<'a>(&'a self, code: &'a str) -> &'a str {
        self.languages
            .iter()
            .find(|l| l.code == code)
            .map(|l| l.name.as_str())
            .unwrap_or(code)
    }

    pub fn handle_key(&mut self, key: SidebarLeftKey, mods: KeyModifiers) -> Vec<SidebarLeftAction> {
        if self.source_dropdown_open || self.target_dropdown_open {
            match key {
                SidebarLeftKey::Backspace => {
                    self.language_filter.pop();
                }
                SidebarLeftKey::Enter => {
                    if let Some(first) = self.filtered_languages().first().map(|l| l.code.clone()) {
                        if self.source_dropdown_open {
                            self.set_source_language(&first);
                        } else {
                            self.set_target_language(&first);
                        }
                        return self.build_translate_action().into_iter().collect();
                    }
                }
                SidebarLeftKey::Char(c) if !mods.ctrl && !mods.alt => {
                    self.language_filter.push(c);
                }
                _ => {}
            }
            return Vec::new();
        }

        match key {
            SidebarLeftKey::Enter if mods.ctrl => {
                self.build_translate_action().into_iter().collect()
            }
            SidebarLeftKey::Backspace => {
                self.input_text.pop();
                Vec::new()
            }
            SidebarLeftKey::Char(c) if !mods.ctrl && !mods.alt => {
                self.input_text.push(c);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    pub fn build_nodes(&self, rect: Rect, theme: &SidebarTheme) -> (Vec<DrawNode>, Vec<HitRegion>) {
        let mut nodes = Vec::new();
        let mut hits = Vec::new();

        let gap = 10.0;
        let ctrl_h = 36.0;
        let canvas_h = ((rect.h - ctrl_h - gap * 2.0) * 0.5).max(80.0);

        // Input box
        let input_rect = Rect::new(rect.x, rect.y, rect.w, canvas_h);
        nodes.push(DrawNode::RoundedRect {
            rect: input_rect,
            corners: Corners::all(12.0),
            fill: theme.secondary_container.with_alpha(0.35),
            border: Some((1.0, theme.outline)),
        });
        nodes.push(DrawNode::Text {
            rect: Rect::new(input_rect.x + 12.0, input_rect.y + 10.0, input_rect.w - 24.0, (canvas_h - 44.0).max(20.0)),
            text: if self.input_text.is_empty() {
                "Enter text to translate...".to_string()
            } else {
                self.input_text.clone()
            },
            size_px: 13.0,
            color: if self.input_text.is_empty() {
                theme.subtext
            } else {
                theme.on_layer
            },
            align: TextAlign::Left,
            bold: false,
            monospace: false,
        });
        let clear_rect = Rect::new(input_rect.right() - 34.0, input_rect.bottom() - 32.0, 26.0, 26.0);
        let paste_rect = Rect::new(clear_rect.x - 32.0, clear_rect.y, 26.0, 26.0);
        for (id, r, icon, action) in [
            ("translator.paste", paste_rect, "content_paste", SidebarLeftAction::TranslatorPasteInput),
            ("translator.clear", clear_rect, "close", SidebarLeftAction::TranslatorClearInput),
        ] {
            nodes.push(DrawNode::RoundedRect {
                rect: r,
                corners: Corners::all(8.0),
                fill: theme.layer2,
                border: None,
            });
            nodes.push(DrawNode::Icon {
                rect: r,
                name: icon.to_string(),
                size_px: 15.0,
                color: theme.subtext,
                filled: false,
            });
            hits.push(HitRegion { id: id.to_string(), rect: r, action });
        }

        // Language selector row: [Source] [Swap] [Target]
        let ctrl_y = input_rect.bottom() + gap;
        let swap_w = 36.0;
        let lang_w = ((rect.w - swap_w - gap * 2.0) * 0.5).max(70.0);
        let src_rect = Rect::new(rect.x, ctrl_y, lang_w, ctrl_h);
        let swap_rect = Rect::new(src_rect.right() + gap, ctrl_y, swap_w, ctrl_h);
        let dst_rect = Rect::new(swap_rect.right() + gap, ctrl_y, lang_w, ctrl_h);

        for (id, r, label, action) in [
            ("translator.source", src_rect, self.language_label(&self.source_language), SidebarLeftAction::TranslatorToggleSourceDropdown),
            ("translator.target", dst_rect, self.language_label(&self.target_language), SidebarLeftAction::TranslatorToggleTargetDropdown),
        ] {
            nodes.push(DrawNode::RoundedRect {
                rect: r,
                corners: Corners::all(10.0),
                fill: theme.secondary_container,
                border: None,
            });
            nodes.push(DrawNode::Text {
                rect: Rect::new(r.x + 8.0, r.y + 8.0, r.w - 16.0, 20.0),
                text: label.to_string(),
                size_px: 12.5,
                color: theme.on_secondary_container,
                align: TextAlign::Center,
                bold: true,
                monospace: false,
            });
            hits.push(HitRegion { id: id.to_string(), rect: r, action });
        }

        nodes.push(DrawNode::RoundedRect {
            rect: swap_rect,
            corners: Corners::all(18.0),
            fill: theme.primary,
            border: None,
        });
        nodes.push(DrawNode::Icon {
            rect: swap_rect,
            name: "swap_horiz".to_string(),
            size_px: 18.0,
            color: theme.on_primary,
            filled: false,
        });
        hits.push(HitRegion {
            id: "translator.swap".to_string(),
            rect: swap_rect,
            action: SidebarLeftAction::TranslatorSwapLanguages,
        });

        // Output box
        let out_y = ctrl_y + ctrl_h + gap;
        let out_rect = Rect::new(rect.x, out_y, rect.w, (rect.bottom() - out_y).max(60.0));
        nodes.push(DrawNode::RoundedRect {
            rect: out_rect,
            corners: Corners::all(12.0),
            fill: theme.layer2,
            border: None,
        });
        let out_text = if self.translating {
            "Translating..."
        } else if self.failed {
            "Translation failed"
        } else if self.translated_text.is_empty() {
            "Translation output"
        } else {
            &self.translated_text
        };
        nodes.push(DrawNode::Text {
            rect: Rect::new(out_rect.x + 12.0, out_rect.y + 10.0, out_rect.w - 24.0, (out_rect.h - 44.0).max(20.0)),
            text: out_text.to_string(),
            size_px: 13.0,
            color: if self.failed {
                theme.error
            } else if self.translated_text.is_empty() {
                theme.subtext
            } else {
                theme.on_layer
            },
            align: TextAlign::Left,
            bold: false,
            monospace: false,
        });
        let copy_rect = Rect::new(out_rect.right() - 62.0, out_rect.bottom() - 32.0, 54.0, 26.0);
        nodes.push(DrawNode::RoundedRect {
            rect: copy_rect,
            corners: Corners::all(8.0),
            fill: theme.primary.with_alpha(0.22),
            border: None,
        });
        nodes.push(DrawNode::Text {
            rect: copy_rect,
            text: "Copy".to_string(),
            size_px: 11.5,
            color: theme.primary,
            align: TextAlign::Center,
            bold: true,
            monospace: false,
        });
        hits.push(HitRegion {
            id: "translator.copy".to_string(),
            rect: copy_rect,
            action: SidebarLeftAction::TranslatorCopyOutput(self.translated_text.clone()),
        });

        // Dropdown overlay
        if self.source_dropdown_open || self.target_dropdown_open {
            let is_target = self.target_dropdown_open;
            let langs = self.filtered_languages();
            let item_h = 26.0;
            let drop_h = (langs.len().min(7) as f32) * item_h + 8.0;
            let anchor = if is_target { dst_rect } else { src_rect };
            let drop_rect = Rect::new(anchor.x, anchor.bottom() + 4.0, anchor.w, drop_h);
            nodes.push(DrawNode::RoundedRect {
                rect: drop_rect,
                corners: Corners::all(10.0),
                fill: theme.layer0,
                border: Some((1.0, theme.outline)),
            });
            for (i, lang) in langs.iter().take(7).enumerate() {
                let r = Rect::new(drop_rect.x + 4.0, drop_rect.y + 4.0 + i as f32 * item_h, drop_rect.w - 8.0, item_h - 2.0);
                nodes.push(DrawNode::Text {
                    rect: Rect::new(r.x + 6.0, r.y + 4.0, r.w - 12.0, 18.0),
                    text: lang.name.clone(),
                    size_px: 11.5,
                    color: theme.on_layer,
                    align: TextAlign::Left,
                    bold: false,
                    monospace: false,
                });
                let action = if is_target {
                    SidebarLeftAction::TranslatorSetTarget(lang.code.clone())
                } else {
                    SidebarLeftAction::TranslatorSetSource(lang.code.clone())
                };
                hits.push(HitRegion {
                    id: format!("translator.lang.{}", lang.code),
                    rect: r,
                    action,
                });
            }
        }

        (nodes, hits)
    }
}
