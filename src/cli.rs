//! The command line. For agents, the calls to a running board ([`agent`]), and `mcp`, which offers them as
//! tools. For the board itself, where it runs: no arguments serve it, `export` and `import` move one, `backups` lists the ones the board made
//! by itself, the rest make and end the keys to it.

use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use thiserror::Error;

use crate::access::{self, AccessError, Secret};
use crate::archive::{self, ArchiveError};
use crate::backup::{BackupError, Backups};
use crate::client::text::shown;
use crate::config::{Config, ConfigError};
use crate::mcp;
use crate::model::Role;
use crate::server::{self, ServerError};

mod agent;
mod connect;
mod doctor;
mod hook;
mod template;

use agent::{AgentCommand, Arguments};
use connect::{ProjectCommand, ProjectError};

/// The second half of the help, after the agents' commands.
const BOARD_HELP: &str = "\
For the board of this computer, which is for all projects. Claude Code's plugin starts it with a session
and puts each project on it, so nobody needs these:

       keelboard start, keelboard stop       the board
       keelboard board KEELBOARD_LANGUAGE=uk        change a setting of the board. Without a value,
                                      KEELBOARD_LANGUAGE=, it takes one out. KEELBOARD_URL names one that
                                      runs already, such as in Docker, and KEELBOARD_PANE=off takes away
                                      what Claude Code shows of the board beside the chat
       keelboard board --import <file>       a new one, with what an export holds
       keelboard upgrade [<program>]  start the board with a newer program, this one or that file, and put it into
                                      ~/.local/bin. If it can't open the board, all stays as it was
       keelboard join                 in a project's folder: put it on the board. It takes the settings
                                      KEELBOARD_PROJECT_NAME, KEELBOARD_REF_LINKS, KEELBOARD_ROLE_NAME,
                                      KEELBOARD_PANE=off, and KEELBOARD_WAKE=off, after which no answer
                                      wakes a closed session of it
       keelboard join --with <folder>       in a project's folder: make it one project with that one.
                                      --apart in place of it makes it one of its own again
       keelboard rule                 in a project's folder: what the owner wants to be asked about there.
                                      rule set <words> and rule clear ask them, on the board, to change it
       keelboard disconnect           in a project's folder: leave it alone. The asks are kept
       keelboard connect              in a project's folder: give it a board of its own, and start that. It
                                      takes settings and --import too

For the owner, not for agents. They are about the board of all projects, or the one that the project of
this folder has for itself. In a container they run with docker exec keelboard keelboard <command>:

       keelboard                      serve a board, set up by the environment alone
       keelboard export <file>        write the whole board to a new file
       keelboard import <file>        restore an export into an empty data dir
       keelboard backups              list the board's own backups; exit code 1 if something is wrong
       keelboard owner-key            make the owner's key and show it once, on a terminal only.
                                      Keys and tokens are for the outside door, not on this computer
       keelboard owner-key --copy     make it for the clipboard: add | pbcopy on a Mac
       keelboard role-token <role>    make the role's token and print it once
       keelboard revoke <role>        end the role's token
       keelboard roles                list the roles that have a token
       keelboard --version            this program's number; one with -dev is not a release
A new key or token ends the one before it. The server may run during all but import.
`keelboard hook` is for Claude Code's plugin, which starts it.
KEELBOARD_* environment variables configure all of them. How to run a board, and what each variable does:
https://github.com/innovestrum/keelboard/blob/main/docs/run.md";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Agent(AgentCommand),
    Doctor,
    Project(ProjectCommand),
    Mcp,
    Hook(hook::HookCommand),
    HookHelp,
    Serve,
    Export(PathBuf),
    Import(PathBuf),
    Backups,
    OwnerKey(HandOver),
    RoleToken(Role),
    Revoke(Role),
    Roles,
    Version,
    Help,
    /// Only their half, so that an agent reads nothing it has no use for.
    AgentHelp,
}

