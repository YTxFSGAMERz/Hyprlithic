//! Native AI client abstractions: OpenAI, Gemini, Mistral, and Anthropic request formatters
//! and streaming SSE chunk parsers, conversation history + markdown tokenizer, Claude/Codex
//! usage parsers, and LaTeX render request builder. Zero hardcoded API keys.

pub mod history;
pub mod json;
pub mod latex;
pub mod providers;
pub mod usage;

pub use history::{
    AiMessage, Annotation, AnnotationSource, Attachment, Conversation, InlineSpan, MarkdownBlock,
    MessageRole, TokenUsage, ToolCall, tokenize_inline, tokenize_markdown, trim_file_protocol,
};
pub use json::{JsonValue, parse_json};
pub use latex::{
    LatexRenderConfig, LatexRenderRequest, LatexRendererState, fallback_unicode_math, fnv1a_64_hex,
};
pub use providers::{
    AiModelConfig, AnthropicStreamParser, ApiFormat, AuthType, CredentialSource,
    GeminiStreamParser, HttpRequestSpec, LOCAL_IMAGE_PREFIX, MistralStreamParser,
    OpenAiStreamParser, ResolvedCredential, StreamChunkResult, UploadedFileRef,
    build_anthropic_request, build_gemini_request, build_mistral_request, build_openai_request,
    build_request, parse_ollama_models_json, parse_vllm_models_json, resolve_api_key,
};
pub use usage::{
    CLAUDE_WINDOW_SECONDS, ClaudeSession, ClaudeUsageSnapshot, CodexUsageSnapshot,
    parse_claude_usage_json, parse_codex_event_line, parse_codex_usage_json,
    parse_iso8601_utc_seconds, read_claude_usage_from_dir,
};

use hyprlithic_ipc::json_escape;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// Builds a strict OpenAI-compatible chat payload JSON (replaces scripts/ai/prepare-openai-payload.py).
pub fn build_openai_payload(
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    max_tokens: u32,
) -> String {
    format!(
        "{{\"model\":\"{}\",\"max_tokens\":{},\"messages\":[{{\"role\":\"system\",\"content\":\"{}\"}},{{\"role\":\"user\",\"content\":\"{}\"}}]}}",
        json_escape(model),
        max_tokens,
        json_escape(system_prompt),
        json_escape(user_prompt),
    )
}

/// Queries local Ollama API (`127.0.0.1:11434/api/tags`) without spawning curl/jq/bash.
pub fn list_ollama_models() -> Result<String, String> {
    http_get_localhost(11434, "/api/tags")
}

/// Queries local vLLM OpenAI-compatible API (`127.0.0.1:8000/v1/models`) without spawning curl/jq/bash.
pub fn list_vllm_models() -> Result<String, String> {
    http_get_localhost(8000, "/v1/models")
}

