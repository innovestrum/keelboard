//! `keelboard hook`, which Claude Code's plugin starts (ADR-0018). Exit code 2 would make Claude Code refuse
//! the question, and any other but 0 shows an error. So this always ends with 0, a wrong command included:
//! without a decision on standard output the chat asks.

use std::ffi::OsString;
use std::io;
use std::process::ExitCode;
use std::time::Duration;

use super::agent::{note, say, Arguments};
use super::{Command, UsageError};
use crate::hook::ask_user_question;

pub(super) const HELP: &str = "\
usage: keelboard hook ask-user-question --wait <time>

For Claude Code's plugin, which starts it. It reads the hook's JSON on standard input, puts the questions on
the board and prints the owner's answers. If the chat is to ask, it prints nothing, or only what the owner
had said to some of them by then, and says why on standard error. Keep --wait below the hook's own timeout, so that there is time to take the asks back.
";

pub(super) fn parse(args: impl Iterator<Item = OsString>) -> Result<Command, UsageError> {
    let wrong = |_| UsageError::Hook;
    let mut args = Arguments::read(args).map_err(wrong)?;
    if args.wants_help() {
        return Ok(Command::HookHelp);
    }
    let wait = args.time("--wait").map_err(wrong)?;
    match (args.words::<1>("").map_err(wrong)?, wait) {
        ([name], Some(wait)) if name == "ask-user-question" => Ok(Command::Hook { wait }),
        _ => Err(UsageError::Hook),
    }
}

pub(super) fn run(wait: Duration) -> ExitCode {
    let (reply, left) = ask_user_question(io::stdin().lock(), wait);
    if let Some(left) = left {
        note(&format!("the chat asks: {left}"));
    }
    if let Some(Err(e)) = reply.map(|reply| say(&reply)) {
        note(&format!("the answer could not be written out: {e}"));
    }
    ExitCode::SUCCESS
}
