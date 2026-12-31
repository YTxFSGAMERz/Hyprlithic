//! Minimal zero-dependency RFC 8259 JSON reader for Hyprland IPC responses.

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Val {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Val>),
    Obj(Vec<(String, Val)>),
}

impl Val {
    pub fn parse(input: &str) -> Result<Self, String> {
        let mut p = P { b: input.as_bytes(), i: 0 };
        let v = p.val(0)?;
        p.ws();
        if p.i != p.b.len() {
            return Err(format!("trailing JSON bytes at {}", p.i));
        }
        Ok(v)
    }
    pub fn get(&self, k: &str) -> Option<&Val> {
        match self {
            Val::Obj(entries) => entries.iter().find(|(ek, _)| ek == k).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self { Val::Str(s) => Some(s), _ => None }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self { Val::Bool(b) => Some(*b), _ => None }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self { Val::Num(n) => Some(*n), _ => None }
    }
    pub fn as_i32(&self) -> Option<i32> {
        self.as_f64().map(|n| n as i32)
    }
    pub fn as_u32(&self) -> Option<u32> {
        self.as_f64().filter(|n| *n >= 0.0).map(|n| n as u32)
    }
    pub fn as_arr(&self) -> Option<&[Val]> {
        match self { Val::Arr(a) => Some(a), _ => None }
    }
    pub fn as_obj(&self) -> Option<&[(String, Val)]> {
        match self { Val::Obj(o) => Some(o), _ => None }
    }
}

struct P<'a> { b: &'a [u8], i: usize }

impl<'a> P<'a> {
    fn ws(&mut self) {
        while let Some(&c) = self.b.get(self.i) {
            if matches!(c, b' ' | b'\t' | b'\r' | b'\n') { self.i += 1; } else { break; }
        }
    }
    fn peek(&self) -> Option<u8> { self.b.get(self.i).copied() }
    fn lit(&mut self, s: &[u8]) -> Result<(), String> {
        if self.b.get(self.i..self.i + s.len()) == Some(s) {
            self.i += s.len(); Ok(())
        } else {
            Err(format!("bad literal at {}", self.i))
        }
    }
    fn val(&mut self, d: usize) -> Result<Val, String> {
        if d > 128 { return Err("JSON depth exceeded".into()); }
        self.ws();
        match self.peek() {
            Some(b'{') => self.obj(d + 1),
            Some(b'[') => self.arr(d + 1),
            Some(b'"') => self.str_val().map(Val::Str),
            Some(b't') => self.lit(b"true").map(|()| Val::Bool(true)),
            Some(b'f') => self.lit(b"false").map(|()| Val::Bool(false)),
            Some(b'n') => self.lit(b"null").map(|()| Val::Null),
            Some(b'-' | b'0'..=b'9') => self.num(),
            Some(c) => Err(format!("unexpected '{}' at {}", c as char, self.i)),
            None => Err("unexpected EOF".into()),
        }
    }
    fn hex4(&mut self) -> Result<u16, String> {
        let mut v = 0u16;
        for _ in 0..4 {
            let c = self.peek().ok_or("eof in \\u")?;
            let d = match c {
                b'0'..=b'9' => (c - b'0') as u16,
                b'a'..=b'f' => (c - b'a' + 10) as u16,
                b'A'..=b'F' => (c - b'A' + 10) as u16,
                _ => return Err("bad hex digit".into()),
            };
            v = (v << 4) | d;
            self.i += 1;
        }
        Ok(v)
    }
    fn str_val(&mut self) -> Result<String, String> {
        self.i += 1;
        let mut out = String::new();
        while let Some(&c) = self.b.get(self.i) {
            match c {
                b'"' => { self.i += 1; return Ok(out); }
                b'\\' => {
                    self.i += 1;
                    match self.peek() {
                        Some(b'"') => { out.push('"'); self.i += 1; }
                        Some(b'\\') => { out.push('\\'); self.i += 1; }
                        Some(b'/') => { out.push('/'); self.i += 1; }
                        Some(b'b') => { out.push('\u{0008}'); self.i += 1; }
                        Some(b'f') => { out.push('\u{000C}'); self.i += 1; }
                        Some(b'n') => { out.push('\n'); self.i += 1; }
                        Some(b'r') => { out.push('\r'); self.i += 1; }
                        Some(b't') => { out.push('\t'); self.i += 1; }
                        Some(b'u') => {
                            self.i += 1;
                            let code = self.hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) && self.b.get(self.i..self.i + 2) == Some(b"\\u") {
                                self.i += 2;
                                let low = self.hex4()?;
                                let cp = 0x10000 + (((code - 0xD800) as u32) << 10) + ((low.saturating_sub(0xDC00)) as u32);
                                if let Some(ch) = char::from_u32(cp) { out.push(ch); }
                            } else if let Some(ch) = char::from_u32(code as u32) {
                                out.push(ch);
                            }
                        }
                        _ => return Err("bad escape".into()),
                    }
                }
                _ if c < 0x80 => { out.push(c as char); self.i += 1; }
                _ => {
                    let rest = std::str::from_utf8(&self.b[self.i..]).map_err(|_| "bad utf8")?;
                    let ch = rest.chars().next().ok_or("eof utf8")?;
                    out.push(ch);
                    self.i += ch.len_utf8();
                }
            }
        }
        Err("unterminated string".into())
    }
    fn num(&mut self) -> Result<Val, String> {
        let start = self.i;
        if self.peek() == Some(b'-') { self.i += 1; }
        while matches!(self.peek(), Some(b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')) {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).map_err(|_| "bad num")?;
        s.parse::<f64>().map(Val::Num).map_err(|e| format!("bad num '{s}': {e}"))
    }
    fn arr(&mut self, d: usize) -> Result<Val, String> {
        self.i += 1;
        self.ws();
        let mut out = Vec::new();
        if self.peek() == Some(b']') { self.i += 1; return Ok(Val::Arr(out)); }
        loop {
            out.push(self.val(d)?);
            self.ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => { self.i += 1; return Ok(Val::Arr(out)); }
                _ => return Err("expected , or ]".into()),
            }
        }
    }
    fn obj(&mut self, d: usize) -> Result<Val, String> {
        self.i += 1;
        self.ws();
        let mut out = Vec::new();
        if self.peek() == Some(b'}') { self.i += 1; return Ok(Val::Obj(out)); }
        loop {
            self.ws();
            if self.peek() != Some(b'"') { return Err("expected key".into()); }
            let k = self.str_val()?;
            self.ws();
            if self.peek() != Some(b':') { return Err("expected :".into()); }
            self.i += 1;
            let v = self.val(d)?;
            out.push((k, v));
            self.ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => { self.i += 1; return Ok(Val::Obj(out)); }
                _ => return Err("expected , or }".into()),
            }
        }
    }
}