fn http_get_localhost(port: u16, path: &str) -> Result<String, String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(500))
        .map_err(|e| format!("service on 127.0.0.1:{port} unreachable: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write error: {e}"))?;
    let mut raw = String::new();
    stream
        .read_to_string(&mut raw)
        .map_err(|e| format!("read error: {e}"))?;
    let body = raw
        .split_once("\r\n\r\n")
        .map(|(_, b)| b)
        .unwrap_or(&raw)
        .trim();
    Ok(body.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;

    #[test]
    fn openai_payload_is_valid_json() {
        let p = build_openai_payload("gpt-5", "Be \"brief\"", "hello\nworld", 256);
        assert!(hyprlithic_ipc::validate_json(&p).is_ok());
    }

    #[test]
    fn json_dom_roundtrips_and_handles_escapes() {
        let raw = r#"{"ok":true,"n":42,"f":3.5,"s":"hi \"there\"\n\u0041","arr":[1,null,false]}"#;
        let v = parse_json(raw).unwrap();
        assert_eq!(v.get("ok").and_then(|x| x.as_bool()), Some(true));
        assert_eq!(v.get("n").and_then(|x| x.as_i64()), Some(42));
        assert_eq!(v.get("s").and_then(|x| x.as_str()), Some("hi \"there\"\nA"));
        assert!(v.get("arr").and_then(|x| x.get_index(1)).unwrap().is_null());
        assert!(hyprlithic_ipc::validate_json(&v.to_json()).is_ok());
    }

    #[test]
    fn openai_request_and_sse_streaming_with_reasoning() {
        let mut msg = AiMessage::new(1, MessageRole::User, "Explain rust", "");
        msg.attachments
            .push(Attachment::from_path("file:///tmp/shot.png", "image/png"));
        let model = AiModelConfig::new(
            "GPT",
            "gpt-5",
            "https://api.openai.com/v1/chat/completions",
            ApiFormat::OpenAi,
            "openai",
        );
        let req = build_request(&model, &[msg], "Be concise", 0.5, None, Some("test-key"), None);
        assert!(hyprlithic_ipc::validate_json(&req.body).is_ok());
        assert!(req.body.contains(LOCAL_IMAGE_PREFIX));
        assert!(req.headers.iter().any(|(k, v)| k == "Authorization" && v == "Bearer test-key"));

        let mut parser = OpenAiStreamParser::default();
        let mut assistant = AiMessage::new(2, MessageRole::Assistant, "", "gpt-5");
        parser
            .parse_line(r#"data: {"choices":[{"delta":{"reasoning_content":"Thinking..."}}]}"#)
            .apply_to_message(&mut assistant);
        parser
            .parse_line(r#"data: {"choices":[{"delta":{"content":"Done!"}}]}"#)
            .apply_to_message(&mut assistant);
        parser
            .parse_line(r#"data: {"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}}"#)
            .apply_to_message(&mut assistant);
        parser.parse_line("data: [DONE]").apply_to_message(&mut assistant);

        assert!(assistant.content.contains("<think>"));
        assert!(assistant.content.contains("</think>"));
        assert!(assistant.content.contains("Done!"));
        assert!(assistant.done);
        assert_eq!(assistant.token_usage.total, 15);
    }

    #[test]
    fn gemini_request_and_array_stream_parser() {
        let msg = AiMessage::new(1, MessageRole::User, "Hello", "");
        let body = build_gemini_request(&[msg], "sys", 0.7, None, None);
        assert!(hyprlithic_ipc::validate_json(&body).is_ok());
        assert!(body.contains("system_instruction"));

        let mut parser = GeminiStreamParser::default();
        let mut out = AiMessage::new(2, MessageRole::Assistant, "", "gemini-2.5-flash");
        parser.parse_line("[");
        parser.parse_line(r#"{"candidates":[{"content":{"parts":[{"text":"Hi "}]}}]}"#);
        parser.parse_line(",").apply_to_message(&mut out);
        parser.parse_line(
            r#"{"candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"there"}]},"groundingMetadata":{"webSearchQueries":["hyprland"],"groundingChunks":[{"web":{"title":"Wiki","uri":"https://wiki.hyprland.org"}}],"groundingSupports":[{"segment":{"startIndex":0,"endIndex":8,"text":"Hi there"},"groundingChunkIndices":[0]}]}}],"usageMetadata":{"promptTokenCount":4,"candidatesTokenCount":2,"totalTokenCount":6}}"#,
        );
        parser.parse_line("]").apply_to_message(&mut out);

        assert_eq!(out.content, "Hi there");
        assert!(out.done);
        assert_eq!(out.token_usage.total, 6);
        assert_eq!(out.search_queries, vec!["hyprland"]);
        assert_eq!(out.annotation_sources[0].url, "https://wiki.hyprland.org");
    }

    #[test]
    fn mistral_tool_call_and_anthropic_stream() {
        let mut tool_msg = AiMessage::new(1, MessageRole::Assistant, "", "mistral-large");
        tool_msg.function_call = Some(ToolCall {
            id: "call_1".to_string(),
            name: "weather".to_string(),
            args_json: r#"{"city":"Tokyo"}"#.to_string(),
        });
        tool_msg.function_response = "Sunny".to_string();
        let body = build_mistral_request("mistral-large", &[tool_msg], "sys", 0.4, None);
        assert!(hyprlithic_ipc::validate_json(&body).is_ok());
        assert!(body.contains("\"role\":\"tool\""));
        assert!(body.contains("\"tool_call_id\":\"call_1\""));

        let mut mp = MistralStreamParser::default();
        let chunk = mp.parse_line(
            r#"data: {"choices":[{"delta":{"tool_calls":[{"id":"c1","function":{"name":"ping","arguments":"{\"host\":\"a\"}"}}]}}]}"#,
        );
        assert_eq!(chunk.tool_call.as_ref().unwrap().name, "ping");

        let mut ap = AnthropicStreamParser::default();
        let mut am = AiMessage::new(2, MessageRole::Assistant, "", "claude");
        ap.parse_line(r#"data: {"type":"message_start","message":{"usage":{"input_tokens":12}}}"#)
            .apply_to_message(&mut am);
        ap.parse_line(r#"data: {"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"hmm"}}"#)
            .apply_to_message(&mut am);
        ap.parse_line(r#"data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"ok"}}"#)
            .apply_to_message(&mut am);
        ap.parse_line(r#"data: {"type":"message_delta","usage":{"output_tokens":8}}"#)
            .apply_to_message(&mut am);
        ap.parse_line(r#"data: {"type":"message_stop"}"#)
            .apply_to_message(&mut am);
        assert_eq!(am.token_usage.total, 20);
        assert!(am.done);
        assert!(am.content.contains("hmm") && am.content.contains("ok"));
    }

    #[test]
    fn credential_resolution_prefers_secret_service_and_has_no_hardcoded_keys() {
        let mut cfg = BTreeMap::new();
        cfg.insert("demo".to_string(), "cfg-val".to_string());
        let from_ss = resolve_api_key("demo", None, &cfg, |_| Some("ss-val".to_string())).unwrap();
        assert_eq!(from_ss.source, CredentialSource::SecretService);
        assert_eq!(from_ss.secret, "ss-val");

        let from_cfg = resolve_api_key("demo", None, &cfg, |_| None).unwrap();
        assert_eq!(from_cfg.source, CredentialSource::ConfigFile);
        assert_eq!(from_cfg.secret, "cfg-val");

        assert!(resolve_api_key("missing", None, &cfg, |_| None).is_none());
    }

    #[test]
    fn conversation_roundtrip_and_markdown_tokenizer() {
        let mut conv = Conversation::new("Helpful", 0.5);
        conv.active_model_id = "gpt-5".to_string();
        conv.push_message(MessageRole::User, "hi", "");
        conv.push_message(
            MessageRole::Assistant,
            "<think>\nplan\n</think>\n## Title\n- **bold** and `code` and [link](https://example.com)\n```rust\nfn main() {}\n```\n$$\\frac{a}{b}$$",
            "gpt-5",
        );
        let json = conv.export_json();
        assert!(hyprlithic_ipc::validate_json(&json).is_ok());
        let restored = Conversation::import_json(&json).unwrap();
        assert_eq!(restored.messages.len(), 2);
        assert!(conv.export_markdown().contains("### Assistant (gpt-5)"));

        let blocks = conv.messages[1].tokens();
        assert!(matches!(blocks[0], MarkdownBlock::ThinkBlock { closed: true, .. }));
        assert!(matches!(blocks[1], MarkdownBlock::Heading { level: 2, .. }));
        assert!(matches!(blocks[2], MarkdownBlock::ListItem { ordered: false, .. }));
        assert!(matches!(&blocks[3], MarkdownBlock::CodeBlock { lang, closed: true, .. } if lang == "rust"));
        assert!(matches!(&blocks[4], MarkdownBlock::MathBlock { expr, closed: true } if expr == "\\frac{a}{b}"));
    }

    #[test]
    fn claude_and_codex_usage_parsers() {
        let claude_json = r#"{"sessions":[{"name":"main","status":"active","cwd":"/tmp"}],"tokens":2500,"resetsAt":1800000000}"#;
        let c = parse_claude_usage_json(claude_json, 10000).unwrap();
        assert_eq!(c.active_sessions(), 1);
        assert!((c.percentage() - 0.25).abs() < 1e-6);

        let codex_json = r#"{"available":true,"percentage":0.4,"resetsAt":100,"weeklyPercentage":0.7,"weeklyResetsAt":200}"#;
        let x = parse_codex_usage_json(codex_json).unwrap();
        assert!(x.available);
        assert!((x.percentage - 0.4).abs() < 1e-6);
        assert!((x.weekly_percentage - 0.7).abs() < 1e-6);

        let line = r#"{"type":"event_msg","timestamp":"2026-01-01T12:00:00Z","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"used_percent":35,"resets_at":500},"secondary":{"used_percent":12,"resets_at":900}}}}"#;
        let (ts, snap) = parse_codex_event_line(line).unwrap();
        assert_eq!(ts, "2026-01-01T12:00:00Z");
        assert!((snap.percentage - 0.35).abs() < 1e-6);

        let dir = std::env::temp_dir().join(format!("hyprlithic-ai-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("projects/p1")).unwrap();
        let now = parse_iso8601_utc_seconds("2026-01-01T12:00:00Z").unwrap();
        fs::write(
            dir.join("projects/p1/s.jsonl"),
            r#"{"timestamp":"2026-01-01T11:30:00Z","requestId":"r1","message":{"id":"m1","usage":{"input_tokens":100,"output_tokens":50,"cache_creation_input_tokens":25}}}"#,
        )
        .unwrap();
        let scanned = read_claude_usage_from_dir(&dir, now, 1000);
        assert_eq!(scanned.tokens, 175);
        assert_eq!(scanned.resets_at, parse_iso8601_utc_seconds("2026-01-01T16:00:00Z").unwrap());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn latex_request_dedup_and_unicode_fallback() {
        let mut renderer = LatexRendererState::new(LatexRenderConfig::default());
        let r1 = renderer.request_render(r"\frac{\alpha + \beta}{\sqrt{x}} \leq \infty");
        let r2 = renderer.request_render(r"\frac{\alpha + \beta}{\sqrt{x}} \leq \infty");
        assert!(r1.is_new);
        assert!(!r2.is_new);
        assert_eq!(r1.hash, r2.hash);
        assert!(r1.fallback_text.contains('α'));
        assert!(r1.fallback_text.contains('√'));
        assert!(r1.fallback_text.contains('≤'));
        assert!(r1.fallback_text.contains('∞'));
        renderer.mark_rendered(&r1.hash, &r1.output_path);
        assert_eq!(renderer.rendered_path(&r1.hash), Some(r1.output_path.as_str()));
    }
}
