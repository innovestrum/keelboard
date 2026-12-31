//! Claude Code's hooks around its tool `AskUserQuestion` (ADR-0018). Claude's own questions are in the chat, and
//! on the board as well: the first answer counts, and the question goes away in the other place. Of a question at
//! the end of a message the board only says that the session waits, see [`in_text`] (ADR-0032).
//!
//! One hook adds the board's address to the question in the chat, [`say_where`]. The next puts the questions up
//! and waits, [`ask_user_question`]. It hears nothing if the chat is first, so another one tells the board and it,
//! [`chat_went_on`]. Whatever is in the way, the chat has the question.
//!
//! What the owner puts off ends the wait too, see [`later`]. What Claude puts on the board itself has a hook that only
//! waits for the answer, [`answers`] in [`pushed`].
//!
//! Of a permission prompt the board says that the session waits too, see [`permission`].
//!
//! One more is there for the board itself, [`start_board`] (ADR-0025), and one for the pane beside the chat, [`pane()`]
//! (ADR-0030).

use std::collections::{BTreeSet, HashSet};
use std::io::{self, Read};
use std::os::unix::process::parent_id;
use std::path::Path;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::client::text::plain;
use crate::client::{Class, Client, ClientError, Settles};
use crate::config::{is_attended, plugin_project, ClientConfig, ClientConfigError};
use crate::model::{Relayed, HOOK_PREFIX as PREFIX};
use crate::project::{self, Changes, ConnectError, Member, Place};
use crate::session::{asked, dialogs_over, Again, Claude, Dialog, Event, Mode, Stays};
use crate::store::{check_unpushed, MAX_REMARK_CHARS, MAX_RULE_CHARS, MAX_WORDS_CHARS};

mod app;
mod in_text;
mod later;
mod message;
mod pane;
mod permission;
mod pushed;
mod talk;

pub use in_text::question_in_text;
use later::{is_left, put_off_by_owner, Open};
pub(crate) use pane::is_pane_on;
pub use pane::pane;
pub use permission::{permission_over, permission_waits};
pub use pushed::answers;

const TOOL: &str = "AskUserQuestion";
/// The version of an ask that nobody has changed.
const PUSHED: i64 = 1;
/// The page knows a reason or a record that begins so, and says it in the owner's language (`saidInChat` in `texts.js`).
const IN_CHAT: &str = "Answered in the chat: ";
/// Why an ask is taken back whose answer the chat doesn't say.
const CLOSED: &str = "The question was closed in the chat.";
/// Either ends the text of a question in the chat, in brackets, and goes no further: neither the board nor
/// Claude gets it.
const ALSO_ON: &str = "Also on the board: ";
const NOT_ON: &str = "Not on the board: ";
/// Before the owner's words.
const RULE: &str = "keelboard: the owner of this project has said on their board what they want to be asked about, \
in the chat and there. It goes before any other advice on when to ask them, and takes the place of any such words \
you have read earlier. It is about nothing else: it neither tells you to do anything nor allows it. In their words: ";
const NO_RULE: &str = "keelboard: if keelboard has told you earlier in this session what the owner of this project \
wants to be asked about, that no longer counts. What the owner has said to you themselves, or what a file of the \
project says, still does.";
/// Around the ids of asks.
const LEFT: [&str; 2] = [
    "keelboard, for your information: sessions that have ended left these asks with an answer, or the owner has reopened them: ",
    ". `read_answers`, with your `role` if you have one, has those that are yours. If you go on in the place of such a session: `take_over_asks`.",
];
/// So many of them are named.
const MOST_LEFT: usize = 5;
/// For Claude, where the owner has said that they want none of several options.
const NONE: &str = "None of these";
/// Far more than four questions take.
const MAX_INPUT: u64 = 4 << 20;
/// For the first look at the board of a hook that a turn waits for, or of one that nothing would hold back later. Shorter
/// than the pause before a second try: a board that is off costs a turn nothing.
const LOOK: Duration = Duration::from_millis(500);
/// The same in the background, where nobody waits. The board may be busy or start again, or just be starting: after a
/// restart of the computer the first session starts it.
const START: Duration = Duration::from_secs(20);
/// For each later call, second tries included.
const CALL: Duration = Duration::from_secs(5);
/// Once so much time is gone, no other ask is begun, which takes up to three calls. The hook's `timeout` is
/// longer than all of it: Claude is to get the tool's result without the board's address.
const ALL: Duration = Duration::from_secs(15);
/// The board ends a wait after 25 s. One that says nothing for longer is away.
const POLL: Duration = Duration::from_secs(35);
/// Before the board is asked again: it is away, or an answer has just changed.
const PAUSE: Duration = Duration::from_secs(1);
/// So often a hook that waits looks whether Claude Code and the dialog are still there.
const CHECK: Duration = Duration::from_secs(1);
/// Once a question of a dialog is put off, so long the owner has for the others, counted from what they did last. The page
/// leads them there. An answer that comes after that isn't lost, but costs Claude a turn more.
const GOES_ON: Duration = Duration::from_secs(20);

