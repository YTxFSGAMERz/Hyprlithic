//! AI Chat panel state, slash commands, markdown code-block extraction, and draw descriptors.

use super::{
    Corners, DrawNode, HitRegion, KeyModifiers, Rect, SidebarLeftAction, SidebarLeftKey,
    SidebarTheme, TextAlign,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
    System,
    Interface,
}

impl ChatRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::User => "You",
            Self::Assistant => "Assistant",
            Self::System => "System",
            Self::Interface => "Notice",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatAttachment {
    pub path: String,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatCodeBlock {
    pub lang: String,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub id: u64,
    pub role: ChatRole,
    pub content: String,
    pub model: String,
    pub thinking_expanded: bool,
    pub streaming: bool,
    pub code_blocks: Vec<ChatCodeBlock>,
    pub attachments: Vec<ChatAttachment>,
}

impl ChatMessage {
    pub fn new(id: u64, role: ChatRole, content: impl Into<String>, model: impl Into<String>) -> Self {
        let content = content.into();
        let code_blocks = extract_code_blocks(&content);
        Self {
            id,
            role,
            content,
            model: model.into(),
            thinking_expanded: false,
            streaming: false,
            code_blocks,
            attachments: Vec::new(),
        }
    }

    pub fn recompute_code_blocks(&mut self) {
        self.code_blocks = extract_code_blocks(&self.content);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatModelOption {
    pub id: String,
    pub label: String,
    pub provider: String,
    pub requires_key: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatCommand {
    pub name: &'static str,
    pub description: &'static str,
}

pub const AI_CHAT_COMMANDS: &[ChatCommand] = &[
    ChatCommand { name: "attach", description: "Attach an image / file" },
    ChatCommand { name: "model", description: "Choose model" },
    ChatCommand { name: "tool", description: "Set tool for the model" },
    ChatCommand { name: "prompt", description: "Set system prompt" },
    ChatCommand { name: "key", description: "Set API key or token" },
    ChatCommand { name: "token", description: "Set Bearer token" },
    ChatCommand { name: "oauth", description: "Sign in with OAuth2" },
    ChatCommand { name: "login", description: "Sign in with OAuth2" },
    ChatCommand { name: "logout", description: "Clear stored credentials" },
    ChatCommand { name: "save", description: "Save chat" },
    ChatCommand { name: "load", description: "Load chat" },
    ChatCommand { name: "clear", description: "Clear chat history" },
    ChatCommand { name: "refresh", description: "Refresh local models (Ollama, vLLM)" },
    ChatCommand { name: "temp", description: "Set temperature" },
];

#[derive(Debug, Clone)]
pub struct AiChatState {
    pub models: Vec<ChatModelOption>,
    pub active_model_id: String,
    pub model_dropdown_open: bool,
    pub messages: Vec<ChatMessage>,
    pub prompt_input: String,
    pub attachments: Vec<ChatAttachment>,
    pub streaming: bool,
    pub temperature: f32,
    pub scroll_offset: f32,
    next_id: u64,
}

impl Default for AiChatState {
    fn default() -> Self {
        let models = vec![
            ChatModelOption {
                id: "gemini-2.5-flash".to_string(),
                label: "Gemini 2.5 Flash".to_string(),
                provider: "gemini".to_string(),
                requires_key: true,
            },
            ChatModelOption {
                id: "gpt-4.1".to_string(),
                label: "GPT-4.1".to_string(),
                provider: "openai".to_string(),
                requires_key: true,
            },
            ChatModelOption {
                id: "mistral-large-latest".to_string(),
                label: "Mistral Large".to_string(),
                provider: "mistral".to_string(),
                requires_key: true,
            },
            ChatModelOption {
                id: "ollama-local".to_string(),
                label: "Local Ollama".to_string(),
                provider: "openai".to_string(),
                requires_key: false,
            },
        ];
        Self {
            active_model_id: models[0].id.clone(),
            models,
            model_dropdown_open: false,
            messages: Vec::new(),
            prompt_input: String::new(),
            attachments: Vec::new(),
            streaming: false,
            temperature: 0.5,
            scroll_offset: 0.0,
            next_id: 1,
        }
    }
}

impl AiChatState {
    pub fn active_model(&self) -> Option<&ChatModelOption> {
        self.models.iter().find(|m| m.id == self.active_model_id)
    }

    pub fn select_model(&mut self, id: &str) -> bool {
        if self.models.iter().any(|m| m.id == id) {
            self.active_model_id = id.to_string();
            self.model_dropdown_open = false;
            true
        } else {
            false
        }
    }

    pub fn push_message(&mut self, role: ChatRole, content: impl Into<String>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let model = if role == ChatRole::Assistant {
            self.active_model_id.clone()
        } else {
            String::new()
        };
        let mut msg = ChatMessage::new(id, role, content, model);
        if role == ChatRole::User && !self.attachments.is_empty() {
            msg.attachments = std::mem::take(&mut self.attachments);
        }
        self.messages.push(msg);
        id
    }

    pub fn start_assistant_stream(&mut self) -> u64 {
        let id = self.push_message(ChatRole::Assistant, "");
        if let Some(m) = self.messages.last_mut() {
            m.streaming = true;
        }
        self.streaming = true;
        id
    }

    pub fn append_stream_delta(&mut self, delta: &str) {
        if let Some(m) = self.messages.last_mut()
            && m.streaming
        {
            m.content.push_str(delta);
            m.recompute_code_blocks();
        }
    }

    pub fn finish_stream(&mut self) {
        if let Some(m) = self.messages.last_mut() {
            m.streaming = false;
            m.recompute_code_blocks();
        }
        self.streaming = false;
    }

    pub fn clear_messages(&mut self) {
        self.messages.clear();
        self.streaming = false;
        self.scroll_offset = 0.0;
    }

    pub fn attach_file(&mut self, path: &str) {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return;
        }
        let clean = trimmed.strip_prefix("file://").unwrap_or(trimmed);
        let display_name = clean.rsplit('/').next().unwrap_or(clean).to_string();
        self.attachments.push(ChatAttachment {
            path: clean.to_string(),
            display_name,
        });
    }

    pub fn remove_attachment(&mut self, idx: usize) {
        if idx < self.attachments.len() {
            self.attachments.remove(idx);
        }
    }

    pub fn toggle_think_block(&mut self, message_id: u64) {
        if let Some(m) = self.messages.iter_mut().find(|m| m.id == message_id) {
            m.thinking_expanded = !m.thinking_expanded;
        }
    }

    pub fn submit_prompt(&mut self, raw: &str) -> Vec<SidebarLeftAction> {
        let text = raw.trim();
        if text.is_empty() {
            return Vec::new();
        }
        self.prompt_input.clear();
        if let Some(cmd_line) = text.strip_prefix('/') {
            return self.execute_slash_command(cmd_line);
        }
        self.push_message(ChatRole::User, text);
        vec![SidebarLeftAction::AiSubmitPrompt(text.to_string())]
    }

    pub fn execute_slash_command(&mut self, cmd_line: &str) -> Vec<SidebarLeftAction> {
        let mut parts = cmd_line.split_whitespace();
        let Some(cmd) = parts.next() else {
            return Vec::new();
        };
        let rest: Vec<&str> = parts.collect();
        match cmd {
            "clear" => {
                self.clear_messages();
                vec![SidebarLeftAction::AiClearMessages]
            }
            "model" => {
                if let Some(id) = rest.first() {
                    if self.select_model(id) {
                        self.push_message(ChatRole::Interface, format!("Model set to: {id}"));
                        vec![SidebarLeftAction::AiSelectModel((*id).to_string())]
                    } else {
                        self.push_message(ChatRole::Interface, format!("Unknown model: {id}"));
                        Vec::new()
                    }
                } else {
                    self.push_message(ChatRole::Interface, "Usage: /model MODEL_ID");
                    Vec::new()
                }
            }
            "attach" => {
                let path = rest.join(" ");
                if !path.is_empty() {
                    self.attach_file(&path);
                    vec![SidebarLeftAction::AiAttachFile(path)]
                } else {
                    Vec::new()
                }
            }
            "refresh" => {
                self.push_message(ChatRole::Interface, "Refreshing local models...");
                vec![SidebarLeftAction::AiRefreshLocalModels]
            }
            "temp" => {
                if let Some(v) = rest.first().and_then(|s| s.parse::<f32>().ok()) {
                    self.temperature = v.clamp(0.0, 2.0);
                    self.push_message(
                        ChatRole::Interface,
                        format!("Temperature set to: {:.2}", self.temperature),
                    );
                } else {
                    self.push_message(
                        ChatRole::Interface,
                        format!("Current temperature: {:.2}", self.temperature),
                    );
                }
                Vec::new()
            }
            other => {
                self.push_message(ChatRole::Interface, format!("Unknown command: {other}"));
                Vec::new()
            }
        }
    }

    pub fn export_markdown(&self) -> String {
        let mut out = String::new();
        for msg in &self.messages {
            out.push_str(&format!("### {}\n\n{}\n\n", msg.role.label(), msg.content));
        }
        out
    }

    pub fn handle_key(&mut self, key: SidebarLeftKey, mods: KeyModifiers) -> Vec<SidebarLeftAction> {
        if mods.ctrl && mods.shift && matches!(key, SidebarLeftKey::Char('O' | 'o')) {
            self.clear_messages();
            return vec![SidebarLeftAction::AiClearMessages];
        }
        match key {
            SidebarLeftKey::Enter if !mods.shift => {
                let text = self.prompt_input.clone();
                self.submit_prompt(&text)
            }
            SidebarLeftKey::Backspace => {
                self.prompt_input.pop();
                Vec::new()
            }
            SidebarLeftKey::PageUp => {
                self.scroll_offset = (self.scroll_offset - 120.0).max(0.0);
                Vec::new()
            }
            SidebarLeftKey::PageDown => {
                self.scroll_offset += 120.0;
                Vec::new()
            }
            SidebarLeftKey::Char(c) if !mods.ctrl && !mods.alt => {
                self.prompt_input.push(c);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    pub fn build_nodes(&self, rect: Rect, theme: &SidebarTheme) -> (Vec<DrawNode>, Vec<HitRegion>) {
        let mut nodes = Vec::new();
        let mut hits = Vec::new();

        // Top toolbar: Model selector + Clear + Export + Attach
        let bar_h = 34.0;
        let btn_w = 30.0;
        let gap = 6.0;
        let selector_w = (rect.w - (btn_w + gap) * 3.0).max(80.0);
        let selector_rect = Rect::new(rect.x, rect.y, selector_w, bar_h);
        nodes.push(DrawNode::RoundedRect {
            rect: selector_rect,
            corners: Corners::all(10.0),
            fill: theme.layer2,
            border: Some((1.0, theme.outline)),
        });
        let active_label = self
            .active_model()
            .map(|m| m.label.as_str())
            .unwrap_or("Select model");
        nodes.push(DrawNode::Text {
            rect: Rect::new(selector_rect.x + 10.0, selector_rect.y + 7.0, selector_w - 30.0, 20.0),
            text: active_label.to_string(),
            size_px: 12.0,
            color: theme.on_layer,
            align: TextAlign::Left,
            bold: true,
            monospace: false,
        });
        nodes.push(DrawNode::Icon {
            rect: Rect::new(selector_rect.right() - 22.0, selector_rect.y + 7.0, 18.0, 18.0),
            name: "expand_more".to_string(),
            size_px: 16.0,
            color: theme.subtext,
            filled: false,
        });
        hits.push(HitRegion {
            id: "ai.model_selector".to_string(),
            rect: selector_rect,
            action: SidebarLeftAction::AiToggleModelDropdown,
        });

        let toolbar_buttons = [
            ("ai.attach", "attach_file", SidebarLeftAction::AiAttachFile(String::new())),
            ("ai.export", "download", SidebarLeftAction::AiExportMarkdown),
            ("ai.clear", "delete_sweep", SidebarLeftAction::AiClearMessages),
        ];
        for (i, (id, icon, action)) in toolbar_buttons.into_iter().enumerate() {
            let r = Rect::new(
                selector_rect.right() + gap + i as f32 * (btn_w + gap),
                rect.y,
                btn_w,
                bar_h,
            );
            nodes.push(DrawNode::RoundedRect {
                rect: r,
                corners: Corners::all(10.0),
                fill: theme.layer2,
                border: None,
            });
            nodes.push(DrawNode::Icon {
                rect: r,
                name: icon.to_string(),
                size_px: 16.0,
                color: theme.subtext,
                filled: false,
            });
            hits.push(HitRegion {
                id: id.to_string(),
                rect: r,
                action,
            });
        }

        // Input box pinned at bottom
        let input_h = 44.0;
        let input_rect = Rect::new(rect.x, rect.bottom() - input_h, rect.w, input_h);
        nodes.push(DrawNode::RoundedRect {
            rect: input_rect,
            corners: Corners::all(14.0),
            fill: theme.layer2,
            border: Some((1.0, theme.outline)),
        });
        let display_prompt = if self.prompt_input.is_empty() {
            "Message or type / for commands..."
        } else {
            &self.prompt_input
        };
        nodes.push(DrawNode::Text {
            rect: Rect::new(input_rect.x + 12.0, input_rect.y + 12.0, (input_rect.w - 58.0).max(0.0), 20.0),
            text: display_prompt.to_string(),
            size_px: 12.5,
            color: if self.prompt_input.is_empty() {
                theme.subtext
            } else {
                theme.on_layer
            },
            align: TextAlign::Left,
            bold: false,
            monospace: false,
        });
        let send_rect = Rect::new(input_rect.right() - 36.0, input_rect.y + 7.0, 30.0, 30.0);
        nodes.push(DrawNode::RoundedRect {
            rect: send_rect,
            corners: Corners::all(15.0),
            fill: theme.primary,
            border: None,
        });
        nodes.push(DrawNode::Icon {
            rect: send_rect,
            name: if self.streaming { "stop" } else { "send" }.to_string(),
            size_px: 16.0,
            color: theme.on_primary,
            filled: true,
        });
        hits.push(HitRegion {
            id: "ai.send".to_string(),
            rect: send_rect,
            action: if self.streaming {
                SidebarLeftAction::AiCancelStream
            } else {
                SidebarLeftAction::AiSubmitPrompt(self.prompt_input.clone())
            },
        });

        // Message list
        let list_y = rect.y + bar_h + 8.0;
        let list_h = (input_rect.y - list_y - 8.0).max(0.0);
        let mut cursor_y = list_y;
        for msg in &self.messages {
            let segments = split_message_segments(&msg.content);
            let mut body_h = 0.0f32;
            for seg in &segments {
                match seg {
                    MessageSegment::Text(t) => {
                        let lines = t.lines().count().max(1) as f32;
                        body_h += lines * 15.5 + 4.0;
                    }
                    MessageSegment::Code { code, .. } => {
                        let lines = code.lines().count().max(1) as f32;
                        body_h += 24.0 + lines * 14.5 + 12.0 + 6.0;
                    }
                }
            }
            let bubble_h = (28.0 + body_h.max(16.0) + 6.0).min(list_h.max(64.0));
            if cursor_y + bubble_h > list_y + list_h + 1.0 {
                break;
            }
            let is_user = msg.role == ChatRole::User;
            let bubble_w = (rect.w * if is_user { 0.85 } else { 0.96 }).max(60.0);
            let bubble_x = if is_user {
                rect.right() - bubble_w
            } else {
                rect.x
            };
            let bubble_rect = Rect::new(bubble_x, cursor_y, bubble_w, bubble_h);
            nodes.push(DrawNode::RoundedRect {
                rect: bubble_rect,
                corners: Corners::all(12.0),
                fill: if is_user {
                    theme.secondary_container
                } else {
                    theme.layer2
                },
                border: None,
            });
            nodes.push(DrawNode::Text {
                rect: Rect::new(bubble_rect.x + 10.0, bubble_rect.y + 6.0, bubble_w - 20.0, 14.0),
                text: msg.role.label().to_string(),
                size_px: 10.5,
                color: theme.subtext,
                align: TextAlign::Left,
                bold: true,
                monospace: false,
            });

            if msg.streaming {
                nodes.push(DrawNode::ProgressSpinner {
                    center_x: bubble_rect.right() - 16.0,
                    center_y: bubble_rect.y + 13.0,
                    radius: 6.0,
                    color: theme.primary,
                });
            }

            let mut inner_y = bubble_rect.y + 24.0;
            let inner_w = (bubble_w - 20.0).max(20.0);
            let max_y = bubble_rect.bottom() - 6.0;
            let mut code_idx = 0usize;

            for seg in segments {
                if inner_y >= max_y {
                    break;
                }
                match seg {
                    MessageSegment::Text(t) => {
                        let lines = t.lines().count().max(1) as f32;
                        let h = (lines * 15.5).min((max_y - inner_y).max(0.0));
                        nodes.push(DrawNode::Text {
                            rect: Rect::new(bubble_rect.x + 10.0, inner_y, inner_w, h),
                            text: t,
                            size_px: 12.0,
                            color: if is_user {
                                theme.on_secondary_container
                            } else {
                                theme.on_layer
                            },
                            align: TextAlign::Left,
                            bold: false,
                            monospace: false,
                        });
                        inner_y += h + 4.0;
                    }
                    MessageSegment::Code { lang, code } => {
                        let lines = code.lines().count().max(1) as f32;
                        let card_h = (24.0 + lines * 14.5 + 10.0).min((max_y - inner_y).max(0.0));
                        let card_rect = Rect::new(bubble_rect.x + 8.0, inner_y, (bubble_w - 16.0).max(20.0), card_h);
                        nodes.push(DrawNode::RoundedRect {
                            rect: card_rect,
                            corners: Corners::all(8.0),
                            fill: theme.layer0,
                            border: Some((1.0, theme.outline)),
                        });
                        let lang_label = if lang.is_empty() { "code" } else { lang.as_str() };
                        nodes.push(DrawNode::Text {
                            rect: Rect::new(card_rect.x + 8.0, card_rect.y + 4.0, (card_rect.w - 72.0).max(20.0), 16.0),
                            text: lang_label.to_string(),
                            size_px: 10.0,
                            color: theme.subtext,
                            align: TextAlign::Left,
                            bold: true,
                            monospace: true,
                        });
                        let copy_rect = Rect::new(card_rect.right() - 56.0, card_rect.y + 3.0, 50.0, 18.0);
                        nodes.push(DrawNode::RoundedRect {
                            rect: copy_rect,
                            corners: Corners::all(6.0),
                            fill: theme.primary.with_alpha(0.2),
                            border: None,
                        });
                        nodes.push(DrawNode::Text {
                            rect: copy_rect,
                            text: "Copy".to_string(),
                            size_px: 9.5,
                            color: theme.primary,
                            align: TextAlign::Center,
                            bold: true,
                            monospace: false,
                        });
                        hits.push(HitRegion {
                            id: format!("ai.copy_code.{}.{}", msg.id, code_idx),
                            rect: copy_rect,
                            action: SidebarLeftAction::AiCopyCodeBlock {
                                message_id: msg.id,
                                block_index: code_idx,
                            },
                        });
                        if card_h > 26.0 {
                            nodes.push(DrawNode::Text {
                                rect: Rect::new(card_rect.x + 8.0, card_rect.y + 24.0, (card_rect.w - 16.0).max(12.0), (card_h - 30.0).max(10.0)),
                                text: code,
                                size_px: 11.0,
                                color: theme.on_layer,
                                align: TextAlign::Left,
                                bold: false,
                                monospace: true,
                            });
                        }
                        code_idx += 1;
                        inner_y += card_h + 6.0;
                    }
                }
            }
            cursor_y += bubble_h + 8.0;
        }

        // Model selector dropdown overlay
        if self.model_dropdown_open {
            let item_h = 30.0;
            let drop_h = self.models.len() as f32 * item_h + 8.0;
            let drop_rect = Rect::new(rect.x, rect.y + bar_h + 4.0, selector_w, drop_h);
            nodes.push(DrawNode::RoundedRect {
                rect: drop_rect,
                corners: Corners::all(10.0),
                fill: theme.layer0,
                border: Some((1.0, theme.outline)),
            });
            for (i, m) in self.models.iter().enumerate() {
                let r = Rect::new(drop_rect.x + 4.0, drop_rect.y + 4.0 + i as f32 * item_h, drop_rect.w - 8.0, item_h - 2.0);
                let active = m.id == self.active_model_id;
                if active {
                    nodes.push(DrawNode::RoundedRect {
                        rect: r,
                        corners: Corners::all(6.0),
                        fill: theme.primary.with_alpha(0.2),
                        border: None,
                    });
                }
                nodes.push(DrawNode::Text {
                    rect: Rect::new(r.x + 8.0, r.y + 5.0, r.w - 16.0, 18.0),
                    text: m.label.clone(),
                    size_px: 12.0,
                    color: if active { theme.primary } else { theme.on_layer },
                    align: TextAlign::Left,
                    bold: active,
                    monospace: false,
                });
                hits.push(HitRegion {
                    id: format!("ai.model.{}", m.id),
                    rect: r,
                    action: SidebarLeftAction::AiSelectModel(m.id.clone()),
                });
            }
        }

        (nodes, hits)
    }
}

pub fn extract_code_blocks(markdown: &str) -> Vec<ChatCodeBlock> {
    let mut blocks = Vec::new();
    let lines: Vec<&str> = markdown.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        if let Some(rest) = lines[i].trim().strip_prefix("```") {
            let lang = rest.trim().to_string();
            let mut code = String::new();
            i += 1;
            while i < lines.len() {
                if lines[i].trim().starts_with("```") {
                    i += 1;
                    break;
                }
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(lines[i]);
                i += 1;
            }
            blocks.push(ChatCodeBlock { lang, code });
        } else {
            i += 1;
        }
    }
    blocks
}

enum MessageSegment {
    Text(String),
    Code { lang: String, code: String },
}

fn split_message_segments(markdown: &str) -> Vec<MessageSegment> {
    let mut segments = Vec::new();
    let lines: Vec<&str> = markdown.lines().collect();
    let mut i = 0usize;
    let mut text_buf: Vec<&str> = Vec::new();

    let flush_text = |buf: &mut Vec<&str>, out: &mut Vec<MessageSegment>| {
        if !buf.is_empty() {
            let joined = buf.join("\n");
            let trimmed = joined.trim();
            if !trimmed.is_empty() {
                out.push(MessageSegment::Text(trimmed.to_string()));
            }
            buf.clear();
        }
    };

    while i < lines.len() {
        if let Some(rest) = lines[i].trim().strip_prefix("```") {
            flush_text(&mut text_buf, &mut segments);
            let lang = rest.trim().to_string();
            let mut code = String::new();
            i += 1;
            while i < lines.len() {
                if lines[i].trim().starts_with("```") {
                    i += 1;
                    break;
                }
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(lines[i]);
                i += 1;
            }
            segments.push(MessageSegment::Code { lang, code });
        } else {
            text_buf.push(lines[i]);
            i += 1;
        }
    }
    flush_text(&mut text_buf, &mut segments);
    segments
}
