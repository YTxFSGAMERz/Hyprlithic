//! Order-preserving, zero-dependency RFC 8259 JSON DOM and serializer.
//!
//! Preserves original key ordering and exact numeric literal formatting so
//! unknown keys in `~/.config/hyprlithic/config.json` survive round-trips
//! losslessly on atomic write.

use hyprlithic_ipc::json_escape;

/// A JSON number storing both its original token (for lossless round-trip) and parsed `f64`.
#[derive(Debug, Clone, PartialEq)]
pub struct JsonNumber {
    raw: String,
    value: f64,
}

impl JsonNumber {
    pub fn from_i64(v: i64) -> Self {
        Self {
            raw: v.to_string(),
            value: v as f64,
        }
    }

    pub fn from_u64(v: u64) -> Self {
        Self {
            raw: v.to_string(),
            value: v as f64,
        }
    }

    pub fn from_f64(v: f64) -> Self {
        let raw = if v.is_finite() {
            if v.fract() == 0.0 && v.abs() < 9_007_199_254_740_992.0 {
                format!("{}", v as i64)
            } else {
                format!("{v}")
            }
        } else {
            "0".to_string()
        };
        Self {
            raw,
            value: if v.is_finite() { v } else { 0.0 },
        }
    }

    pub fn from_raw(raw: String) -> Result<Self, String> {
        let value = raw
            .parse::<f64>()
            .map_err(|e| format!("invalid number '{raw}': {e}"))?;
        Ok(Self { raw, value })
    }

    pub fn as_f64(&self) -> f64 {
        self.value
    }

    pub fn as_i64(&self) -> Option<i64> {
        if let Ok(i) = self.raw.parse::<i64>() {
            Some(i)
        } else if self.value.is_finite() && self.value.fract() == 0.0 {
            Some(self.value as i64)
        } else {
            None
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        if let Ok(u) = self.raw.parse::<u64>() {
            Some(u)
        } else if self.value.is_finite() && self.value >= 0.0 && self.value.fract() == 0.0 {
            Some(self.value as u64)
        } else {
            None
        }
    }

    pub fn raw(&self) -> &str {
        &self.raw
    }
}

/// Ordered RFC 8259 JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(JsonNumber),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn empty_object() -> Self {
        Self::Object(Vec::new())
    }

    pub fn from_bool(v: bool) -> Self {
        Self::Bool(v)
    }

    pub fn from_i64(v: i64) -> Self {
        Self::Number(JsonNumber::from_i64(v))
    }

    pub fn from_u64(v: u64) -> Self {
        Self::Number(JsonNumber::from_u64(v))
    }

    pub fn from_f64(v: f64) -> Self {
        Self::Number(JsonNumber::from_f64(v))
    }

    pub fn from_str_val(v: impl Into<String>) -> Self {
        Self::String(v.into())
    }

    pub fn from_string_vec(vals: &[String]) -> Self {
        Self::Array(vals.iter().cloned().map(JsonValue::String).collect())
    }

    pub fn parse(input: &str) -> Result<Self, String> {
        let mut p = Parser::new(input.as_bytes());
        let val = p.parse_value(0)?;
        p.skip_ws();
        if p.pos != p.bytes.len() {
            return Err(format!("trailing bytes at offset {}", p.pos));
        }
        Ok(val)
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Number(n) => n.as_i64(),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Number(n) => n.as_u64(),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(n.as_f64()),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, JsonValue)]> {
        match self {
            Self::Object(o) => Some(o.as_slice()),
            _ => None,
        }
    }

    pub fn as_object_mut(&mut self) -> Option<&mut Vec<(String, JsonValue)>> {
        match self {
            Self::Object(o) => Some(o),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.as_object()?
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut JsonValue> {
        self.as_object_mut()?
            .iter_mut()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    pub fn get_path(&self, dot_path: &str) -> Option<&JsonValue> {
        let mut cur = self;
        for seg in dot_path.split('.') {
            if seg.is_empty() {
                continue;
            }
            cur = cur.get(seg)?;
        }
        Some(cur)
    }

    pub fn ensure_object_mut(&mut self) -> &mut Vec<(String, JsonValue)> {
        if !matches!(self, Self::Object(_)) {
            *self = Self::Object(Vec::new());
        }
        match self {
            Self::Object(entries) => entries,
            _ => unreachable!(),
        }
    }

    /// Sets `key` in place (preserving position if present, appending if new).
    pub fn set_key(&mut self, key: &str, value: JsonValue) {
        let entries = self.ensure_object_mut();
        if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == key) {
            if let (JsonValue::Number(old), JsonValue::Number(new)) = (&*existing, &value)
                && old.as_f64() == new.as_f64()
            {
                return;
            }
            *existing = value;
        } else {
            entries.push((key.to_string(), value));
        }
    }

    pub fn child_object_mut(&mut self, key: &str) -> &mut JsonValue {
        let entries = self.ensure_object_mut();
        if let Some(idx) = entries.iter().position(|(k, _)| k == key) {
            if !matches!(entries[idx].1, JsonValue::Object(_)) {
                entries[idx].1 = JsonValue::empty_object();
            }
            &mut entries[idx].1
        } else {
            entries.push((key.to_string(), JsonValue::empty_object()));
            let last = entries.len() - 1;
            &mut entries[last].1
        }
    }

    pub fn set_path(&mut self, dot_path: &str, value: JsonValue) {
        let parts: Vec<&str> = dot_path.split('.').filter(|s| !s.is_empty()).collect();
        if parts.is_empty() {
            return;
        }
        let mut cur = self;
        for seg in &parts[..parts.len() - 1] {
            cur = cur.child_object_mut(seg);
        }
        cur.set_key(parts[parts.len() - 1], value);
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(JsonValue::as_bool)
    }

    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(JsonValue::as_i64)
    }

    pub fn get_u64(&self, key: &str) -> Option<u64> {
        self.get(key).and_then(JsonValue::as_u64)
    }

    pub fn get_f64(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(JsonValue::as_f64)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(JsonValue::as_str)
    }

    pub fn get_string_vec(&self, key: &str) -> Option<Vec<String>> {
        let arr = self.get(key)?.as_array()?;
        Some(
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
        )
    }

    /// Counts total leaf values under this JSON node (primitives and arrays).
    pub fn count_leaves(&self) -> usize {
        match self {
            Self::Object(entries) => entries.iter().map(|(_, v)| v.count_leaves()).sum(),
            _ => 1,
        }
    }

    pub fn to_json_compact(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out, false, 0);
        out
    }

    pub fn to_json_pretty(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out, true, 0);
        out.push('\n');
        out
    }

    fn write_json(&self, out: &mut String, pretty: bool, indent: usize) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Self::Number(n) => out.push_str(n.raw()),
            Self::String(s) => {
                out.push('"');
                out.push_str(&json_escape(s));
                out.push('"');
            }
            Self::Array(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    if pretty {
                        out.push('\n');
                        push_indent(out, indent + 2);
                    }
                    item.write_json(out, pretty, indent + 2);
                }
                if pretty {
                    out.push('\n');
                    push_indent(out, indent);
                }
                out.push(']');
            }
            Self::Object(entries) => {
                if entries.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push('{');
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    if pretty {
                        out.push('\n');
                        push_indent(out, indent + 2);
                    }
                    out.push('"');
                    out.push_str(&json_escape(k));
                    out.push_str(if pretty { "\": " } else { "\":" });
                    v.write_json(out, pretty, indent + 2);
                }
                if pretty {
                    out.push('\n');
                    push_indent(out, indent);
                }
                out.push('}');
            }
        }
    }
}