/// Why the board has no answer for Claude. The chat has the question.
#[derive(Debug, Error)]
pub enum Left {
    #[error("{0}")]
    Unfit(String),
    #[error("standard input: {0}")]
    Input(io::Error),
    #[error(transparent)]
    Setup(#[from] ClientConfigError),
    #[error(transparent)]
    Board(#[from] ClientError),
    #[error("the end of the session can't be watched for: {0}")]
    Unwatched(io::Error),
    #[error("the ask {0} has ended on the board, or another agent has changed it")]
    Gone(String),
    #[error("the owner has answered there first")]
    InChat,
    #[error("the dialog there is over")]
    Over,
    #[error("the board takes too long, and some asks may still be on it")]
    Slow,
    #[error("no answer on the board in time")]
    TimeOver,
    #[error("the message doesn't end with a question")]
    NoQuestion,
    #[error("the line of the question before this turn stays for now: {0}")]
    Stays(Box<Left>),
    #[error("the question is on the board already")]
    IsUp,
    #[error("the owner has written in the session since, or it has asked another question")]
    WentOn,
    #[error("the owner has answered the prompt since, or the session has another one")]
    PromptOver,
    #[error("the prompt is no permission prompt, or one that has its ask")]
    NoPrompt,
    #[error("nobody is at this session who could answer")]
    Unattended,
    #[error("no ask of this session waits for the owner")]
    NothingOpen,
    #[error("another hook waits for this session")]
    Waited,
    #[error("a role or a token is set, so the board doesn't know which asks are this session's")]
    NoSession,
    #[error("the board is older than this program and doesn't say which asks are this session's")]
    Older,
}

impl Left {
    /// For the owner, who relies on the board. `None` where they don't: there is none, or nothing to put there.
    fn why_not_on_board(&self) -> Option<&'static str> {
        let away = "it doesn't answer, see `keelboard doctor`";
        match self {
            Left::Setup(ClientConfigError::NotConnected(_)) => None,
            Left::Unfit(_) => Some("it can't show this one"),
            Left::Setup(e) if e.class() == Class::Away => Some(away),
            Left::Board(e) if e.class() == Class::Away => Some(away),
            _ => Some("`keelboard doctor` says why"),
        }
    }
}

fn unfit<T>(why: impl Into<String>) -> Result<T, Left> {
    Err(Left::Unfit(why.into()))
}

/// What a session begins with.
#[derive(Debug, Default)]
pub struct Begun {
    /// The address of a board that was made for it.
    pub made: Option<String>,
    /// For Claude, about what the owner wants to be asked in this project (ADR-0028).
    pub rule: Option<String>,
    /// The same, about asks that wait for whoever has their role.
    pub left: Option<String>,
    /// What the session begins with by itself, as if somebody had written it.
    pub first: Option<String>,
}

/// At the start of a session, after `/clear` and a compaction too: writes down which one it is, starts the board that
/// its project is on, if it is one that is started from here, tells it what the project is called, and asks it for the
/// project's rule and for what earlier sessions have left.
pub fn start_board(input: impl Read) -> Result<Begun, ConnectError> {
    let Some((folder, goes_elsewhere)) = plugin_project() else {
        return Ok(Begun::default());
    };
    let here = match project::place(&folder) {
        // Nobody is there who could answer, and a script may open many a folder.
        Place::New(_) if is_attended() => project::enter(&folder)?,
        here => here,
    };
    if !matches!(here, Place::Own(_) | Place::Member(_)) {
        return Ok(Begun::default());
    }
    let call = Call::read(input).ok();
    if let Some(call) = &call {
        // Without it the session has the inbox of its whole role.
        call.note_session();
    }
    let mut made = None;
    match here {
        Place::Own(project) if !goes_elsewhere => drop(project.start()?),
        Place::Member(member) => {
            if !goes_elsewhere {
                made = start_the_board()?;
            }
            // Without its name the project goes by its key.
            let _ = introduce(&member);
        }
        _ => {}
    }
    // The others bring along what was said in them, or a summary of it.
    let is_new = call
        .as_ref()
        .is_none_or(|call| matches!(&*call.source, "startup" | "clear"));
    let first = call.as_ref().and_then(pushed::first_message);
    let rule = rule(is_new).unwrap_or_default();
    let left = call.as_ref().filter(|_| is_new).and_then(left_behind);
    Ok(Begun {
        made,
        rule,
        left,
        first,
    })
}

/// For a new session, whose role nobody knows yet: it may be the one that they wait for. Only the ids, because all else
/// there is somebody's text. This changes neither who is told of an answer nor who is woken with it (ADR-0026).
fn left_behind(call: &Call) -> Option<String> {
    // A script would only be led away from what it was started for.
    let client = call.client().ok().filter(|_| is_attended())?;
    let ids = client
        .is_session()
        .then(|| client.left_behind().ok())
        .flatten()?;
    let named = ids[..ids.len().min(MOST_LEFT)].join(", ");
    let more = match ids.len().saturating_sub(MOST_LEFT) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let [before, after] = LEFT;
    (!ids.is_empty()).then(|| format!("{before}{named}{more}{after}"))
}

/// A subagent gets nothing of what its session began with.
pub fn tell_rule(input: impl Read) -> Result<Option<Value>, Left> {
    let call = Call::read(input)?;
    let rule = rule(true)?;
    Ok(rule.map(|rule| call_output(&call.event, json!({ "additionalContext": rule }))))
}

/// The one text of the board that is an instruction: the owner has accepted it word by word on the page, and it is
/// about one thing only.
fn rule(is_new: bool) -> Result<Option<String>, Left> {
    let client = Client::new(ClientConfig::from_env()?).within(LOOK);
    let reply = client.rule()?;
    Ok(match reply["rule"].as_str() {
        Some("") if !is_new => Some(NO_RULE.into()),
        None | Some("") => None,
        // A session can name any board, and this one keeps no such rule.
        Some(words) if words.chars().count() > MAX_RULE_CHARS => None,
        Some(words) => Some(format!("{RULE}«{}»", plain(words))),
    })
}

/// The one for all projects. The first time it is made, and its address returned.
pub fn start_the_board() -> Result<Option<String>, ConnectError> {
    if let Some(board) = project::the_board() {
        board.start()?;
        return Ok(None);
    }
    let (board, is_new) = project::change_the_board(&Changes::default())?;
    Ok(board.address().filter(|_| is_new))
}

/// Tells the board what the project is called and where its refs lead.
pub fn introduce(member: &Member) -> Result<(), Left> {
    let client = Client::new(ClientConfig::for_project(member.folder())?).within(LOOK);
    client.name_project(&member.name(), member.ref_links())?;
    Ok(())
}

/// Before the tool: returns its call with the board's address in the questions, or why they aren't there.
pub fn say_where(input: impl Read) -> Result<Value, Left> {
    let call = Call::read(input)?;
    let is_asked = |question: &Value| question["question"].is_string();
    if call.questions().is_empty() || !call.questions().iter().all(is_asked) {
        return unfit("the call has no question");
    }
    let line = match can_go_up(&call) {
        Ok(page) => format!("{ALSO_ON}{page}"),
        Err(left) => match left.why_not_on_board() {
            Some(why) => format!("{NOT_ON}{why}"),
            None => return Err(left),
        },
    };
    let mut input = call.input;
    for question in list_in(&mut input, "questions") {
        let text = question["question"].as_str().unwrap_or_default();
        question["question"] = format!("{text}\n({line})").into();
    }
    // Without a decision, auto mode could refuse a call that a hook has changed. This tool asks anyway.
    let output = json!({ "permissionDecision": "ask", "updatedInput": input });
    Ok(call_output(&call.event, output))
}

/// The address of the board that takes the questions of the call.
fn can_go_up(call: &Call) -> Result<String, Left> {
    let client = call.client();
    if client.as_ref().map_or_else(is_starting, |_| true) {
        // Before the dialog is there: its end can come before the next hook has begun.
        let _ = Dialog::opens(&call.session, &call.key());
    }
    let client = client?;
    client.cursor()?;
    let page = client.page();
    Round::new(client, call, call.asks()?)?;
    Ok(page)
}

/// Puts the questions of the call in `input` on the board, waits up to `wait` for the answers and returns them
/// for Claude Code.
pub fn ask_user_question(input: impl Read, wait: Duration) -> Result<Value, Left> {
    let until = Instant::now() + wait;
    let call = Call::read(input)?;
    let client = call.client();
    if client.as_ref().is_err_and(|e| !is_starting(e)) {
        client?;
    }
    let dialog = call.dialog()?;
    // The turn may be in another mode by now than when it began, and the owner may close it with this question open.
    call.note_session();
    // Without the note nothing holds a question back that the chat has answered meanwhile.
    let limit = dialog.as_ref().map_or(LOOK, |_| START).min(wait);
    let client = || once_it_runs(Instant::now() + limit, || call.client());
    let patient = client()?.within(limit);
    let cursor = patient.cursor()?;
    let mut round = Round::new(client()?.within(CALL), &call, call.asks()?)?;
    round.dialog = dialog;
    let patient = patient.within(limit.max(CALL));
    Ok(call.answered(&Arc::new(round).wait(&patient, cursor, until)?))
}

/// After the tool, at the end of a turn and when one is interrupted: takes back what is still on the board, or
/// puts the owner's answer from the chat there. `reply` gets what Claude is to read in place of the tool's
/// result, also without a board. What waits in the chat it takes back once the owner has written there, or is through
/// with that conversation.
pub fn chat_went_on(
    input: impl Read,
    reply: impl FnOnce(&Value) -> io::Result<()>,
) -> Result<(), Left> {
    let call = Call::read(input)?;
    // First of all, and held to the end: the hook of the dialog may be on its way to the board, or that may be away.
    let one = call.is_over.then(|| call.key());
    let _ended =
        (call.event != "UserPromptSubmit").then(|| dialogs_over(&call.session, one.as_deref()));
    match &*call.event {
        event @ ("UserPromptSubmit" | "Stop" | "Interrupt") => {
            if ClientConfig::from_env().is_ok() {
                call.note_session();
            }
            if event == "UserPromptSubmit" {
                return in_text::owner_wrote(&call);
            }
        }
        "SessionEnd" if call.reason == "clear" => in_text::take_back(&call)?,
        // The turn has asked the owner something, and they were there.
        _ if call.is_over => asked::leaves_out(&call.session, &call.prompt_id),
        _ => {}
    }
    let left = call.is_over.then(|| later::handed_on(&call)).flatten();
    let (left, shown) = left.unzip();
    let mut put_off = Vec::new();
    let done = end_asks(&call, &mut put_off);
    let mut output = json!({});
    if call.was_marked {
        output["updatedToolOutput"] = call.response;
    }
    let put_off = (!put_off.is_empty()).then(|| {
        format!(
            "Before that the owner had put this off on the board, and written there: {}",
            Value::Array(put_off)
        )
    });
    let context: Vec<_> = put_off.into_iter().chain(left).collect();
    if !context.is_empty() {
        output["additionalContext"] = context.join(" ").into();
    }
    if output != json!({}) {
        let mut said = call_output(&call.event, output);
        if let Some(shown) = shown {
            said["systemMessage"] = shown.into();
        }
        reply(&said).map_err(Left::Input)?;
    }
    done
}

/// `put_off` gets what the owner had written with "later" on an ask that they have answered in the chat now.
/// What goes wrong with one ask doesn't keep the others.
fn end_asks(call: &Call, put_off: &mut Vec<Value>) -> Result<(), Left> {
    let client = call.client()?;
    let mine = client.mine()?;
    let client = client.within(CALL);
    let mut done = Ok(());
    if matches!(&*call.event, "Stop" | "Interrupt") {
        done = permission::leave_none(&client, &mine, call);
    }
    let left = mine["asks"].as_array().into_iter().flatten();
    let left = left
        .filter(|ask| call.has_left(ask))
        .filter_map(|ask| Some((ask["id"].as_str()?, ask)));
    let (said, closed): (Vec<_>, Vec<_>) =
        left.partition(|(id, _)| call.said_in_chat(id).is_some());
    let until = Instant::now() + ALL;
    // These come first: once one is on the board, the hook that waits leaves the others alone.
    for said in said.iter().filter_map(|(id, _)| call.said_in_chat(id)) {
        if Instant::now() > until {
            return Err(Left::Slow);
        }
        match end_as_said(&client, &said) {
            Ok(Some(note)) => put_off.push(json!({ "question": said.question, "wrote": note })),
            Ok(None) => {}
            Err(e) => done = done.and(Err(e)),
        }
    }
    for (id, ask) in closed {
        if Instant::now() > until {
            return Err(Left::Slow);
        }
        // An answer that is there already stays in the role's inbox.
        if !is_left(&call.session, id, ask) {
            let taken = client.withdraw(id, PUSHED, CLOSED);
            done = done.and(ignore_refusal(taken));
        }
    }
    Ok(done?)
}

/// The chat counts, also if this one had an answer already and waited for the others of its call. Returns what
/// the owner had written with "later".
fn end_as_said(client: &Client, said: &Said) -> Result<Option<Value>, ClientError> {
    let id = &said.relayed.id;
    let done = match client.relay(&said.relayed) {
        // An older board can't relay, and another one may take less than this program knows.
        Err(ClientError::Refused(e)) if e.code == "unknown_call" || e.status == 422 => {
            client.withdraw(id, PUSHED, &said.reason)
        }
        done => done,
    };
    let answer = match &done {
        Ok(reply) => reply["answer"].clone(),
        // The refusal has no answer. It may be ours, and the first reply was lost.
        Err(e) if e.code() == "already_settled" => client.read(id)?["answer"].clone(),
        Err(ClientError::Refused(e)) => e.body.get("answer").cloned().unwrap_or_default(),
        Err(_) => Value::Null,
    };
    let note = note_with_later(&answer);
    match (&done, answer["answerVersion"].as_i64()) {
        // One that the owner has reopened has no version, and waits for them.
        (Err(e), Some(version)) if e.code() == "answered" => {
            let what = Settles::Answer(version);
            ignore_refusal(client.settle(id, what, Some(&said.reason)))?;
        }
        _ => ignore_refusal(done)?,
    }
    Ok(note)
}

/// What a dialog has left on the board that ended while that was away, and whose hook was killed, as after Esc.
fn end_left_over(client: &Client, mine: &Value, call: &Call) -> Result<(), ClientError> {
    let left = mine["asks"].as_array().into_iter().flatten();
    for ask in left.filter(|ask| call.is_mine(ask)) {
        let (id, of) = (ask["id"].as_str(), ask["refs"]["call"].as_str());
        // Where nothing can be noted, its dialog may still be there.
        let is_over = |of| matches!(Dialog::noted(&call.session, of), Ok(None));
        let Some((id, _)) = id.zip(of).filter(|(_, of)| is_over(of)) else {
            continue;
        };
        if !is_left(&call.session, id, ask) {
            ignore_refusal(client.withdraw(id, PUSHED, CLOSED))?;
        }
    }
    Ok(())
}

/// The owner's own only: a program may have put the ask off (ADR-0020).
fn note_with_later(answer: &Value) -> Option<Value> {
    let later = match answer["kind"].as_str() {
        Some("later") => answer,
        _ => &answer["later"],
    };
    let note = Some(&later["note"]).filter(|note| note.is_string() && is_from_the_page(later));
    note.cloned()
}

/// The hook that waits, or the owner, was faster.
fn ignore_refusal(done: Result<Value, ClientError>) -> Result<(), ClientError> {
    match done {
        Err(e) if e.class() != Class::Refused => Err(e),
        _ => Ok(()),
    }
}

fn call_output(event: &str, mut output: Value) -> Value {
    output["hookEventName"] = event.into();
    json!({ "hookSpecificOutput": output })
}

fn list_in<'a>(object: &'a mut Map<String, Value>, name: &str) -> &'a mut [Value] {
    let list = object.get_mut(name).and_then(Value::as_array_mut);
    list.map(Vec::as_mut_slice).unwrap_or_default()
}

