use std::path::PathBuf;

/// Parse a Freedesktop `text/uri-list` payload into local filesystem paths.
///
/// Accepts `file:///...` and `file://localhost/...` URIs, skips `#` comments
/// and blank lines, percent-decodes UTF-8 paths, and rejects remote hosts or NULs.
pub fn parse_uri_list(bytes: &[u8]) -> Vec<PathBuf> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(rest) = line.strip_prefix("file://") else {
            continue;
        };
        let path_part = if let Some(p) = rest.strip_prefix('/') {
            format!("/{p}")
        } else if let Some(p) = rest.strip_prefix("localhost/") {
            format!("/{p}")
        } else {
            continue;
        };
        if let Some(decoded) = percent_decode_path(&path_part) {
            out.push(decoded);
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_path(encoded: &str) -> Option<PathBuf> {
    let src = encoded.as_bytes();
    let mut dst = Vec::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        if src[i] == b'%' {
            if i + 2 >= src.len() {
                return None;
            }
            let hi = hex_val(src[i + 1])?;
            let lo = hex_val(src[i + 2])?;
            let byte = (hi << 4) | lo;
            if byte == 0 {
                return None;
            }
            dst.push(byte);
            i += 3;
        } else {
            if src[i] == 0 {
                return None;
            }
            dst.push(src[i]);
            i += 1;
        }
    }
    let s = String::from_utf8(dst).ok()?;
    if !s.starts_with('/') {
        return None;
    }
    Some(PathBuf::from(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_file_uris_and_rejects_remote_or_nul() {
        let payload = b"# comment\r\n\
            file:///home/user/My%20File.txt\r\n\
            file://localhost/tmp/folder%20name\r\n\
            https://example.com/nope\r\n\
            file://evilhost/etc/passwd\r\n\
            file:///tmp/bad%00name\r\n";
        let paths = parse_uri_list(payload);
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/home/user/My File.txt"),
                PathBuf::from("/tmp/folder name"),
            ]
        );
    }
}