fn push_indent(out: &mut String, spaces: usize) {
    for _ in 0..spaces {
        out.push(' ');
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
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

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, String> {
        if depth > 128 {
            return Err("JSON nesting depth exceeded 128".to_string());
        }
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b't') => self.expect_lit(b"true").map(|()| JsonValue::Bool(true)),
            Some(b'f') => self.expect_lit(b"false").map(|()| JsonValue::Bool(false)),
            Some(b'n') => self.expect_lit(b"null").map(|()| JsonValue::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number().map(JsonValue::Number),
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

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let mut val = 0u16;
        for _ in 0..4 {
            let b = self
                .peek()
                .ok_or_else(|| format!("unterminated unicode escape at {}", self.pos))?;
            let digit = match b {
                b'0'..=b'9' => (b - b'0') as u16,
                b'a'..=b'f' => (b - b'a' + 10) as u16,
                b'A'..=b'F' => (b - b'A' + 10) as u16,
                _ => return Err(format!("invalid unicode escape at {}", self.pos)),
            };
            val = (val << 4) | digit;
            self.pos += 1;
        }
        Ok(val)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1;
        let mut out = String::new();
        while let Some(&b) = self.bytes.get(self.pos) {
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    match self.peek() {
                        Some(b'"') => {
                            out.push('"');
                            self.pos += 1;
                        }
                        Some(b'\\') => {
                            out.push('\\');
                            self.pos += 1;
                        }
                        Some(b'/') => {
                            out.push('/');
                            self.pos += 1;
                        }
                        Some(b'b') => {
                            out.push('\u{0008}');
                            self.pos += 1;
                        }
                        Some(b'f') => {
                            out.push('\u{000C}');
                            self.pos += 1;
                        }
                        Some(b'n') => {
                            out.push('\n');
                            self.pos += 1;
                        }
                        Some(b'r') => {
                            out.push('\r');
                            self.pos += 1;
                        }
                        Some(b't') => {
                            out.push('\t');
                            self.pos += 1;
                        }
                        Some(b'u') => {
                            self.pos += 1;
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return Err(format!("unpaired high surrogate at {}", self.pos));
                                }
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err(format!("invalid low surrogate at {}", self.pos));
                                }
                                let cp = 0x10000
                                    + (((code - 0xD800) as u32) << 10)
                                    + ((low - 0xDC00) as u32);
                                let ch = char::from_u32(cp)
                                    .ok_or_else(|| format!("invalid codepoint {cp:#x}"))?;
                                out.push(ch);
                            } else {
                                let ch = char::from_u32(code as u32)
                                    .ok_or_else(|| format!("invalid codepoint {code:#x}"))?;
                                out.push(ch);
                            }
                        }
                        _ => return Err(format!("invalid escape at offset {}", self.pos)),
                    }
                }
                0x00..=0x1F => return Err(format!("unescaped control char at offset {}", self.pos)),
                _ if b < 0x80 => {
                    out.push(b as char);
                    self.pos += 1;
                }
                _ => {
                    let rest = std::str::from_utf8(&self.bytes[self.pos..])
                        .map_err(|_| format!("invalid UTF-8 at offset {}", self.pos))?;
                    let ch = rest
                        .chars()
                        .next()
                        .ok_or_else(|| "unexpected end of UTF-8".to_string())?;
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_number(&mut self) -> Result<JsonNumber, String> {
        let start = self.pos;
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
        let raw = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "invalid UTF-8 in number".to_string())?
            .to_string();
        JsonNumber::from_raw(raw)
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err(format!("expected ',' or ']' at offset {}", self.pos)),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1;
        self.skip_ws();
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected object key string at offset {}", self.pos));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at offset {}", self.pos));
            }
            self.pos += 1;
            let value = self.parse_value(depth)?;
            entries.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                _ => return Err(format!("expected ',' or '}}' at offset {}", self.pos)),
            }
        }
    }
}