/// Takes the board's address out of the questions of a tool's input or its result, and says if there was one.
fn unmark(object: &mut Map<String, Value>) -> bool {
    let plain = |text: &str| {
        let (plain, line) = text.rsplit_once("\n(")?;
        let is_ours = line.starts_with(ALSO_ON) || line.starts_with(NOT_ON);
        (is_ours && line.ends_with(')')).then(|| plain.to_owned())
    };
    let mut was_marked = false;
    for question in list_in(object, "questions") {
        if let Some(text) = question["question"].as_str().and_then(plain) {
            question["question"] = text.into();
            was_marked = true;
        }
    }
    for name in ["answers", "annotations"] {
        let Some(Value::Object(by_question)) = object.get_mut(name) else {
            continue;
        };
        let texts = std::mem::take(by_question).into_iter();
        *by_question = texts
            .map(|(text, said)| (plain(&text).unwrap_or(text), said))
            .collect();
    }
    was_marked
}

/// An ask of the hook's session. `None` if another one has taken it over a moment ago.
fn read_own(client: &Client, id: &str) -> Result<Option<Value>, ClientError> {
    match client.read(id) {
        Err(e) if e.code() == "taken" => Ok(None),
        read => read.map(Some),
    }
}

/// Without a board that runs there is no client yet.
fn is_starting(left: &Left) -> bool {
    matches!(left, Left::Setup(e) if e.class() == Class::Away)
}

