//! The buttons that Claude's desktop app has under a question in the chat (ADR-0024), and no hook is told of. There are
//! two ways, and a session has one of them. In some Claude fills the app's box itself with a tool, before its last
//! message: [`closing`]. In the others the app makes the buttons after the turn, in words of its own, and they stand
//! in its file of the session: [`buttons`].
//!
//! Both are private to the app and in no documentation. So whatever isn't exactly as expected here means no buttons,
//! and never a wrong or an old one.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde::Deserialize;
use serde_json::Value;

use super::talk::turn_of;
use super::Call;
use crate::client::text::plain;
use crate::config::app_sessions;

/// The app gives its buttons up 10 s after the turn, and writes its file up to 3 s later. Then nobody looks any more: a
/// question can stand for days.
const LOOKS: Duration = Duration::from_secs(15);
const EACH: Duration = Duration::from_millis(250);
/// The turn has ended before the hook began. A file that wasn't written since has none of its buttons.
const BEFORE: Duration = Duration::from_secs(10);
/// Far more than a session's file has: 330 KB was the largest of 800.
const MOST: u64 = 8 << 20;
/// The tool with which Claude fills the box itself.
const WRAP_UP: &str = "mcp__ccd_turn__wrap_up";
/// So its result begins if the app shows a box.
const SHOWN: &str = "Shown in the next-step box";
/// In its result if the app leaves some of the buttons out.
const LEFT_OUT: &str = "app drops";
/// In its result if the app has anything to say about the call.
const ADVICE: &str = "Do not call wrap_up again";
/// Buttons that need no explanation beside them.
const PLAIN: usize = 2;

/// What this program reads of the app's file.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Session {
    cli_session_id: String,
    #[serde(default)]
    answer_box: Value,
}

/// A button that sends its label to Claude, or one that commits or archives, with an `action`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    label: Option<String>,
    action: Option<String>,
    /// An explanation beside it.
    line: Option<String>,
}

impl Reply {
    /// The action first: the app ignores a label beside it, which could say something else than the button does.
    fn words(&self) -> String {
        let Some(action) = &self.action else {
            return self.label.clone().unwrap_or_default();
        };
        let words = action.replace('_', " ");
        let mut letters = words.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        first.chain(letters).collect()
    }
}

/// What Claude has put into the app's box, or that it wanted none.
#[derive(Default)]
pub(super) struct Closing {
    /// The question in the box. The message is told not to ask it again.
    pub ask: Option<String>,
    pub labels: Vec<String>,
}

/// The call with which the hook's turn closes, if the app has taken it. One after which Claude has worked on, or was
/// told something, belongs to an earlier end of the same turn.
pub(super) fn closing(call: &Call) -> Option<Closing> {
    let turn = turn_of(call);
    let mut results = HashMap::new();
    // From the end, so the result of a call comes before it.
    for line in &turn {
        if line.is_told() {
            return None;
        }
        for block in line.blocks().iter().rev() {
            if block["type"] == "tool_result" {
                results.insert(block["tool_use_id"].as_str(), block);
            } else if block["type"] == "tool_use" {
                if block["name"] != WRAP_UP {
                    return None;
                }
                let result = results.get(&block["id"].as_str());
                if let Some(result) = result.filter(|result| result["is_error"] != true) {
                    return Some(Closing::of(&block["input"], &text_of(&result["content"])));
                }
            }
        }
    }
    None
}

/// Whether Claude has done so in the hook's turn, at its end or before. Then the app makes no other box.
fn fills_the_box(call: &Call) -> bool {
    let turn = turn_of(call);
    let blocks = || turn.iter().flat_map(|line| line.blocks());
    let is_taken = |id: &Value| {
        let mut results = blocks().filter(|block| block["tool_use_id"] == *id);
        results.any(|result| result["is_error"] != true)
    };
    let mut calls = blocks().filter(|block| block["name"] == WRAP_UP);
    calls.any(|call| is_taken(&call["id"]))
}

fn text_of(content: &Value) -> String {
    let blocks = content.as_array().into_iter().flatten();
    let texts = blocks.filter_map(|block| block["text"].as_str());
    content.as_str().map_or_else(|| texts.collect(), Into::into)
}

