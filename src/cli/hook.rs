//! `keelboard hook`, which Claude Code's plugin starts (ADR-0018). Exit code 2 would make Claude Code refuse
//! the question, and any other but 0 shows an error. So this ends with 0, a wrong command included: without a
//! decision on standard output the chat's answer counts. Only the hook in the background has the 2, by which
//! it wakes Claude with the owner's answer (ADR-0024).

use std::ffi::OsString;
use std::io;
use std::process::ExitCode;
use std::time::Duration;

use serde_json::json;

use super::agent::{note, say, Arguments};
use super::{Command, UsageError};
use crate::client::text::plain;
use crate::hook::{
    ask_user_question, chat_went_on, question_in_text, say_where, start_board, Left,
};

pub(super) const HELP: &str = "\
usage: keelboard hook start-board
       keelboard hook say-where
       keelboard hook ask-user-question --wait <time>
       keelboard hook chat-went-on
       keelboard hook question-in-text --wait <time>

For Claude Code's plugin, which starts them. Each reads the hook's JSON on standard input, and says on
standard error what was in the way. In a project that the owner has left out they do nothing.

start-board starts the board, if it doesn't run, and tells it the project's name. If it can't, the owner
sees why. It also writes down in ~/.keelboard which session this is, so that an answer finds it.

say-where adds the board's address to a question in the chat, or why the board doesn't have it.

ask-user-question puts Claude's questions on the board, waits, and prints the owner's answers once all are
there. Otherwise it prints nothing, and the chat's answer counts. Keep --wait below the hook's own timeout,
so that there is time to take the asks back.

chat-went-on puts the owner's answers from the chat on the board, which ends the asks there. At the end of a
turn it takes back what is left. A question in a text it takes back once the owner writes in the chat, or
the session is over.

question-in-text puts a question that ends a message of Claude's on the board and waits, in the background. If
the owner answers there, it says so on standard error and ends with exit code 2, which wakes Claude. In any
other case the exit code is 0.
";

const WAKES: u8 = 2;

#[derive(Debug, PartialEq, Eq)]
pub enum HookCommand {
    StartBoard,
    SayWhere,
    AskUserQuestion { wait: Duration },
    ChatWentOn,
    QuestionInText { wait: Duration },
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
        ("question-in-text", Some(wait)) => Ok(HookCommand::QuestionInText { wait }),
        ("start-board", None) => Ok(HookCommand::StartBoard),
        ("say-where", None) => Ok(HookCommand::SayWhere),
        ("chat-went-on", None) => Ok(HookCommand::ChatWentOn),
        _ => Err(UsageError::Hook),
    }
    .map(Command::Hook)
}

impl HookCommand {
    pub(super) fn run(self) -> ExitCode {
        self.reply().unwrap_or_else(|left| {
            note(&match left {
                Left::NoQuestion | Left::IsUp => left.to_string(),
                left => format!("the question is in the chat only: {left}"),
            });
            ExitCode::SUCCESS
        })
    }

    fn reply(self) -> Result<ExitCode, Left> {
        let input = io::stdin().lock();
        match self {
            HookCommand::SayWhere => say(&say_where(input)?).map_err(Left::Input)?,
            HookCommand::AskUserQuestion { wait } => {
                say(&ask_user_question(input, wait)?).map_err(Left::Input)?;
            }
            HookCommand::ChatWentOn => chat_went_on(input, say)?,
            HookCommand::StartBoard => start_with_the_session(input),
            HookCommand::QuestionInText { wait } => {
                eprintln!("{}", plain(&question_in_text(input, wait)?));
                return Ok(ExitCode::from(WAKES));
            }
        }
        Ok(ExitCode::SUCCESS)
    }
}

/// Both are the owner's matter: it is said to them and not to Claude.
fn start_with_the_session(input: impl io::Read) {
    let said = match start_board(input) {
        Ok(None) => return,
        // Once on a computer, or nobody would know where it is before the first question.
        Ok(Some(url)) => format!("keelboard: from now on Claude's questions from all your projects are on your board too, at {url}. To leave a project out: `keelboard disconnect` in its folder"),
        Err(e) => format!("keelboard: the board didn't start, so questions are in the chat only. The reason: {}. /keelboard:setup looks after it", plain(&e.to_string())),
    };
    let _ = say(&json!({ "systemMessage": said }));
}
