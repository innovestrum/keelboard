//! A client that nothing prepares a board for (ADR-0016): any but Claude Code with the plugin, whose hook has done it by
//! then. So the first call of a tool does what `keelboard join` does. The start of the server doesn't: many a client,
//! and every directory of servers, starts it only to list the tools.

use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::client::text::plain;
use crate::config::{self, ClientConfig, ClientConfigError};
use crate::hook::{introduce, start_the_board};
use crate::project::{self, ConnectError, Place};

/// For a board that another server is just starting. One that this starts has had its own time by then.
const UP_WITHIN: Duration = Duration::from_secs(5);
const LOOK_EVERY: Duration = Duration::from_millis(50);

type Result<T> = std::result::Result<T, ClientConfigError>;

/// How a call of a tool reaches the board, which runs from now on.
pub fn config() -> Result<ClientConfig> {
    let Some(folder) = config::folder_to_join()? else {
        return ClientConfig::from_env();
    };
    // Not `join`, which brings back a project that was left out, also one that was so only just now.
    if let Place::New(_) = project::place(&folder) {
        project::enter(&folder).map_err(|e| ClientConfigError::Unwritten(e.to_string()))?;
    }
    let config = reached(&folder)?;
    say_its_name(&folder);
    Ok(config)
}

/// Starts the board only if it doesn't run: a home folder that is read-only by now is no obstacle to a call.
fn reached(folder: &Path) -> Result<ClientConfig> {
    let until = Instant::now() + UP_WITHIN;
    loop {
        match ClientConfig::for_project(folder) {
            Err(ClientConfigError::NotRunning(_)) => {}
            config => return config,
        }
        if Instant::now() > until {
            return Err(ClientConfigError::Starting);
        }
        start(folder).map_err(|error| {
            ClientConfigError::NotStarted(match error {
                ConnectError::Start(why, _) => why.to_string(),
                error => error.to_string(),
            })
        })?;
        thread::sleep(LOOK_EVERY);
    }
}

/// Comes back at once if somebody else is at it.
fn start(folder: &Path) -> std::result::Result<(), ConnectError> {
    match project::place(folder) {
        Place::Own(project) => drop(project.start()?),
        Place::Member(_) => drop(start_the_board()?),
        // Left out meanwhile.
        _ => {}
    }
    Ok(())
}

/// Once for each server, as the plugin does for each session. Without it the page has only the project's key.
fn say_its_name(folder: &Path) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if SAID.load(Ordering::Relaxed) {
        return;
    }
    if let Place::Member(member) = project::place(folder) {
        match introduce(&member) {
            Ok(()) => SAID.store(true, Ordering::Relaxed),
            Err(e) => {
                let why = plain(&e.to_string());
                let _ = writeln!(
                    io::stderr(),
                    "keelboard: the board doesn't know the project's name yet: {why}"
                );
            }
        }
    }
}