impl Closing {
    fn of(input: &Value, result: &str) -> Self {
        let words = input["ask"].as_str().unwrap_or_default().split_whitespace();
        let ask = words.collect::<Vec<_>>().join(" ");
        if ask.is_empty() || !result.starts_with(SHOWN) {
            return Closing::default();
        }
        let has_steps = input["steps"].as_array().is_some_and(|all| !all.is_empty());
        let labels = replies(&input["actions"]).filter(|replies| {
            let is_shown = |reply: &Reply| is_shown(&reply.words());
            let has_line = |reply: &Reply| reply.line.is_some();
            // Of more than two it takes the first two, unless each has its line.
            let is_whole = replies.len() <= PLAIN
                || (replies.iter().all(has_line) && !result.contains(ADVICE));
            // The buttons are for the steps then.
            is_whole && !result.contains(LEFT_OUT) && !has_steps && replies.iter().all(is_shown)
        });
        Closing {
            ask: Some(ask),
            labels: labels.and_then(labels_of).unwrap_or_default(),
        }
    }
}

/// The app leaves out a reply that would be a command, or that has something in it that nobody sees.
fn is_shown(label: &str) -> bool {
    let is_hidden = |c: char| matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}');
    !label.trim().starts_with(['/', '!'])
        && !label.contains(is_hidden)
        && !label.contains('<')
        && plain(label) == label
}

/// The labels of the buttons under the message that the hook was called for, once the app has made them.
pub(super) fn buttons(call: &Call) -> Option<Vec<String>> {
    if fills_the_box(call) {
        return None;
    }
    let folder = app_sessions()?;
    let until = Instant::now() + LOOKS;
    let since = SystemTime::now().checked_sub(BEFORE)?;
    let is_own = |file: &PathBuf| read(file).is_some_and(|it| it.cli_session_id == call.session);
    let mut own = None;
    loop {
        own = own.or_else(|| written_since(&folder, since).find(is_own));
        // One that is just being written is read again.
        let made = own.as_deref().and_then(read).map(|it| it.answer_box);
        let is_under = |made: &Value| {
            let line = made["afterUuid"].as_str();
            line.is_some() && line == line_of(call).as_deref()
        };
        if let Some(made) = made.filter(is_under) {
            return replies(&made["actions"]).and_then(labels_of);
        }
        if Instant::now() > until {
            return None;
        }
        thread::sleep(EACH);
    }
}

/// The files of sessions, as `<a>/<b>/local_<id>.json`.
fn written_since(folder: &Path, since: SystemTime) -> impl Iterator<Item = PathBuf> {
    let within = |folder: PathBuf| fs::read_dir(folder).into_iter().flatten().flatten();
    let files = within(folder.into()).flat_map(move |a| within(a.path()));
    let files = files.flat_map(move |b| within(b.path()));
    let files = files.filter(|file| {
        let name = file.file_name();
        let name = name.to_string_lossy();
        name.starts_with("local_") && name.ends_with(".json")
    });
    let is_new = move |file: &fs::DirEntry| {
        let written = file.metadata().and_then(|it| it.modified());
        written.is_ok_and(|at| at >= since)
    };
    files.filter(is_new).map(|file| file.path())
}

fn read(file: &Path) -> Option<Session> {
    let about = fs::metadata(file).ok()?;
    if !about.is_file() || about.len() > MOST {
        return None;
    }
    let mut text = Vec::new();
    File::open(file)
        .ok()?
        .take(MOST)
        .read_to_end(&mut text)
        .ok()?;
    serde_json::from_slice(&text).ok()
}

/// The id of the line that has the hook's message, by which a box names it: Claude's last one in the hook's turn. Other
/// turns can end in the same words.
fn line_of(call: &Call) -> Option<String> {
    let last = turn_of(call).into_iter().find(|line| !line.is_told())?;
    let text = last.blocks().last()?["text"].as_str()?.trim();
    let is_same = !text.is_empty() && call.message.trim().ends_with(text);
    (last.is_claudes() && is_same).then_some(last.uuid)
}

/// All of them or none: without one of them, part of the choice would be missing.
fn replies(actions: &Value) -> Option<Vec<Reply>> {
    Vec::deserialize(actions).ok()
}

fn labels_of(replies: Vec<Reply>) -> Option<Vec<String>> {
    let labels = replies.iter().map(|reply| reply.words().trim().to_owned());
    let mut labels: Vec<_> = labels.collect();
    // An action alone is no choice: the app's box can be left, an ask on the board waits for an answer.
    if replies.len() == 1 && replies[0].action.is_some() {
        labels.push("Not now".into());
    }
    let different: HashSet<_> = labels.iter().collect();
    let is_clear = different.len() == labels.len() && labels.iter().all(|label| !label.is_empty());
    (is_clear && !labels.is_empty()).then_some(labels)
}
