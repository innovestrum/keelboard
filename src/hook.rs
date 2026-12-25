//! Claude Code's hook on `AskUserQuestion` (ADR-0018): Claude's own questions go on the board, and the
//! owner's answers go back as the answers of that tool.
//!
//! Whatever is in the way, the question must come up in the chat. So everything here ends in a reply or in
//! a reason why there is none, and an ask that nobody waits for any more is taken back.

use std::collections::HashSet;
use std::io::{self, Read};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use thiserror::Error;

use crate::client::{Class, Client, ClientError, Settles};
use crate::config::{ClientConfig, ClientConfigError};

const TOOL: &str = "AskUserQuestion";
/// Far more than four questions take.
const MAX_INPUT: u64 = 4 << 20;
/// For the first look at the board: if it is off, the owner is waiting for the question in the chat.
const LOOK: Duration = Duration::from_secs(1);
/// For each later call, second tries included.
const CALL: Duration = Duration::from_secs(5);
/// A restart of the board fits in. After it the owner may be waiting in the chat.
const AWAY: Duration = Duration::from_secs(60);
/// Before an ask is read again whose answer has just changed.
const PAUSE: Duration = Duration::from_millis(200);
const PARENT_CHECK: Duration = Duration::from_secs(1);

/// Why the question is left to the chat.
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
    #[error("the ask {0} was taken off the board")]
    Gone(String),
    #[error("no answer in time")]
    TimeOver,
}

fn unfit<T>(why: impl Into<String>) -> Result<T, Left> {
    Err(Left::Unfit(why.into()))
}

/// Puts the questions of the call in `input` on the board and waits up to `wait` for the answers. What it
/// returns is for Claude Code. With `Left` beside it, that is only what the owner had said by then, without
/// a decision, and the chat asks.
pub fn ask_user_question(input: impl Read, wait: Duration) -> (Option<Value>, Option<Left>) {
    let until = Instant::now() + wait;
    let prepared = Call::read(input).and_then(|call| {
        let client = Client::new(ClientConfig::from_env()?).within(LOOK);
        let cursor = client.cursor()?;
        let round = Arc::new(Round::new(client.within(CALL), &call, wait)?);
        end_with_the_session(&round).map_err(Left::Unwatched)?;
        Ok((call, round, cursor))
    });
    let (call, round, cursor) = match prepared {
        Ok(prepared) => prepared,
        Err(left) => return (None, Some(left)),
    };
    match round.answered(cursor, until) {
        Ok(()) => (Some(call.answered(&round.lock())), None),
        Err(left) => {
            let mut asks = round.lock();
            round.take_back(&mut asks, "The question went on to the chat.", true);
            // The last answer can come in the moment in which the time is over.
            if asks
                .iter()
                .all(|ask| matches!(ask.state, State::Answered(_)))
            {
                return (Some(call.answered(&asks)), None);
            }
            (said_so_far(&asks), Some(left))
        }
    }
}

/// What Claude Code hands to the hook.
struct Call {
    input: Map<String, Value>,
    session: String,
    /// The name of the directory Claude works in: the owner may have several sessions.
    place: String,
}

impl Call {
    fn read(input: impl Read) -> Result<Self, Left> {
        let mut text = Vec::new();
        let read = input.take(MAX_INPUT).read_to_end(&mut text);
        read.map_err(Left::Input)?;
        let Ok(mut hook) = serde_json::from_slice::<Value>(&text) else {
            return unfit("standard input isn't the JSON of a hook");
        };
        if hook["tool_name"] != TOOL {
            return unfit(format!("this hook is for {TOOL} only"));
        }
        let Value::Object(input) = hook["tool_input"].take() else {
            return unfit("the tool has no input");
        };
        let session = hook["session_id"].as_str().unwrap_or_default();
        let place = Path::new(hook["cwd"].as_str().unwrap_or_default()).file_name();
        Ok(Call {
            input,
            session: session.chars().take(36).collect(),
            place: place.map_or("a session".into(), |name| name.to_string_lossy().into()),
        })
    }

    /// The tool's input with the answers in it: Claude Code then doesn't ask.
    fn answered(&self, asks: &[Asked]) -> Value {
        let mut input = self.input.clone();
        let answers = asks.iter().filter_map(|ask| match &ask.state {
            State::Answered(text) => Some((ask.question.clone(), text.clone().into())),
            _ => None,
        });
        input.insert("answers".into(), Value::Object(answers.collect()));
        json!({ "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "updatedInput": input,
        }})
    }
}