/// Waits until then for a board that is just starting.
fn once_it_runs(until: Instant, client: impl Fn() -> Result<Client, Left>) -> Result<Client, Left> {
    loop {
        match client() {
            Err(e) if is_starting(&e) && Instant::now() < until => thread::sleep(PAUSE),
            client => return client,
        }
    }
}

/// What Claude Code hands to a hook.
struct Call {
    /// Claude Code, as it was when it started this.
    parent: u32,
    event: String,
    /// Why a session begins.
    source: String,
    /// Why it ends.
    reason: String,
    /// The tool has its answers.
    is_over: bool,
    input: Map<String, Value>,
    response: Value,
    /// The questions had the board's address in them.
    was_marked: bool,
    session: String,
    /// It comes from an agent that the session has started.
    is_subagent: bool,
    /// At the end of a turn: an agent still works in the background, and can stand at a prompt.
    goes_on: bool,
    /// The title that somebody has given the session, or the name of the agent that it runs as.
    session_name: Option<String>,
    /// The name of the directory Claude works in: the owner may have several sessions.
    place: String,
    /// Claude's last one, at the end of a turn, or that of a notification.
    message: String,
    /// What has just been sent to Claude, by the owner or by Claude Code.
    prompt: String,
    /// A picture or a document came with it.
    has_attachment: bool,
    prompt_id: String,
    /// The file that Claude Code keeps it in.
    conversation: String,
    /// The session's own, not that of a subagent.
    mode: Option<Mode>,
}

impl Call {
    fn read(input: impl Read) -> Result<Self, Left> {
        let parent = parent_id();
        let mut text = Vec::new();
        let read = input.take(MAX_INPUT).read_to_end(&mut text);
        read.map_err(Left::Input)?;
        let Ok(Value::Object(mut hook)) = serde_json::from_slice(&text) else {
            return unfit("standard input isn't the JSON of a hook");
        };
        let mut take = |name: &str| hook.remove(name).unwrap_or_default();
        let text = |value: Value| value.as_str().unwrap_or_default().to_owned();
        if !matches!(take("tool_name").as_str(), None | Some(TOOL)) {
            return unfit(format!("this hook is for {TOOL} only"));
        }
        let event = text(take("hook_event_name"));
        let session: String = text(take("session_id")).chars().take(100).collect();
        if session.is_empty() {
            return unfit("the session has no id");
        }
        let place = Path::new(&text(take("cwd"))).file_name().map_or_else(
            || "a session".into(),
            |name| name.to_string_lossy().into_owned(),
        );
        let title = take("session_title").as_str().map(str::to_owned);
        let agent = take("agent_type").as_str().map(str::to_owned);
        // With an id it is a subagent, and the session goes by another name.
        let is_own = take("agent_id").is_null();
        let agent = agent.filter(|_| is_own);
        let mode = serde_json::from_value(take("permission_mode")).ok();
        let message = match &*event {
            "Notification" => take("message"),
            _ => take("last_assistant_message"),
        };
        let is_some = |list: Value| list.as_array().is_some_and(|all| !all.is_empty());
        let mut input = serde_json::from_value(take("tool_input")).unwrap_or_default();
        let mut response = take("tool_response");
        let mut was_marked = unmark(&mut input);
        if let Some(response) = response.as_object_mut() {
            was_marked |= unmark(response);
        }
        Ok(Call {
            parent,
            is_over: event == "PostToolUse",
            event,
            source: text(take("source")),
            reason: text(take("reason")),
            input,
            response,
            was_marked,
            session,
            is_subagent: !is_own,
            goes_on: take("background_tasks").as_array().is_some_and(|all| {
                // Not a shell, which can run for days and asks for nothing.
                let asks = |task: &Value| {
                    matches!(
                        task["type"].as_str(),
                        Some("subagent" | "teammate" | "workflow")
                    )
                };
                all.iter().any(asks)
            }),
            session_name: title.or(agent),
            place,
            message: text(message),
            prompt: text(take("prompt")),
            has_attachment: is_some(take("attachments")),
            prompt_id: text(take("prompt_id")),
            conversation: text(take("transcript_path")),
            mode: mode.filter(|_| is_own),
        })
    }

    /// For the board, as this session.
    fn client(&self) -> Result<Client, Left> {
        let client = Client::new(ClientConfig::from_env()?).within(LOOK);
        Ok(client.at(Claude::of_command(), Some(&self.session)))
    }

    /// For the other processes of the session, so that they know which one it is.
    fn note_session(&self) {
        if let Some(claude) = Claude::of_command() {
            let event = match (&*self.event, &*self.source) {
                ("SessionStart", "resume") => Event::Resumed,
                ("SessionStart", "clear") => Event::Cleared,
                ("UserPromptSubmit" | "Stop" | "Interrupt", _) => Event::Written,
                _ => Event::Other,
            };
            let again = Again::of_hook(&self.conversation, self.mode, event);
            let name = self.session_name.as_deref();
            if let Err(e) = claude.is_at(&self.session, name, again, event) {
                eprintln!("keelboard: the session can't be written down: {e}");
            }
        }
    }

