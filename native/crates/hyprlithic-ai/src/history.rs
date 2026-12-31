//! Conversation history model, attachments, tool calls, and markdown tokenization.

use crate::json::{JsonValue, parse_json};
use hyprlithic_ipc::json_escape;
use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageRole {
    System,
    User,
    Assistant,
    Tool,
    Interface,
}

impl MessageRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Tool => "tool",
            Self::Interface => "interface",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "system" => Self::System,
            "user" => Self::User,
            "assistant" | "model" => Self::Assistant,
            "tool" | "function" => Self::Tool,
            _ => Self::Interface,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Attachment {
    pub local_file_path: String,
    pub file_uri: String,
    pub mime_type: String,
    pub display_name: String,
    pub size_bytes: u64,
}

impl Attachment {
    pub fn from_path(path: impl Into<String>, mime_type: impl Into<String>) -> Self {
        let raw = path.into();
        let trimmed = trim_file_protocol(&raw).to_string();
        let display_name = trimmed
            .rsplit('/')
            .next()
            .unwrap_or(&trimmed)
            .to_string();
        Self {
            local_file_path: trimmed,
            file_uri: String::new(),
            mime_type: mime_type.into(),
            display_name,
            size_bytes: 0,
        }
    }

    pub fn is_image(&self) -> bool {
        self.mime_type.starts_with("image/")
            || matches!(
                self.local_file_path
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg"
            )
    }
}