/// Without a decision, so the chat asks, and Claude reads this beside what the owner says there.
fn said_so_far(asks: &[Asked]) -> Option<Value> {
    let said = asks.iter().filter_map(|ask| match &ask.state {
        State::Answered(text) => Some(json!({ "question": ask.question, "answer": text })),
        State::Later(note) => {
            Some(json!({ "question": ask.question, "answer": "later", "note": note }))
        }
        _ => None,
    });
    let said: Vec<_> = said.collect();
    let text = format!(
        "On the board the owner had already said this, before the questions came to the chat. An answer in the chat is newer: {}",
        Value::from(said.clone())
    );
    (!said.is_empty()).then(|| {
        json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "additionalContext": text } })
    })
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
    /// Taken back after the owner had said "later", with this note.
    Later(String),
    Ended,
}

/// What the board says about an ask that is up.
enum Now {
    Waiting,
    /// `version` is the answer's, if it can still be locked.
    Said {
        version: Option<i64>,
        text: String,
    },
    /// Nothing will come of it for Claude.
    Gone,
}

/// Where the questions of a call stand together.
enum Standing {
    Waiting,
    /// Each answer is locked.
    Answered,
    /// To be read again.
    Unclear,
}

impl Asked {
    fn new(id: String, question: &Value, waits: &str) -> Result<Self, Left> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        if question["multiSelect"] == true {
            return unfit("an answer on the board has one choice, and this question takes several");
        }
        // Other ways to answer than by a choice or in words, such as a number between two others.
        if !matches!(question["type"].as_str(), None | Some("choice" | "text")) {
            return unfit("the board has no such kind of question");
        }
        let mut options = Vec::new();
        for (key, option) in ('a'..='z').zip(question["options"].as_array().into_iter().flatten()) {
            if !option["preview"].is_null() {
                return unfit("an option has a preview, and the board wouldn't show it");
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
        let question = text(&question["question"]);
        if question.is_empty() {
            return unfit("a question has no text");
        }
        let ask =
            json!({ "title": title, "question": question, "blocks": waits, "options": options });
        Ok(Asked {
            id,
            question,
            ask,
            state: State::New,
        })
    }

    /// The answer in the words that Claude gets.
    fn words_of(&self, answer: &Value) -> Option<String> {
        let note = answer["note"].as_str().filter(|note| !note.is_empty());
        let Some(choice) = answer["choice"].as_str() else {
            return note.map(Into::into);
        };
        let mut options = self.ask["options"].as_array()?.iter();
        let option = options.find(|option| option["key"] == choice)?;
        let label = option["label"].as_str()?;
        Some(match note {
            Some(note) => format!("{label} (note: {note})"),
            None => label.into(),
        })
    }
}

/// The questions of one call.
struct Round {
    client: Client,
    /// Locked while a call changes one of them, so that the end of the session doesn't come in between.
    asks: Mutex<Vec<Asked>>,
    record: String,
}

impl Round {
    fn new(client: Client, call: &Call, wait: Duration) -> Result<Self, Left> {
        let questions = call.input.get("questions").and_then(Value::as_array);
        let questions = questions.map(Vec::as_slice).unwrap_or_default();
        let mut waits = format!(
            "Claude Code in {}, for {} min at the most. Then it asks in the chat.",
            call.place,
            wait.as_secs().div_ceil(60)
        );
        if questions.len() > 1 {
            waits += &format!(
                " It goes on when all {} of its asks are answered.",
                questions.len()
            );
        }
        let mut random = [0; 8];
        getrandom::fill(&mut random).map_err(|e| Left::Unfit(e.to_string()))?;
        let random = u64::from_ne_bytes(random);
        let asks = questions
            .iter()
            .zip(1..)
            .map(|(question, n)| Asked::new(format!("claude-{random:016x}-{n}"), question, &waits));
        let asks = asks.collect::<Result<Vec<_>, _>>()?;
        let different: HashSet<_> = asks.iter().map(|ask| &ask.question).collect();
        // Claude Code tells the answers apart by the question.
        if asks.is_empty() || different.len() < asks.len() {
            return unfit("there is no question, or the same one twice");
        }
        Ok(Round {
            client,
            asks: Mutex::new(asks),
            record: format!("Handed to Claude Code, session {}", call.session),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Asked>> {
        self.asks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Puts all of them up, and returns once each has an answer that is locked.
    fn answered(&self, mut cursor: i64, until: Instant) -> Result<(), Left> {
        let count = self.lock().len();
        for n in 0..count {
            let ask = &mut self.lock()[n];
            let fields = ask.ask.as_object().cloned().unwrap_or_default();
            // Before the call: if its reply is lost, the ask may be up all the same.
            ask.state = State::Up(1);
            let reply = self.client.push(&ask.id, fields, None)?;
            ask.state = State::Up(reply["version"].as_i64().unwrap_or(1));
        }
        loop {
            let Some(moved) = self.client.owner_moves(cursor, until, AWAY)? else {
                return Err(Left::TimeOver);
            };
            match self.standing()? {
                Standing::Answered => return Ok(()),
                Standing::Waiting => cursor = moved,
                // With the old cursor the same comes again, at once or when the board is back.
                Standing::Unclear => thread::sleep(PAUSE),
            }
        }
    }

    /// Locks nothing before each has an answer: until then the owner can change the others.
    fn standing(&self) -> Result<Standing, Left> {
        let mut asks = self.lock();
        let open = asks.iter_mut();
        let open = open.filter(|ask| matches!(ask.state, State::Up(_)));
        let (mut said, mut is_waiting) = (Vec::new(), false);
        for ask in open {
            match self.now(ask) {
                Ok(Now::Waiting) => is_waiting = true,
                Ok(Now::Gone) => return Err(Left::Gone(ask.id.clone())),
                Ok(Now::Said { version, text }) => said.push((ask, version, text)),
                Err(e) if e.class() == Class::Away => return Ok(Standing::Unclear),
                Err(e) => return Err(e.into()),
            }
        }
        if is_waiting {
            return Ok(Standing::Waiting);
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
        Ok(Standing::Answered)
    }

    fn now(&self, ask: &Asked) -> Result<Now, ClientError> {
        let read = self.client.read(&ask.id)?;
        let state = read["state"].as_str().unwrap_or_default();
        let is_settled = state == "settled";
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
            "open" | "later" => Now::Waiting,
            "answered" | "settled" => ask.words_of(answer).map_or(Now::Gone, |text| Now::Said {
                version: answer["answerVersion"].as_i64().filter(|_| !is_settled),
                text,
            }),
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

    /// Nobody waits for these asks any more. An answer that is there already is locked if Claude gets it
    /// (`hands_on`); if not, it stays in the role's inbox. Without the board nothing can be done.
    fn take_back(&self, asks: &mut [Asked], reason: &str, hands_on: bool) {
        for ask in asks {
            let State::Up(version) = ask.state else {
                continue;
            };
            let refused = match self.client.withdraw(&ask.id, version, reason) {
                Ok(reply) => {
                    let note = reply["answer"]["note"].as_str();
                    ask.state = note.map_or(State::Ended, |note| State::Later(note.into()));
                    continue;
                }
                Err(ClientError::Refused(refusal)) => refusal.code,
                // The same would come of the others, and the owner is waiting for the question.
                Err(e) if e.class() == Class::Away => return,
                Err(_) => continue,
            };
            match &*refused {
                // Closed: it is settled, or another agent has withdrawn it.
                "answered" | "closed" if hands_on => {
                    if let Ok(Now::Said { version, text }) = self.now(ask) {
                        // If that fails, the answer stays in the role's inbox.
                        let _ = self.settle(ask, version, text);
                    }
                }
                // Or it would stay in the role's inbox.
                "removed" => drop(self.client.settle(&ask.id, Settles::Removal, None)),
                _ => {}
            }
        }
    }
}

/// From now on a signal to end, or the end of Claude Code itself, takes the asks back and ends the program.
fn end_with_the_session(round: &Arc<Round>) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let end = {
        let _inside = runtime.enter();
        end_of_session()?
    };
    let round = Arc::clone(round);
    thread::spawn(move || {
        runtime.block_on(end);
        // Kept until the exit, so that no other ask goes up.
        let mut asks = round.lock();
        round.take_back(
            &mut asks,
            "The session that asked has ended or was interrupted.",
            false,
        );
        std::process::exit(0);
    });
    Ok(())
}

#[cfg(unix)]
fn end_of_session() -> io::Result<impl std::future::Future<Output = ()> + Send + 'static> {
    use std::os::unix::process::parent_id;
    use tokio::signal::unix::{signal, SignalKind};
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut hangup = signal(SignalKind::hangup())?;
    let parent = parent_id();
    let orphaned = async move {
        while parent_id() == parent {
            tokio::time::sleep(PARENT_CHECK).await;
        }
    };
    Ok(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
            _ = hangup.recv() => {}
            () = orphaned => {}
        }
    })
}

#[cfg(not(unix))]
fn end_of_session() -> io::Result<impl std::future::Future<Output = ()> + Send + 'static> {
    Ok(async {
        let _ = tokio::signal::ctrl_c().await;
    })
}
