//! The Claude Code plugin in `plugin/` (ADR-0018): its files name each other, its texts stay small, and the
//! line of its hook does no harm where the program is missing or older. `claude plugin validate` isn't in CI:
//! run it by hand.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

#[path = "common/agents.rs"]
mod agents;
use agents::mode;
#[path = "common/serving.rs"]
mod serving;
#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;

fn text(path: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

fn json_in(path: &str) -> Value {
    serde_json::from_str(&text(path)).unwrap()
}

fn hook() -> Value {
    let hooks = json_in("plugin/hooks/hooks.json");
    let on = &hooks["hooks"]["PreToolUse"][0];
    assert_eq!(on["matcher"], "AskUserQuestion");
    on["hooks"][0].clone()
}

#[test]
fn the_marketplace_leads_to_the_plugin_and_its_parts() {
    let entry = json_in(".claude-plugin/marketplace.json")["plugins"][0].clone();
    assert_eq!(
        (&entry["name"], &entry["source"]),
        (&json!("keelboard"), &json!("./plugin"))
    );
    assert_eq!(
        json_in("plugin/.claude-plugin/plugin.json")["name"],
        "keelboard"
    );
    let server = json_in("plugin/.mcp.json")["mcpServers"]["keelboard"].clone();
    // Claude Code starts one server for the same command, so `claude mcp add` beside the plugin does no harm.
    assert_eq!(server, json!({ "command": "keelboard", "args": ["mcp"] }));
}

/// Every session pays for the description, and one that uses the skill for the rest.
#[test]
fn the_texts_are_small_and_say_who_answers() {
    let skill = text("plugin/skills/ask/SKILL.md");
    let (head, body) = skill
        .strip_prefix("---\n")
        .unwrap()
        .split_once("\n---\n")
        .unwrap();
    assert!(head.len() < 200, "{} bytes", head.len());
    assert!(body.len() < 2000, "{} bytes", body.len());
    assert!(body.contains("**Only the owner answers.**"));
}

#[test]
fn the_hook_notices_the_end_of_the_session_and_has_time_to_take_the_asks_back() {
    let hook = hook();
    let command = hook["command"].as_str().unwrap();
    // With a shell in between it wouldn't notice the end of Claude Code.
    assert!(command.contains("; exec keelboard hook ask-user-question "));
    let wait = command
        .split("--wait ")
        .nth(1)
        .unwrap()
        .strip_suffix('m')
        .unwrap();
    let wait: u64 = wait.parse::<u64>().unwrap() * 60;
    assert!(wait + 60 <= hook["timeout"].as_u64().unwrap());
    assert!(text("plugin/skills/ask/SKILL.md").contains(&format!("{} minutes", wait / 60)));
}

#[test]
fn without_the_program_or_with_an_older_one_the_chat_asks_and_no_error_shows() {
    let dir = temp_dir();
    let line = hook()["command"].as_str().unwrap().to_owned();
    let run = || -> Output {
        let mut shell = Command::new("/bin/sh");
        let shell = shell.args(["-c", &line]).env_clear().env("PATH", &dir);
        shell.stdin(Stdio::null()).output().unwrap()
    };
    // Standard error with exit code 0 goes to Claude Code's debug log only.
    let left = |out: Output| {
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains("the chat asks: no keelboard program"), "{err}");
        (out.status.code(), out.stdout.len())
    };
    assert_eq!(left(run()), (Some(0), 0), "no program");
    let program = dir.join("keelboard");
    fs::write(&program, "#!/bin/sh\necho 'unknown command' >&2\nexit 2\n").unwrap();
    mode(&program, 0o755);
    assert_eq!(left(run()), (Some(0), 0), "an older program");
    fs::remove_file(&program).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_keelboard"), &program).unwrap();
    let out = run();
    assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.contains("the chat asks"),
        "this one knows the command: {err}"
    );
    fs::remove_dir_all(dir).unwrap();
}