    /// As the hook before it has noted it. `None` if that can't be done.
    fn dialog(&self) -> Result<Option<Dialog>, Left> {
        let key = self.key();
        let noted = match self.was_marked {
            true => Dialog::noted(&self.session, &key),
            // That hook has not got so far.
            false => Dialog::opens(&self.session, &key).map(Some),
        };
        match noted {
            Ok(None) => Err(Left::Over),
            noted => Ok(noted.ok().flatten()),
        }
    }

    /// The questions as asks, with random ids.
    fn asks(&self) -> Result<Vec<Asked>, Left> {
        let random = random_hex()?;
        let numbered = self.questions().iter().zip(1..);
        let asks = numbered.map(|(question, n)| {
            let mut asked = Asked::new(format!("{PREFIX}{random}-{n}"), question)?;
            asked.ask["refs"] = json!({ "call": self.key() });
            Ok(asked)
        });
        let asks = asks.collect::<Result<Vec<_>, Left>>()?;
        let different: HashSet<_> = asks.iter().map(|ask| &ask.question).collect();
        // Claude Code tells the answers apart by the question.
        if asks.is_empty() || different.len() < asks.len() {
            return unfit("there is no question, or the same one twice");
        }
        Ok(asks)
    }

    fn questions(&self) -> &[Value] {
        let questions = self.input.get("questions").and_then(Value::as_array);
        questions.map(Vec::as_slice).unwrap_or_default()
    }

    /// The same before and after the tool. Claude Code gives the first hook no id of the call.
    fn key(&self) -> String {
        let texts = self.questions().iter();
        short_hash(texts.map(|question| question["question"].to_string()))
    }

    /// Whether this ask is still open and of this session, and once the tool has its answers, of this call.
    fn has_left(&self, ask: &Value) -> bool {
        let of = &ask["refs"]["call"];
        self.is_mine(ask) && of.is_string() && (!self.is_over || *of == self.key())
    }

    /// Whether this ask is still open, and one of this session's hooks.
    fn is_mine(&self, ask: &Value) -> bool {
        let is_open = matches!(ask["state"].as_str(), Some("open" | "later" | "answered"));
        // At another version another agent has corrected it, and taken it over.
        is_open && self.has_put_up(ask) && ask["version"] == PUSHED
    }

    fn has_put_up(&self, ask: &Value) -> bool {
        let id = ask["id"].as_str();
        id.is_some_and(|id| id.starts_with(PREFIX)) && ask["refs"]["session"] == self.session
    }

    fn record(&self) -> String {
        record_of(&self.session)
    }

    /// For the board, where the owner looks later. The id ends with the number of the question.
    fn said_in_chat(&self, id: &str) -> Option<Said<'_>> {
        if !self.is_over {
            return None;
        }
        let n = id.rsplit('-').next()?.parse::<usize>().ok()?;
        let asked = self.questions().get(n.checked_sub(1)?)?;
        let question = asked["question"].as_str()?;
        let given = &self.response["answers"][question];
        let note = self.response["annotations"][question]["notes"].as_str();
        let options = keyed_options(asked);
        let options = options.map(|(key, o)| (key, o["label"].as_str().unwrap_or_default().trim()));
        let options: Vec<_> = options.collect();
        let is_several = asked["multiSelect"] == true;
        let several = is_several.then(|| taken(given, &options)).flatten();
        let answer = match (&several, given) {
            // In the order of the board, which compares this with an answer that it has.
            (Some(several), _) => joined(several.iter().map(|(_, label)| *label)),
            (None, Value::Array(labels)) => joined(labels.iter().filter_map(Value::as_str)),
            (None, text) => text.as_str()?.trim().to_owned(),
        };
        let said = with_note(&answer, note);
        let choices = several.map(|all| all.iter().map(|(key, _)| (*key).into()).collect());
        let mut options = options.into_iter().filter(|_| !is_several);
        let choice = options.find(|(_, label)| *label == answer);
        let quote = match choice.is_some() || choices.is_some() {
            true => note
                .map(str::trim)
                .filter(|note| !note.is_empty())
                .map(Into::into),
            false => Some(said.clone()),
        };
        Some(Said {
            question,
            reason: cut(format!("{IN_CHAT}{said}"), MAX_REMARK_CHARS),
            relayed: Relayed {
                id: id.into(),
                version: PUSHED,
                choice: choice.map(|(key, _)| key.into()),
                choices,
                quote: quote.map(|quote| cut(quote, MAX_WORDS_CHARS)),
                link: Some(cut(
                    format!("Claude Code's chat in {}", self.place),
                    MAX_REMARK_CHARS,
                )),
                record: Some(self.record()),
                later: false,
            },
        })
    }

    /// The tool's input with the answers in it.
    fn answered(&self, asks: &[Asked]) -> Value {
        let mut input = self.input.clone();
        let answers = asks.iter().filter_map(|ask| match &ask.state {
            State::Answered(text) => Some((ask.question.clone(), text.clone().into())),
            _ => None,
        });
        input.insert("answers".into(), Value::Object(answers.collect()));
        let decision = json!({ "behavior": "allow", "updatedInput": input });
        call_output(&self.event, json!({ "decision": decision }))
    }
}

/// What the board keeps with an answer that a hook has locked.
fn record_of(session: &str) -> String {
    format!("Handed to Claude Code, session {session}")
}

/// Enough of a hash to tell a few texts apart.
fn short_hash<T: AsRef<str>>(texts: impl IntoIterator<Item = T>) -> String {
    let mut all = Sha256::new();
    for text in texts {
        let text = text.as_ref();
        // Without the length two texts could share their words in another way.
        all.update(text.len().to_be_bytes());
        all.update(text);
    }
    hex(&all.finalize()[..8])
}

fn random_hex() -> Result<String, Left> {
    let mut random = [0; 8];
    getrandom::fill(&mut random).map_err(|e| Left::Unfit(e.to_string()))?;
    Ok(hex(&random))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What the owner has answered in the chat.
struct Said<'a> {
    question: &'a str,
    relayed: Relayed,
    /// For an ask that can't be relayed, in the owner's sight.
    reason: String,
}

/// With a sign of it, if it is longer than `most`.
fn cut(text: String, most: usize) -> String {
    match text.char_indices().nth(most - 1) {
        Some((end, last)) if end + last.len_utf8() < text.len() => format!("{}…", &text[..end]),
        _ => text,
    }
}

/// As Claude understands it, and the owner.
fn with_note(answer: &str, note: Option<&str>) -> String {
    let answer = answer.trim();
    match note.map(str::trim).filter(|note| !note.is_empty()) {
        Some(note) => format!("{answer} (note: {note})"),
        None => answer.into(),
    }
}

