//! A question that Claude writes at the end of a message (ADR-0032). It is answered there: the board only says that the
//! session waits, about this, and leads the owner to it. Claude hears nothing of it.

use std::io::Read;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::app::question_in_box;
use super::message::{asks, Asks, MARKS};
use super::{
    cut, end_left_over, ignore_refusal, is_starting, once_it_runs, short_hash, Call, Class, Client,
    ClientError, Left, PREFIX, PUSHED, START,
};
use crate::config::{is_attended, is_in_app};
use crate::session::{asked, prompts_over};
use crate::waits::{is_for_permission, is_question, unsigned, STEP, WAITS};
use crate::wake;

/// Of the question, in characters. The chat has all of it.
const MOST: usize = 300;
/// The most of a text in an ask's `refs`.
const MOST_IN_REFS: usize = 200;
/// Tags with a hyphen for what the owner does: a command with `!`, and a button of the desktop app.
const OF_THE_OWNER: [&str; 2] = ["bash-input", "create-pr-command"];
/// It is idle, or has got a message. What it writes itself comes in a tag.
const OF_ANOTHER_SESSION: &str = "[Cross-session ";
/// The desktop app's record of a voice call. What the owner says to the session itself comes in a message of its own.
const OF_A_VOICE_CALL: [&str; 2] = ["Claude (voice): ", "User (voice): "];
/// Around a name, in several languages. A single one is an apostrophe too.
const QUOTES: [char; 8] = ['"', '«', '»', '“', '”', '„', '「', '」'];
/// So many turns that the owner hasn't started, and the question before them has mostly been settled (ADR-0032, #370).
const TURNS: usize = 3;
/// To take it back. The owner's message waits for that.
const TAKE_BACK: Duration = Duration::from_secs(2);

/// Has the board say that the session waits for the owner, about the question that the message ends with. It takes the
/// place of the session's one before it.
pub fn question_in_text(input: impl Read) -> Result<(), Left> {
    let call = Call::read(input)?;
    let asked = question_of(&call);
    if matches!(asked, Err(Left::NoQuestion)) && !call.is_subagent {
        return ends_without(&call);
    }
    let Asks {
        question,
        is_step,
        beside,
    } = asked?;
    let client = call.client();
    if client.as_ref().is_err_and(|e| !is_starting(e)) {
        return client.map(drop);
    }
    // The same turn gives the same one, so that two hooks mean one.
    let of = [&call.session, &call.prompt_id, &call.message, &question];
    let id = format!("{PREFIX}{}-1", short_hash(of));
    // From here on it may wait for the board, and the session can go on meanwhile. If this can't be noted, the question
    // goes up all the same.
    let _turn = asked::asks_this(&call.session, &id, &call.prompt_id);
    let client = once_it_runs(Instant::now() + START, || call.client())?.within(START);
    let mine = client.mine()?;
    let is_up = |ask: &Value| ask["id"] == *id || is_named(ask, &client, &beside);
    // A step isn't what an ask is for.
    let is_repeated = |ask: &Value| {
        !is_step && is_named(ask, &client, &call.message) && is_same(ask, &client, &question)
    };
    if open(&mine).any(is_up) || undecided(&mine).any(is_repeated) {
        return Err(Left::IsUp);
    }
    let line = Line {
        text: cut(question, MOST),
        about: match is_step {
            true => json!({ WAITS: STEP }),
            false => json!({}),
        },
        older: in_chat(&mine, &call).rfind(|ask| !is_for_permission(&ask["refs"])),
    };
    let is_over = || asked::asks_another(&call.session, &id);
    match line.goes_up(&client, &call, &id, is_over)? {
        true => Ok(()),
        false => Err(Left::WentOn),
    }
}

/// A turn has ended without a question. After so many the line of the one before them goes.
fn ends_without(call: &Call) -> Result<(), Left> {
    match asked::ends(&call.session, &call.prompt_id) {
        Some((ask, turns)) if turns >= TURNS => {
            no_longer_waits_at(call, &ask).map_err(|left| Left::TookNoneOff(Box::new(left)))
        }
        _ => Err(Left::NoQuestion),
    }
}

