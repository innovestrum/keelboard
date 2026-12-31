//! `keelboard hook`, which Claude Code's plugin starts (ADR-0018). Exit code 2 would make Claude Code refuse
//! the question, and any other but 0 shows an error. So this ends with 0, a wrong command included: without a
//! decision on standard output the chat's answer counts. Only the hook that waits in the background has the 2, by
//! which it wakes Claude with the owner's answer (ADR-0032).

use std::ffi::OsString;
use std::io;
use std::process::ExitCode;
use std::time::Duration;

use serde_json::json;

use super::agent::{note, say, Arguments};
use super::{Command, UsageError};
use crate::client::text::plain;
use crate::hook::{
    answers, ask_user_question, chat_went_on, pane, permission_over, permission_waits,
    question_in_text, say_where, start_board, tell_rule, Begun, Left,
};

pub(super) const HELP: &str = "\
usage: keelboard hook start-board
       keelboard hook tell-rule
       keelboard hook say-where
       keelboard hook ask-user-question --wait <time>
       keelboard hook chat-went-on
       keelboard hook question-in-text
       keelboard hook permission-waits
       keelboard hook permission-over
       keelboard hook answers --wait <time>
       keelboard hook pane

For Claude Code's plugin, which starts them. Each reads the hook's JSON on standard input, and says on
standard error what was in the way. In a project that the owner has left out they do nothing.

start-board starts the board, if it doesn't run, and tells it the project's name. If it can't, the owner
sees why. It also writes down in ~/.keelboard which session this is, so that an answer finds it, and tells
Claude what the owner wants to be asked about in this project, and a new session which answered asks others
have left. tell-rule tells a subagent the first of the two.

say-where adds the board's address to a question in the chat, or why the board doesn't have it.

ask-user-question puts Claude's questions on the board, waits, and prints the owner's answers once all are
there. A board that is busy or just starting it gives 20 seconds. If the owner puts one off, it prints those that are there, and the rest stays on the board. Otherwise
it prints nothing, and the chat's answer counts. Keep --wait below the hook's own timeout, so that there is
time to take the asks back.

chat-went-on puts the owner's answers from the chat on the board, which ends the asks there. At the end of a
turn it takes back what is left. What the owner has put off stays. After a dialog that ended so, it tells Claude.
Once the owner writes in the chat, and after /clear, it takes off what question-in-text and permission-waits
have put there.

question-in-text has the board say that this session waits in the chat, if a message of Claude's ends with a
question. It is answered there, so nothing waits for it.

permission-waits has the board say that this session waits for a permission, and for what kind of tool, never
with what that is called with. permission-over takes that off. Neither allows or denies anything.

answers waits, in the background, for what the owner says to the asks that this session has put on the board
itself, and to questions of a dialog that they have put off. It says so on standard error and ends with exit
code 2, which wakes Claude. It changes only the latter: it locks their answer first. That one is put off it
says once. One waits for each session, and it ends once none of its asks is open. While the agent waits with
`read-answers --wait`, it leaves the answers to that.

pane reads nothing. It prints where the board is and the words for the pane beside the chat, or nothing if there
is to be none.
";

const WAKES: u8 = 2;

#[derive(Debug, PartialEq, Eq)]
pub enum HookCommand {
    StartBoard,
    TellRule,
    SayWhere,
    AskUserQuestion { wait: Duration },
    ChatWentOn,
    QuestionInText,
    PermissionWaits,
    PermissionOver,
    Answers { wait: Duration },
    Pane,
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
        // TODO(#305): the plugin says `--wait 72h` for a program from before 0032, which needs it. Goes from here and from
        // hooks.json once the plugin asks for a newer one.
        ("question-in-text", _) => Ok(HookCommand::QuestionInText),
        ("answers", Some(wait)) => Ok(HookCommand::Answers { wait }),
        ("start-board", None) => Ok(HookCommand::StartBoard),
        ("tell-rule", None) => Ok(HookCommand::TellRule),
        ("say-where", None) => Ok(HookCommand::SayWhere),
        ("chat-went-on", None) => Ok(HookCommand::ChatWentOn),
        ("permission-waits", None) => Ok(HookCommand::PermissionWaits),
        ("permission-over", None) => Ok(HookCommand::PermissionOver),
        ("pane", None) => Ok(HookCommand::Pane),
        _ => Err(UsageError::Hook),
    }
    .map(Command::Hook)
}

impl HookCommand {
    pub(super) fn run(self) -> ExitCode {
        self.reply().unwrap_or_else(|left| {
            note(&match left {
                Left::NoQuestion | Left::TookNoneOff(_) | Left::IsUp => left.to_string(),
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
            HookCommand::Pane => {
                if let Some(about) = pane() {
                    say(&about).map_err(Left::Input)?;
                }
            }
            HookCommand::TellRule => match tell_rule(input) {
                Ok(Some(rule)) => say(&rule).map_err(Left::Input)?,
                Ok(None) => {}
                Err(e) => note(&format!(
                    "the subagent begins without the project's rule: {e}"
                )),
            },
            HookCommand::QuestionInText => question_in_text(input)?,
            HookCommand::PermissionWaits => {
                if let Err(e) = permission_waits(input) {
                    note(&format!("no line about a permission: {e}"));
                }
            }
            HookCommand::PermissionOver => {
                if let Err(e) = permission_over(input) {
                    note(&format!("a line about a permission may be left: {e}"));
                }
            }
            HookCommand::Answers { wait } => match answers(input, wait) {
                Ok(told) => {
                    eprintln!("{}", plain(&told));
                    return Ok(ExitCode::from(WAKES));
                }
                Err(e) => note(&format!("no answer to wake the session with: {e}")),
            },
        }
        Ok(ExitCode::SUCCESS)
    }
}

/// How the board is, is said to the owner and not to Claude. The project's rule and what others have left are for Claude.
fn start_with_the_session(input: impl io::Read) {
    let begun = start_board(input);
    let said = match &begun {
        Ok(Begun { made: None, .. }) => None,
        // Once on a computer, or nobody would know where it is before the first question.
        Ok(Begun { made: Some(url), .. }) => Some(format!("keelboard: from now on Claude's questions from all your projects are on your board too, at {url}. To leave a project out: `keelboard disconnect` in its folder")),
        Err(e) => Some(format!("keelboard: the board didn't start, so questions are in the chat only. The reason: {}. /keelboard:settings looks after it", plain(&e.to_string()))),
    };
    let mut output = json!({});
    if let Some(said) = said {
        output["systemMessage"] = said.into();
    }
    let begun = begun.unwrap_or_default();
    let told: Vec<_> = begun.rule.into_iter().chain(begun.left).collect();
    let told = (!told.is_empty()).then(|| told.join("\n"));
    let more = [
        ("additionalContext", told),
        ("initialUserMessage", begun.first),
    ];
    for (name, text) in more {
        if let Some(text) = text {
            output["hookSpecificOutput"]["hookEventName"] = "SessionStart".into();
            output["hookSpecificOutput"][name] = text.into();
        }
    }
    if output != json!({}) {
        let _ = say(&output);
    }
}
