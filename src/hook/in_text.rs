//! A question that Claude writes at the end of a message (ADR-0024). It stays in the chat as it is. In the
//! background a hook has it on the board too, to be answered in words, and an answer there wakes the session.
//! Claude spends no words on any of it.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Read};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::message::{asks, Asks};
use super::{
    cut, ignore_refusal, is_put_off_with_a_note, line_for, short_hash, Asked, Call, Left, Round,
    State, CALL, LOOK, PREFIX, PUSHED,
};
use crate::client::{Client, ClientError};
use crate::config::{is_attended, ClientConfig};

/// Of what stood before the question, in characters: five comfortable paragraphs (ADR-0008). The chat has all.
const MOST_BEFORE: usize = 3000;
/// In characters, about two lines of the page's list.
const TITLE: usize = 60;
/// A shorter question can stand in another one by chance.
const TELLING: usize = 8;

/// Puts the question at the end of the message on the board, waits up to `wait` for the answer, and returns
/// what Claude is to read.
pub fn question_in_text(input: impl Read, wait: Duration) -> Result<String, Left> {
    let until = Instant::now() + wait;
    let call = Call::read(input)?;
    let asked = asked(&call)?;
    let client = Client::new(ClientConfig::from_env()?).within(LOOK);
    let cursor = client.cursor()?;
    look_for(&client, &call, &asked)?;
    let round = Round::new(client.within(CALL), &call, vec![asked])?;
    let answered = round.wait(cursor, until)?;
    let answer = answered.iter().find_map(|ask| match &ask.state {
        State::Answered(words) => Some(for_claude(ask, words)),
        _ => None,
    });
    answer.ok_or(Left::NoQuestion)
}

/// Claude Code hands this over as a notice of its own and not as the owner's message, which is right. So it
/// says where Claude can see for itself who has answered.
fn for_claude(ask: &Asked, words: &str) -> String {
    format!(
        "Your question {} has an answer on the owner's board: {}. `mine` with the id {} shows it, and how it was given.",
        json!(cut(ask.question.clone(), 200)),
        json!(words),
        ask.id
    )
}

/// The line under a question in the message, for the owner.
pub(super) fn say_where(call: &Call) -> Result<Value, Left> {
    let asked = asked(call)?;
    let once = short_hash([&call.session, &asked.question]);
    let page = page_for(call, asked);
    let is_missing = |left: &Left| left.why_not_on_board().is_some();
    if page.as_ref().is_err_and(is_missing) && !is_first(&once) {
        return page.map(Value::from);
    }
    Ok(json!({ "systemMessage": line_for(page)? }))
}

/// The address of the board that takes the question.
fn page_for(call: &Call, asked: Asked) -> Result<String, Left> {
    let client = Client::new(ClientConfig::from_env()?).within(LOOK);
    look_for(&client, call, &asked)?;
    let page = client.page();
    Round::new(client, call, vec![asked])?;
    Ok(page)
}

/// While a question waits Claude may come back to it. That the board doesn't have it is said once: an empty
/// file remembers it, until the system clears its directory for such.
fn is_first(once: &str) -> bool {
    let path = std::env::temp_dir().join(format!("keelboard-said-{once}"));
    let made = OpenOptions::new().write(true).create_new(true).open(path);
    !made.is_err_and(|e| e.kind() == ErrorKind::AlreadyExists)
}

/// The owner has written in the chat, so they have seen the question there. Whether that is the answer only
/// Claude knows, and asking it would cost a call.
pub(super) fn owner_wrote(call: &Call) -> Result<(), Left> {
    match is_from_claude_code(&call.prompt) {
        true => Ok(()),
        false => take_back(call, "You went on in the chat."),
    }
}

/// `/clear` leaves the hook that waits running, and an answer would wake a session that knows nothing of it.
pub(super) fn session_ended(call: &Call) -> Result<(), Left> {
    take_back(call, "The session that asked has ended.")
}

fn take_back(call: &Call, reason: &str) -> Result<(), Left> {
    let client = Client::new(ClientConfig::from_env()?).within(LOOK);
    for ask in in_text(&client, call)? {
        // An answer that is there already is on its way to Claude.
        if let Some(id) = ask["id"].as_str().filter(|_| !is_put_off_with_a_note(&ask)) {
            ignore_refusal(client.withdraw(id, PUSHED, reason))?;
        }
    }
    Ok(())
}

/// Such as the end of a task in the background: `<task-notification>` and others of its kind.
fn is_from_claude_code(prompt: &str) -> bool {
    let tag = prompt.trim_start().strip_prefix('<');
    let name = tag.and_then(|tag| tag.split(['>', ' ']).next());
    name.is_some_and(|name| name.contains('-'))
}

/// The question at the end of the message, as an ask. The same message gives the same one, so that two hooks
/// mean one.
fn asked(call: &Call) -> Result<Asked, Left> {
    let Asks { question, rest } = asks(&call.message).ok_or(Left::NoQuestion)?;
    if !is_attended() {
        return Err(Left::Unattended);
    }
    let of = short_hash([&call.session, &call.prompt_id, &call.message]);
    let id = format!("{PREFIX}{of}-1");
    // The page's list has only the title to tell two of them apart.
    let title = cut(question.clone(), TITLE);
    let mut asked = Asked::new(id, &json!({ "question": question, "header": title }))?;
    let context = last_of(rest);
    if !context.is_empty() {
        asked.ask["context"] = json!([context]);
    }
    Ok(asked)
}

/// The last paragraphs, with a sign if some are left out. An ask has room for four texts, so they are one.
fn last_of(paragraphs: Vec<String>) -> String {
    let mut left = MOST_BEFORE;
    let mut last = Vec::new();
    for text in paragraphs.into_iter().rev() {
        let length = text.chars().count();
        if length > left {
            last.push(match last.is_empty() {
                true => cut(text, MOST_BEFORE),
                false => "…".into(),
            });
            break;
        }
        left -= length;
        last.push(text);
    }
    last.reverse();
    last.join("\n\n")
}

/// This session's open asks out of a message.
fn in_text(client: &Client, call: &Call) -> Result<Vec<Value>, ClientError> {
    let mut mine = client.mine()?;
    let asks = mine["asks"].as_array_mut().map(std::mem::take);
    let asks = asks.unwrap_or_default().into_iter();
    let is_in_text = |ask: &Value| call.is_mine(ask) && ask["refs"]["call"].is_null();
    Ok(asks.filter(is_in_text).collect())
}

/// Nothing goes up twice: neither what Claude has pushed and names here with its link, nor a question that it
/// comes back to while it waits.
fn look_for(client: &Client, call: &Call, asked: &Asked) -> Result<(), Left> {
    let is_linked = call.message.contains(&format!("{}/#", client.page()));
    for ask in in_text(client, call)? {
        let id = ask["id"].as_str().unwrap_or_default();
        if id != asked.id && is_same(&client.read(id)?["ask"]["question"], &asked.question) {
            return Err(Left::IsUp);
        }
    }
    match is_linked {
        true => Err(Left::IsUp),
        false => Ok(()),
    }
}

/// Also with a few words around one of them: "Still open: which colour?"
fn is_same(up: &Value, question: &str) -> bool {
    let letters = |text: &str| {
        let letters = text.chars().filter(|c| c.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect::<String>()
    };
    let (up, new) = (letters(up.as_str().unwrap_or_default()), letters(question));
    let is_within = |a: &str, b: &str| a.chars().count() >= TELLING && b.contains(a);
    up == new || is_within(&up, &new) || is_within(&new, &up)
}
