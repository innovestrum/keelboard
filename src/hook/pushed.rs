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
    cut, is_from_the_page, joined, with_note, Call, Left, CALL, PARENT_CHECK, PAUSE, POLL, PREFIX,
};
use crate::client::{Class, Client, ClientError, OwnAsk};
use crate::config::is_attended;
use crate::session::{leave, left, wait_alone, Claude};
use crate::wake;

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
    let parent = parent_id();
    let call = Call::read(input)?;
    if !is_attended() {
        return Err(Left::Unattended);
    }
    let mut client = client_of(&call);
    if client.as_ref().is_err_and(|e| !is_starting(e)) {
        return client.map(|_| String::new());
    }
    if call.event == "SessionStart" {
        // The hook that starts the board does it too, but may come later.
        call.note_session();
    }
    let claude = Claude::of_command();
    end_with_the_session(claude, call.session.clone());
    let _alone = alone(&call.session)?;
    while client.as_ref().is_err_and(is_starting) && started.elapsed() < START {
        thread::sleep(PAUSE);
        client = client_of(&call);
    }
    let mut waiting = Waiting {
        client: client?,
        parent,
        claude,
        is_reached: false,
        sent: Vec::new(),
        session: call.session.clone(),
    };
    let mut cursor = None;
    let mut is_left_noted = call.event != "SessionStart";
    loop {
        let asked = Instant::now();
        let left = until.saturating_duration_since(asked);
        if left.is_zero() {
            return Err(Left::TimeOver);
        }
        if !is_left_noted {
            match waiting.note_left() {
                Ok(()) => is_left_noted = true,
                // It takes no question of this session's either until it is back.
                Err(e) if e.class() == Class::Away && started.elapsed() < START => {
                    thread::sleep(PAUSE.min(left));
                    continue;
                }
                Err(e) => return Err(e.into()),
            }
        }
        // It would only lie in the queue there, and be gone with the session.
        if waiting.is_untouched() {
            thread::sleep(PAUSE.min(left));
            continue;
        }
        let has_moved = match waiting.look(cursor, left.min(POLL)) {
            Ok(Seen::News(told)) => return Ok(told),
            Ok(Seen::Nothing(now)) => cursor.replace(now) != Some(now),
            Err(Left::Board(e)) if e.class() == Class::Away => {
                if !waiting.is_reached && started.elapsed() > START {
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

/// For a session that is opened again, not in a terminal, and has an answer waiting: what it goes on with. Without it
/// the session does nothing before somebody writes in it. It takes nothing, so that the page and the hook that waits
/// go on as before where Claude Code makes nothing of this.
pub(super) fn first_message(call: &Call) -> Option<String> {
    let claude = Claude::of_command()?;
    let is_untouched = claude.session().is_some_and(|now| now.is_untouched);
    if call.source != "resume" || !is_untouched {
        return None;
    }
    let client = call.client().ok().filter(Client::is_session)?;
    let (_, own) = client.own_asks(None, CALL).ok()?;
    let is_waiting = |ask: &OwnAsk| {
        let is_new = ask.state == "answered" && !ask.fetched;
        is_new && news_of(&client, ask).is_ok_and(|news| news.is_some())
    };
    let own = own?.into_iter().filter(is_waiting);
    let ids: Vec<_> = own.map(|ask| ask.id).collect();
    (!ids.is_empty()).then(|| wake::opened_with(&ids))
}

fn client_of(call: &Call) -> Result<Client, Left> {
    match call.client()? {
        client if client.is_session() => Ok(client.within(START)),
        _ => Err(Left::NoSession),
    }
}

/// Without a board that runs there is no client yet.
fn is_starting(left: &Left) -> bool {
    matches!(left, Left::Setup(e) if e.class() == Class::Away)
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

struct Waiting {
    client: Client,
    /// Claude Code, while it is there.
    parent: u32,
    claude: Option<Claude>,
    /// The board has replied, so one that is away comes back.
    is_reached: bool,
    /// What the board was told that Claude gets. Without a reply to that Claude hasn't got it.
    sent: Vec<OwnAsk>,
    session: String,
}

impl Waiting {
    fn is_untouched(&self) -> bool {
        let now = self.claude.and_then(Claude::session);
        now.is_some_and(|now| now.id == self.session && now.is_untouched)
    }

    /// To be called before the session can have put up another one.
    fn note_left(&self) -> Result<(), ClientError> {
        let own = self.client.own_asks(None, CALL)?.1;
        let own = own.into_iter().flatten().map(|ask| ask.id);
        let left: Vec<_> = own.filter(|id| has_its_own_hook(id)).collect();
        if let Err(e) = leave(&self.session, &left) {
            eprintln!(
                "keelboard: what the session has left on the board can't be written down: {e}"
            );
        }
        Ok(())
    }

    /// At once, or once the owner has done something after `since`.
    fn look(&mut self, since: Option<i64>, limit: Duration) -> Result<Seen, Left> {
        let (cursor, own) = self.client.own_asks(since, limit)?;
        self.is_reached = true;
        let mut own = own.ok_or(Left::Older)?;
        let left = left(&self.session);
        own.retain(|ask| !has_its_own_hook(&ask.id) || left.contains(&ask.id));
        if own.is_empty() {
            return Err(Left::NothingOpen);
        }
        own.retain(|ask| matches!(&*ask.state, "answered" | "removed"));
        own.retain(|ask| !ask.fetched || self.was_sent(ask));
        let mut news = Vec::new();
        for ask in own {
            if let Some(text) = news_of(&self.client, &ask)? {
                news.push((ask, text));
            }
        }
        // The agent's own wait has the answers when it ends, and has told the board before it does.
        if news.is_empty() || self.claude.is_some_and(Claude::is_waiting) {
            return Ok(Seen::Nothing(cursor));
        }
        if parent_id() != self.parent {
            // Nobody is left to wake, and the answer is still to be had.
            return Err(Left::NoSession);
        }
        let (asks, texts): (Vec<_>, Vec<_>) = news.into_iter().unzip();
        let sent = std::mem::replace(&mut self.sent, asks.clone());
        let new = self.client.tell(&asks)?;
        let is_new = |ask: &OwnAsk| new.contains(&ask.id) || sent.iter().any(|s| is_same(s, ask));
        let texts = asks.iter().zip(texts);
        let texts = texts.filter(|(ask, _)| is_new(ask));
        let texts: Vec<_> = texts.map(|(_, text)| text).collect();
        self.sent.clear();
        if texts.is_empty() {
            return Ok(Seen::Nothing(cursor));
        }
        let more = "`inbox` has it whole, and how it was given.";
        Ok(Seen::News(format!("{} {more}", texts.join(" "))))
    }

    fn was_sent(&self, ask: &OwnAsk) -> bool {
        self.sent.iter().any(|sent| is_same(sent, ask))
    }
}

/// With the same answer, or removed.
fn is_same(one: &OwnAsk, other: &OwnAsk) -> bool {
    (&one.id, one.answer_version) == (&other.id, other.answer_version)
}

/// Whether the id is one that the hooks for Claude's questions in the chat give: `claude-`, 16 hex digits and a number.
fn has_its_own_hook(id: &str) -> bool {
    let rest = id
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.split_once('-'));
    rest.is_some_and(|(hash, n)| {
        hash.len() == 16
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && !n.is_empty()
            && n.bytes().all(|b| b.is_ascii_digit())
    })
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
