//! What a session waits for in its chat, and how the board says it (ADR-0032): a question, a step that the owner takes
//! somewhere else first, or a permission. That goes by the kind of tool, and never with what the tool is called with.

use serde_json::{Map, Value};

use crate::language::Language;

/// In the `refs` of an ask that waits in the chat: what for, if it is no question, and for a permission the name of the
/// tool.
pub(crate) const WAITS: &str = "waits";
pub(crate) const STEP: &str = "step";
pub(crate) const PERMISSION: &str = "permission";
pub(crate) const TOOL: &str = "tool";

/// To say yes to a plan gives no access to anything.
const PLAN: &str = "ExitPlanMode";

/// Before a question that wants a step of the owner's.
const STEP_SIGN: char = '\u{1f449}';
/// Other signs before a question. The owner may have a rule for them.
const SIGNS: [char; 2] = ['\u{2753}', '\u{2754}'];

/// What is said behind the signs that `question` begins with, and whether one of them is that of a step.
pub(crate) fn unsigned(question: &str) -> (&str, bool) {
    // How a sign is drawn, and its colour.
    let is_of_sign = |c: char| matches!(c, '\u{fe0e}' | '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}');
    let is_bold = |c: char| matches!(c, '*' | '_');
    let (mut said, mut is_step) = (question, false);
    loop {
        let next = said.trim_start_matches(|c: char| c.is_whitespace() || is_bold(c));
        let Some(behind) = next.strip_prefix(|c| c == STEP_SIGN || SIGNS.contains(&c)) else {
            break;
        };
        is_step |= next.starts_with(STEP_SIGN);
        said = behind.trim_start_matches(is_of_sign);
        // Before a space the sign's own bold letters end. Else it is a word of the question, `*.log` say.
        let after = said.trim_start_matches(is_bold);
        if after.starts_with(char::is_whitespace) {
            said = after;
        }
    }
    match said.len() == question.len() {
        true => (question, false),
        false => (said.trim_start(), is_step),
    }
}

/// Whether the ask with these `refs` is about a permission prompt.
pub(crate) fn is_for_permission(refs: &Value) -> bool {
    refs[WAITS] == PERMISSION
}

/// What a line of "Waits in the chat" is, and what it says.
pub(crate) struct Line {
    pub kind: &'static str,
    pub text: String,
}

/// Of an ask that waits in the chat of its session.
pub(crate) fn line_of(ask: &Value, language: Language) -> Line {
    let refs = &ask["refs"];
    if !is_for_permission(refs) {
        let question = ask["question"].as_str().unwrap_or_default();
        // The signs are for the chat. One that is all sign stays.
        let text = match unsigned(question).0 {
            "" => question,
            said => said,
        };
        let is_step = refs[WAITS] == STEP;
        return Line {
            kind: if is_step { STEP } else { "question" },
            text: text.into(),
        };
    }
    let tool = refs[TOOL].as_str();
    Line {
        // Claude asks something there too.
        kind: if tool == Some(PLAN) {
            "question"
        } else {
            PERMISSION
        },
        text: said(tool, &language.words()),
    }
}

fn said(tool: Option<&str>, words: &Map<String, Value>) -> String {
    let say = |name: &str| words[name].as_str().unwrap_or_default();
    let known = match tool {
        None => "chat.permission.any",
        Some("Bash" | "PowerShell" | "Monitor") => "chat.permission.command",
        Some("Write" | "Edit" | "MultiEdit" | "NotebookEdit") => "chat.permission.change",
        Some("Read" | "Glob" | "Grep") => "chat.permission.read",
        Some("WebFetch") => "chat.permission.page",
        Some(PLAN) => "chat.plan",
        Some(other) => return say("chat.permission.tool").replace("{tool}", &readable(other)),
    };
    say(known).into()
}

