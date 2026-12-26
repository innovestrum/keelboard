//! `keelboard hook`, which Claude Code's plugin starts (ADR-0018). Exit code 2 would make Claude Code refuse
//! the question, and any other but 0 shows an error. So this always ends with 0, a wrong command included:
//! without a decision on standard output the chat's answer counts.

use std::ffi::OsString;
use std::io;
use std::process::ExitCode;
use std::time::Duration;

use serde_json::json;

use super::agent::{note, say, Arguments};
use super::{Command, UsageError};
use crate::client::text::plain;
use crate::hook::{ask_user_question, chat_went_on, say_where, start_board, Left};

pub(super) const HELP: &str = "\
usage: keelboard hook start-board
       keelboard hook say-where
       keelboard hook ask-user-question --wait <time>
       keelboard hook chat-went-on

For Claude Code's plugin, which starts them. Each reads the hook's JSON on standard input, and says on
standard error what was in the way. In a project that isn't connected to a board they do nothing.

start-board starts the project's board, if it doesn't run. If it can't, the owner sees why.

say-where adds the board's address to a question in the chat, if the question can go up.

ask-user-question puts Claude's questions on the board, waits, and prints the owner's answers once all are
there. Otherwise it prints nothing, and the chat's answer counts. Keep --wait below the hook's own timeout,
so that there is time to take the asks back.

chat-went-on puts the owner's answers from the chat on the board, which ends the asks there. At the end of a
turn it takes back what is left.
";

#[derive(Debug, PartialEq, Eq)]
pub enum HookCommand {
    StartBoard,
    SayWhere,
    AskUserQuestion { wait: Duration },
    ChatWentOn,
}

pub(super) fn parse(args: impl Iterator<Item = OsString>) -> Result<Command, UsageError> {
    let wrong = |_| UsageError::Hook;
    let mut args = Arguments::read(args).map_err(wrong)?;
    if args.wants_help() {
        return Ok(Command::HookHelp);
    }
    let wait = args.time("--wait").map_err(wrong)?;
    let [name] = args.words("").map_err(wrong)?;
    match (&*name, wait) {
        ("ask-user-question", Some(wait)) => Ok(HookCommand::AskUserQuestion { wait }),
        ("start-board", None) => Ok(HookCommand::StartBoard),
        ("say-where", None) => Ok(HookCommand::SayWhere),
        ("chat-went-on", None) => Ok(HookCommand::ChatWentOn),
        _ => Err(UsageError::Hook),
    }
    .map(Command::Hook)
}

impl HookCommand {
    pub(super) fn run(self) -> ExitCode {
        if let Err(left) = self.reply() {
            note(&format!("the question is in the chat only: {left}"));
        }
        ExitCode::SUCCESS
    }

    fn reply(self) -> Result<(), Left> {
        let input = io::stdin().lock();
        match self {
            HookCommand::SayWhere => say(&say_where(input)?).map_err(Left::Input),
            HookCommand::AskUserQuestion { wait } => {
                say(&ask_user_question(input, wait)?).map_err(Left::Input)
            }
            HookCommand::ChatWentOn => chat_went_on(input, say),
            HookCommand::StartBoard => {
                start_with_the_session();
                Ok(())
            }
        }
    }
}

/// Only the owner can do something about a board that doesn't start, so it is said to them and not to Claude.
fn start_with_the_session() {
    let Err(e) = start_board() else { return };
    let e = plain(&e.to_string());
    let said = format!("keelboard: the board of this project didn't start, so questions are in the chat only. The reason: {e}. /keelboard:setup looks after it");
    let _ = say(&json!({ "systemMessage": said }));
}
