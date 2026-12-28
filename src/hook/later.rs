//! What the owner puts off on the board (ADR-0024). Claude hears of it once for each ask, so that its work goes on, and
//! that this is no answer. The ask stays where it is. Whichever hook has put it up is gone then, and [`super::answers`]
//! waits for its answer.

use std::io;

use serde_json::{json, Value};

use super::pushed::words_of;
use super::{is_from_the_page, Call};
use crate::client::Client;
use crate::session;

/// In front of the questions that a dialog has left on the board, in the chat.
const STILL_ON: &str = "Still on the board";

/// An ask that stays on the board without an answer.
pub(super) struct Open {
    pub title: String,
    pub id: String,
    pub note: Option<String>,
}

/// What the owner has written with it, if they have put the ask off themselves (ADR-0020).
pub(super) fn put_off_by_owner(answer: &Value) -> Option<Option<String>> {
    let is_theirs = answer["kind"] == "later" && is_from_the_page(answer);
    is_theirs.then(|| Some(words_of(answer)).filter(|words| !words.is_empty()))
}

/// What Claude reads. `is_waited_for` says that a hook wakes the session with the answer.
pub(super) fn told(asks: &[Open], is_waited_for: bool) -> String {
    let each = asks.iter().map(|Open { title, id, note }| {
        let note = note
            .as_ref()
            .map(|note| format!(", and they wrote: {}", json!(note)));
        format!("{} ({id}){}", json!(title), note.unwrap_or_default())
    });
    let each: Vec<_> = each.collect();
    let (this, it) = match asks {
        [_] => ("this", "it"),
        _ => ("these", "them"),
    };
    let comes = match is_waited_for {
        true => "theirs wakes you",
        false => "`inbox` has theirs once it is there",
    };
    format!(
        "The owner answers {this} later: {}. That is no answer, and you needn't ask again: {comes}. \
         Go on with what doesn't depend on {it}, or end your turn.",
        each.join("; ")
    )
}

/// Leaves for the hook after the tool what it is to say, for Claude and in the chat: the one that ends the dialog can say
/// neither. It needs no board for it, which may be away by then.
pub(super) fn hand_on(session: &str, call: &str, to: &Client, asks: &[Open]) -> io::Result<()> {
    let titles: Vec<_> = asks.iter().map(|ask| &*ask.title).collect();
    let shown = format!("{STILL_ON} ({}): {}", to.page(), titles.join(" / "));
    let said = json!({ "told": told(asks, to.is_waited_for()), "shown": shown });
    session::hand_on(session, call, &said)
}

/// What was left for the hook after the tool. Nothing if the chat has all answers: the owner was faster there.
pub(super) fn handed_on(call: &Call) -> Option<(String, String)> {
    let said = session::handed_on(&call.session, &call.key())?;
    let answers = &call.response["answers"];
    let is_open = |question: &Value| {
        let question = question["question"].as_str().unwrap_or_default();
        answers[question].is_null()
    };
    let is_open = call.questions().iter().any(is_open);
    let text = |name: &str| said[name].as_str().map(Into::into);
    text("told").zip(text("shown")).filter(|_| is_open)
}

/// Whether no hook may take the ask off the board: Claude goes by it that it is there, or the owner has written with
/// "later" what no agent would read any more.
pub(super) fn stays(ask: &Value, session: &str) -> bool {
    let id = ask["id"].as_str().unwrap_or_default();
    is_put_off_with_a_note(ask) || session::is_put_off(session, id)
}

/// `mine` has the note while the ask is open.
pub(super) fn is_put_off_with_a_note(ask: &Value) -> bool {
    ask["state"] == "later" && ask["note"].is_string()
}
