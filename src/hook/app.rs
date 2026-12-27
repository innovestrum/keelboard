//! The buttons that Claude's desktop app puts under a question in the chat (ADR-0024). It makes them after the turn,
//! in words of its own, and tells no hook. They stand in its file of the session, which is private to the app and in
//! no documentation. So whatever isn't exactly as expected here means no buttons, and never a wrong or an old one.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde::Deserialize;
use serde_json::Value;

use super::Call;
use crate::config::app_sessions;

/// The app gives its buttons up 10 s after the turn, and writes its file up to 3 s later. Then nobody looks any more: a
/// question can stand for days.
const LOOKS: Duration = Duration::from_secs(15);
const EACH: Duration = Duration::from_millis(250);
/// The turn has ended before the hook began. A file that wasn't written since has none of its buttons.
const BEFORE: Duration = Duration::from_secs(10);
/// Far more than a session's file has: 330 KB was the largest of 800.
const MOST: u64 = 8 << 20;
/// Of the conversation, which can have hundreds of megabytes. The message stands in its last few kilobytes.
const TAIL: u64 = 1 << 20;

/// What this program reads of the app's file.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Session {
    cli_session_id: String,
    #[serde(default)]
    answer_box: Value,
}

/// A button that sends its label to Claude. One that commits or archives has an `action`, and is none.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    label: String,
    /// An explanation beside it.
    #[serde(rename = "line")]
    _line: Option<String>,
}

/// A line of the conversation.
#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type")]
    kind: String,
    uuid: String,
    /// Of what was said to Claude, and of what its tools gave it: the same for all of a turn.
    #[serde(default, rename = "promptId")]
    prompt: Value,
    /// Of a subagent.
    #[serde(default, rename = "isSidechain")]
    is_beside: bool,
    message: Value,
}

/// The labels of the buttons under the message that the hook was called for, once the app has made them.
pub(super) fn buttons(call: &Call) -> Option<Vec<String>> {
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
            return labels(&made["actions"]);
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
/// turns can end in the same words, also the next one, which a task that ends can begin.
fn line_of(call: &Call) -> Option<String> {
    let tail = tail_of(Path::new(&call.conversation))?;
    let lines = tail.rsplit(|byte| *byte == b'\n');
    let lines = lines.filter_map(|line| serde_json::from_slice::<Line>(line).ok());
    let mut last = None;
    for line in lines.filter(|line| !line.is_beside) {
        match &*line.kind {
            "assistant" => last = last.or(Some(line)),
            "user" if line.prompt == *call.prompt_id => {
                let last = last.filter(|line| line.has_words_of(&call.message))?;
                return Some(last.uuid);
            }
            "user" => last = None,
            _ => {}
        }
    }
    None
}

impl Line {
    fn has_words_of(&self, message: &str) -> bool {
        let blocks = self.message["content"].as_array();
        let text = blocks.and_then(|blocks| blocks.last()?["text"].as_str());
        let text = text.unwrap_or_default().trim();
        !text.is_empty() && message.trim().ends_with(text)
    }
}

fn tail_of(conversation: &Path) -> Option<Vec<u8>> {
    let about = fs::metadata(conversation).ok()?;
    if !about.is_file() {
        return None;
    }
    let mut file = File::open(conversation).ok()?;
    file.seek(SeekFrom::Start(about.len().saturating_sub(TAIL)))
        .ok()?;
    let mut tail = Vec::new();
    file.take(TAIL).read_to_end(&mut tail).ok()?;
    Some(tail)
}

/// All of them or none: with "Not now" alone, beside a button that commits, half of the choice would be missing.
fn labels(actions: &Value) -> Option<Vec<String>> {
    let replies = Vec::<Reply>::deserialize(actions).ok()?;
    let labels = replies
        .into_iter()
        .map(|reply| reply.label.trim().to_owned());
    let labels: Vec<_> = labels.collect();
    let different: HashSet<_> = labels.iter().collect();
    let is_clear = different.len() == labels.len() && labels.iter().all(|label| !label.is_empty());
    (is_clear && !labels.is_empty()).then_some(labels)
}
