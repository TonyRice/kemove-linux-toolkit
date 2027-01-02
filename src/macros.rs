//! One-shot text macro payload builder (F75/KBAccess layout).

pub const MAX_NAME_CHARS: usize = 30;
pub const DEFAULT_DELAY: u32 = 20;
pub const DEFAULT_TAP_DELAY: u32 = 4;

fn plain(ch: char) -> Option<u8> {
    Some(match ch {
        '1' => 0x1E,
        '2' => 0x1F,
        '3' => 0x20,
        '4' => 0x21,
        '5' => 0x22,
        '6' => 0x23,
        '7' => 0x24,
        '8' => 0x25,
        '9' => 0x26,
        '0' => 0x27,
        '\n' => 0x28,
        '\t' => 0x2B,
        ' ' => 0x2C,
        '-' => 0x2D,
        '=' => 0x2E,
        '[' => 0x2F,
        ']' => 0x30,
        '\\' => 0x31,
        ';' => 0x33,
        '\'' => 0x34,
        '`' => 0x35,
        ',' => 0x36,
        '.' => 0x37,
        '/' => 0x38,
        _ => return None,
    })
}

fn shifted(ch: char) -> Option<(u8, bool)> {
    Some(match ch {
        '!' => (0x1E, true),
        '@' => (0x1F, true),
        '#' => (0x20, true),
        '$' => (0x21, true),
        '%' => (0x22, true),
        '^' => (0x23, true),
        '&' => (0x24, true),
        '*' => (0x25, true),
        '(' => (0x26, true),
        ')' => (0x27, true),
        '_' => (0x2D, true),
        '+' => (0x2E, true),
        '{' => (0x2F, true),
        '}' => (0x30, true),
        '|' => (0x31, true),
        ':' => (0x33, true),
        '"' => (0x34, true),
        '~' => (0x35, true),
        '<' => (0x36, true),
        '>' => (0x37, true),
        '?' => (0x38, true),
        _ => return None,
    })
}

fn char_usage(ch: char) -> Option<(u8, bool)> {
    if ch.is_ascii_lowercase() {
        return Some((0x04 + (ch as u8 - b'a'), false));
    }
    if ch.is_ascii_uppercase() {
        return Some((0x04 + (ch as u8 - b'A'), true));
    }
    if let Some(usage) = plain(ch) {
        return Some((usage, false));
    }
    shifted(ch)
}

fn encode_event(usage: u8, down: bool, delay_ms: u32) -> [u8; 4] {
    let delay = delay_ms.min(0xFFFFF);
    let kind = if (0xE0..=0xE7).contains(&usage) { 1 } else { 0 };
    let mut head = ((kind << 4) | ((delay >> 16) as u8 & 0x0F)) as u8;
    if !down {
        head |= 0x80;
    }
    [
        head,
        ((delay >> 8) & 0xFF) as u8,
        (delay & 0xFF) as u8,
        usage,
    ]
}

/// Build a single-macro buffer (4-byte table + UTF-16LE name + key events).
pub fn build_macro(name: &str, text: &str, delay: u32, tap_delay: u32) -> Result<Vec<u8>, String> {
    if name.is_empty() {
        return Err("macro name must not be empty".to_owned());
    }
    if text.is_empty() {
        return Err("macro text must not be empty".to_owned());
    }
    let name: String = name.chars().take(MAX_NAME_CHARS).collect();
    let mut events = Vec::new();
    for ch in text.chars() {
        let Some((usage, shift)) = char_usage(ch) else {
            return Err(format!("unsupported character in macro text: {ch:?}"));
        };
        if shift {
            events.extend(encode_event(0xE1, true, tap_delay));
        }
        events.extend(encode_event(usage, true, delay));
        events.extend(encode_event(usage, false, tap_delay));
        if shift {
            events.extend(encode_event(0xE1, false, delay));
        }
    }
    let name_utf16: Vec<u8> = name
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    if name_utf16.len() > 0xFF {
        return Err("macro name is too long".to_owned());
    }
    let mut blob = Vec::with_capacity(1 + name_utf16.len() + events.len());
    blob.push(name_utf16.len() as u8);
    blob.extend_from_slice(&name_utf16);
    blob.extend_from_slice(&events);
    if 4 + blob.len() > 0x1000 {
        return Err("macro exceeds the 4096-byte keyboard area".to_owned());
    }
    let mut body = Vec::with_capacity(4 + blob.len());
    body.extend_from_slice(&4u16.to_le_bytes());
    body.extend_from_slice(&(blob.len() as u16).to_le_bytes());
    body.extend_from_slice(&blob);
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_simple_macro() {
        let body = build_macro("test1", "abc", DEFAULT_DELAY, DEFAULT_TAP_DELAY).unwrap();
        assert_eq!(&body[0..2], &4u16.to_le_bytes());
        assert_eq!(body.len(), 4 + 1 + 10 + 24);
        assert_eq!(body[4], 10); // UTF-16LE bytes of "test1"
    }

    #[test]
    fn shifts_uppercase() {
        let body = build_macro("cap", "A", 20, 4).unwrap();
        // shift down, A down, A up, shift up => 16 event bytes
        assert_eq!(body.len(), 4 + 1 + 6 + 16);
    }

    #[test]
    fn rejects_unsupported_text() {
        assert!(build_macro("bad", "é", 20, 4).is_err());
    }
}
