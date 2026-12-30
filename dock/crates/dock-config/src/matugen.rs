use std::env;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_COLORS_JSON_BYTES: u64 = 256 * 1024;

/// Returns `~/.local/state/quickshell/user/generated/colors.json` (honoring `XDG_STATE_HOME`).
pub fn default_matugen_path() -> PathBuf {
    let base = env::var_os("XDG_STATE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("quickshell")
        .join("user")
        .join("generated")
        .join("colors.json")
}

/// Parsed subset of Matugen `colors.json` represented as linear-free sRGB floats in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MatugenColors {
    pub primary: Option<[f32; 3]>,
    pub background: Option<[f32; 3]>,
    pub surface: Option<[f32; 3]>,
    pub surface_container: Option<[f32; 3]>,
    pub secondary: Option<[f32; 3]>,
    pub tertiary: Option<[f32; 3]>,
    pub on_primary: Option<[f32; 3]>,
    pub on_surface: Option<[f32; 3]>,
    pub error: Option<[f32; 3]>,
}

impl MatugenColors {
    /// Returns the primary accent RGB color if present.
    pub fn accent_rgb(&self) -> Option<[f32; 3]> {
        self.primary
    }

    pub fn is_empty(&self) -> bool {
        self.primary.is_none()
            && self.background.is_none()
            && self.surface.is_none()
            && self.surface_container.is_none()
            && self.secondary.is_none()
            && self.tertiary.is_none()
            && self.on_primary.is_none()
            && self.on_surface.is_none()
            && self.error.is_none()
    }

    /// Reads and parses a Matugen `colors.json` file, returning `None` if missing,
    /// unreadable, oversized, malformed, or containing no valid recognized color keys.
    pub fn load(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        if !meta.is_file() || meta.len() > MAX_COLORS_JSON_BYTES {
            return None;
        }
        let mut buf = String::with_capacity(meta.len() as usize);
        let bytes_read = File::open(path)
            .ok()?
            .take(MAX_COLORS_JSON_BYTES + 1)
            .read_to_string(&mut buf)
            .ok()?;
        if bytes_read as u64 > MAX_COLORS_JSON_BYTES {
            return None;
        }
        Self::parse_json(&buf)
    }

    /// Loads from `default_matugen_path()`.
    pub fn load_default() -> Option<Self> {
        Self::load(&default_matugen_path())
    }

    /// Parses a Matugen JSON object without external JSON crate dependencies.
    ///
    /// Invalid hex values for individual fields are ignored, while syntactically
    /// broken JSON or non-object roots return `None`.
    pub fn parse_json(input: &str) -> Option<Self> {
        let mut parser = JsonParser::new(input);
        let mut colors = MatugenColors::default();

        parser.skip_ws();
        parser.expect_byte(b'{')?;
        parser.skip_ws();

        if parser.peek() == Some(b'}') {
            return None;
        }

        loop {
            parser.skip_ws();
            let key = parser.parse_string()?;
            parser.skip_ws();
            parser.expect_byte(b':')?;
            parser.skip_ws();

            if parser.peek() == Some(b'"') {
                let value = parser.parse_string()?;
                if let Some(rgb) = parse_hex_rgb(&value) {
                    match key.as_str() {
                        "primary" => colors.primary = Some(rgb),
                        "background" => colors.background = Some(rgb),
                        "surface" => colors.surface = Some(rgb),
                        "surface_container" => colors.surface_container = Some(rgb),
                        "secondary" => colors.secondary = Some(rgb),
                        "tertiary" => colors.tertiary = Some(rgb),
                        "on_primary" => colors.on_primary = Some(rgb),
                        "on_surface" => colors.on_surface = Some(rgb),
                        "error" => colors.error = Some(rgb),
                        _ => {}
                    }
                }
            } else {
                parser.skip_value()?;
            }

            parser.skip_ws();
            match parser.next_byte()? {
                b',' => continue,
                b'}' => break,
                _ => return None,
            }
        }

        parser.skip_ws();
        if !parser.is_eof() || colors.is_empty() {
            return None;
        }
        Some(colors)
    }
}

/// Convenience helper returning just the `"primary"` RGB float accent from `path`.
pub fn load_accent_rgb(path: &Path) -> Option<[f32; 3]> {
    MatugenColors::load(path)?.accent_rgb()
}

/// Convenience helper returning the `"primary"` RGB float accent from `default_matugen_path()`.
pub fn load_default_accent_rgb() -> Option<[f32; 3]> {
    MatugenColors::load_default()?.accent_rgb()
}

