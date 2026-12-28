//! A question that Claude writes at the end of a message (ADR-0024). It stays in the chat as it is. In the
//! background a hook has it on the board too, to be answered in words, and an answer there wakes the session.
//! Claude spends no words on any of it.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Read};
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::app::{buttons, closing};
use super::message::{asks, paragraphs, Asks};
use super::{
    call_output, cut, ignore_refusal, is_from_the_page, is_left, is_starting, later, left_at,
    line_for, once_it_runs, read_own, short_hash, stays, Asked, Call, Left, OnLater, Round, State,
    CALL, LOOK, PREFIX, START,
};
use crate::client::{Client, ClientError, OwnAsk, Settles};
use crate::config::{is_attended, is_in_app};
use crate::session;
use crate::store::check_unpushed;
use crate::wake;

/// Of what stood before the question, in characters: five comfortable paragraphs (ADR-0008). The chat has all.
const MOST_BEFORE: usize = 3000;
/// In characters, about two lines of the page's list.
const TITLE: usize = 60;
/// To take one ask back. The owner's message waits for it, and for three such at the most.
const TAKE_BACK: Duration = Duration::from_secs(2);
/// Words before a question that Claude comes back to: "Still open from this morning:".
const LEAD_IN: usize = 6;
/// Paragraphs of the message that can be about the question in the box below it.
const BESIDE: usize = 2;

/// Puts the question at the end of the message on the board, waits up to `wait` for the answer, and returns
/// what Claude is to read.
pub fn question_in_text(input: impl Read, wait: Duration) -> Result<String, Left> {
    let until = Instant::now() + wait;
    let call = Call::read(input)?;
    let mut question = question_of(&call)?;
    let client = call.client();
    if client.as_ref().is_err_and(|e| !is_starting(e)) {
        return client.map(|_| String::new());
    }
    // From here on it may wait for the board, and a later turn can end with a question meanwhile. If this can't be
    // noted, the question goes up all the same, and nothing is said: Claude would read it with the answer.
    let turn = session::asks(&call.session, &question.asked.id).ok();
    let client = once_it_runs(Instant::now() + START, || call.client())?.within(START);
    let cursor = client.cursor()?;
    let older = look_for(&client, &call, &question, START)?;
    if let Some(open) = older.open {
        // In one write: without the new one the board keeps the older one.
        question.asked.ask["replaces"] = open.into();
    }
    let is_waited_for = client.is_waited_for();
    let mut round = Round::new(client.within(CALL), &call, vec![question.asked])?;
    if is_waited_for {
        round.later = OnLater::Wakes;
    }
    if round.is_closed() || session::asks_another(&call.session, &round.lock()[0].id) {
        return Err(Left::WentOn);
    }
    lock_answers(&round, older.answered)?;
    let round = Arc::new(round);
    if is_in_app() {
        let round = Arc::clone(&round);
        // They come some seconds after the turn, or never. The question is up meanwhile.
        thread::spawn(move || {
            if let Some(labels) = buttons(&call) {
                round.give_options(&labels);
            }
        });
    }
    let answered = round.wait(cursor, until, turn)?;
    let answer = answered.iter().find_map(|ask| match &ask.state {
        State::Answered(words) => Some(for_claude(ask, words)),
        State::PutOff(note) => Some(later::told(&[ask.left_open(note)], &[], is_waited_for)),
        _ => None,
    });
    answer.ok_or(Left::NoQuestion)
}

/// Claude Code hands this over as a notice of its own and not as the owner's message, which is right. So it
/// says where Claude can see for itself who has answered.
fn for_claude(ask: &Asked, words: &str) -> String {
    let before = ask.noted_before.as_ref().map(|note| {
        format!(" The question before it they had put off, and written there: {note}.")
    });
    format!(
        "Your question {} has an answer on the owner's board: {}. `mine` with the id {} shows it, and how it was given.{}",
        json!(cut(ask.question.clone(), 200)),
        json!(words),
        ask.id,
        before.unwrap_or_default()
    )
}

/// The line under a question in the message, for the owner.
pub(super) fn say_where(call: &Call) -> Result<Value, Left> {
    let question = question_of(call)?;
    let once = short_hash([&call.session, &question.asked.question]);
    let sign = std::env::temp_dir().join(format!("keelboard-said-{once}"));
    let page = page_for(call, question);
    let is_missing = |left: &Left| left.why_not_on_board().is_some();
    if page.as_ref().is_err_and(is_missing) && !is_first(&sign) {
        return page.map(Value::from);
    }
    if page.is_ok() {
        // The next time it is off, that is news again.
        let _ = fs::remove_file(sign);
    }
    Ok(json!({ "systemMessage": line_for(page)? }))
}