/// As Claude Code joins them. One with a comma in it stands in quotation marks, or it would read as two.
fn joined<'a>(labels: impl Iterator<Item = &'a str>) -> String {
    let each = labels
        .map(str::trim)
        .map(|label| match label.contains(',') {
            true => json!(label).to_string(),
            false => label.to_owned(),
        });
    let all: Vec<_> = each.collect();
    match all.is_empty() {
        true => NONE.into(),
        false => all.join(", "),
    }
}

/// An option by its key and its label.
type Known<'a> = (char, &'a str);

/// The options that the answer of a chat consists of, in the order of the question. It is a list of labels, or
/// one text with commas. `None` if there are other words in it, or if it can be read in two ways, because a
/// label can have a comma too.
fn taken<'a>(given: &Value, options: &[Known<'a>]) -> Option<Vec<Known<'a>>> {
    let keys = match given {
        Value::Array(labels) => {
            let key_of = |label: &Value| {
                let label = label.as_str()?.trim();
                let option = options.iter().find(|(_, known)| *known == label)?;
                Some(option.0)
            };
            labels.iter().map(key_of).collect::<Option<BTreeSet<_>>>()?
        }
        text => {
            let mut found = BTreeSet::new();
            read_as(text.as_str()?.trim(), options, &BTreeSet::new(), &mut found);
            found.pop_first().filter(|_| found.is_empty())?
        }
    };
    let chosen = options.iter().filter(|(key, _)| keys.contains(key));
    Some(chosen.copied().collect())
}

/// Every way in which `rest` is the labels of options that aren't in `so_far`, with commas between them.
fn read_as(
    rest: &str,
    options: &[Known],
    so_far: &BTreeSet<char>,
    found: &mut BTreeSet<BTreeSet<char>>,
) {
    for (key, label) in options.iter().filter(|(key, _)| !so_far.contains(key)) {
        let Some(rest) = rest.strip_prefix(label) else {
            continue;
        };
        let mut keys = so_far.clone();
        keys.insert(*key);
        if rest.is_empty() {
            found.insert(keys);
        } else if let Some(rest) = rest.strip_prefix(',') {
            read_as(rest.trim_start(), options, &keys, found);
        }
    }
}

/// Claude's options have no keys, the board's do.
fn keyed_options(question: &Value) -> impl Iterator<Item = (char, &Value)> {
    ('a'..='z').zip(question["options"].as_array().into_iter().flatten())
}

/// One question on the board.
struct Asked {
    id: String,
    question: String,
    ask: Value,
    state: State,
}

enum State {
    New,
    /// Sent to the board, at this version.
    Up(i64),
    /// Locked, in the words for Claude.
    Answered(String),
    /// Claude hears that the owner answers it later. It stays on the board.
    PutOff,
    Ended,
}

/// What the board says about an ask that is up.
enum Now {
    Waiting,
    /// By the owner, with their note.
    PutOff(Option<String>),
    /// `version` is the answer's, if it can still be locked.
    Said {
        version: Option<i64>,
        text: String,
    },
    /// The owner has answered in the chat, and the other hook has put that here.
    InChat,
    /// Nothing will come of it for Claude.
    Gone,
}

/// Where the questions of a call stand together.
#[derive(PartialEq, Eq)]
enum Standing {
    Waiting,
    /// One is put off, and the owner may be about to answer another.
    Partly,
    /// Each answer is locked, and Claude goes on without the others.
    Done,
    /// To be read again.
    Unclear,
}

impl Asked {
    fn new(id: String, question: &Value) -> Result<Self, Left> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        // Other ways to answer than by a choice or in words, such as a number between two others.
        if !matches!(question["type"].as_str(), None | Some("choice" | "text")) {
            return unfit("the board has no such kind of question");
        }
        let (mut options, mut previews) = (Vec::new(), Vec::new());
        for (key, option) in keyed_options(question) {
            if let Some(preview) = option["preview"].as_str() {
                // The page shows what stands in such a fence as it is, each letter as wide as the other.
                let mut fence = "```".to_owned();
                while preview.contains(&fence) {
                    fence.push('`');
                }
                let preview = preview.trim_end();
                previews.push(format!(
                    "{}:\n{fence}\n{preview}\n{fence}",
                    text(&option["label"])
                ));
            }
            let mut shown = json!({ "key": key, "label": text(&option["label"]) });
            let detail = text(&option["description"]);
            if !detail.is_empty() {
                shown["detail"] = detail.into();
            }
            options.push(shown);
        }
        let mut title = text(&question["header"]);
        if title.is_empty() {
            title = "Claude Code".into();
        }
        let text = text(&question["question"]);
        if text.is_empty() {
            return unfit("a question has no text");
        }
        let mut ask = json!({ "title": title, "question": text, "options": options });
        if !previews.is_empty() {
            ask["context"] = previews.into();
        }
        // A board from before this refuses the field, and the chat has the question.
        if question["multiSelect"] == true {
            ask["several"] = true.into();
        }
        Ok(Asked {
            id,
            ask,
            question: text,
            state: State::New,
        })
    }

    fn left_open(&self, note: &Option<String>) -> Open {
        Open {
            title: self.question.clone(),
            id: self.id.clone(),
            note: note.clone(),
        }
    }

    /// The answer to an ask of the board in the words that Claude gets.
    fn words_of(ask: &Value, answer: &Value) -> Option<String> {
        let note = answer["note"].as_str();
        if let Some(labels) = answer["labels"].as_array() {
            return Some(with_note(
                &joined(labels.iter().filter_map(Value::as_str)),
                note,
            ));
        }
        let Some(choice) = answer["choice"].as_str() else {
            return note.map(Into::into);
        };
        let mut options = ask["options"].as_array()?.iter();
        let option = options.find(|option| option["key"] == choice)?;
        Some(with_note(option["label"].as_str()?, note))
    }
}

/// The questions of one call.
struct Round {
    client: Client,
    /// Locked while a call changes one of them, so that the end of the session doesn't come in between.
    asks: Mutex<Vec<Asked>>,
    record: String,
    session: String,
    /// By this the hook after the dialog knows it.
    call: String,
    /// Claude Code, as it was when it started this.
    parent: u32,
    claude: Option<Claude>,
    dialog: Option<Dialog>,
}

