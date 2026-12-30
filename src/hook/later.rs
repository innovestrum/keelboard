//! What the owner puts off on the board (ADR-0032). Claude hears of it once for each ask, so that its work goes on, and
//! that this is no answer. No hook takes such an ask off the board. The one that has put it up is gone then, and
//! [`super::answers`] waits for the answer.

use std::io;

use serde_json::{json, Value};

use super::pushed::words_of;
use super::{is_from_the_page, is_relayed, Call};
use crate::client::Client;
use crate::session::{self, Stays};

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

/// What Claude reads. `untouched` are those beside `later` in a dialog. `is_waited_for` says that a hook wakes the session
/// with the answer.
pub(super) fn told(later: &[Open], untouched: &[Open], is_waited_for: bool) -> String {
    let this = match later {
        [_] => "this",
        _ => "these",
    };
    let it = match later.len() + untouched.len() {
        1 => "it",
        _ => "them",
    };
    let beside = match untouched {
        [] => String::new(),
        _ => format!(" Not answered yet: {}.", named(untouched)),
    };
    let comes = match is_waited_for {
        true => "theirs wakes you",
        false => "`read_answers` has theirs once it is there",
    };
    format!(
        "The owner answers {this} later: {}.{beside} That is no answer, and you needn't ask again: {comes}. \
         Go on with what doesn't depend on {it}, or end your turn.",
        named(later)
    )
}

fn named(asks: &[Open]) -> String {
    let each = asks.iter().map(|Open { title, id, note }| {
        let note = note.as_ref();
        let note = note.map(|note| format!(", and they wrote: {}", json!(note)));
        format!("{} ({id}){}", json!(title), note.unwrap_or_default())
    });
    each.collect::<Vec<_>>().join("; ")
}

/// Leaves for the hook after the tool what it is to say, for Claude and in the chat: the one that ends the dialog can say
/// neither. It needs no board for it, which may be away by then.
pub(super) fn hand_on(
    session: &str,
    call: &str,
    to: &Client,
    later: &[Open],
    untouched: &[Open],
) -> io::Result<()> {
    let titles = later.iter().chain(untouched).map(|ask| &*ask.title);
    let titles: Vec<_> = titles.collect();
    let shown = format!("{STILL_ON} ({}): {}", to.page(), titles.join(" / "));
    let told = told(later, untouched, to.is_waited_for());
    session::hand_on(session, call, &json!({ "told": told, "shown": shown }))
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

/// Whether no hook may take the ask off the board: the owner wants to come back to it, or Claude goes by it that it is
/// there. What a program has put off stays with a note only, which no agent would read any more.
pub(super) fn stays(session: &str, id: &str, ask: &Value) -> bool {
    let is_kept = is_from_the_page(ask) || is_relayed(ask) || ask["note"].is_string();
    (ask["state"] == "later" && is_kept) || Stays::of(session, id).is_some()
}

/// The same for a hook that would take it off now. Nobody may be waiting for it any more, so the next hook is to.
pub(super) fn is_left(session: &str, id: &str, ask: &Value) -> bool {
    if ask["state"] == "later" && (is_from_the_page(ask) || is_relayed(ask)) {
        // Without it the answer is in the inbox all the same.
        let _ = Stays::PutOff.note(session, id);
    }
    stays(session, id, ask)
}
