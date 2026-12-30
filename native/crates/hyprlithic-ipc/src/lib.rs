use std::env;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Normal,
    Warning,
    Critical,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Normal => "normal",
            Severity::Warning => "warning",
            Severity::Critical => "critical",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemorySnapshot {
    pub total_kb: u64,
    pub available_kb: u64,
    pub used_kb: u64,
    pub used_ratio: f64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
    pub swap_used_kb: u64,
    pub swap_used_ratio: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CpuSnapshot {
    pub usage_ratio: f64,
    pub temp_c: f64,
    pub cur_ghz: f64,
    pub max_ghz: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiskSnapshot {
    pub total_kb: u64,
    pub used_kb: u64,
    pub free_kb: u64,
    pub used_ratio: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IgpuSnapshot {
    pub available: bool,
    pub usage_ratio: f64,
    pub temp_c: f64,
    pub mem_used_mib: f64,
    pub mem_total_mib: f64,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DgpuSnapshot {
    pub available: bool,
    pub suspended: bool,
    pub usage_ratio: f64,
    pub temp_c: f64,
    pub mem_used_mib: f64,
    pub mem_total_mib: f64,
    pub power_w: f64,
    pub sublabel: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BatterySnapshot {
    pub available: bool,
    pub percentage: f64,
    pub status: String,
    pub plugged_in: bool,
    pub charging: bool,
    pub fully_charged: bool,
    pub energy_rate_w: f64,
    pub time_to_full_s: u64,
    pub time_to_empty_s: u64,
    pub severity: Severity,
    pub sublabel: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NetworkSnapshot {
    pub down_bps: f64,
    pub up_bps: f64,
    pub total_bps: f64,
    pub peak_bps: f64,
    pub usage_ratio: f64,
    pub down_formatted: String,
    pub up_formatted: String,
    pub total_formatted: String,
    pub total_compact: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TelemetrySnapshot {
    pub timestamp_ms: u64,
    pub cpu: CpuSnapshot,
    pub memory: MemorySnapshot,
    pub disk: DiskSnapshot,
    pub igpu: IgpuSnapshot,
    pub dgpu: DgpuSnapshot,
    pub battery: BatterySnapshot,
    pub network: NetworkSnapshot,
}

impl TelemetrySnapshot {
    pub fn to_json(&self) -> String {
        let mut s = String::with_capacity(1024);
        let _ = write!(
            s,
            concat!(
                "{{\"timestampMs\":{},",
                "\"cpu\":{{\"usageRatio\":{:.4},\"tempC\":{:.1},\"curGhz\":{:.2},\"maxGhz\":{:.2}}},",
                "\"memory\":{{\"totalKb\":{},\"availableKb\":{},\"usedKb\":{},\"usedRatio\":{:.4},",
                "\"swapTotalKb\":{},\"swapFreeKb\":{},\"swapUsedKb\":{},\"swapUsedRatio\":{:.4}}},",
                "\"disk\":{{\"totalKb\":{},\"usedKb\":{},\"freeKb\":{},\"usedRatio\":{:.4}}},",
                "\"igpu\":{{\"available\":{},\"usageRatio\":{:.4},\"tempC\":{:.1},",
                "\"memUsedMib\":{:.1},\"memTotalMib\":{:.1},\"label\":\"{}\"}},",
                "\"dgpu\":{{\"available\":{},\"suspended\":{},\"usageRatio\":{:.4},\"tempC\":{:.1},",
                "\"memUsedMib\":{:.1},\"memTotalMib\":{:.1},\"powerW\":{:.1},\"sublabel\":\"{}\"}},",
                "\"battery\":{{\"available\":{},\"percentage\":{:.4},\"status\":\"{}\",\"pluggedIn\":{},",
                "\"charging\":{},\"fullyCharged\":{},\"energyRateW\":{:.2},\"timeToFullS\":{},",
                "\"timeToEmptyS\":{},\"severity\":\"{}\",\"sublabel\":\"{}\"}},",
                "\"network\":{{\"downBps\":{:.1},\"upBps\":{:.1},\"totalBps\":{:.1},\"peakBps\":{:.1},",
                "\"usageRatio\":{:.4},\"downFormatted\":\"{}\",\"upFormatted\":\"{}\",",
                "\"totalFormatted\":\"{}\",\"totalCompact\":\"{}\"}}}}"
            ),
            self.timestamp_ms,
            self.cpu.usage_ratio,
            self.cpu.temp_c,
            self.cpu.cur_ghz,
            self.cpu.max_ghz,
            self.memory.total_kb,
            self.memory.available_kb,
            self.memory.used_kb,
            self.memory.used_ratio,
            self.memory.swap_total_kb,
            self.memory.swap_free_kb,
            self.memory.swap_used_kb,
            self.memory.swap_used_ratio,
            self.disk.total_kb,
            self.disk.used_kb,
            self.disk.free_kb,
            self.disk.used_ratio,
            self.igpu.available,
            self.igpu.usage_ratio,
            self.igpu.temp_c,
            self.igpu.mem_used_mib,
            self.igpu.mem_total_mib,
            json_escape(&self.igpu.label),
            self.dgpu.available,
            self.dgpu.suspended,
            self.dgpu.usage_ratio,
            self.dgpu.temp_c,
            self.dgpu.mem_used_mib,
            self.dgpu.mem_total_mib,
            self.dgpu.power_w,
            json_escape(&self.dgpu.sublabel),
            self.battery.available,
            self.battery.percentage,
            json_escape(&self.battery.status),
            self.battery.plugged_in,
            self.battery.charging,
            self.battery.fully_charged,
            self.battery.energy_rate_w,
            self.battery.time_to_full_s,
            self.battery.time_to_empty_s,
            self.battery.severity.as_str(),
            json_escape(&self.battery.sublabel),
            self.network.down_bps,
            self.network.up_bps,
            self.network.total_bps,
            self.network.peak_bps,
            self.network.usage_ratio,
            json_escape(&self.network.down_formatted),
            json_escape(&self.network.up_formatted),
            json_escape(&self.network.total_formatted),
            json_escape(&self.network.total_compact),
        );
        s
    }
}

pub fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

pub fn socket_path() -> PathBuf {
    if let Ok(dir) = env::var("XDG_RUNTIME_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir).join("hyprlithic.sock");
    }
    let uid = env::var("UID").unwrap_or_else(|_| "1000".to_string());
    PathBuf::from(format!("/tmp/hyprlithic-{uid}.sock"))
}

pub fn send_command(command: &str) -> Result<String, String> {
    let path = socket_path();
    let mut stream = UnixStream::connect(&path)
        .map_err(|e| format!("failed to connect to {}: {e}", path.display()))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    stream
        .write_all(format!("{command}\n").as_bytes())
        .map_err(|e| format!("write error: {e}"))?;
    stream.flush().map_err(|e| format!("flush error: {e}"))?;
    let mut reader = BufReader::new(stream);
    let mut resp = String::new();
    reader
        .read_line(&mut resp)
        .map_err(|e| format!("read error: {e}"))?;
    Ok(resp.trim_end().to_string())
}

/// Strict RFC 8259 JSON syntax validator (zero external dependencies).
pub fn validate_json(input: &str) -> Result<(), String> {
    let mut p = JsonValidator::new(input.as_bytes());
    p.skip_ws();
    p.parse_value(0)?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(format!("trailing bytes at offset {}", p.pos));
    }
    Ok(())
}

struct JsonValidator<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonValidator<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<(), String> {
        if depth > 128 {
            return Err("JSON nesting depth exceeded 128".to_string());
        }
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => self.parse_string(),
            Some(b't') => self.expect_lit(b"true"),
            Some(b'f') => self.expect_lit(b"false"),
            Some(b'n') => self.expect_lit(b"null"),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(b) => Err(format!("unexpected byte '{}' at offset {}", b as char, self.pos)),
            None => Err("unexpected end of JSON input".to_string()),
        }
    }

    fn expect_lit(&mut self, lit: &[u8]) -> Result<(), String> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("invalid literal at offset {}", self.pos))
        }
    }

    fn parse_string(&mut self) -> Result<(), String> {
        self.pos += 1; // opening quote
        while let Some(&b) = self.bytes.get(self.pos) {
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(());
                }
                b'\\' => {
                    self.pos += 1;
                    match self.peek() {
                        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {
                            self.pos += 1;
                        }
                        Some(b'u') => {
                            self.pos += 1;
                            for _ in 0..4 {
                                match self.peek() {
                                    Some(c) if c.is_ascii_hexdigit() => self.pos += 1,
                                    _ => return Err(format!("invalid unicode escape at {}", self.pos)),
                                }
                            }
                        }
                        _ => return Err(format!("invalid escape at offset {}", self.pos)),
                    }
                }
                0x00..=0x1F => return Err(format!("unescaped control char at offset {}", self.pos)),
                _ => self.pos += 1,
            }
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_number(&mut self) -> Result<(), String> {
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("invalid number at offset {}", self.pos)),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("invalid fraction at offset {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("invalid exponent at offset {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        Ok(())
    }

    fn parse_array(&mut self, depth: usize) -> Result<(), String> {
        self.pos += 1;
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(());
        }
        loop {
            self.parse_value(depth)?;
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(());
                }
                _ => return Err(format!("expected ',' or ']' at offset {}", self.pos)),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<(), String> {
        self.pos += 1;
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(());
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected object key string at offset {}", self.pos));
            }
            self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at offset {}", self.pos));
            }
            self.pos += 1;
            self.parse_value(depth)?;
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(());
                }
                _ => return Err(format!("expected ',' or '}}' at offset {}", self.pos)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escape_handles_specials() {
        assert_eq!(json_escape("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
    }

    #[test]
    fn validate_json_accepts_valid_and_rejects_broken() {
        assert!(validate_json(r#"{"a":1,"b":[true,false,null,"hi\n"],"c":3.14e-2}"#).is_ok());
        assert!(validate_json(r#"{"a":1,}"#).is_err());
        assert!(validate_json(r#"{"a": }"#).is_err());
        assert!(validate_json(r#"[1, 2"#).is_err());
    }
}