/// The address of the board that takes the question.
fn page_for(call: &Call, question: Question) -> Result<String, Left> {
    let client = call.client()?;
    look_for(&client, call, &question, LOOK)?;
    let page = client.page();
    Round::new(client, call, vec![question.asked])?;
    Ok(page)
}

/// While a question waits Claude may come back to it. That the board doesn't have it is said once: an empty
/// file remembers it, until the system clears its directory for such.
fn is_first(sign: &Path) -> bool {
    let made = OpenOptions::new().write(true).create_new(true).open(sign);
    !made.is_err_and(|e| e.kind() == ErrorKind::AlreadyExists)
}

/// The owner has written in the chat, so they have seen the question there. Whether that is the answer only
/// Claude knows, and asking it would cost a call. It can put the question off, if that is what they have written, and
/// `reply` gets what it needs for that: until now it didn't know that the board had the question.
pub(super) fn owner_wrote(
    call: &Call,
    reply: impl FnOnce(&Value) -> io::Result<()>,
) -> Result<(), Left> {
    let mut taken = Vec::new();
    let done = match &call.prompt {
        prompt if is_from_claude_code(prompt) => Ok(()),
        // Nobody waits for the others any more: the hooks that did ended with the session.
        prompt if wake::is_prompt(prompt) => {
            let reason = "The session that asked went on with another answer of yours.";
            return take_back(call, reason, &mut taken);
        }
        _ => take_back(call, "You went on in the chat.", &mut taken),
    };
    if !taken.is_empty() {
        let told = json!({ "additionalContext": taken_off(&taken) });
        reply(&call_output(&call.event, told)).map_err(Left::Input)?;
    }
    done
}

/// Claude pays for it with each question that is answered in the chat, so it is short.
fn taken_off(asks: &[(String, i64)]) -> String {
    let each = asks
        .iter()
        .map(|(id, version)| format!("id {id}, version {version}"));
    format!(
        "Your question is off the owner's board. Only if they will answer it within days, `relay` puts it back, with \
         `later` and a `quote`: {}.",
        each.collect::<Vec<_>>().join("; ")
    )
}

/// `/clear` leaves the hook that waits running, and an answer would wake a session that knows nothing of it. After
/// `/resume` that hook ends by itself, and an answer wakes the session that was left.
pub(super) fn session_ended(call: &Call) -> Result<(), Left> {
    if call.reason == "resume" && call.client()?.wakes_closed() {
        return Ok(());
    }
    take_back(call, "The session that asked has ended.", &mut Vec::new())
}

/// `taken` gets each with the version that it has then.
fn take_back(call: &Call, reason: &str, taken: &mut Vec<(String, i64)>) -> Result<(), Left> {
    let client = call.client()?;
    let asks = in_text(&client.mine()?, call);
    let client = client.within(TAKE_BACK);
    let until = Instant::now() + 2 * TAKE_BACK;
    let mut done = Ok(());
    for ask in &asks {
        if Instant::now() > until {
            return Err(Left::Slow);
        }
        // An answer that is there already is on its way to Claude.
        let id = ask["id"].as_str().unwrap_or_default();
        if !is_left(&call.session, id, ask) {
            match withdraw(&client, ask, id, reason) {
                Ok(reply) => {
                    let version = reply["version"].as_i64();
                    taken.extend(version.map(|version| (id.to_owned(), version)));
                }
                refused => done = done.and(ignore_refusal(refused)),
            }
        }
    }
    Ok(done?)
}

fn withdraw(client: &Client, ask: &Value, id: &str, reason: &str) -> Result<Value, ClientError> {
    match client.withdraw(id, left_at(ask), reason) {
        // It has just got its options.
        Err(e) if e.code() == "version_moved" => {
            let now = client.read(id)?;
            client.withdraw(id, left_at(&now["ask"]), reason)
        }
        done => done,
    }
}

/// Such as the end of a task in the background: `<task-notification>` and others of its kind.
fn is_from_claude_code(prompt: &str) -> bool {
    let tag = prompt.trim_start().strip_prefix('<');
    let name = tag.and_then(|tag| tag.split(['>', ' ']).next());
    name.is_some_and(|name| name.contains('-'))
}

/// The question at the end of a turn.
struct Question {
    asked: Asked,
    /// Where Claude can have named an ask of the board with its link.
    beside: String,
    /// Claude has put it into the box of the app, with its buttons if it has any.
    is_boxed: bool,
}