/// A step and a permission still wait, however much the session does without them.
fn no_longer_waits_at(call: &Call, ask: &str) -> Result<(), Left> {
    // Its own hook may be at the board with it still.
    let _turn = asked::alone(&call.session);
    // If the board is away for longer, the next turn does it.
    let client = once_it_runs(Instant::now() + START, || call.client())?.within(START);
    let mine = client.mine()?;
    // Only now: a line of the next question is among them only if that is noted.
    if asked::asks_another(&call.session, ask) {
        return Err(Left::WentOn);
    }
    for line in in_chat(&mine, call).filter(|ask| is_question(&ask["refs"])) {
        take_off(&client, line, NO_ANSWER)?;
    }
    asked::count_is_over(&call.session, ask);
    Ok(())
}

pub(super) const WENT_ON: &str = "You went on in the chat.";
const NO_ANSWER: &str = "The session has gone on without an answer.";

/// What the board is to say of the session.
pub(super) struct Line<'a> {
    pub text: String,
    /// More for its `refs`.
    pub about: Value,
    /// The one whose place it takes.
    pub older: Option<&'a Value>,
}

impl Line<'_> {
    /// Under this id, unless it `is_over` by then: that is looked at before and after, because whoever ends it may have
    /// found nothing on the board yet. Returns whether it is there.
    pub fn goes_up(
        self,
        client: &Client,
        call: &Call,
        id: &str,
        is_over: impl Fn() -> bool,
    ) -> Result<bool, ClientError> {
        let mut ask = json!({ "title": self.text, "question": self.text, "refs": self.about });
        ask["refs"]["session"] = call.session.as_str().into();
        ask["refs"]["folder"] = cut(call.place.clone(), MOST_IN_REFS).into();
        if let Some(older) = self.older {
            // In one write: without the new one the board keeps the older one.
            ask["replaces"] = older["id"].clone();
        }
        if is_over() {
            return Ok(false);
        }
        let version = put_up(client, id, ask)?["version"].as_i64();
        if is_over() {
            client.withdraw(id, version.unwrap_or(PUSHED), WENT_ON)?;
            return Ok(false);
        }
        Ok(true)
    }
}

fn put_up(client: &Client, id: &str, ask: Value) -> Result<Value, ClientError> {
    let mut fields = ask.as_object().cloned().unwrap_or_default();
    match client.push(id, fields.clone(), None) {
        // The owner has just taken the older one off, say.
        Err(e) if e.class() == Class::Refused && fields.remove("replaces").is_some() => {
            client.push(id, fields, None)
        }
        done => done,
    }
}

/// The question in the app's box, or the one that the message ends with.
fn question_of(call: &Call) -> Result<Asks, Left> {
    let in_box = is_in_app().then(|| question_in_box(call)).flatten();
    let question = in_box.or_else(|| asks(&call.message));
    match question {
        // A subagent asks the agent that has started it.
        Some(question) if !call.is_subagent => match is_attended() {
            true => Ok(question),
            false => Err(Left::Unattended),
        },
        _ => Err(Left::NoQuestion),
    }
}

/// The owner has written in the chat, so they have been there.
pub(super) fn owner_wrote(call: &Call) -> Result<(), Left> {
    if is_of_voice_call(call) {
        // They are there, and only talk: that isn't the session at work by itself.
        asked::leaves_out(&call.session, &call.prompt_id);
        return Ok(());
    }
    match is_from_claude_code(call) {
        true => Ok(()),
        false => take_back(call),
    }
}

/// The session no longer waits, nor at a dialog that is over. A hook that is still at its question finds that out by itself.
pub(super) fn take_back(call: &Call) -> Result<(), Left> {
    let _ = asked::asks_nothing(&call.session);
    let _ = prompts_over(&call.session);
    let client = call.client()?;
    let mine = client.mine()?;
    let client = client.within(TAKE_BACK);
    for ask in in_chat(&mine, call) {
        take_off(&client, ask, WENT_ON)?;
    }
    Ok(end_left_over(&client, &mine, call)?)
}

pub(super) fn take_off(client: &Client, line: &Value, reason: &str) -> Result<(), ClientError> {
    let id = line["id"].as_str().unwrap_or_default();
    let version = line["version"].as_i64().unwrap_or_default();
    ignore_refusal(client.withdraw(id, version, reason))
}