pub fn trim_file_protocol(path: &str) -> &str {
    path.strip_prefix("file://").unwrap_or(path)
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub args_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AnnotationSource {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Annotation {
    pub start_index: usize,
    pub end_index: usize,
    pub text: String,
    pub url: String,
    pub sources: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TokenUsage {
    pub input: i64,
    pub output: i64,
    pub total: i64,
}

impl TokenUsage {
    pub const UNKNOWN: Self = Self {
        input: -1,
        output: -1,
        total: -1,
    };

    pub fn recompute_total(&mut self) {
        if self.input >= 0 && self.output >= 0 {
            self.total = self.input + self.output;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiMessage {
    pub id: u64,
    pub role: MessageRole,
    pub content: String,
    pub raw_content: String,
    pub model: String,
    pub thinking: bool,
    pub done: bool,
    pub visible_to_user: bool,
    pub attachments: Vec<Attachment>,
    pub annotations: Vec<Annotation>,
    pub annotation_sources: Vec<AnnotationSource>,
    pub search_queries: Vec<String>,
    pub function_name: String,
    pub function_call: Option<ToolCall>,
    pub function_response: String,
    pub function_pending: bool,
    pub token_usage: TokenUsage,
    pub timestamp_ms: u64,
}

impl AiMessage {
    pub fn new(id: u64, role: MessageRole, content: impl Into<String>, model: impl Into<String>) -> Self {
        let text = content.into();
        Self {
            id,
            role,
            raw_content: text.clone(),
            content: text,
            model: model.into(),
            thinking: role == MessageRole::Assistant,
            done: role != MessageRole::Assistant,
            visible_to_user: true,
            attachments: Vec::new(),
            annotations: Vec::new(),
            annotation_sources: Vec::new(),
            search_queries: Vec::new(),
            function_name: String::new(),
            function_call: None,
            function_response: String::new(),
            function_pending: false,
            token_usage: TokenUsage::UNKNOWN,
            timestamp_ms: 0,
        }
    }

    pub fn append_delta(&mut self, delta: &str) {
        if !delta.is_empty() {
            self.content.push_str(delta);
            self.raw_content.push_str(delta);
        }
    }

    pub fn tokens(&self) -> Vec<MarkdownBlock> {
        tokenize_markdown(&self.content)
    }

    pub fn to_json(&self) -> String {
        let mut s = String::with_capacity(256 + self.raw_content.len());
        let _ = write!(
            s,
            "{{\"id\":{},\"role\":\"{}\",\"content\":\"{}\",\"rawContent\":\"{}\",\"model\":\"{}\",\"thinking\":{},\"done\":{},\"visibleToUser\":{},\"functionName\":\"{}\",\"functionResponse\":\"{}\",\"timestampMs\":{},\"attachments\":[",
            self.id,
            self.role.as_str(),
            json_escape(&self.content),
            json_escape(&self.raw_content),
            json_escape(&self.model),
            self.thinking,
            self.done,
            self.visible_to_user,
            json_escape(&self.function_name),
            json_escape(&self.function_response),
            self.timestamp_ms,
        );
        for (i, att) in self.attachments.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(
                s,
                "{{\"localFilePath\":\"{}\",\"fileUri\":\"{}\",\"mimeType\":\"{}\",\"displayName\":\"{}\",\"sizeBytes\":{}}}",
                json_escape(&att.local_file_path),
                json_escape(&att.file_uri),
                json_escape(&att.mime_type),
                json_escape(&att.display_name),
                att.size_bytes,
            );
        }
        let _ = write!(
            s,
            "],\"tokenUsage\":{{\"input\":{},\"output\":{},\"total\":{}}}}}",
            self.token_usage.input, self.token_usage.output, self.token_usage.total
        );
        s
    }

    pub fn from_json_value(v: &JsonValue) -> Result<Self, String> {
        let role = v
            .get("role")
            .and_then(|x| x.as_str())
            .map(MessageRole::parse)
            .ok_or_else(|| "message missing 'role'".to_string())?;
        let raw_content = v
            .get("rawContent")
            .or_else(|| v.get("content"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let content = v
            .get("content")
            .and_then(|x| x.as_str())
            .unwrap_or(&raw_content)
            .to_string();
        let mut msg = AiMessage::new(
            v.get("id").and_then(|x| x.as_u64()).unwrap_or(0),
            role,
            raw_content,
            v.get("model").and_then(|x| x.as_str()).unwrap_or(""),
        );
        msg.content = content;
        msg.thinking = v.get("thinking").and_then(|x| x.as_bool()).unwrap_or(false);
        msg.done = v.get("done").and_then(|x| x.as_bool()).unwrap_or(true);
        msg.visible_to_user = v
            .get("visibleToUser")
            .and_then(|x| x.as_bool())
            .unwrap_or(true);
        msg.function_name = v
            .get("functionName")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        msg.function_response = v
            .get("functionResponse")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        msg.timestamp_ms = v.get("timestampMs").and_then(|x| x.as_u64()).unwrap_or(0);
        if let Some(atts) = v.get("attachments").and_then(|x| x.as_array()) {
            for a in atts {
                msg.attachments.push(Attachment {
                    local_file_path: a
                        .get("localFilePath")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    file_uri: a
                        .get("fileUri")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    mime_type: a
                        .get("mimeType")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    display_name: a
                        .get("displayName")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    size_bytes: a.get("sizeBytes").and_then(|x| x.as_u64()).unwrap_or(0),
                });
            }
        }
        if let Some(u) = v.get("tokenUsage") {
            msg.token_usage = TokenUsage {
                input: u.get("input").and_then(|x| x.as_i64()).unwrap_or(-1),
                output: u.get("output").and_then(|x| x.as_i64()).unwrap_or(-1),
                total: u.get("total").and_then(|x| x.as_i64()).unwrap_or(-1),
            };
        }
        Ok(msg)
    }
}

#[derive(Debug, Clone)]
pub struct Conversation {
    pub messages: Vec<AiMessage>,
    pub system_prompt: String,
    pub temperature: f64,
    pub active_model_id: String,
    next_id: u64,
}

impl Default for Conversation {
    fn default() -> Self {
        Self::new("You are a helpful assistant.", 0.5)
    }
}

impl Conversation {
    pub fn new(system_prompt: impl Into<String>, temperature: f64) -> Self {
        Self {
            messages: Vec::new(),
            system_prompt: system_prompt.into(),
            temperature: temperature.clamp(0.0, 2.0),
            active_model_id: String::new(),
            next_id: 1,
        }
    }

    pub fn push_message(
        &mut self,
        role: MessageRole,
        content: impl Into<String>,
        model: impl Into<String>,
    ) -> &mut AiMessage {
        let id = self.next_id;
        self.next_id += 1;
        let msg = AiMessage::new(id, role, content, model);
        self.messages.push(msg);
        self.messages.last_mut().unwrap()
    }

    pub fn clear(&mut self) {
        self.messages.clear();
    }

    pub fn export_markdown(&self) -> String {
        let mut out = String::new();
        if !self.system_prompt.is_empty() {
            let _ = writeln!(out, "<!-- system: {} -->\n", self.system_prompt);
        }
        for msg in &self.messages {
            if !msg.visible_to_user {
                continue;
            }
            let header = match msg.role {
                MessageRole::User => "User".to_string(),
                MessageRole::Assistant if !msg.model.is_empty() => {
                    format!("Assistant ({})", msg.model)
                }
                MessageRole::Assistant => "Assistant".to_string(),
                MessageRole::Tool => format!("Tool ({})", msg.function_name),
                MessageRole::System => "System".to_string(),
                MessageRole::Interface => "Notice".to_string(),
            };
            let _ = writeln!(out, "### {header}\n\n{}\n", msg.content);
        }
        out
    }

    pub fn export_json(&self) -> String {
        let mut s = String::with_capacity(512);
        let _ = write!(
            s,
            "{{\"systemPrompt\":\"{}\",\"temperature\":{:.2},\"activeModelId\":\"{}\",\"messages\":[",
            json_escape(&self.system_prompt),
            self.temperature,
            json_escape(&self.active_model_id),
        );
        for (i, msg) in self.messages.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&msg.to_json());
        }
        s.push_str("]}");
        s
    }

    pub fn import_json(raw: &str) -> Result<Self, String> {
        let val = parse_json(raw)?;
        let system_prompt = val
            .get("systemPrompt")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let temperature = val
            .get("temperature")
            .and_then(|x| x.as_f64())
            .unwrap_or(0.5);
        let active_model_id = val
            .get("activeModelId")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let mut conv = Self::new(system_prompt, temperature);
        conv.active_model_id = active_model_id;
        if let Some(arr) = val.get("messages").and_then(|x| x.as_array()) {
            for item in arr {
                let msg = AiMessage::from_json_value(item)?;
                conv.next_id = conv.next_id.max(msg.id + 1);
                conv.messages.push(msg);
            }
        }
        Ok(conv)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineSpan {
    Text(String),
    Bold(String),
    Italic(String),
    Code(String),
    Link { text: String, url: String },
    InlineMath(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownBlock {
    Heading { level: u8, spans: Vec<InlineSpan> },
    Paragraph(Vec<InlineSpan>),
    CodeBlock { lang: String, code: String, closed: bool },
    ThinkBlock { content: String, closed: bool },
    ListItem { ordered: bool, index: usize, spans: Vec<InlineSpan> },
    Quote(Vec<InlineSpan>),
    MathBlock { expr: String, closed: bool },
    HorizontalRule,
}

pub fn tokenize_markdown(input: &str) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    let lines: Vec<&str> = input.lines().collect();
    let mut i = 0usize;
    let mut paragraph_buf: Vec<&str> = Vec::new();

    let flush_paragraph = |buf: &mut Vec<&str>, out: &mut Vec<MarkdownBlock>| {
        if !buf.is_empty() {
            let joined = buf.join("\n");
            out.push(MarkdownBlock::Paragraph(tokenize_inline(&joined)));
            buf.clear();
        }
    };

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if let Some(after_open) = trimmed.strip_prefix("<think>") {
            flush_paragraph(&mut paragraph_buf, &mut blocks);
            let mut content = String::new();
            if let Some(pos) = after_open.find("</think>") {
                content.push_str(after_open[..pos].trim());
                blocks.push(MarkdownBlock::ThinkBlock {
                    content,
                    closed: true,
                });
                i += 1;
                continue;
            }
            if !after_open.trim().is_empty() {
                content.push_str(after_open.trim());
            }
            i += 1;
            let mut closed = false;
            while i < lines.len() {
                let l = lines[i];
                if let Some(pos) = l.find("</think>") {
                    let before = l[..pos].trim_end();
                    if !before.is_empty() {
                        if !content.is_empty() {
                            content.push('\n');
                        }
                        content.push_str(before);
                    }
                    closed = true;
                    i += 1;
                    break;
                }
                if !content.is_empty() {
                    content.push('\n');
                }
                content.push_str(l);
                i += 1;
            }
            blocks.push(MarkdownBlock::ThinkBlock {
                content: content.trim().to_string(),
                closed,
            });
            continue;
        }

        if let Some(after_fence) = trimmed.strip_prefix("```") {
            flush_paragraph(&mut paragraph_buf, &mut blocks);
            let lang = after_fence.trim().to_string();
            let mut code = String::new();
            let mut closed = false;
            i += 1;
            while i < lines.len() {
                if lines[i].trim().starts_with("```") {
                    closed = true;
                    i += 1;
                    break;
                }
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(lines[i]);
                i += 1;
            }
            blocks.push(MarkdownBlock::CodeBlock { lang, code, closed });
            continue;
        }

        if let Some(after_math) = trimmed.strip_prefix("$$") {
            flush_paragraph(&mut paragraph_buf, &mut blocks);
            if let Some(end_pos) = after_math.find("$$") {
                blocks.push(MarkdownBlock::MathBlock {
                    expr: after_math[..end_pos].trim().to_string(),
                    closed: true,
                });
                i += 1;
                continue;
            }
            let mut expr = after_math.trim().to_string();
            let mut closed = false;
            i += 1;
            while i < lines.len() {
                if let Some(end_pos) = lines[i].find("$$") {
                    let before = lines[i][..end_pos].trim();
                    if !before.is_empty() {
                        if !expr.is_empty() {
                            expr.push('\n');
                        }
                        expr.push_str(before);
                    }
                    closed = true;
                    i += 1;
                    break;
                }
                if !expr.is_empty() {
                    expr.push('\n');
                }
                expr.push_str(lines[i]);
                i += 1;
            }
            blocks.push(MarkdownBlock::MathBlock {
                expr: expr.trim().to_string(),
                closed,
            });
            continue;
        }

        if trimmed.is_empty() {
            flush_paragraph(&mut paragraph_buf, &mut blocks);
            i += 1;
            continue;
        }

        if matches!(trimmed, "---" | "***" | "___") {
            flush_paragraph(&mut paragraph_buf, &mut blocks);
            blocks.push(MarkdownBlock::HorizontalRule);
            i += 1;
            continue;
        }

        let hash_count = trimmed.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hash_count) && trimmed.as_bytes().get(hash_count) == Some(&b' ') {
            flush_paragraph(&mut paragraph_buf, &mut blocks);
            let text = trimmed[hash_count + 1..].trim();
            blocks.push(MarkdownBlock::Heading {
                level: hash_count as u8,
                spans: tokenize_inline(text),
            });
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("> ") {
            flush_paragraph(&mut paragraph_buf, &mut blocks);
            blocks.push(MarkdownBlock::Quote(tokenize_inline(rest)));
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            flush_paragraph(&mut paragraph_buf, &mut blocks);
            blocks.push(MarkdownBlock::ListItem {
                ordered: false,
                index: 0,
                spans: tokenize_inline(rest),
            });
            i += 1;
            continue;
        }

        let digit_len = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digit_len > 0
            && trimmed.as_bytes().get(digit_len) == Some(&b'.')
            && trimmed.as_bytes().get(digit_len + 1) == Some(&b' ')
        {
            flush_paragraph(&mut paragraph_buf, &mut blocks);
            let index = trimmed[..digit_len].parse::<usize>().unwrap_or(1);
            let rest = &trimmed[digit_len + 2..];
            blocks.push(MarkdownBlock::ListItem {
                ordered: true,
                index,
                spans: tokenize_inline(rest),
            });
            i += 1;
            continue;
        }

        paragraph_buf.push(line);
        i += 1;
    }

    flush_paragraph(&mut paragraph_buf, &mut blocks);
    blocks
}

pub fn tokenize_inline(input: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut text = String::new();
    let bytes = input.as_bytes();
    let mut i = 0usize;

    let flush_text = |buf: &mut String, out: &mut Vec<InlineSpan>| {
        if !buf.is_empty() {
            out.push(InlineSpan::Text(std::mem::take(buf)));
        }
    };

    while i < bytes.len() {
        if bytes[i] == b'`'
            && let Some(end) = input[i + 1..].find('`')
        {
            flush_text(&mut text, &mut spans);
            spans.push(InlineSpan::Code(input[i + 1..i + 1 + end].to_string()));
            i = i + 1 + end + 1;
            continue;
        }

        if input[i..].starts_with("**")
            && let Some(end) = input[i + 2..].find("**")
        {
            flush_text(&mut text, &mut spans);
            spans.push(InlineSpan::Bold(input[i + 2..i + 2 + end].to_string()));
            i = i + 2 + end + 2;
            continue;
        }

        if bytes[i] == b'*'
            && !input[i..].starts_with("**")
            && let Some(end) = input[i + 1..].find('*')
            && end > 0
        {
            flush_text(&mut text, &mut spans);
            spans.push(InlineSpan::Italic(input[i + 1..i + 1 + end].to_string()));
            i = i + 1 + end + 1;
            continue;
        }

        if bytes[i] == b'$'
            && !input[i..].starts_with("$$")
            && let Some(end) = input[i + 1..].find('$')
            && end > 0
        {
            flush_text(&mut text, &mut spans);
            spans.push(InlineSpan::InlineMath(
                input[i + 1..i + 1 + end].to_string(),
            ));
            i = i + 1 + end + 1;
            continue;
        }

        if bytes[i] == b'['
            && let Some(close_bracket) = input[i + 1..].find(']')
        {
            let after_bracket = i + 1 + close_bracket + 1;
            if input[after_bracket..].starts_with('(')
                && let Some(close_paren) = input[after_bracket + 1..].find(')')
            {
                flush_text(&mut text, &mut spans);
                let link_text = input[i + 1..i + 1 + close_bracket].to_string();
                let url = input[after_bracket + 1..after_bracket + 1 + close_paren].to_string();
                spans.push(InlineSpan::Link {
                    text: link_text,
                    url,
                });
                i = after_bracket + 1 + close_paren + 1;
                continue;
            }
        }

        let ch = input[i..].chars().next().unwrap();
        text.push(ch);
        i += ch.len_utf8();
    }

    flush_text(&mut text, &mut spans);
    spans
}
