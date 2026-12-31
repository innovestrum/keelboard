//! A permission prompt in the chat (ADR-0032). The board says that the session waits for the owner there, and for what kind of
//! tool. Nobody can allow or deny anything on the board, and no hook here says anything to Claude Code.
//!
//! The plugin's module starts both: one once a prompt has waited for six seconds, the other as soon as none waits any more.

use std::io::Read;
use std::time::Instant;

use serde_json::{json, Value};

use super::in_text::{in_chat, take_off, Line, WENT_ON};
use super::{
    is_starting, once_it_runs, random_hex, Call, Client, ClientError, Left, PREFIX, START,
    TOOL as DIALOG,
};
use crate::config::is_attended;
use crate::language::Language;
use crate::session::{prompts, prompts_for, prompts_over};
use crate::waits::{is_for_permission, line_of, PERMISSION, TOOL, WAITS};

/// So Claude Code's notification begins if it names the tool.
const TO_USE: &str = "Claude needs your permission to use ";
/// Of a tool's name, in characters.
const MOST: usize = 60;

/// Has the board say that the session waits for a permission.
pub fn permission_waits(input: impl Read) -> Result<(), Left> {
    let call = Call::read(input)?;
    let tool = tool_in(&call.message).unwrap_or_default();
    if call.event != "Notification" || tool == DIALOG {
        return Err(Left::NoPrompt);
    }
    if !is_attended() {
        return Err(Left::Unattended);
    }
    let client = call.client();
    if client.as_ref().is_err_and(|e| !is_starting(e)) {
        return client.map(drop);
    }
    let id = format!("{PREFIX}{}-1", random_hex()?);
    // From here on it may wait for the board. Without the note there is no line: it could be left over.
    let noted = prompts_for(&call.session, &id, tool);
    let tools = noted.map_err(|e| Left::Unfit(format!("it can't be noted: {e}")))?;
    let mut about = json!({ WAITS: PERMISSION });
    // Of several at once, which stands in front nobody says.
    if !tool.is_empty() && tools.iter().all(|other| other == tool) {
        about[TOOL] = tool.into();
    }
    let client = once_it_runs(Instant::now() + START, || call.client())?.within(START);
    let mine = client.mine()?;
    let line = Line {
        // For a program that doesn't know the `refs`.
        text: line_of(&json!({ "refs": about }), Language::English).text,
        about,
        older: of_prompts(&mine, &call).last(),
    };
    let is_over = || {
        prompts(&call.session)
            .last()
            .is_none_or(|(last, _)| *last != id)
    };
    match line.goes_up(&client, &call, &id, is_over)? {
        true => Ok(()),
        false => Err(Left::PromptOver),
    }
}

/// The owner has allowed or denied it, or the session has ended.
pub fn permission_over(input: impl Read) -> Result<(), Left> {
    let call = Call::read(input)?;
    let _ = prompts_over(&call.session);
    let client = call.client();
    if client.as_ref().is_err_and(|e| !is_starting(e)) {
        return client.map(drop);
    }
    let client = once_it_runs(Instant::now() + START, || call.client())?.within(START);
    let mine = client.mine()?;
    Ok(take_off_answered(&client, &mine, &call)?)
}

/// At the end of a turn, or once one is interrupted: a line that is left over because the board was away, say. That of a
/// subagent which goes on in the background stays.
pub(super) fn leave_none(client: &Client, mine: &Value, call: &Call) -> Result<(), ClientError> {
    if call.event != "Stop" || !call.goes_on {
        let _ = prompts_over(&call.session);
    }
    take_off_answered(client, mine, call)
}

/// But for those that have come meanwhile.
fn take_off_answered(client: &Client, mine: &Value, call: &Call) -> Result<(), ClientError> {
    let waiting = prompts(&call.session);
    let is_answered = |line: &&Value| waiting.iter().all(|(id, _)| line["id"] != *id);
    let mut lines = of_prompts(mine, call).filter(is_answered);
    lines.try_for_each(|line| take_off(client, line, WENT_ON))
}

fn of_prompts<'a>(mine: &'a Value, call: &'a Call) -> impl Iterator<Item = &'a Value> {
    in_chat(mine, call).filter(|ask| is_for_permission(&ask["refs"]))
}

/// The name of the tool, if the notification has one.
///
/// What the tool is called with can be private, and isn't in the message today. This is for a Claude Code that says more.
/// A name is one word, `Bash` or `mcp__calendar__list_events`, or several that don't begin with a small letter, "Start
/// Session". So a command with an argument, a path and an address aren't taken, not even in part. What gets through is a
/// single word, such as a command without anything behind it, and a text with a capital letter at each word, such as
/// `Remove-Item Secrets`.
fn tool_in(message: &str) -> Option<&str> {
    let name = message.strip_prefix(TO_USE)?.trim();
    let is_word = |word: &str| {
        let is_of_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-');
        word.starts_with(char::is_alphabetic) && word.chars().all(is_of_word)
    };
    let begins_small = |word: &str| word.starts_with(char::is_lowercase);
    let words: Vec<_> = name.split(' ').collect();
    let is_one = words.len() == 1;
    let is_name = words
        .iter()
        .all(|word| is_word(word) && (is_one || !begins_small(word)));
    (is_name && name.chars().count() <= MOST).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_name_is_taken_from_the_message() {
        for (message, name) in [
            ("Claude needs your permission to use Bash", Some("Bash")),
            (
                "Claude needs your permission to use Start Session",
                Some("Start Session"),
            ),
            (
                "Claude needs your permission to use mcp__my-shop__list_all",
                Some("mcp__my-shop__list_all"),
            ),
            ("Claude needs your permission to use Bash(rm -rf old)", None),
            (
                "Claude needs your permission to use /Users/me/tax.txt",
                None,
            ),
            ("Claude needs your permission to use shop.example", None),
            ("Claude needs your permission to use localhost:8080", None),
            (
                "Claude needs your permission to use git push --force main",
                None,
            ),
            ("Claude needs your permission to use rm -rf old", None),
            ("Claude needs your permission to use Bash rm old", None),
            ("Claude needs your permission to use Bash\u{202e}", None),
            ("Claude needs your permission to use ", None),
            ("Claude needs your permission", None),
            ("Claude wants to reach shop.example", None),
        ] {
            assert_eq!(tool_in(message), name, "{message}");
        }
        let long = format!("{TO_USE}{}", "x".repeat(MOST + 1));
        assert_eq!(tool_in(&long), None);
    }
}
