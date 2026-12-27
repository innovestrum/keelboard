//! What was said in the turn that a hook is called for, out of the file in which Claude Code keeps the conversation.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use super::Call;

/// Of the conversation, which can have hundreds of megabytes. The end of a turn stands in its last few kilobytes.
const TAIL: u64 = 1 << 20;

#[derive(Deserialize)]
pub(super) struct Line {
    #[serde(rename = "type")]
    kind: String,
    pub uuid: String,
    /// Of what was said to Claude, and of what its tools gave it: the same for all of a turn.
    #[serde(default, rename = "promptId")]
    prompt: Value,
    /// Of a subagent.
    #[serde(default, rename = "isSidechain")]
    is_beside: bool,
    #[serde(default)]
    message: Value,
    #[serde(default)]
    attachment: Value,
}

impl Line {
    pub fn is_claudes(&self) -> bool {
        self.kind == "assistant"
    }

    /// Something that somebody said to Claude, and not what a tool gave.
    pub fn is_told(&self) -> bool {
        let is_result = |block: &Value| block["type"] == "tool_result";
        let is_result = self.blocks().iter().any(is_result);
        self.is_sent_meanwhile() || (self.kind == "user" && !is_result)
    }

    /// During the turn. The end of a task comes in the same way, with another mode.
    fn is_sent_meanwhile(&self) -> bool {
        let sent = &self.attachment;
        sent["type"] == "queued_command" && sent["commandMode"] == "prompt"
    }

    pub fn blocks(&self) -> &[Value] {
        let blocks = self.message["content"].as_array();
        blocks.map(Vec::as_slice).unwrap_or_default()
    }
}

/// The lines of the hook's turn, the last one first. Another turn can have begun meanwhile, and be over: a task that
/// ends begins one. Of a long turn it is the end.
pub(super) fn turn_of(call: &Call) -> Vec<Line> {
    let tail = tail_of(Path::new(&call.conversation)).unwrap_or_default();
    let lines = tail.rsplit(|byte| *byte == b'\n');
    let lines = lines.filter_map(|line| serde_json::from_slice::<Line>(line).ok());
    // Whose turn a line of Claude's is, the one before it from the other side says.
    let (mut turn, mut unclear) = (Vec::new(), Vec::new());
    for line in lines.filter(|line| !line.is_beside) {
        match &*line.kind {
            "assistant" => unclear.push(line),
            _ if line.is_sent_meanwhile() => unclear.push(line),
            "user" if line.prompt == *call.prompt_id => {
                turn.append(&mut unclear);
                turn.push(line);
            }
            "user" if turn.is_empty() => unclear.clear(),
            "user" => break,
            _ => {}
        }
    }
    turn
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