/// How the owner gets the new key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandOver {
    Show,
    /// To a program that puts it on the clipboard.
    Copy,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UsageError {
    /// A key may stand here too.
    #[error("unknown command {:?}", shown(Path::new(.0)))]
    Unknown(OsString),
    /// Of an agent's command. The text names no argument.
    #[error("{0}")]
    Agent(String),
    #[error("the command is: hook start-board, hook tell-rule, hook say-where, hook ask-user-question --wait <time>, a time such as 8h, hook question-in-text, hook answers --wait <time>, or hook chat-went-on")]
    Hook,
    #[error(
        "connect, board and join take settings such as KEELBOARD_LANGUAGE=uk, each once. connect and board also take --import <file>, which fills a new board and so goes without KEELBOARD_URL"
    )]
    Connect,
    #[error("join takes settings such as KEELBOARD_PROJECT_NAME=Shop, or one of these alone: --with <folder>, --apart")]
    Join,
    #[error("{0} takes one file")]
    OneFile(&'static str),
    #[error("{0} takes one role: up to 32 lower-case letters, digits and -, starting with a letter, and not `owner`")]
    OneRole(&'static str),
    #[error("{0} takes no arguments")]
    NoArguments(&'static str),
    #[error("owner-key takes --copy or nothing")]
    OwnerKey,
}

impl UsageError {
    /// Says what is wrong. An agent gets its line of JSON for this too, and not the whole help: it pays for
    /// every word it reads, and the message says how the command goes.
    pub fn report(&self) -> ExitCode {
        if let UsageError::Agent(message) = self {
            return agent::misused(message);
        }
        if let UsageError::Hook = self {
            agent::note(&self.to_string());
            return ExitCode::SUCCESS;
        }
        let _ = write!(io::stderr(), "keelboard: {self}\n{}", help());
        ExitCode::from(2)
    }
}

fn help() -> String {
    format!("{}\n{BOARD_HELP}\n", agent::HELP)
}

/// Why a command for the board failed; `main` prints it and exits 1.
#[derive(Debug, Error)]
pub enum CommandError {
    #[error("mcp: standard input can't be read: {0}")]
    Mcp(io::Error),
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Server(#[from] ServerError),
    #[error("export: {0}")]
    Export(ArchiveError),
    #[error("import: {0}")]
    Import(ArchiveError),
    #[error("backups: {0}")]
    Backups(#[from] BackupError),
    #[error("backups: the board should have made one by now and hasn't. The server tries every hour and writes to its log why it fails")]
    BackupsLate,
    #[error("backups: files are missing or damaged on the board, and no new backup has them")]
    DamagedFiles,
    #[error(transparent)]
    Access(#[from] AccessError),
    /// Stops an agent, or a log, from getting the owner's key by accident.
    /// It doesn't name `--copy`: an agent that got here would then print the key into its own output.
    #[error("owner-key shows the key on a terminal only: run it in your own (docker exec needs -it). Nothing was changed")]
    NotATerminal,
    #[error("owner-key --copy hands the key to another program and never shows it on a terminal. Add that program, such as | pbcopy on a Mac, and leave out docker's -t. Nothing was changed")]
    NoPipe,
    /// The key is made by then, and nobody has seen it.
    #[error("the new key could not be written out ({0}), and the one before it no longer works: run the command again for another one")]
    Output(io::Error),
}

impl Command {
    /// Parses the arguments after the program name.
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, UsageError> {
        let mut args = args.into_iter();
        let Some(name) = args.next() else {
            return Ok(Command::Serve);
        };
        if let Some(parse) = name.to_str().and_then(agent::parser) {
            let mut args = Arguments::read(args)?;
            if args.wants_help() {
                return Ok(Command::AgentHelp);
            }
            let role = args.take("--role");
            let command = parse(args)?;
            return Ok(Command::Agent(match role {
                Some(role) => AgentCommand::As(role, Box::new(command)),
                None => command,
            }));
        }
        match name.to_str() {
            Some("doctor") => no_arguments("doctor", args).map(|()| Command::Doctor),
            Some("join") => connect::parse_join(args).map(Command::Project),
            Some("board") => {
                connect::parse(args).map(|c| Command::Project(ProjectCommand::Board(c)))
            }
            Some("connect") => {
                connect::parse(args).map(|c| Command::Project(ProjectCommand::Connect(c)))
            }
            Some("disconnect") => project("disconnect", ProjectCommand::Disconnect, args),
            Some("start") => project("start", ProjectCommand::Start, args),
            Some("stop") => project("stop", ProjectCommand::Stop, args),
            Some("upgrade") => {
                let mut args = args.peekable();
                let new = args.peek().is_some().then(|| one_file("upgrade", args));
                let new = new.transpose()?;
                Ok(Command::Project(ProjectCommand::Upgrade(new)))
            }
            Some("mcp") => no_arguments("mcp", args).map(|()| Command::Mcp),
            Some("hook") => hook::parse(args),
            Some("export") => one_file("export", args).map(Command::Export),
            Some("import") => one_file("import", args).map(Command::Import),
            Some("backups") => no_arguments("backups", args).map(|()| Command::Backups),
            Some("owner-key") => hand_over(args).map(Command::OwnerKey),
            Some("role-token") => one_role("role-token", args).map(Command::RoleToken),
            Some("revoke") => one_role("revoke", args).map(Command::Revoke),
            Some("roles") => no_arguments("roles", args).map(|()| Command::Roles),
            Some("--version" | "-V") => Ok(Command::Version),
            Some("help" | "--help" | "-h") => Ok(Command::Help),
            _ => Err(UsageError::Unknown(name)),
        }
    }

    pub fn run(self) -> Result<ExitCode, CommandError> {
        match self {
            Command::Agent(command) => return Ok(command.run()),
            Command::Doctor => return Ok(doctor::run()),
            Command::Project(command) => command.run()?,
            Command::Mcp => {
                if io::stdin().is_terminal() {
                    eprintln!("keelboard: this is for an agent's client to start. It speaks MCP on standard input and output (https://github.com/innovestrum/keelboard/blob/main/docs/agents.md)");
                }
                mcp::serve(io::stdin().lock(), io::stdout()).map_err(CommandError::Mcp)?;
            }
            Command::Hook(command) => return Ok(command.run()),
            Command::HookHelp => drop(io::stdout().write_all(hook::HELP.as_bytes())),
            Command::Version => {
                drop(writeln!(
                    io::stdout(),
                    "keelboard {}",
                    env!("CARGO_PKG_VERSION")
                ));
            }
            // Not `print!`, which panics on `| head`.
            Command::Help => drop(io::stdout().write_all(help().as_bytes())),
            Command::AgentHelp => drop(io::stdout().write_all(agent::HELP.as_bytes())),
            Command::Serve => {
                server::run(&Config::from_env()?)?;
            }
            Command::Export(file) => {
                let dir = Config::from_env_or_project()?.data_dir;
                let exported = archive::export(&dir, &file).map_err(CommandError::Export)?;
                exported.warn_of_damaged(&dir);
                println!("exported {} to {}", dir.display(), file.display());
                println!("{}", exported.summary);
            }
            Command::Import(file) => {
                let config = Config::from_env_or_project()?;
                let dir = config.data_dir;
                let summary = archive::import(&dir, config.blob_quota, &file)
                    .map_err(CommandError::Import)?;
                println!("imported {} into {}", file.display(), dir.display());
                println!("{summary}");
            }
            Command::Backups => {
                let listing = Backups::new(&Config::from_env_or_project()?).list()?;
                println!("{listing}");
                if listing.is_late() {
                    return Err(CommandError::BackupsLate);
                }
                if listing.has_damaged_files() {
                    return Err(CommandError::DamagedFiles);
                }
            }
            Command::OwnerKey(hand_over) => owner_key(hand_over)?,
            Command::RoleToken(role) => {
                let (_lock, mut access) =
                    access::beside_server(&Config::from_env_or_project()?.data_dir)?;
                // Nothing else, on stderr either: `docker exec -t` would mix it into a redirect.
                hand_out(&access.new_role_token(&role)?, "\n")?;
            }
            Command::Revoke(role) => {
                let (_lock, mut access) =
                    access::beside_server(&Config::from_env_or_project()?.data_dir)?;
                access.revoke(&role)?;
                println!("{role}: token revoked");
            }
            Command::Roles => {
                let (_lock, access) =
                    access::beside_server(&Config::from_env_or_project()?.data_dir)?;
                for token in access.roles()? {
                    println!("{}\t{}", token.role, token.made_at);
                }
            }
        }
        Ok(ExitCode::SUCCESS)
    }
}

/// `Copy` can't tell a forgotten pipe: `docker exec` without `-t` gives this process one in any case.
fn owner_key(hand_over: HandOver) -> Result<(), CommandError> {
    match (hand_over, io::stdout().is_terminal()) {
        (HandOver::Show, false) => return Err(CommandError::NotATerminal),
        (HandOver::Copy, true) => return Err(CommandError::NoPipe),
        _ => {}
    }
    let (_lock, mut access) = access::beside_server(&Config::from_env_or_project()?.data_dir)?;
    let key = access.new_owner_key()?;
    match hand_over {
        HandOver::Show => {
            hand_out(&key, "\n")?;
            eprintln!("This is the owner's key. Save it in a password manager, because the board can't show it again, and paste it on the board's page to sign in.");
        }
        HandOver::Copy => {
            hand_out(&key, "")?;
            eprintln!("The new owner's key went to the program after the |. Paste it on the board's page to sign in, and save it in a password manager, because the board can't show it again.");
            eprintln!(
                "If you see the key here, or that program failed, run the whole command again."
            );
        }
    }
    eprintln!("A key made before it no longer works, and every browser is signed out.");
    Ok(())
}

/// The only place a key leaves the process. Not `print!`, which panics where writing fails.
fn hand_out(key: &Secret, line_end: &str) -> Result<(), CommandError> {
    let mut out = io::stdout().lock();
    write!(out, "{}{line_end}", key.reveal())
        .and_then(|()| out.flush())
        .map_err(CommandError::Output)
}

/// As [`one_role`], the refusal repeats nothing.
fn hand_over(args: impl Iterator<Item = OsString>) -> Result<HandOver, UsageError> {
    let args: Vec<_> = args.collect();
    match args.as_slice() {
        [] => Ok(HandOver::Show),
        [flag] if flag == "--copy" => Ok(HandOver::Copy),
        _ => Err(UsageError::OwnerKey),
    }
}

/// The argument isn't repeated in the refusal: it may be a token, pasted by mistake.
fn one_role(
    command: &'static str,
    mut args: impl Iterator<Item = OsString>,
) -> Result<Role, UsageError> {
    let (Some(name), None) = (args.next(), args.next()) else {
        return Err(UsageError::OneRole(command));
    };
    let role = name.into_string().ok().and_then(|n| Role::new(n).ok());
    role.ok_or(UsageError::OneRole(command))
}

fn project(
    name: &'static str,
    command: ProjectCommand,
    args: impl Iterator<Item = OsString>,
) -> Result<Command, UsageError> {
    no_arguments(name, args).map(|()| Command::Project(command))
}

fn no_arguments(
    command: &'static str,
    mut args: impl Iterator<Item = OsString>,
) -> Result<(), UsageError> {
    match args.next() {
        None => Ok(()),
        Some(_) => Err(UsageError::NoArguments(command)),
    }
}

/// A leading `-` is refused, so `export --help` doesn't write a file of that name; `./-x` still works.
fn one_file(
    command: &'static str,
    mut args: impl Iterator<Item = OsString>,
) -> Result<PathBuf, UsageError> {
    match (args.next(), args.next()) {
        (Some(file), None) if !file.is_empty() && !file.as_encoded_bytes().starts_with(b"-") => {
            Ok(file.into())
        }
        _ => Err(UsageError::OneFile(command)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, UsageError> {
        Command::parse(args.iter().map(OsString::from))
    }

    #[test]
    fn no_arguments_serve() {
        assert_eq!(parse(&[]), Ok(Command::Serve));
    }

    #[test]
    fn export_and_import_take_exactly_one_file() {
        assert_eq!(parse(&["export", "b"]), Ok(Command::Export("b".into())));
        assert_eq!(parse(&["import", "b"]), Ok(Command::Import("b".into())));
        for args in [
            &["export"][..],
            &["export", ""],
            &["export", "a", "b"],
            &["export", "--help"],
        ] {
            assert_eq!(parse(args), Err(UsageError::OneFile("export")), "{args:?}");
        }
        assert_eq!(parse(&["import"]), Err(UsageError::OneFile("import")));
        let upgrade = |new| Ok(Command::Project(ProjectCommand::Upgrade(new)));
        assert_eq!(parse(&["upgrade"]), upgrade(None));
        assert_eq!(parse(&["upgrade", "b"]), upgrade(Some("b".into())));
        for args in [&["upgrade", "--help"][..], &["upgrade", "a", "b"]] {
            assert_eq!(parse(args), Err(UsageError::OneFile("upgrade")), "{args:?}");
        }
    }

    #[test]
    fn the_key_commands_take_what_they_need_and_no_more() {
        let role = Role::new("engineering").unwrap();
        for (args, hand_over) in [
            (&["owner-key"][..], HandOver::Show),
            (&["owner-key", "--copy"], HandOver::Copy),
        ] {
            assert_eq!(parse(args), Ok(Command::OwnerKey(hand_over)));
        }
        for args in [
            &["x"][..],
            &["-copy"],
            &["--copy", "--copy"],
            &["--copy", "x"],
        ] {
            let args = [&["owner-key"], args].concat();
            assert_eq!(parse(&args), Err(UsageError::OwnerKey), "{args:?}");
        }
        for (name, command) in [
            ("roles", Command::Roles),
            ("backups", Command::Backups),
            ("mcp", Command::Mcp),
            ("doctor", Command::Doctor),
        ] {
            assert_eq!(parse(&[name]), Ok(command));
            assert_eq!(parse(&[name, "x"]), Err(UsageError::NoArguments(name)));
        }
        assert_eq!(
            parse(&["role-token", "engineering"]),
            Ok(Command::RoleToken(role.clone()))
        );
        assert_eq!(parse(&["revoke", "engineering"]), Ok(Command::Revoke(role)));
        for name in ["role-token", "revoke"] {
            for args in [&[][..], &["owner"], &["Engineering"], &["a", "b"]] {
                let args = [&[name], args].concat();
                assert_eq!(parse(&args), Err(UsageError::OneRole(name)), "{args:?}");
            }
        }
    }

    #[test]
    fn the_version_is_said_not_served() {
        assert_eq!(parse(&["--version"]), Ok(Command::Version));
        assert_eq!(parse(&["-V"]), Ok(Command::Version));
    }

    #[test]
    fn anything_else_is_refused_not_served() {
        for name in ["serve", "Export", "-v", ""] {
            assert_eq!(parse(&[name]), Err(UsageError::Unknown(name.into())));
        }
        // What the agents' commands were called before #351.
        for name in [
            "push", "inbox", "settle", "relay", "withdraw", "mine", "take", "template",
        ] {
            for args in [
                &[name][..],
                &[name, "q", "--version", "1"],
                &[name, "--help"],
            ] {
                assert_eq!(parse(args), Err(UsageError::Unknown(name.into())));
            }
        }
    }
}