/// Such as the end of a task in the background: `<task-notification>` and others of its kind. Nothing but the text says
/// so while the hook runs (ADR-0032).
fn is_from_claude_code(call: &Call) -> bool {
    let left = without_notes(&call.prompt);
    if left.is_empty() {
        // The owner can send a picture without a word.
        return !call.prompt.is_empty() && !call.has_attachment;
    }
    let tag = left.strip_prefix('<');
    let name = tag.and_then(|tag| tag.split(['>', ' ']).next());
    name.is_some_and(|name| name.contains('-') && !OF_THE_OWNER.contains(&name))
        || left.starts_with(OF_ANOTHER_SESSION)
        || wake::is_prompt(left)
}

fn is_of_voice_call(call: &Call) -> bool {
    let said = without_notes(&call.prompt);
    OF_A_VOICE_CALL.iter().any(|by| said.starts_with(by))
}

/// The desktop app puts notes for Claude in front of what the owner writes.
fn without_notes(prompt: &str) -> &str {
    let mut left = prompt.trim_start();
    while let Some((_, after)) = left
        .strip_prefix("<system-reminder>")
        .and_then(|note| note.split_once("</system-reminder>"))
    {
        left = after.trim_start();
    }
    left
}

/// What the session waits for in its chat. An older program let the owner answer such a question on the board or put it
/// off there: one with an answer stays an ask.
pub(super) fn in_chat<'a>(
    mine: &'a Value,
    call: &'a Call,
) -> impl DoubleEndedIterator<Item = &'a Value> {
    open(mine).filter(|ask| call.has_put_up(ask) && ask["refs"]["call"].is_null())
}

fn open(mine: &Value) -> impl DoubleEndedIterator<Item = &Value> {
    undecided(mine).filter(|ask| ask["state"] == "open")
}

/// Also what the owner has put off or reopened: it is on the board still.
fn undecided(mine: &Value) -> impl DoubleEndedIterator<Item = &Value> {
    let asks = mine["asks"].as_array().map(Vec::as_slice);
    let asks = asks.unwrap_or_default().iter();
    asks.filter(|ask| matches!(ask["state"].as_str(), Some("open" | "later" | "reopened")))
}

/// Whether Claude has put this ask up itself, and names it in `text` with its link.
fn is_named(ask: &Value, client: &Client, text: &str) -> bool {
    let link = format!("{}/#", client.page());
    let mut linked = text.split(&link).skip(1).filter_map(|rest| {
        let mut address = rest.split(|c: char| !(c.is_ascii_alphanumeric() || "-:".contains(c)));
        // In a link the project stands in front.
        let id = address.next()?.trim_end_matches(':');
        id.rsplit(':').next()
    });
    linked.any(|id| ask["id"] == *id)
}

/// Whether `question`, in a message that links the ask, puts the same once more: in the ask's own words, or with a name
/// in quotation marks that is in its title too. What only looks alike is another question: rather a line too many.
fn is_same(ask: &Value, client: &Client, question: &str) -> bool {
    let Ok(ask) = client.read(ask["id"].as_str().unwrap_or_default()) else {
        return false;
    };
    let said = |field: &str| ask["ask"][field].as_str().unwrap_or_default();
    let words = |text| unsigned(text).0.split_whitespace();
    let title: Vec<_> = names_in(said("title")).collect();
    // With a second question beside it, that one would be lost. Greek asks with a semicolon.
    let marks = question.split(QUOTES).step_by(2).flat_map(str::chars);
    let is_one = marks.filter(|c| MARKS.contains(*c) || *c == ';').count() < 2;
    words(said("question")).eq(words(question))
        || is_one && names_in(question).any(|name| title.contains(&name))
}

/// What stands in quotation marks, without the marks at its ends.
fn names_in(text: &str) -> impl Iterator<Item = &str> {
    let quoted = text.split(QUOTES).skip(1).step_by(2);
    let names = quoted.map(|name| name.trim_matches(|c: char| !c.is_alphanumeric()));
    names.filter(|name| !name.is_empty())
}
