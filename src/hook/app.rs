//! The question that stands only in the box of Claude's desktop app (ADR-0032): Claude fills that with a tool, before its
//! last message, and is told not to ask it there again.
//!
//! The tool is private to the app and in no documentation. So whatever isn't as expected here means no question.

use std::collections::HashMap;

use serde_json::Value;

use super::message::Asks;
use super::talk::turn_of;
use super::Call;
use crate::waits::unsigned;

const WRAP_UP: &str = "mcp__ccd_turn__wrap_up";
/// So its result begins if the app shows a box.
const SHOWN: &str = "Shown in the next-step box";
/// Lines of the message that can be about the question in the box below it.
const BESIDE: usize = 2;

/// Of the call with which the hook's turn closes, if the app has taken it. One after which Claude has worked on, or was
/// told something, belongs to an earlier end of the same turn.
pub(super) fn question_in_box(call: &Call) -> Option<Asks> {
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
                    let is_shown = text_of(&result["content"]).starts_with(SHOWN);
                    let question = on_one_line(block["input"]["ask"].as_str()?);
                    return (is_shown && !question.is_empty()).then(|| Asks {
                        is_step: unsigned(&question).1,
                        question,
                        beside: end_of(&call.message),
                    });
                }
            }
        }
    }
    None
}

fn text_of(content: &Value) -> String {
    let blocks = content.as_array().into_iter().flatten();
    let texts = blocks.filter_map(|block| block["text"].as_str());
    content.as_str().map_or_else(|| texts.collect(), Into::into)
}

fn on_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn end_of(message: &str) -> String {
    let lines = message.lines().rev().filter(|line| !line.trim().is_empty());
    lines.take(BESIDE).collect::<Vec<_>>().join("\n")
}