/// Parses `#RRGGBB`, `RRGGBB`, `#RGB`, or `RGB` hex strings into `[r, g, b]` in `[0.0, 1.0]`.
pub fn parse_hex_rgb(raw: &str) -> Option<[f32; 3]> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    let bytes = hex.as_bytes();
    match bytes.len() {
        6 => {
            let r = hex_byte(bytes[0], bytes[1])?;
            let g = hex_byte(bytes[2], bytes[3])?;
            let b = hex_byte(bytes[4], bytes[5])?;
            Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
        }
        3 => {
            let r = hex_nibble(bytes[0])?;
            let g = hex_nibble(bytes[1])?;
            let b = hex_nibble(bytes[2])?;
            Some([
                ((r << 4) | r) as f32 / 255.0,
                ((g << 4) | g) as f32 / 255.0,
                ((b << 4) | b) as f32 / 255.0,
            ])
        }
        _ => None,
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next_byte(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn expect_byte(&mut self, expected: u8) -> Option<()> {
        (self.next_byte()? == expected).then_some(())
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.pos += 1;
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        self.expect_byte(b'"')?;
        let mut out = String::new();
        loop {
            let b = self.next_byte()?;
            match b {
                b'"' => return Some(out),
                b'\\' => {
                    let esc = self.next_byte()?;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_u16_hex()?;
                            let ch = if (0xD800..=0xDBFF).contains(&code) {
                                self.expect_byte(b'\\')?;
                                self.expect_byte(b'u')?;
                                let low = self.parse_u16_hex()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return None;
                                }
                                let combined = 0x10000
                                    + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                char::from_u32(combined)?
                            } else {
                                char::from_u32(code as u32)?
                            };
                            out.push(ch);
                        }
                        _ => return None,
                    }
                }
                0x00..=0x1F => return None,
                0x20..=0x7F => out.push(b as char),
                _ => {
                    // Decode UTF-8 sequence starting at `b`.
                    let start = self.pos - 1;
                    let width = utf8_width(b)?;
                    let end = start + width;
                    let slice = self.bytes.get(start..end)?;
                    let s = std::str::from_utf8(slice).ok()?;
                    out.push_str(s);
                    self.pos = end;
                }
            }
        }
    }

    fn parse_u16_hex(&mut self) -> Option<u16> {
        let mut val = 0u16;
        for _ in 0..4 {
            val = (val << 4) | hex_nibble(self.next_byte()?)? as u16;
        }
        Some(val)
    }

    fn skip_value(&mut self) -> Option<()> {
        self.skip_value_depth(0)
    }

    fn skip_value_depth(&mut self, depth: usize) -> Option<()> {
        if depth > 64 {
            return None;
        }
        self.skip_ws();
        match self.peek()? {
            b'"' => {
                let _ = self.parse_string()?;
                Some(())
            }
            b'{' => {
                self.pos += 1;
                self.skip_ws();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Some(());
                }
                loop {
                    self.skip_ws();
                    let _ = self.parse_string()?;
                    self.skip_ws();
                    self.expect_byte(b':')?;
                    self.skip_value_depth(depth + 1)?;
                    self.skip_ws();
                    match self.next_byte()? {
                        b',' => continue,
                        b'}' => return Some(()),
                        _ => return None,
                    }
                }
            }
            b'[' => {
                self.pos += 1;
                self.skip_ws();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Some(());
                }
                loop {
                    self.skip_value_depth(depth + 1)?;
                    self.skip_ws();
                    match self.next_byte()? {
                        b',' => continue,
                        b']' => return Some(()),
                        _ => return None,
                    }
                }
            }
            b't' => self.expect_literal(b"true"),
            b'f' => self.expect_literal(b"false"),
            b'n' => self.expect_literal(b"null"),
            b'-' | b'0'..=b'9' => self.skip_number(),
            _ => None,
        }
    }

    fn expect_literal(&mut self, lit: &[u8]) -> Option<()> {
        let end = self.pos + lit.len();
        if self.bytes.get(self.pos..end) == Some(lit) {
            self.pos = end;
            Some(())
        } else {
            None
        }
    }

    fn skip_number(&mut self) -> Option<()> {
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.next_byte()? {
            b'0' => {}
            b'1'..=b'9' => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return None,
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.next_byte(), Some(b'0'..=b'9')) {
                return None;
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
            if !matches!(self.next_byte(), Some(b'0'..=b'9')) {
                return None;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        Some(())
    }
}

fn utf8_width(first: u8) -> Option<usize> {
    match first {
        0xC2..=0xDF => Some(2),
        0xE0..=0xEF => Some(3),
        0xF0..=0xF4 => Some(4),
        _ => None,
    }
}
