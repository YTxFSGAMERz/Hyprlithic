//! OpenAI, Gemini, Mistral, and Anthropic request formatters, streaming SSE chunk parsers,
//! and credential lookup (zero hardcoded API keys).

use crate::history::{
    AiMessage, Annotation, AnnotationSource, MessageRole, TokenUsage, ToolCall,
};
use crate::json::{JsonValue, parse_json};
use hyprlithic_ipc::json_escape;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub const LOCAL_IMAGE_PREFIX: &str = "__LOCAL_IMAGE_FILE__:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiFormat {
    OpenAi,
    Gemini,
    Mistral,
    Anthropic,
}

impl ApiFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Gemini => "gemini",
            Self::Mistral => "mistral",
            Self::Anthropic => "anthropic",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "gemini" => Self::Gemini,
            "mistral" => Self::Mistral,
            "anthropic" => Self::Anthropic,
            _ => Self::OpenAi,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthType {
    ApiKey,
    Bearer,
    Header,
    OAuth2Pkce,
    OAuth2Device,
    None,
}

impl AuthType {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "api_key" => Self::ApiKey,
            "bearer" => Self::Bearer,
            "header" => Self::Header,
            "oauth2_pkce" => Self::OAuth2Pkce,
            "oauth2_device" => Self::OAuth2Device,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiModelConfig {
    pub name: String,
    pub icon: String,
    pub description: String,
    pub homepage: String,
    pub endpoint: String,
    pub model: String,
    pub requires_key: bool,
    pub key_id: String,
    pub key_get_link: String,
    pub api_format: ApiFormat,
    pub auth_type: AuthType,
    pub auth_header: String,
    pub extra_headers: BTreeMap<String, String>,
    pub extra_params_json: Option<String>,
}

impl AiModelConfig {
    pub fn new(
        name: impl Into<String>,
        model: impl Into<String>,
        endpoint: impl Into<String>,
        api_format: ApiFormat,
        key_id: impl Into<String>,
    ) -> Self {
        let key_id_s = key_id.into();
        let requires_key = !key_id_s.is_empty();
        Self {
            name: name.into(),
            icon: String::new(),
            description: String::new(),
            homepage: String::new(),
            endpoint: endpoint.into(),
            model: model.into(),
            requires_key,
            key_id: key_id_s,
            key_get_link: String::new(),
            api_format,
            auth_type: if requires_key {
                match api_format {
                    ApiFormat::Gemini => AuthType::ApiKey,
                    ApiFormat::Anthropic => AuthType::Header,
                    _ => AuthType::Bearer,
                }
            } else {
                AuthType::None
            },
            auth_header: if api_format == ApiFormat::Anthropic {
                "x-api-key".to_string()
            } else {
                String::new()
            },
            extra_headers: BTreeMap::new(),
            extra_params_json: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialSource {
    SecretService,
    Environment(String),
    ConfigFile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCredential {
    pub secret: String,
    pub source: CredentialSource,
}

/// Resolves an API key from Secret Service callback, environment variable, or config map.
/// Never contains hardcoded keys.
pub fn resolve_api_key<F>(
    key_id: &str,
    env_var: Option<&str>,
    config_keys: &BTreeMap<String, String>,
    secret_service_lookup: F,
) -> Option<ResolvedCredential>
where
    F: FnOnce(&str) -> Option<String>,
{
    if !key_id.is_empty()
        && let Some(val) = secret_service_lookup(key_id)
        && !val.trim().is_empty()
    {
        return Some(ResolvedCredential {
            secret: val.trim().to_string(),
            source: CredentialSource::SecretService,
        });
    }

    let derived_env = if key_id.is_empty() {
        String::new()
    } else {
        format!(
            "HYPRLITHIC_AI_KEY_{}",
            key_id
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_uppercase()
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        )
    };
    let candidates: Vec<&str> = match env_var {
        Some(v) if !v.is_empty() => vec![v, derived_env.as_str()],
        _ => vec![derived_env.as_str()],
    };
    for var in candidates {
        if var.is_empty() {
            continue;
        }
        if let Ok(val) = std::env::var(var)
            && !val.trim().is_empty()
        {
            return Some(ResolvedCredential {
                secret: val.trim().to_string(),
                source: CredentialSource::Environment(var.to_string()),
            });
        }
    }

    if !key_id.is_empty()
        && let Some(val) = config_keys.get(key_id)
        && !val.trim().is_empty()
    {
        return Some(ResolvedCredential {
            secret: val.trim().to_string(),
            source: CredentialSource::ConfigFile,
        });
    }

    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequestSpec {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UploadedFileRef {
    pub uri: String,
    pub mime_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StreamChunkResult {
    pub delta_text: String,
    pub delta_reasoning: String,
    pub emitted_think_open: bool,
    pub emitted_think_close: bool,
    pub tool_call: Option<ToolCall>,
    pub token_usage: Option<TokenUsage>,
    pub uploaded_file: Option<UploadedFileRef>,
    pub annotations: Vec<Annotation>,
    pub annotation_sources: Vec<AnnotationSource>,
    pub search_queries: Vec<String>,
    pub error: Option<String>,
    pub finished: bool,
}

impl StreamChunkResult {
    pub fn apply_to_message(&self, message: &mut AiMessage) {
        if let Some(ref err) = self.error {
            let formatted = format!("**Error**: {err}");
            message.append_delta(&formatted);
            message.done = true;
            message.thinking = false;
            return;
        }
        if self.emitted_think_open {
            message.append_delta("\n\n<think>\n\n");
            message.thinking = true;
        }
        if !self.delta_reasoning.is_empty() {
            message.append_delta(&self.delta_reasoning);
        }
        if self.emitted_think_close {
            message.append_delta("\n\n</think>\n\n");
        }
        if !self.delta_text.is_empty() {
            message.append_delta(&self.delta_text);
        }
        if let Some(ref tc) = self.tool_call {
            message.function_name = tc.name.clone();
            message.function_call = Some(tc.clone());
            let formatted = format!("\n\n[[ Function: {}({}) ]]\n", tc.name, tc.args_json);
            message.append_delta(&formatted);
        }
        if let Some(usage) = self.token_usage {
            if usage.input >= 0 {
                message.token_usage.input = usage.input;
            }
            if usage.output >= 0 {
                message.token_usage.output = usage.output;
            }
            if usage.total >= 0 {
                message.token_usage.total = usage.total;
            } else {
                message.token_usage.recompute_total();
            }
        }
        if !self.annotation_sources.is_empty() {
            message.annotation_sources = self.annotation_sources.clone();
        }
        if !self.annotations.is_empty() {
            message.annotations = self.annotations.clone();
        }
        if !self.search_queries.is_empty() {
            message.search_queries = self.search_queries.clone();
        }
        if self.finished {
            message.done = true;
            message.thinking = false;
        }
    }
}

pub fn build_request(
    model: &AiModelConfig,
    messages: &[AiMessage],
    system_prompt: &str,
    temperature: f64,
    tools_json: Option<&str>,
    api_key: Option<&str>,
    pending_file_path: Option<&str>,
) -> HttpRequestSpec {
    let mut headers = vec![("Content-Type".to_string(), "application/json".to_string())];
    for (k, v) in &model.extra_headers {
        headers.push((k.clone(), v.clone()));
    }

    let url = match model.api_format {
        ApiFormat::Gemini => {
            if let Some(key) = api_key
                && !key.is_empty()
            {
                let sep = if model.endpoint.contains('?') { '&' } else { '?' };
                format!("{}{}key={}", model.endpoint, sep, key)
            } else {
                model.endpoint.clone()
            }
        }
        ApiFormat::Anthropic => {
            if let Some(key) = api_key
                && !key.is_empty()
            {
                headers.push(("x-api-key".to_string(), key.to_string()));
            }
            headers.push(("anthropic-version".to_string(), "2023-06-01".to_string()));
            model.endpoint.clone()
        }
        ApiFormat::OpenAi | ApiFormat::Mistral => {
            if let Some(key) = api_key
                && !key.is_empty()
            {
                match model.auth_type {
                    AuthType::Header if !model.auth_header.is_empty() => {
                        headers.push((model.auth_header.clone(), key.to_string()));
                    }
                    _ => {
                        headers.push(("Authorization".to_string(), format!("Bearer {key}")));
                    }
                }
            }
            model.endpoint.clone()
        }
    };

    let body = match model.api_format {
        ApiFormat::OpenAi => build_openai_request(
            &model.model,
            messages,
            system_prompt,
            temperature,
            tools_json,
            pending_file_path,
        ),
        ApiFormat::Gemini => build_gemini_request(
            messages,
            system_prompt,
            temperature,
            tools_json,
            pending_file_path,
        ),
        ApiFormat::Mistral => build_mistral_request(
            &model.model,
            messages,
            system_prompt,
            temperature,
            tools_json,
        ),
        ApiFormat::Anthropic => build_anthropic_request(
            &model.model,
            messages,
            system_prompt,
            temperature,
            tools_json,
            8192,
        ),
    };

    HttpRequestSpec {
        method: "POST".to_string(),
        url,
        headers,
        body,
    }
}

pub fn build_openai_request(
    model: &str,
    messages: &[AiMessage],
    system_prompt: &str,
    temperature: f64,
    tools_json: Option<&str>,
    pending_file_path: Option<&str>,
) -> String {
    let mut s = String::with_capacity(512);
    let _ = write!(
        s,
        "{{\"model\":\"{}\",\"stream\":true,\"temperature\":{:.2},\"messages\":[{{\"role\":\"system\",\"content\":\"{}\"}}",
        json_escape(model),
        temperature.clamp(0.0, 2.0),
        json_escape(system_prompt),
    );
    let last_idx = messages.len().saturating_sub(1);
    for (i, msg) in messages.iter().enumerate() {
        let image_path = if i == last_idx
            && let Some(p) = pending_file_path
            && !p.is_empty()
        {
            Some(p)
        } else {
            msg.attachments
                .first()
                .map(|a| a.local_file_path.as_str())
                .filter(|p| !p.is_empty())
        };
        if msg.role == MessageRole::User
            && let Some(path) = image_path
        {
            let _ = write!(
                s,
                ",{{\"role\":\"{}\",\"content\":[{{\"type\":\"text\",\"text\":\"{}\"}},{{\"type\":\"image_url\",\"image_url\":{{\"url\":\"{}{}\"}}}}]}}",
                msg.role.as_str(),
                json_escape(&msg.raw_content),
                LOCAL_IMAGE_PREFIX,
                json_escape(path),
            );
        } else {
            let _ = write!(
                s,
                ",{{\"role\":\"{}\",\"content\":\"{}\"}}",
                msg.role.as_str(),
                json_escape(&msg.raw_content),
            );
        }
    }
    s.push(']');
    if let Some(tools) = tools_json
        && !tools.trim().is_empty()
    {
        let _ = write!(s, ",\"tools\":{}", tools.trim());
    }
    s.push('}');
    s
}

pub fn build_gemini_request(
    messages: &[AiMessage],
    system_prompt: &str,
    temperature: f64,
    tools_json: Option<&str>,
    pending_file_path: Option<&str>,
) -> String {
    let mut s = String::with_capacity(512);
    s.push_str("{\"contents\":[");
    let last_idx = messages.len().saturating_sub(1);
    for (i, msg) in messages.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        let role = match msg.role {
            MessageRole::Assistant => "model",
            other => other.as_str(),
        };
        let _ = write!(s, "{{\"role\":\"{role}\",\"parts\":[");
        if let Some(ref tc) = msg.function_call
            && !msg.function_response.is_empty()
        {
            let _ = write!(
                s,
                "{{\"functionResponse\":{{\"name\":\"{}\",\"response\":{{\"content\":\"{}\"}}}}}}",
                json_escape(&tc.name),
                json_escape(&msg.function_response),
            );
        } else if let Some(ref tc) = msg.function_call {
            let _ = write!(
                s,
                "{{\"functionCall\":{{\"name\":\"{}\"}}}}",
                json_escape(&tc.name),
            );
        } else {
            let mut wrote_part = false;
            if i == last_idx
                && let Some(p) = pending_file_path
                && !p.is_empty()
            {
                s.push_str("{\"file_data\":{\"mime_type\":\"{{ fileMimeTypeVarName }}\",\"file_uri\":\"{{ fileUriVarName }}\"}}");
                wrote_part = true;
            }
            if wrote_part {
                s.push(',');
            }
            let _ = write!(s, "{{\"text\":\"{}\"}}", json_escape(&msg.raw_content));
            for att in &msg.attachments {
                if !att.file_uri.is_empty() {
                    let _ = write!(
                        s,
                        ",{{\"file_data\":{{\"mime_type\":\"{}\",\"file_uri\":\"{}\"}}}}",
                        json_escape(&att.mime_type),
                        json_escape(&att.file_uri),
                    );
                }
            }
        }
        s.push_str("]}");
    }
    let _ = write!(
        s,
        "],\"system_instruction\":{{\"parts\":[{{\"text\":\"{}\"}}]}},\"generationConfig\":{{\"temperature\":{:.2}}}",
        json_escape(system_prompt),
        temperature.clamp(0.0, 2.0),
    );
    if let Some(tools) = tools_json
        && !tools.trim().is_empty()
    {
        let _ = write!(s, ",\"tools\":{}", tools.trim());
    }
    s.push('}');
    s
}

pub fn build_mistral_request(
    model: &str,
    messages: &[AiMessage],
    system_prompt: &str,
    temperature: f64,
    tools_json: Option<&str>,
) -> String {
    let mut s = String::with_capacity(512);
    let _ = write!(
        s,
        "{{\"model\":\"{}\",\"stream\":true,\"temperature\":{:.2},\"messages\":[{{\"role\":\"system\",\"content\":\"{}\"}}",
        json_escape(model),
        temperature.clamp(0.0, 1.5),
        json_escape(system_prompt),
    );
    for msg in messages {
        if let Some(ref tc) = msg.function_call
            && !msg.function_response.is_empty()
        {
            let _ = write!(
                s,
                ",{{\"role\":\"tool\",\"name\":\"{}\",\"tool_call_id\":\"{}\",\"content\":\"{}\"}}",
                json_escape(&tc.name),
                json_escape(&tc.id),
                json_escape(&msg.function_response),
            );
        } else {
            let _ = write!(
                s,
                ",{{\"role\":\"{}\",\"content\":\"{}\"}}",
                msg.role.as_str(),
                json_escape(&msg.raw_content),
            );
        }
    }
    s.push(']');
    if let Some(tools) = tools_json
        && !tools.trim().is_empty()
    {
        let _ = write!(s, ",\"tools\":{}", tools.trim());
    }
    s.push('}');
    s
}

pub fn build_anthropic_request(
    model: &str,
    messages: &[AiMessage],
    system_prompt: &str,
    temperature: f64,
    tools_json: Option<&str>,
    max_tokens: u32,
) -> String {
    let mut s = String::with_capacity(512);
    let _ = write!(
        s,
        "{{\"model\":\"{}\",\"max_tokens\":{},\"stream\":true,\"temperature\":{:.2},\"messages\":[",
        json_escape(model),
        max_tokens,
        temperature.clamp(0.0, 1.0),
    );
    let mut first = true;
    for msg in messages {
        if !matches!(msg.role, MessageRole::User | MessageRole::Assistant) {
            continue;
        }
        if !first {
            s.push(',');
        }
        first = false;
        let _ = write!(
            s,
            "{{\"role\":\"{}\",\"content\":\"{}\"}}",
            msg.role.as_str(),
            json_escape(&msg.raw_content),
        );
    }
    s.push(']');
    if !system_prompt.is_empty() {
        let _ = write!(s, ",\"system\":\"{}\"", json_escape(system_prompt));
    }
    if let Some(tools) = tools_json
        && !tools.trim().is_empty()
    {
        let _ = write!(s, ",\"tools\":{}", tools.trim());
    }
    s.push('}');
    s
}

#[derive(Debug, Default)]
pub struct OpenAiStreamParser {
    pub is_reasoning: bool,
}

impl OpenAiStreamParser {
    pub fn reset(&mut self) {
        self.is_reasoning = false;
    }

    pub fn parse_line(&mut self, line: &str) -> StreamChunkResult {
        let mut out = StreamChunkResult::default();
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(':') {
            return out;
        }
        let clean = trimmed
            .strip_prefix("data:")
            .map(str::trim)
            .unwrap_or(trimmed);
        if clean.is_empty() || clean.starts_with(':') {
            return out;
        }
        if clean == "[DONE]" {
            if self.is_reasoning {
                self.is_reasoning = false;
                out.emitted_think_close = true;
            }
            out.finished = true;
            return out;
        }
        let Ok(json) = parse_json(clean) else {
            out.delta_text = line.to_string();
            return out;
        };
        if let Some(err) = json.get("error") {
            out.error = Some(
                err.get("message")
                    .and_then(|x| x.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| err.to_json()),
            );
            out.finished = true;
            return out;
        }
        let delta_content = json
            .get("choices")
            .and_then(|c| c.get_index(0))
            .and_then(|c| c.get("delta"))
            .and_then(|d| d.get("content"))
            .and_then(|x| x.as_str())
            .or_else(|| {
                json.get("message")
                    .and_then(|m| m.get("content"))
                    .and_then(|x| x.as_str())
            });
        let delta_reasoning = json
            .get("choices")
            .and_then(|c| c.get_index(0))
            .and_then(|c| c.get("delta"))
            .and_then(|d| d.get("reasoning").or_else(|| d.get("reasoning_content")))
            .and_then(|x| x.as_str());

        if let Some(text) = delta_content
            && !text.is_empty()
        {
            if self.is_reasoning {
                self.is_reasoning = false;
                out.emitted_think_close = true;
            }
            out.delta_text = text.to_string();
        } else if let Some(reasoning) = delta_reasoning
            && !reasoning.is_empty()
        {
            if !self.is_reasoning {
                self.is_reasoning = true;
                out.emitted_think_open = true;
            }
            out.delta_reasoning = reasoning.to_string();
        }

        if let Some(tc) = json
            .get("choices")
            .and_then(|c| c.get_index(0))
            .and_then(|c| c.get("delta"))
            .and_then(|d| d.get("tool_calls"))
            .and_then(|t| t.get_index(0))
        {
            let id = tc.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let func = tc.get("function");
            let name = func
                .and_then(|f| f.get("name"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let args_json = func
                .and_then(|f| f.get("arguments"))
                .and_then(|x| x.as_str())
                .unwrap_or("{}")
                .to_string();
            if !name.is_empty() {
                out.tool_call = Some(ToolCall {
                    id,
                    name,
                    args_json,
                });
            }
        }

        if let Some(usage) = json.get("usage") {
            out.token_usage = Some(TokenUsage {
                input: usage.get("prompt_tokens").and_then(|x| x.as_i64()).unwrap_or(-1),
                output: usage
                    .get("completion_tokens")
                    .and_then(|x| x.as_i64())
                    .unwrap_or(-1),
                total: usage.get("total_tokens").and_then(|x| x.as_i64()).unwrap_or(-1),
            });
        }

        if json.get("done").and_then(|x| x.as_bool()) == Some(true) {
            out.finished = true;
        }
        out
    }
}

#[derive(Debug, Default)]
pub struct GeminiStreamParser {
    buffer: String,
}

impl GeminiStreamParser {
    pub fn reset(&mut self) {
        self.buffer.clear();
    }

    pub fn parse_line(&mut self, line: &str) -> StreamChunkResult {
        let trimmed = line.trim();
        if let Some(sse) = trimmed.strip_prefix("data:") {
            let clean = sse.trim();
            if clean.is_empty() || clean == "[DONE]" {
                return StreamChunkResult {
                    finished: clean == "[DONE]",
                    ..Default::default()
                };
            }
            self.buffer.clear();
            self.buffer.push_str(clean);
            return self.parse_buffer();
        }
        if let Some(rest) = trimmed.strip_prefix('[') {
            self.buffer.push_str(rest.trim());
            StreamChunkResult::default()
        } else if trimmed == "]" || trimmed.starts_with(',') {
            self.parse_buffer()
        } else {
            self.buffer.push_str(trimmed);
            StreamChunkResult::default()
        }
    }

    pub fn finish(&mut self) -> StreamChunkResult {
        self.parse_buffer()
    }

    fn parse_buffer(&mut self) -> StreamChunkResult {
        let mut out = StreamChunkResult::default();
        let raw = std::mem::take(&mut self.buffer);
        let raw = raw.trim();
        if raw.is_empty() {
            return out;
        }
        let Ok(json) = parse_json(raw) else {
            out.delta_text = raw.to_string();
            return out;
        };

        if let Some(up) = json.get("uploadedFile") {
            out.uploaded_file = Some(UploadedFileRef {
                uri: up.get("uri").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                mime_type: up
                    .get("mimeType")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
            });
            return out;
        }

        if let Some(err) = json.get("error") {
            let code = err.get("code").and_then(|x| x.as_i64()).unwrap_or(0);
            let msg = err
                .get("message")
                .and_then(|x| x.as_str())
                .unwrap_or("unknown error");
            out.error = Some(if code != 0 {
                format!("({code}) {msg}")
            } else {
                msg.to_string()
            });
            out.finished = true;
            return out;
        }

        if let Some(cand) = json.get("candidates").and_then(|c| c.get_index(0)) {
            if cand.get("finishReason").and_then(|x| x.as_str()).is_some() {
                out.finished = true;
            }
            if let Some(part) = cand
                .get("content")
                .and_then(|c| c.get("parts"))
                .and_then(|p| p.get_index(0))
            {
                if let Some(fc) = part.get("functionCall") {
                    let name = fc
                        .get("name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let args_json = fc
                        .get("args")
                        .map(JsonValue::to_json)
                        .unwrap_or_else(|| "{}".to_string());
                    out.tool_call = Some(ToolCall {
                        id: String::new(),
                        name,
                        args_json,
                    });
                } else if let Some(text) = part.get("text").and_then(|x| x.as_str()) {
                    out.delta_text = text.to_string();
                }
            }
            if let Some(gm) = cand.get("groundingMetadata") {
                if let Some(chunks) = gm.get("groundingChunks").and_then(|x| x.as_array()) {
                    for chunk in chunks {
                        let web = chunk.get("web");
                        out.annotation_sources.push(AnnotationSource {
                            title: web
                                .and_then(|w| w.get("title"))
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string(),
                            url: web
                                .and_then(|w| w.get("uri"))
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string(),
                        });
                    }
                }
                if let Some(supports) = gm.get("groundingSupports").and_then(|x| x.as_array()) {
                    for sup in supports {
                        let seg = sup.get("segment");
                        let sources: Vec<usize> = sup
                            .get("groundingChunkIndices")
                            .and_then(|x| x.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|v| v.as_u64().map(|n| n as usize))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let url = sources
                            .first()
                            .and_then(|&idx| out.annotation_sources.get(idx))
                            .map(|s| s.url.clone())
                            .unwrap_or_default();
                        out.annotations.push(Annotation {
                            start_index: seg
                                .and_then(|s| s.get("startIndex"))
                                .and_then(|x| x.as_u64())
                                .unwrap_or(0) as usize,
                            end_index: seg
                                .and_then(|s| s.get("endIndex"))
                                .and_then(|x| x.as_u64())
                                .unwrap_or(0) as usize,
                            text: seg
                                .and_then(|s| s.get("text"))
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string(),
                            url,
                            sources,
                        });
                    }
                }
                if let Some(queries) = gm.get("webSearchQueries").and_then(|x| x.as_array()) {
                    out.search_queries = queries
                        .iter()
                        .filter_map(|q| q.as_str().map(str::to_string))
                        .collect();
                }
            }
        }

        if let Some(usage) = json.get("usageMetadata") {
            out.token_usage = Some(TokenUsage {
                input: usage
                    .get("promptTokenCount")
                    .and_then(|x| x.as_i64())
                    .unwrap_or(-1),
                output: usage
                    .get("candidatesTokenCount")
                    .and_then(|x| x.as_i64())
                    .unwrap_or(-1),
                total: usage
                    .get("totalTokenCount")
                    .and_then(|x| x.as_i64())
                    .unwrap_or(-1),
            });
        }
        out
    }
}

#[derive(Debug, Default)]
pub struct MistralStreamParser {
    inner: OpenAiStreamParser,
}

impl MistralStreamParser {
    pub fn reset(&mut self) {
        self.inner.reset();
    }

    pub fn parse_line(&mut self, line: &str) -> StreamChunkResult {
        self.inner.parse_line(line)
    }
}

#[derive(Debug, Default)]
pub struct AnthropicStreamParser {
    pub is_reasoning: bool,
    last_input_tokens: i64,
}

impl AnthropicStreamParser {
    pub fn reset(&mut self) {
        self.is_reasoning = false;
        self.last_input_tokens = -1;
    }

    pub fn parse_line(&mut self, line: &str) -> StreamChunkResult {
        let mut out = StreamChunkResult::default();
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("event:") {
            return out;
        }
        let clean = trimmed
            .strip_prefix("data:")
            .map(str::trim)
            .unwrap_or(trimmed);
        if clean.is_empty() || clean == "[DONE]" {
            out.finished = clean == "[DONE]";
            return out;
        }
        let Ok(json) = parse_json(clean) else {
            return out;
        };
        let event_type = json.get("type").and_then(|x| x.as_str()).unwrap_or("");
        match event_type {
            "content_block_delta" => {
                if let Some(delta) = json.get("delta") {
                    match delta.get("type").and_then(|x| x.as_str()).unwrap_or("") {
                        "text_delta" => {
                            if let Some(text) = delta.get("text").and_then(|x| x.as_str()) {
                                if self.is_reasoning {
                                    self.is_reasoning = false;
                                    out.emitted_think_close = true;
                                }
                                out.delta_text = text.to_string();
                            }
                        }
                        "thinking_delta" => {
                            if let Some(thinking) = delta.get("thinking").and_then(|x| x.as_str()) {
                                if !self.is_reasoning {
                                    self.is_reasoning = true;
                                    out.emitted_think_open = true;
                                }
                                out.delta_reasoning = thinking.to_string();
                            }
                        }
                        _ => {}
                    }
                }
            }
            "message_start" => {
                if let Some(u) = json.get("message").and_then(|m| m.get("usage")) {
                    let input = u.get("input_tokens").and_then(|x| x.as_i64()).unwrap_or(-1);
                    self.last_input_tokens = input;
                    out.token_usage = Some(TokenUsage {
                        input,
                        output: -1,
                        total: -1,
                    });
                }
            }
            "message_delta" => {
                if let Some(u) = json.get("usage") {
                    let output = u.get("output_tokens").and_then(|x| x.as_i64()).unwrap_or(-1);
                    let mut usage = TokenUsage {
                        input: self.last_input_tokens,
                        output,
                        total: -1,
                    };
                    usage.recompute_total();
                    out.token_usage = Some(usage);
                }
            }
            "message_stop" => {
                if self.is_reasoning {
                    self.is_reasoning = false;
                    out.emitted_think_close = true;
                }
                out.finished = true;
            }
            "error" => {
                if let Some(err) = json.get("error") {
                    out.error = Some(
                        err.get("message")
                            .and_then(|x| x.as_str())
                            .map(str::to_string)
                            .unwrap_or_else(|| err.to_json()),
                    );
                    out.finished = true;
                }
            }
            _ => {}
        }
        out
    }
}

pub fn parse_ollama_models_json(raw: &str) -> Result<Vec<String>, String> {
    let val = parse_json(raw)?;
    let models = val
        .get("models")
        .and_then(|x| x.as_array())
        .ok_or_else(|| "missing 'models' array".to_string())?;
    Ok(models
        .iter()
        .filter_map(|m| m.get("name").and_then(|x| x.as_str()).map(str::to_string))
        .collect())
}

pub fn parse_vllm_models_json(raw: &str) -> Result<Vec<String>, String> {
    let val = parse_json(raw)?;
    let data = val
        .get("data")
        .and_then(|x| x.as_array())
        .ok_or_else(|| "missing 'data' array".to_string())?;
    Ok(data
        .iter()
        .filter_map(|m| m.get("id").and_then(|x| x.as_str()).map(str::to_string))
        .collect())
}