/// `mcp__calendar__list_events` as "list events", and `WebSearch` as "Web Search".
fn readable(tool: &str) -> String {
    let own = tool.strip_prefix("mcp__").and_then(|t| t.split_once("__"));
    let name = own.map_or(tool, |(_, name)| name);
    let mut words = String::new();
    let mut before = ' ';
    for c in name.chars() {
        let c = if matches!(c, '_' | '-') { ' ' } else { c };
        if c.is_uppercase() && before.is_lowercase() {
            words.push(' ');
        }
        words.push(c);
        before = c;
    }
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn it_is_said_by_the_kind_of_tool() {
        for (tool, kind, text) in [
            ("Bash", PERMISSION, "Needs your permission: run a command"),
            ("Edit", PERMISSION, "Needs your permission: change a file"),
            ("Read", PERMISSION, "Needs your permission: read a file"),
            ("WebFetch", PERMISSION, "Needs your permission: open a page"),
            ("WebSearch", PERMISSION, "Needs your permission: Web Search"),
            (
                "Start Session",
                PERMISSION,
                "Needs your permission: Start Session",
            ),
            (
                "mcp__my-files__list_all-files",
                PERMISSION,
                "Needs your permission: list all files",
            ),
            (PLAN, "question", "A plan waits for your approval"),
        ] {
            let ask = json!({ "question": "x", "refs": { WAITS: PERMISSION, TOOL: tool } });
            let line = line_of(&ask, Language::English);
            assert_eq!((line.kind, &*line.text), (kind, text), "{tool}");
        }
        let any = json!({ "question": "x", "refs": { WAITS: PERMISSION } });
        assert_eq!(
            line_of(&any, Language::English).text,
            "Needs your permission"
        );
    }

    #[test]
    fn the_signs_before_a_question_are_for_the_chat() {
        for (asked, waits, kind, said) in [
            ("👉 Is it on?", STEP, STEP, "Is it on?"),
            ("❓ 👉 Is it on?", STEP, STEP, "Is it on?"),
            // From a program that doesn't tell them apart.
            ("👉 Is it on?", "", "question", "Is it on?"),
            ("❓ Is it on?", "", "question", "Is it on?"),
            ("❔\u{fe0f}❓Is it on?", "", "question", "Is it on?"),
            ("Is ❓ it 👉 on?", "", "question", "Is ❓ it 👉 on?"),
            ("*Is* it on?", "", "question", "*Is* it on?"),
            ("❓ *.log files too?", "", "question", "*.log files too?"),
            ("**👉** Is it on?", STEP, STEP, "Is it on?"),
            ("❓ __👉__ Is it on?", STEP, STEP, "Is it on?"),
            ("**❓ 👉** Is it on?", STEP, STEP, "Is it on?"),
            ("**❓** 👉🏽 Is it on?", STEP, STEP, "Is it on?"),
            ("**❓** **👉** Is it on?", STEP, STEP, "Is it on?"),
            ("_❓_ __👉__ *Is* it on?", STEP, STEP, "*Is* it on?"),
            ("*👉 *.log files too?", STEP, STEP, "*.log files too?"),
            ("__👉 __init__.py too?", STEP, STEP, "__init__.py too?"),
            ("👉 _headers uploaded?", STEP, STEP, "_headers uploaded?"),
            ("❓", "", "question", "❓"),
            ("❓ ❓", "", "question", "❓ ❓"),
        ] {
            let ask = json!({ "question": asked, "refs": { WAITS: waits } });
            let line = line_of(&ask, Language::English);
            assert_eq!((line.kind, &*line.text), (kind, said), "{asked}");
        }
    }

    #[test]
    fn what_waits_for_something_unknown_is_a_question_as_it_stands() {
        for refs in [json!({}), json!({ WAITS: "tide", TOOL: "Bash" })] {
            let line = line_of(
                &json!({ "question": "Ready?", "refs": refs }),
                Language::Ukrainian,
            );
            assert_eq!((line.kind, &*line.text), ("question", "Ready?"));
        }
    }
}
