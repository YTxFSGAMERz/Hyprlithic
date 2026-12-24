use hyprlithic_ipc::json_escape;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// Builds a strict OpenAI-compatible chat payload JSON (replaces scripts/ai/prepare-openai-payload.py).
pub fn build_openai_payload(model: &str, system_prompt: &str, user_prompt: &str, max_tokens: u32) -> String {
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

    #[test]
    fn openai_payload_is_valid_json() {
        let p = build_openai_payload("gpt-5", "Be \"brief\"", "hello\nworld", 256);
        assert!(hyprlithic_ipc::validate_json(&p).is_ok());
    }
}