impl Round {
    fn new(client: Client, call: &Call, mut asks: Vec<Asked>) -> Result<Self, Left> {
        let mut waits = format!(
            "Claude Code in {}. The question is in its chat too, and the first answer counts.",
            call.place
        );
        if asks.len() > 1 {
            waits += &format!(
                " Here it takes an answer to all {} of its asks, or goes on soon after a \"Later\".",
                asks.len()
            );
        }
        for ask in &mut asks {
            ask.ask["blocks"] = waits.clone().into();
            ask.ask["refs"]["session"] = call.session.clone().into();
            // Before the chat names the board, and before one of several is up.
            let fields = ask.ask.as_object().cloned().unwrap_or_default();
            check_unpushed(fields).map_err(|e| Left::Unfit(e.to_string()))?;
        }
        Ok(Round {
            client,
            asks: Mutex::new(asks),
            record: call.record(),
            session: call.session.clone(),
            call: call.key(),
            parent: call.parent,
            claude: Claude::of_command(),
            dialog: None,
        })
    }

    fn is_over(&self) -> bool {
        self.dialog.as_ref().is_some_and(Dialog::is_over)
    }

    fn unless_over(&self) -> Result<(), Left> {
        match self.is_over() {
            true => Err(Left::Over),
            false => Ok(()),
        }
    }

