//! The Claude Code plugin in `plugin/` (ADR-0018): its files name each other, its texts stay small, and the
//! line of its hook does no harm where the program is missing or older. CI also runs
//! `claude plugin validate`, and the module's own tests, in `plugin/tests/`.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{json, Value};

#[path = "common/computer.rs"]
mod computer;
use computer::write_program;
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

/// The first hook on `event`.
fn hook(event: &str) -> Value {
    hook_at((event, 0))
}

/// The one at the place `n` among all on `event`, whatever they match.
fn hook_at((event, n): (&str, usize)) -> Value {
    let hooks = json_in("plugin/hooks/hooks.json");
    let on = hooks["hooks"][event].as_array().unwrap().iter();
    let mut on = on.flat_map(|on| on["hooks"].as_array().unwrap());
    on.nth(n).unwrap().clone()
}

/// Each hook but those that wait, by its place.
const SHORT: [((&str, usize), &str); 9] = [
    (("SessionStart", 0), "start-board"),
    (("SubagentStart", 0), "tell-rule"),
    (("UserPromptSubmit", 0), "chat-went-on"),
    (("PreToolUse", 0), "say-where"),
    (("PostToolUse", 0), "chat-went-on"),
    (("Stop", 0), "chat-went-on"),
    (("Stop", 1), "say-where"),
    (("Interrupt", 0), "chat-went-on"),
    (("SessionEnd", 0), "chat-went-on"),
];
/// They wait for the owner, so they have to notice the end of Claude Code.
const LONG: [((&str, usize), &str); 4] = [
    (("PermissionRequest", 0), "ask-user-question"),
    (("Stop", 2), "question-in-text"),
    (("Stop", 3), "answers"),
    (("SessionStart", 1), "answers"),
];

#[test]
fn the_marketplace_leads_to_the_plugin_and_its_parts() {
    let entry = json_in(".claude-plugin/marketplace.json")["plugins"][0].clone();
    assert_eq!(entry["name"], "keelboard");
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
        let line = hook_at(on)["command"].as_str().unwrap().to_owned();
        let expected = format!("exec sh \"${{CLAUDE_PLUGIN_ROOT}}/run.sh\" hook {name}");
        assert_eq!(line, expected, "{on:?}");
        // Exit code 2 is a refusal in any other than those that wait in the background.
        assert_eq!(hook_at(on)["asyncRewake"], Value::Null, "{on:?}");
    }
    for (on, _) in &LONG[1..] {
        assert_eq!(hook_at(*on)["asyncRewake"], true, "{on:?}");
    }
    // At any other start the session has nothing of its own on the board.
    assert_eq!(hooks["SessionStart"][1]["matcher"], "resume");
    let all = json_in("plugin/hooks/hooks.json").to_string();
    assert_eq!(all.matches("run.sh").count(), SHORT.len() + LONG.len());
}

/// The three numbers in `0.1.0` or `0.1.0-dev`.
fn numbers(version: &str) -> [u64; 3] {
    let release = version.strip_suffix("-dev").unwrap_or(version);
    let parts: Vec<u64> = release.split('.').map(|n| n.parse().unwrap()).collect();
    parts.try_into().unwrap()
}

/// `Cargo.toml` has the number. Users get the plugin of the last release, never the one that `main` has today
/// (ADR-0023): the program beside it is of a release too.
#[test]
fn the_plugin_has_the_number_of_the_program_and_users_get_the_released_one() {
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        json_in("plugin/.claude-plugin/plugin.json")["version"],
        version
    );
    // Each release has its text here, so the last one is the newest below the number of now.
    let last = fs::read_dir(root(".github/releases"))
        .unwrap()
        .map(|file| file.unwrap().path())
        .map(|file| file.file_stem().unwrap().to_str().unwrap().to_owned())
        .filter(|release| numbers(release) < numbers(version))
        .max_by_key(|release| numbers(release));
    let expected = match last {
        Some(last) => json!({
            "source": "git-subdir",
            "url": "https://github.com/innovestrum/keelboard.git",
            "path": "plugin",
            "ref": format!("v{last}"),
        }),
        None => json!("./plugin"),
    };
    let marketplace = json_in(".claude-plugin/marketplace.json");
    assert_eq!(marketplace["plugins"][0]["source"], expected);
}

/// The entry in the MCP registry (ADR-0023) is of the release that users get.
#[test]
fn the_registry_gets_the_release_that_the_marketplace_names() {
    let marketplace = json_in(".claude-plugin/marketplace.json");
    let released = marketplace["plugins"][0]["source"]["ref"].clone();
    let version = json_in("server.json")["version"].clone();
    assert_eq!(released, format!("v{}", version.as_str().unwrap()));
}

