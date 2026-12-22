//! Text from asks and answers on its way to a terminal. Others wrote it, and a terminal obeys what it is
//! sent: colours, a moved cursor, a new window title, a line that reads backwards.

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
