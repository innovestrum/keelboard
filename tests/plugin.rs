//! The Claude Code plugin in `plugin/` (ADR-0018): its files name each other, its texts stay small, and the
//! line of its hook does no harm where the program is missing or older. `claude plugin validate` isn't in CI:
//! run it by hand.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{json, Value};

#[path = "common/agents.rs"]
mod agents;
use agents::mode;
#[path = "common/serving.rs"]
mod serving;
#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;

const PROJECT: &str = "/work/Garden \"Shop\"";

fn root(path: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn text(path: &str) -> String {
    fs::read_to_string(root(path)).unwrap()
}

fn json_in(path: &str) -> Value {
    serde_json::from_str(&text(path)).unwrap()
}

/// The one hook on `event`.
fn hook(event: &str) -> Value {
    let hooks = json_in("plugin/hooks/hooks.json");
    hooks["hooks"][event][0]["hooks"][0].clone()
}

/// Each hook but the one that waits.
const SHORT: [(&str, &str); 5] = [
    ("SessionStart", "start-board"),
    ("PreToolUse", "say-where"),
    ("PostToolUse", "chat-went-on"),
    ("Stop", "chat-went-on"),
    ("Interrupt", "chat-went-on"),
];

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
    let env = json!({ "CLAUDE_PROJECT_DIR": "${CLAUDE_PROJECT_DIR}" });
    let args = json!(["${CLAUDE_PLUGIN_ROOT}/run.sh", "mcp"]);
    assert_eq!(server, json!({ "command": "sh", "args": args, "env": env }));
    let hooks = json_in("plugin/hooks/hooks.json")["hooks"].clone();
    for on in ["PreToolUse", "PermissionRequest", "PostToolUse"] {
        assert_eq!(hooks[on][0]["matcher"], "AskUserQuestion");
    }
    for on in ["PreToolUse", "PermissionRequest"] {
        // Where the line can't run, such as in PowerShell, the question would be refused without it.
        assert_eq!(hook(on)["onFailure"], "continue", "{on}");
    }
    for (on, name) in SHORT {
        let line = hook(on)["command"].as_str().unwrap().to_owned();
        let expected = format!("exec sh \"${{CLAUDE_PLUGIN_ROOT}}/run.sh\" hook {name}");
        assert_eq!(line, expected, "{on}");
    }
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
    let hook = hook("PermissionRequest");
    let command = hook["command"].as_str().unwrap();
    // With a shell in between it wouldn't notice the end of Claude Code.
    let (_, wait) = command
        .split_once("/run.sh\" hook ask-user-question --wait ")
        .unwrap();
    let hours: u64 = wait.strip_suffix('h').unwrap().parse().unwrap();
    assert!(hours * 3600 + 60 <= hook["timeout"].as_u64().unwrap());
    assert!(text("plugin/skills/ask/SKILL.md").contains(&format!("{hours} hours")));
}

/// 15 s for its asks, the last of which takes up to three calls of 5 s. What Claude reads comes after them.
#[test]
fn the_hook_after_the_tool_has_time_for_a_slow_board() {
    for on in ["PostToolUse", "Stop", "Interrupt"] {
        assert!(hook(on)["timeout"].as_u64().unwrap() > 15 + 3 * 5, "{on}");
    }
}

#[test]
fn without_the_program_or_with_an_older_one_only_the_chat_has_the_question_and_no_error_shows() {
    let dir = temp_dir();
    let program = dir.join("keelboard");
    let run = |event: &str| {
        let line = hook(event)["command"].as_str().unwrap().to_owned();
        let mut shell = Command::new("/bin/sh");
        let shell = shell.args(["-c", &line]).env_clear().env("HOME", &dir);
        let path = format!("{}:/bin", dir.display());
        let shell = shell.env("PATH", path).env("CLAUDE_PROJECT_DIR", PROJECT);
        let shell = shell.env("CLAUDE_PLUGIN_ROOT", root("plugin"));
        let out = shell.stdin(Stdio::null()).output().unwrap();
        // Standard error with exit code 0 goes to Claude Code's debug log only.
        assert_eq!(
            (out.status.code(), out.stdout.len()),
            (Some(0), 0),
            "{event}"
        );
        String::from_utf8(out.stderr).unwrap()
    };
    let older = "#!/bin/sh\necho 'unknown command' >&2\nexit 2\n";
    let this = "#!/bin/sh\n[ $2 = --help ] && echo hook start-board hook say-where hook ask-user-question hook chat-went-on && exit\necho \"$KEELBOARD_PROJECT_DIR\" >&2\n";
    for event in ["PermissionRequest"]
        .into_iter()
        .chain(SHORT.map(|(on, _)| on))
    {
        assert!(run(event).contains("no program here"), "none at all");
        fs::write(&program, older).unwrap();
        mode(&program, 0o755);
        assert!(run(event).contains("no program here"), "an older one");
        // From before there were connections: it would ask on whatever board has port 8080.
        fs::write(
            &program,
            "#!/bin/sh\necho 'hook say-where hook ask-user-question hook chat-went-on'\n",
        )
        .unwrap();
        assert!(
            run(event).contains("no program here"),
            "an older one with hooks"
        );
        let ours = dir.join(".local/bin/keelboard");
        fs::create_dir_all(ours.parent().unwrap()).unwrap();
        fs::write(&ours, this).unwrap();
        mode(&ours, 0o755);
        assert_eq!(run(event), format!("{PROJECT}\n"), "the new one behind it");
        fs::remove_file(ours).unwrap();
        fs::write(&program, this).unwrap();
        assert_eq!(run(event), format!("{PROJECT}\n"));
        fs::remove_file(&program).unwrap();
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_keelboard"), &program).unwrap();
        // It knows the command, and has no hook's JSON. This one takes nothing from it.
        let said = run(event);
        let is_start = event == "SessionStart";
        assert!(
            said.contains("isn't the JSON of a hook") != is_start,
            "{said}"
        );
        fs::remove_file(&program).unwrap();
    }
    fs::remove_dir_all(dir).unwrap();
}