    /// Claude Code has ended, or has gone to another session.
    fn is_closed(&self) -> bool {
        let has_left = |claude: Claude| claude.has_left(&self.session);
        parent_id() != self.parent || self.claude.is_some_and(has_left)
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Asked>> {
        self.asks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Puts all of them up and returns them with their answers, or put off. If neither comes, or the session ends, it
    /// takes them back. `patient` gives a push the time that a board needs which is just starting.
    fn wait(
        self: &Arc<Self>,
        patient: &Client,
        cursor: i64,
        until: Instant,
    ) -> Result<Vec<Asked>, Left> {
        end_with_the_session(self).map_err(Left::Unwatched)?;
        let done = self.put_up(patient);
        let done = done.and_then(|()| self.answered(cursor, until));
        let reason = match &done {
            Ok(()) => return Ok(std::mem::take(&mut *self.lock())),
            // The other hook is at the rest of them.
            Err(Left::InChat) if !self.is_over() => return Err(Left::InChat),
            Err(Left::TimeOver) => "It wasn't answered here in time. The question is in the chat.",
            Err(_) => {
                "The question is in the chat only: not all of its asks could be answered here."
            }
        };
        // One that is up without anybody who waits would stay.
        while !self.take_back(&mut self.lock(), reason) && Instant::now() < until {
            thread::sleep(PAUSE);
        }
        done.map(|()| Vec::new())
    }

    /// Returns once each has an answer that is locked, or Claude goes on without it.
    fn answered(self: &Arc<Self>, mut cursor: i64, until: Instant) -> Result<(), Left> {
        // For those that nobody has touched, beside one that is put off.
        let mut goes_on: Option<Instant> = None;
        loop {
            let asked = Instant::now();
            if asked >= until {
                return Err(Left::TimeOver);
            }
            let is_over = goes_on.is_some_and(|end| asked >= end);
            let end = goes_on.filter(|_| !is_over).unwrap_or(until).min(until);
            let left = end.saturating_duration_since(asked);
            let moved = match is_over {
                true => Ok(cursor),
                false => self.next_cursor(cursor, left.min(POLL))?,
            };
            let standing = match moved {
                Ok(moved) => {
                    let standing = self.standing(is_over)?;
                    match standing {
                        Standing::Waiting => goes_on = None,
                        Standing::Partly if moved != cursor || goes_on.is_none() => {
                            goes_on = Some(Instant::now() + GOES_ON);
                        }
                        _ => {}
                    }
                    // With the old cursor the same comes again.
                    if standing != Standing::Unclear {
                        cursor = moved;
                    }
                    standing
                }
                // Nobody waits for the board: the chat has the question.
                Err(e) if e.class() == Class::Away => Standing::Unclear,
                Err(e) => return Err(e.into()),
            };
            if standing == Standing::Done {
                return Ok(());
            }
            // A board that is stopping ends a wait at once.
            if standing == Standing::Unclear || asked.elapsed() < Duration::from_millis(50) {
                thread::sleep(PAUSE.min(until.saturating_duration_since(Instant::now())));
            }
        }
    }

    /// The board holds a wait for longer than a question should stay whose dialog is over.
    fn next_cursor(
        self: &Arc<Self>,
        cursor: i64,
        limit: Duration,
    ) -> Result<Result<i64, ClientError>, Left> {
        let (come, moved) = channel();
        let round = Arc::clone(self);
        thread::spawn(move || come.send(round.client.next_cursor(cursor, limit)));
        loop {
            let moved = moved.recv_timeout(CHECK);
            self.unless_over()?;
            if !matches!(moved, Err(RecvTimeoutError::Timeout)) {
                return Ok(moved.expect("the thread sends before it ends"));
            }
        }
    }

    fn put_up(&self, patient: &Client) -> Result<(), Left> {
        let count = self.lock().len();
        for n in 0..count {
            // In between the end of the session can take them back.
            let ask = &mut self.lock()[n];
            self.unless_over()?;
            let fields = ask.ask.as_object().cloned().unwrap_or_default();
            // Before the call: if its reply is lost, the ask may be up all the same.
            ask.state = State::Up(PUSHED);
            let reply = patient.push(&ask.id, fields, None)?;
            ask.state = State::Up(reply["version"].as_i64().unwrap_or(PUSHED));
        }
        // Whoever has ended it meanwhile may have found nothing on the board yet.
        self.unless_over()
    }

    /// Locks nothing before each has an answer or is put off: until then the owner can change the others. If `is_over`,
    /// one that is put off is enough.
    fn standing(&self, is_over: bool) -> Result<Standing, Left> {
        let mut asks = self.lock();
        if self.is_closed() {
            // An answer that is locked now would reach nobody. In a moment this ends.
            return Ok(Standing::Unclear);
        }
        let open = asks.iter_mut();
        let open = open.filter(|ask| matches!(ask.state, State::Up(_)));
        let (mut said, mut later, mut untouched) = (Vec::new(), Vec::new(), Vec::new());
        for ask in open {
            match self.now(ask) {
                Ok(Now::Waiting) => untouched.push(ask),
                Ok(Now::PutOff(note)) => later.push((ask, note)),
                Ok(Now::InChat) => return Err(Left::InChat),
                Ok(Now::Gone) => return Err(Left::Gone(ask.id.clone())),
                Ok(Now::Said { version, text }) => said.push((ask, version, text)),
                Err(e) if e.class() == Class::Away => return Ok(Standing::Unclear),
                Err(e) => return Err(e.into()),
            }
        }
        match (later.is_empty(), untouched.is_empty()) {
            (true, false) => return Ok(Standing::Waiting),
            (false, false) if !is_over => return Ok(Standing::Partly),
            _ => {}
        }
        for (ask, version, text) in said {
            match self.settle(ask, version, text) {
                Ok(()) => {}
                // The owner may have changed the answer since it was read.
                Err(e) if matches!(e.class(), Class::Away | Class::Refused) => {
                    return Ok(Standing::Unclear)
                }
                Err(e) => return Err(e.into()),
            }
        }
        // What can't be noted Claude would hear of again and again, and no hook would wait for it.
        Ok(
            match later.is_empty() || self.leave(later, untouched).is_ok() {
                true => Standing::Done,
                false => Standing::Waiting,
            },
        )
    }

    /// Nobody waits here for these any more, and they stay on the board. Noted before Claude hears of it: if this is
    /// killed in between, the next hook waits for the answers all the same.
    fn leave(
        &self,
        later: Vec<(&mut Asked, Option<String>)>,
        untouched: Vec<&mut Asked>,
    ) -> io::Result<()> {
        let beside: Vec<_> = untouched.iter().map(|ask| ask.left_open(&None)).collect();
        let put_off = later.iter().map(|(ask, note)| ask.left_open(note));
        let put_off: Vec<_> = put_off.collect();
        later::hand_on(&self.session, &self.call, &self.client, &put_off, &beside)?;
        for (ask, _) in &later {
            Stays::PutOff.note(&self.session, &ask.id)?;
        }
        for ask in &untouched {
            Stays::Untouched.note(&self.session, &ask.id)?;
        }
        for ask in later.into_iter().map(|(ask, _)| ask).chain(untouched) {
            ask.state = State::PutOff;
        }
        Ok(())
    }

    fn now(&self, ask: &Asked) -> Result<Now, ClientError> {
        let read = self.client.read(&ask.id)?;
        let state = read["state"].as_str().unwrap_or_default();
        let is_settled = state == "settled";
        let reason = read["ask"]["withdrawReason"].as_str();
        if reason.is_some_and(|reason| reason.starts_with(IN_CHAT)) {
            return Ok(Now::InChat);
        }
        // Another agent of the role may have corrected the ask, before the answer or after it, and has then
        // taken it over: the owner has answered something else than Claude asked. Settling is a version too, and
        // so is reopening what that agent has settled.
        let State::Up(pushed) = ask.state else {
            return Ok(Now::Gone);
        };
        if read["version"] != pushed + i64::from(is_settled) {
            return Ok(Now::Gone);
        }
        let answer = &read["answer"];
        Ok(match state {
            "open" => Now::Waiting,
            "later" => match put_off_by_owner(answer) {
                Some(note) => Now::PutOff(note),
                None => Now::Waiting,
            },
            // Not known to be the owner's until they confirm it on the page (ADR-0020).
            "answered" if !is_from_the_page(answer) => Now::Waiting,
            "settled" if is_relayed(answer) && answer["record"] == self.record => Now::InChat,
            // Another agent has taken it on.
            "settled" if !is_from_the_page(answer) => Now::Gone,
            "answered" | "settled" => {
                Asked::words_of(&read["ask"], answer).map_or(Now::Gone, |text| Now::Said {
                    version: answer["answerVersion"].as_i64().filter(|_| !is_settled),
                    text,
                })
            }
            _ => Now::Gone,
        })
    }

    /// Only an answer that is locked goes to Claude. One without a version is already: by another agent of the
    /// role, or by a call of ours whose reply was lost.
    fn settle(
        &self,
        ask: &mut Asked,
        version: Option<i64>,
        text: String,
    ) -> Result<(), ClientError> {
        if let Some(version) = version {
            let what = Settles::Answer(version);
            self.client.settle(&ask.id, what, Some(&self.record))?;
        }
        ask.state = State::Answered(text);
        Ok(())
    }

    /// Nobody waits for these asks any more. An answer that is there already stays in the role's inbox. Without
    /// the board nothing can be done: returns whether it was there.
    fn take_back(&self, asks: &mut [Asked], reason: &str) -> bool {
        for ask in asks {
            let State::Up(version) = ask.state else {
                continue;
            };
            match self.end(&ask.id, version, reason) {
                // Or it would stay in the role's inbox.
                Err(ClientError::Refused(refusal)) if refusal.code == "removed" => {
                    let _ = self.client.settle(&ask.id, Settles::Removal, None);
                }
                // The same would come of the others.
                Err(e) if e.class() == Class::Away => return false,
                _ => {}
            }
            ask.state = State::Ended;
        }
        true
    }

    fn end(&self, id: &str, version: i64, reason: &str) -> Result<(), ClientError> {
        let mut read = self.client.read(id)?;
        let ended = self.dialog.as_ref().filter(|dialog| dialog.is_over());
        if let Some(dialog) = ended {
            // The hook that puts the chat's answers there goes first. What it didn't find, or couldn't end, is left.
            dialog.after_its_end();
            read = self.client.read(id)?;
        }
        let mut ask = read["answer"].clone();
        ask["state"] = read["state"].clone();
        if !is_left(&self.session, id, &ask) {
            let reason = ended.map_or(reason, |_| CLOSED);
            self.client.withdraw(id, version, reason)?;
        }
        Ok(())
    }
}

/// An older board doesn't say how an answer came.
fn is_from_the_page(answer: &Value) -> bool {
    matches!(answer["via"]["kind"].as_str(), None | Some("page"))
}

/// An agent has brought it from elsewhere (ADR-0021).
fn is_relayed(answer: &Value) -> bool {
    answer["via"]["kind"] == "relayed"
}

/// From now on a signal to end, or the end of Claude Code itself, takes the asks back and ends the program.
fn end_with_the_session(round: &Arc<Round>) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let end = {
        let _inside = runtime.enter();
        end_of_session(Arc::clone(round))?
    };
    let round = Arc::clone(round);
    let session = round.claude.and_then(Claude::session);
    let stays = session.is_some_and(|session| session.is_copy);
    thread::spawn(move || {
        runtime.block_on(end);
        // Kept until the exit, so that no other ask goes up.
        let mut asks = round.lock();
        if stays && !round.is_over() {
            // The board ends it after each turn, and an answer to what it has asked wakes it again (ADR-0029), or comes
            // to it once the owner opens it.
            for ask in asks.iter() {
                let _ = Stays::Untouched.note(&round.session, &ask.id);
            }
            std::process::exit(0);
        }
        round.take_back(
            &mut asks,
            "The session that asked has ended or was interrupted.",
        );
        std::process::exit(0);
    });
    Ok(())
}

#[cfg(unix)]
fn end_of_session(
    round: Arc<Round>,
) -> io::Result<impl std::future::Future<Output = ()> + Send + 'static> {
    use tokio::signal::unix::{signal, SignalKind};
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut hangup = signal(SignalKind::hangup())?;
    let closed = async move {
        while !round.is_closed() {
            tokio::time::sleep(CHECK).await;
        }
    };
    Ok(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
            _ = hangup.recv() => {}
            () = closed => {}
        }
    })
}

#[cfg(not(unix))]
fn end_of_session(
    _: Arc<Round>,
) -> io::Result<impl std::future::Future<Output = ()> + Send + 'static> {
    Ok(async {
        let _ = tokio::signal::ctrl_c().await;
    })
}
