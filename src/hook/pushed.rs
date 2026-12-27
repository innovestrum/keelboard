//! The answers to what Claude has put on the board itself (ADR-0024): with `push`, as a template or as a rule. The
//! ask stays Claude's, to settle or to withdraw. A hook only waits in the background and wakes the session once the
//! owner has done something, so that Claude doesn't have to think of waiting.

use std::fs::File;
use std::io::Read;
use std::os::unix::process::parent_id;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{
    cut, is_from_the_page, joined, with_note, Call, Left, PARENT_CHECK, PAUSE, POLL, PREFIX,
};
use crate::client::{Class, Client, ClientError, OwnAsk};
use crate::config::is_attended;
use crate::session::{wait_alone, Claude};

/// The board may just be starting: after a restart of the computer the first session starts it.
const START: Duration = Duration::from_secs(20);
/// The hook of the turn before may be about to end.
const TURN: Duration = Duration::from_secs(2);
/// Of each answer, in characters. `inbox` has all of it.
const WORDS: usize = 300;

/// Waits up to `wait` until the owner has done something to an ask that this session has put up itself, and returns
/// what Claude is to read. Of several hooks of a session one waits.
pub fn answers(input: impl Read, wait: Duration) -> Result<String, Left> {
    let started = Instant::now();
    let until = started + wait;
    let call = Call::read(input)?;
    if !is_attended() {
        return Err(Left::Unattended);
    }
    let client = call.client()?.within(START);
    if !client.is_session() {
        return Err(Left::NoSession);
    }
    if call.event == "SessionStart" {
        // The hook that starts the board does it too, but may come later.
        call.note_session();
    }
    let claude = Claude::of_command();
    end_with_the_session(claude, call.session.clone());
    let _alone = alone(&call.session)?;
    let mut cursor = None;
    loop {
        let asked = Instant::now();
        let left = until.saturating_duration_since(asked);
        if left.is_zero() {
            return Err(Left::TimeOver);
        }
        let has_moved = match look(&client, claude, cursor, left.min(POLL)) {
            Ok(Seen::News(told)) => return Ok(told),
            Ok(Seen::Nothing(now)) => cursor.replace(now) != Some(now),
            Err(Left::Board(e)) if e.class() == Class::Away => {
                if cursor.is_none() && started.elapsed() > START {
                    return Err(e.into());
                }
                false
            }
            Err(e) => return Err(e),
        };
        // A board that is stopping ends a wait at once.
        if !has_moved && asked.elapsed() < Duration::from_millis(50) {
            thread::sleep(PAUSE.min(until.saturating_duration_since(Instant::now())));
        }
    }
}

fn alone(session: &str) -> Result<File, Left> {
    let until = Instant::now() + TURN;
    loop {
        if let Some(lock) = wait_alone(session).map_err(Left::Unwatched)? {
            return Ok(lock);
        }
        if Instant::now() > until {
            return Err(Left::Waited);
        }
        thread::sleep(TURN / 10);
    }
}

enum Seen {
    /// For Claude.
    News(String),
    /// With the board's cursor.
    Nothing(i64),
}

/// At once, or once the owner has done something after `since`.
fn look(
    client: &Client,
    claude: Option<Claude>,
    since: Option<i64>,
    limit: Duration,
) -> Result<Seen, Left> {
    let (cursor, own) = client.own_asks(since, limit)?;
    let mut own = own.ok_or(Left::Older)?;
    // Another hook waits for each of those.
    own.retain(|ask| !ask.id.starts_with(PREFIX));
    if own.is_empty() {
        return Err(Left::NothingOpen);
    }
    own.retain(|ask| !ask.fetched && matches!(&*ask.state, "answered" | "removed"));
    let mut news = Vec::new();
    for ask in own {
        if let Some(text) = news_of(client, &ask)? {
            news.push((ask, text));
        }
    }
    // The agent's own wait has the answers when it ends, and has told the board before it does.
    if news.is_empty() || claude.is_some_and(Claude::is_waiting) {
        return Ok(Seen::Nothing(cursor));
    }
    let (asks, texts): (Vec<_>, Vec<_>) = news.into_iter().unzip();
    let new = client.tell(&asks)?;
    let texts = asks.iter().zip(texts);
    let texts = texts.filter(|(ask, _)| new.contains(&ask.id));
    let texts: Vec<_> = texts.map(|(_, text)| text).collect();
    if texts.is_empty() {
        return Ok(Seen::Nothing(cursor));
    }
    let more = "`inbox` has it whole, and how it was given.";
    Ok(Seen::News(format!("{} {more}", texts.join(" "))))
}

/// What Claude reads about one ask. `None` if the answer isn't known to be the owner's until they confirm it on the
/// page (ADR-0020), or if there is none any more.
fn news_of(client: &Client, ask: &OwnAsk) -> Result<Option<String>, ClientError> {
    let read = client.read(&ask.id)?;
    let title = read["ask"]["title"].as_str().unwrap_or_default();
    let named = format!("{} ({})", json!(title), ask.id);
    if ask.state == "removed" {
        return Ok(Some(format!(
            "The owner has taken your ask {named} off the board, which is no answer."
        )));
    }
    let answer = &read["answer"];
    if answer["answerVersion"].as_i64() != ask.answer_version || !is_from_the_page(answer) {
        return Ok(None);
    }
    let words = words_of(answer);
    let words = match words.is_empty() {
        true => String::new(),
        false => format!(": {}", json!(cut(words, WORDS))),
    };
    Ok(Some(format!(
        "Your ask {named} has an answer on the owner's board{words}."
    )))
}

/// The option as Claude knows it, with what the owner has added, or that alone.
fn words_of(answer: &Value) -> String {
    let more = [&answer["note"], &answer["words"]];
    let more: Vec<_> = more.into_iter().filter_map(Value::as_str).collect();
    let more = more.join(" / ");
    let option = match answer["labels"].as_array() {
        Some(labels) => Some(joined(labels.iter().filter_map(Value::as_str))),
        None => answer["label"].as_str().map(Into::into),
    };
    match option {
        Some(option) => with_note(&option, Some(&more)),
        None => more,
    }
}

/// From now on the end of Claude Code ends this program, and so does its going to another session: that one knows
/// nothing of these asks. They stay on the board as they are. A signal needs no care either.
fn end_with_the_session(claude: Option<Claude>, session: String) {
    let parent = parent_id();
    thread::spawn(move || loop {
        thread::sleep(PARENT_CHECK);
        let now = claude.and_then(Claude::session);
        if parent_id() != parent || now.is_some_and(|now| now.id != session) {
            std::process::exit(0);
        }
    });
}
