//! Text from asks and answers on its way to a terminal. Others wrote it, and a terminal obeys what it is
//! sent: colours, a moved cursor, a new window title, a line that reads backwards.

use std::path::Path;

use serde_json::Value;

/// One line of JSON with the same data. Outside its strings JSON has nothing that needs an escape, and
/// `serde_json` has already escaped the controls below U+0020.
pub fn json_line(value: &Value) -> String {
    plain(&value.to_string())
}

/// `text` on one line, with everything a terminal would act on written as `\u….`.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_unsafe(c) {
            out.push_str(&format!("\\u{:04x}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// A path, or whatever stands where one belongs, for a message. If that is a key, pasted by mistake, only
/// its first letters are left: messages end up in logs and in an agent's transcript.
pub fn shown(path: &Path) -> String {
    let text = path.to_string_lossy();
    let mut out = String::new();
    let mut rest = &*text;
    while let Some(at) = key_in(rest) {
        let (before, key) = rest.split_at(at + 4);
        out = out + before + "…";
        rest = key.trim_start_matches(|c: char| c.is_ascii_alphanumeric());
    }
    out + rest
}

/// Where a key of the board's begins, whatever kind it is: a kind that comes later has the same form.
pub(super) fn key_in(text: &str) -> Option<usize> {
    let mut starts = text.as_bytes().windows(4);
    starts.position(|start| matches!(start, [b'k', b'b', b'a'..=b'z', b'_']))
}

/// Whether a whole key of the board's is in `bytes`: its first letters and 64 hex digits (ADR-0011). It
/// stops a key file that is sent by mistake or because a text said so, and not one that was packed or
/// split for the purpose.
pub(super) fn holds_a_key(bytes: &[u8]) -> bool {
    bytes.windows(4 + 64).any(|part| {
        matches!(part, [b'k', b'b', b'a'..=b'z', b'_', digits @ ..] if digits.iter().all(u8::is_ascii_hexdigit))
    })
}

/// Controls, U+0080 to U+009F among them, and what changes the direction of the text or ends a line.
fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_key_in_the_place_of_a_path_is_not_repeated() {
        for (path, message) in [
            ("shots/before.png", "shots/before.png"),
            ("kbr_0f0f", "kbr_…"),
            ("/tmp/kbo_0f0f/kbs_0F0F.png", "/tmp/kbo_…/kbs_….png"),
            ("kbr_", "kbr_…"),
            ("http://é/#kbd_0f0f", "http://é/#kbd_…"),
            ("kbf_0f kb_notes", "kbf_… kb_notes"),
        ] {
            assert_eq!(shown(Path::new(path)), message);
        }
    }

    #[test]
    fn a_whole_key_is_found_anywhere_and_a_part_of_one_is_none() {
        for kind in ["kbr_", "kbo_", "kbs_"] {
            let key = format!("{kind}{}", "0f".repeat(32));
            for text in [
                key.clone(),
                format!("\u{89}PNG {key}\n"),
                format!("a: {key}00"),
            ] {
                assert!(holds_a_key(text.as_bytes()), "{text}");
            }
            assert!(!holds_a_key(&key.as_bytes()[..67]));
        }
        assert!(!holds_a_key(b""));
        assert!(!holds_a_key(
            b"make a kbr_ token with role-token, then kbo_"
        ));
    }

    #[test]
    fn nothing_a_terminal_obeys_is_left_and_the_data_is_the_same() {
        let nasty =
            "\u{1b}[31mred\u{7} \u{9b}2J \u{7f}\u{202e}txt.exe\u{2066} \u{2028}\r\n\"\\ é 🙂";
        let value = json!({ nasty: [nasty] });
        let line = json_line(&value);
        assert!(!line.chars().any(is_unsafe), "{line:?}");
        assert!(line.contains("é 🙂"), "{line}");
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), value);
        assert_eq!(plain("a\u{1b}[2J\nb"), "a\\u001b[2J\\u000ab");
    }
}