/// The same turn gives the same one, so that two hooks mean one.
fn question_of(call: &Call) -> Result<Question, Left> {
    let (asks, labels) = asks_of(call).ok_or(Left::NoQuestion)?;
    if call.is_subagent {
        // It asks the agent that has started it.
        return Err(Left::NoQuestion);
    }
    if !is_attended() {
        return Err(Left::Unattended);
    }
    let is_boxed = labels.is_some();
    let labels = labels.unwrap_or_default();
    // One turn can end twice with the same message, and with another box.
    let turn = [
        &call.session,
        &call.prompt_id,
        &call.message,
        &asks.question,
    ];
    let of = short_hash(turn.into_iter().chain(&labels));
    let mut asked = ask_with(format!("{PREFIX}{of}-1"), &asks.question, &labels)?;
    let context = last_of(asks.rest);
    if !context.is_empty() {
        asked.ask["context"] = json!([context]);
    }
    Ok(Question {
        asked,
        beside: asks.beside,
        is_boxed,
    })
}

fn ask_with(id: String, question: &str, labels: &[String]) -> Result<Asked, Left> {
    let options = labels.iter().map(|label| json!({ "label": label }));
    let options: Value = options.collect();
    // The page's list has only the title to tell two of them apart.
    let title = cut(question.to_owned(), TITLE);
    let question = json!({ "question": question, "header": title, "options": options });
    Asked::new(id, &question)
}

/// Whether the board takes it like this.
fn fits(question: &str, labels: &[String]) -> bool {
    let ask = ask_with(PREFIX.into(), question, labels);
    let fields = ask.ok().and_then(|ask| ask.ask.as_object().cloned());
    fields.is_some_and(|fields| check_unpushed(fields).is_ok())
}

/// The question that the message ends with, or the one that Claude has put into the box of the app, with the labels
/// of its buttons. That one goes first, for the buttons answer it, and the message can end with another one.
fn asks_of(call: &Call) -> Option<(Asks, Option<Vec<String>>)> {
    let in_message = asks(&call.message);
    let closing = is_in_app().then(|| closing(call)).flatten();
    let closing = closing.unwrap_or_default();
    let Some(question) = closing.ask.filter(|ask| fits(ask, &[])) else {
        return Some((in_message?, None));
    };
    let labels = Some(closing.labels).filter(|labels| fits(&question, labels));
    let asked = match in_message {
        Some(asked) if is_same(&asked.question, &question) => Asks { question, ..asked },
        _ => {
            let rest = paragraphs(&call.message);
            // The box stands below all of them.
            let beside = rest[rest.len().saturating_sub(BESIDE)..].join("\n");
            Asks {
                question,
                rest,
                beside,
            }
        }
    };
    Some((asked, Some(labels.unwrap_or_default())))
}