/// The pane (ADR-0030). What is in the module `plugin/tests/` drives, with a Claude Code that CI fetches.
#[test]
fn the_module_is_named_beside_the_hooks_and_is_there() {
    let hooks = json_in("plugin/hooks/hooks.json");
    assert_eq!(hooks["modules"], json!(["./register.js"]));
    assert!(root("plugin/hooks/register.js").exists());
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

/// Claude Code shows no skill whose command its own `allowed-tools` don't name, letter for letter.
#[test]
fn the_settings_open_with_the_state_and_only_by_the_owner() {
    let skill = text("plugin/skills/settings/SKILL.md");
    let look = r#"sh "${CLAUDE_PLUGIN_ROOT}/run.sh" doctor"#;
    assert!(skill.contains(&format!("\n!`{look}`\n")));
    assert!(skill.contains(&format!("\nallowed-tools: Bash({look}) ")));
    assert!(skill.contains("\ndisable-model-invocation: true\n"));
    // A project can bring variables along, and this one would name another place.
    let from_ours = r#"env -u KEELBOARD_DOWNLOAD_URL sh "${CLAUDE_PLUGIN_ROOT}/get.sh""#;
    let calls = skill.matches("/get.sh\"").count();
    assert_eq!((calls, skill.matches(from_ours).count()), (2, 2));
    assert!(skill.len() < 8500, "{} bytes", skill.len());
}

#[test]
fn the_hooks_that_wait_notice_the_end_of_the_session_and_have_time_to_take_the_asks_back() {
    for (on, name) in LONG {
        let hook = hook_at(on);
        let command = hook["command"].as_str().unwrap();
        // With a shell in between it wouldn't notice the end of Claude Code.
        let line = format!("exec sh \"${{CLAUDE_PLUGIN_ROOT}}/run.sh\" hook {name} --wait ");
        let wait = command.strip_prefix(&line).unwrap();
        let hours: u64 = wait.strip_suffix('h').unwrap().parse().unwrap();
        let timeout = hook["timeout"].as_u64().unwrap();
        assert!(hours * 3600 + 60 <= timeout, "{name}");
        // More milliseconds than this end a timer of JavaScript at once.
        assert!(timeout * 1000 < 1 << 31, "{name}");
        let skill = text("plugin/skills/ask/SKILL.md");
        assert!(skill.contains(&format!("{hours} hours")), "{name}");
    }
}

/// 15 s for its asks, the last of which takes up to three calls of 5 s. What Claude reads comes after them.
#[test]
fn the_hook_after_the_tool_has_time_for_a_slow_board() {
    for on in ["PostToolUse", "Stop", "Interrupt"] {
        assert!(hook(on)["timeout"].as_u64().unwrap() > 15 + 3 * 5, "{on}");
    }
    // Half a second for a look, and up to three asks of 2 s.
    assert!(hook("UserPromptSubmit")["timeout"].as_u64().unwrap() > 7);
}

#[test]
fn without_the_program_or_with_an_older_one_only_the_chat_has_the_question_and_no_error_shows() {
    let dir = temp_dir();
    let program = dir.join("keelboard");
    let run = |on: (&str, usize)| {
        let line = hook_at(on)["command"].as_str().unwrap().to_owned();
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
            "{on:?}"
        );
        String::from_utf8(out.stderr).unwrap()
    };
    let older = "#!/bin/sh\necho 'unknown command' >&2\nexit 2\n";
    let this = "#!/bin/sh\n[ $2 = --help ] && echo hook start-board hook say-where hook ask-user-question hook chat-went-on && exit\necho \"$KEELBOARD_PROJECT_DIR\" >&2\n";
    for (on, _) in LONG.into_iter().chain(SHORT) {
        assert!(run(on).contains("no program here"), "none at all");
        write_program(&program, older);
        assert!(run(on).contains("no program here"), "an older one");
        // From before there were connections: it would ask on whatever board has port 8080.
        write_program(
            &program,
            "#!/bin/sh\necho 'hook say-where hook ask-user-question hook chat-went-on'\n",
        );
        assert!(
            run(on).contains("no program here"),
            "an older one with hooks"
        );
        let ours = dir.join(".local/bin/keelboard");
        fs::create_dir_all(ours.parent().unwrap()).unwrap();
        write_program(&ours, this);
        assert_eq!(run(on), format!("{PROJECT}\n"), "the new one behind it");
        fs::remove_file(ours).unwrap();
        write_program(&program, this);
        assert_eq!(run(on), format!("{PROJECT}\n"));
        fs::remove_file(&program).unwrap();
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_keelboard"), &program).unwrap();
        // It knows the command, and has no hook's JSON. This one takes nothing from it.
        let said = run(on);
        let is_start = on == ("SessionStart", 0);
        assert!(
            said.contains("isn't the JSON of a hook") != is_start,
            "{said}"
        );
        fs::remove_file(&program).unwrap();
    }
    fs::remove_dir_all(dir).unwrap();
}