/// The last paragraphs, with a sign if some are left out. An ask has room for four texts, so they are one.
fn last_of(paragraphs: Vec<String>) -> String {
    let mut left = MOST_BEFORE;
    let mut last = Vec::new();
    for text in paragraphs.into_iter().rev() {
        let length = text.chars().count();
        if length > left {
            last.push(match last.is_empty() {
                true => end_of(&text, MOST_BEFORE),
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

/// The end of a text is what stands next to the question.
fn end_of(text: &str, most: usize) -> String {
    let start = text.char_indices().nth_back(most - 2);
    format!("…{}", &text[start.map_or(0, |(at, _)| at)..])
}

/// This session's open asks out of a message: as its hooks have left them, or put off, which can be at a later version.
fn in_text(mine: &Value, call: &Call) -> Vec<Value> {
    let is_put_off = |ask: &Value| {
        let id = ask["id"].as_str().unwrap_or_default();
        call.has_put_up(ask) && stays(&call.session, id, ask)
    };
    let is_in_text =
        |ask: &&Value| ask["refs"]["call"].is_null() && (call.is_mine(ask) || is_put_off(ask));
    open_asks(mine).filter(is_in_text).cloned().collect()
}

fn open_asks(mine: &Value) -> impl Iterator<Item = &Value> {
    let asks = mine["asks"].as_array().into_iter().flatten();
    asks.filter(|ask| is_open(ask))
}

fn is_open(ask: &Value) -> bool {
    let state = ask["state"].as_str();
    matches!(state, Some("open" | "later" | "answered" | "reopened"))
}

/// Those of the session's questions whose place the new one takes.
#[derive(Default)]
struct Older {
    /// The one before it: the board has only the session's last.
    open: Option<String>,
    /// The same question, with the version of the answer that Claude has read and that wasn't enough.
    answered: Vec<(String, i64)>,
}

/// Nothing goes up twice: neither what Claude has pushed and names beside the question with its link, nor a
/// question that it comes back to while that waits, or while the answer is on its way. One that the owner has put off
/// stays. Each look takes `limit` at the most.
fn look_for(
    client: &Client,
    call: &Call,
    question: &Question,
    limit: Duration,
) -> Result<Older, Left> {
    let Question { asked, beside, .. } = question;
    let mine = client.mine()?;
    let link = format!("{}/#", client.page());
    let linked = beside.split(&link).skip(1).filter_map(|rest| {
        let mut address = rest.split(|c: char| !(c.is_ascii_alphanumeric() || "-:".contains(c)));
        // In a link the project stands in front.
        let id = address.next()?.trim_end_matches(':');
        id.rsplit(':').next()
    });
    let linked: Vec<_> = linked.collect();
    if open_asks(&mine).any(|ask| linked.iter().any(|id| ask["id"] == **id)) {
        return Err(Left::IsUp);
    }
    let mut older = Older::default();
    let asks = in_text(&mine, call);
    let own = match asks.iter().any(|ask| ask["state"] == "answered") {
        // Before each is read: one that the other hook at the end of this turn locks meanwhile is no longer open then.
        true => client.own_asks(None, limit)?.1.unwrap_or_default(),
        false => Vec::new(),
    };
    for ask in asks {
        let id = ask["id"].as_str().unwrap_or_default();
        let read = read_own(client, id)?.filter(|read| id != asked.id && is_open(read));
        let Some(read) = read else {
            continue;
        };
        let up = &read["ask"];
        let is_same = is_same(up["question"].as_str().unwrap_or_default(), &asked.question);
        let is_other = question.is_boxed && labels_in(up) != labels_in(&asked.ask);
        if is_same {
            match answer_it_has(&own, id, &read) {
                Some(version) => older.answered.push((id.to_owned(), version)),
                None if !is_other => return Err(Left::IsUp),
                None => {}
            }
        }
        if ask["state"] != "answered" && !stays(&call.session, id, &ask) {
            older.open = Some(id.to_owned());
        }
    }
    Ok(older)
}

/// The version of the owner's answer, if the session has read that. Where the board doesn't know, it hasn't.
fn answer_it_has(own: &[OwnAsk], id: &str, read: &Value) -> Option<i64> {
    let answer = &read["answer"];
    let version = answer["answerVersion"].as_i64();
    let is_it = |ask: &OwnAsk| ask.id == id && ask.read && ask.answer_version == version;
    let is_theirs = read["state"] == "answered" && is_from_the_page(answer);
    version.filter(|_| is_theirs && own.iter().any(is_it))
}

/// Locks the answers that Claude has read, as a hook that hands one on does. One that the owner has changed since is
/// still on its way, and the question is up with it.
fn lock_answers(round: &Round, answered: Vec<(String, i64)>) -> Result<(), Left> {
    for (id, version) in answered {
        let what = Settles::Answer(version);
        let done = round.client.settle(&id, what, Some(&round.record));
        if done.is_err_and(|e| matches!(e.code(), "answer_moved" | "not_answered")) {
            return Err(Left::IsUp);
        }
        // Whatever else is in the way, such as a lock that is there already, keeps no question from the board.
    }
    Ok(())
}

/// The same words above other buttons are another question. Those that the app makes come only later.
fn labels_in(ask: &Value) -> Vec<&Value> {
    let options = ask["options"].as_array().into_iter().flatten();
    options.map(|option| &option["label"]).collect()
}

/// Word for word, or with a few more before one of them. A word more at the end asks something else: "Shall I
/// commit?" and "Shall I commit and push?"
fn is_same(up: &str, new: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        let text = text.to_lowercase();
        let words = text.split(|c: char| !c.is_alphanumeric());
        words
            .filter(|word| !word.is_empty())
            .map(Into::into)
            .collect()
    };
    let (up, new) = (words(up), words(new));
    let (short, long) = if up.len() < new.len() {
        (up, new)
    } else {
        (new, up)
    };
    // "Why?" ends many a question.
    let is_telling = short.concat().chars().count() > 3;
    let is_led_in = long.ends_with(&short) && long.len() - short.len() <= LEAD_IN;
    long == short || (is_telling && is_led_in)
}
