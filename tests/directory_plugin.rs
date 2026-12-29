//! The plugin for Claude's plugin directory (ADR-0033) on a computer without the program, or with one that is too old: its
//! own lines tell the user once how to install it, and nothing asks the network. That its files are those of `plugin/`, and
//! that none of them fetches: `.github/scripts/test_directory_plugin.py`.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

#[path = "common/computer.rs"]
mod computer;
#[path = "common/temp.rs"]
mod temp;
use computer::{given, is_there, question, send, write_program, Home};
use temp::temp_dir;

const PLUGIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/directory-plugin");
const LINE: &str = include_str!("../directory-plugin/install.txt");
/// What could ask the network. Each notes that it was called.
const ASKING: [&str; 7] = ["curl", "wget", "git", "npm", "npx", "cargo", "brew"];

/// A computer with the plugin and nothing of keelboard's.
struct Fresh(Home);

impl Fresh {
    fn new() -> Self {
        Self::in_home(fs::canonicalize(temp_dir()).unwrap())
    }

    fn in_home(folder: PathBuf) -> Self {
        let new = Fresh(Home(folder));
        for name in ASKING {
            let note = "#!/bin/sh\necho \"$0 $*\" >>\"$HOME/asked\"\nexit 1\n";
            new.write(&format!("bin/{name}"), note);
        }
        new
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0 .0.join(path)
    }

    fn write(&self, path: &str, text: &str) {
        fs::create_dir_all(self.at(path).parent().unwrap()).unwrap();
        write_program(&self.at(path), text);
    }

    /// The first line of the plugin on `event`, as Claude Code runs it.
    fn hook(&self, folder: &Path, event: &str) -> Command {
        let mut hook = self.0.hook_of(PLUGIN, folder, event);
        let path = format!("{}:/usr/bin:/bin", self.at("bin").display());
        hook.env("PATH", path)
            .env("CLAUDE_PLUGIN_DATA", self.at("plugin data"));
        hook
    }

    /// What the user sees when a session opens.
    fn opens(&self, folder: &Path) -> Option<String> {
        let (said, _) = given(self.hook(folder, "SessionStart"), "{}");
        said["systemMessage"].as_str().map(str::to_owned)
    }

    /// As the module asks for what the pane beside the chat shows.
    fn pane(&self, folder: &Path) -> Command {
        let run = format!("{PLUGIN}/run.sh");
        let mut pane = self.0.command(folder, "/bin/sh", &[&run, "hook", "pane"]);
        let path = format!("{}:/usr/bin:/bin", self.at("bin").display());
        pane.env("PATH", path)
            .env("CLAUDE_PLUGIN_DATA", self.at("plugin data"));
        pane
    }

    /// What of the program is missing, by the pane.
    fn missing(&self, folder: &Path) -> Value {
        given(self.pane(folder), "").0["missing"].take()
    }

    fn asked_nobody(&self) {
        let asked = fs::read_to_string(self.at("asked")).unwrap_or_default();
        assert_eq!(asked, "");
    }
}

/// Below the reason, in a line of its own, so that it can be copied.
fn has_the_line(told: &str) -> bool {
    told.lines().last() == Some(LINE.trim_end()) && told.lines().count() == 2
}

#[test]
fn without_a_program_it_says_once_how_to_install_it_and_then_the_board_is_there() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    let told = new.opens(&shop).unwrap();
    assert!(
        told.starts_with(
            "keelboard: its program isn't on this computer yet, so questions are in the chat only."
        ),
        "{told}"
    );
    assert!(has_the_line(&told), "{told}");
    assert_eq!(new.opens(&shop), None, "a second time");
    assert_eq!(new.opens(&new.0.folder("cafe")), None, "in another project");
    // As without the plugin.
    for event in [
        "SubagentStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PermissionRequest",
        "PostToolUse",
        "Stop",
        "Interrupt",
        "SessionEnd",
    ] {
        let hook = new.hook(&shop, event);
        assert_eq!(given(hook, &question(event)).0, Value::Null, "{event}");
    }
    // Without the program its server has no tools, and Claude Code doesn't mark it as failed.
    let mut server = new
        .0
        .command(&shop, "/bin/sh", &[&format!("{PLUGIN}/run.sh"), "mcp"]);
    server.env("PATH", format!("{}:/usr/bin:/bin", new.at("bin").display()));
    let said = given(server, "{\"id\": 1, \"method\": \"initialize\"}\n").0;
    assert_eq!(said["result"]["serverInfo"]["name"], "keelboard");
    new.asked_nobody();
    for made in [".local", ".keelboard"] {
        assert!(!new.at(made).exists(), "{made}");
    }

    // The user has run the line.
    fs::create_dir_all(new.at(".local/bin")).unwrap();
    let program = env!("CARGO_BIN_EXE_keelboard");
    symlink(program, new.at(".local/bin/keelboard")).unwrap();
    let told = new.opens(&shop).unwrap();
    let port = told.split("127.0.0.1:").nth(1).unwrap();
    let port = port[..port.find('.').unwrap()].parse().unwrap();
    assert!(is_there(port), "{told}");
    let asking = new.hook(&shop, "PreToolUse");
    let (said, _) = given(asking, &question("PreToolUse"));
    assert!(said.to_string().contains("Also on the board: "), "{said}");
}

#[test]
fn a_program_that_is_too_old_is_named_once_and_left() {
    let older = "#!/bin/sh\necho 'unknown command' >&2\nexit 2\n";
    for path in ["bin/keelboard", ".local/bin/keelboard"] {
        // The path goes into JSON.
        let parent = fs::canonicalize(temp_dir()).unwrap();
        let new = Fresh::in_home(parent.join("a \"quote\", a %s and \\"));
        let shop = new.0.folder("shop");
        new.write(path, older);
        let told = new.opens(&shop).unwrap();
        let named = format!("keelboard: {} is too old for", new.at(path).display());
        assert!(told.starts_with(&named) && has_the_line(&told), "{told}");
        assert!(!told.contains("/keelboard:settings"), "{told}");
        let missing = new.missing(&shop);
        assert_eq!(missing["old"], new.at(path).to_str().unwrap());
        assert_eq!(missing["hasBoard"], false);
        assert_eq!(new.opens(&shop), None, "a second time");
        assert_eq!(fs::read_to_string(new.at(path)).unwrap(), older);
        new.asked_nobody();
        drop(new);
        fs::remove_dir_all(parent).unwrap();
    }
}

/// The line would put the new program in the old one's place, untried on what that board has.
#[test]
fn where_there_is_a_board_an_old_program_leads_to_the_settings_first() {
    // Without data here, as with a board in Docker from the start, `keelboard upgrade` would refuse. So it would with a
    // program that is elsewhere or only a link.
    for (program, board, leads_there) in [
        (".local/bin/keelboard", ".keelboard/_board/data", true),
        (".local/bin/keelboard", ".keelboard/_board", false),
        ("bin/keelboard", ".keelboard/_board/data", false),
        ("a link", ".keelboard/_board/data", false),
    ] {
        let new = Fresh::new();
        let shop = new.0.folder("shop");
        new.write(program, "#!/bin/sh\nexit 2\n");
        if program == "a link" {
            fs::create_dir_all(new.at(".local/bin")).unwrap();
            symlink(new.at(program), new.at(".local/bin/keelboard")).unwrap();
        }
        fs::create_dir_all(new.at(board)).unwrap();
        let told = new.opens(&shop).unwrap();
        assert!(has_the_line(&told), "{told}");
        let said = told.contains("/keelboard:settings");
        assert_eq!(said, leads_there, "{program}, {board}: {told}");
        assert_eq!(new.missing(&shop)["hasBoard"], leads_there, "{program}");
    }
}

/// In each session: that it was closed is for the module to know. And the line in the chat isn't used up by it.
#[test]
fn the_pane_gets_the_line_and_where_it_is_explained() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    let page =
        "https://github.com/innovestrum/keelboard/tree/main/directory-plugin#install-the-program";
    let all = json!({ "line": LINE.trim_end(), "page": page, "old": "", "hasBoard": false });
    assert_eq!(new.missing(&shop), all);
    assert!(new.opens(&shop).is_some());
    assert_eq!(new.missing(&shop), all);
    let readme = fs::read_to_string(format!("{PLUGIN}/README.md")).unwrap();
    assert!(readme.contains("\n## Install the program\n"));
    new.asked_nobody();

    for (name, value) in [
        ("CLAUDE_CODE_SESSION_ATTENDED", "0"),
        ("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
        ("CLAUDE_CODE_REMOTE", "true"),
        ("CLAUDE_JOB_DIR", "/x"),
        ("KEELBOARD_PANE", "off"),
    ] {
        let mut pane = new.pane(&shop);
        pane.env(name, value);
        assert_eq!(given(pane, "").0, Value::Null, "{name}");
    }
}

/// Somebody who was told that there is none may have an old one later.
#[test]
fn that_there_is_none_does_not_keep_it_from_saying_that_one_is_too_old() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    assert!(new.opens(&shop).unwrap().contains("isn't on this computer"));
    // A link that leads nowhere is no program either.
    fs::create_dir_all(new.at(".local/bin")).unwrap();
    symlink("/nowhere", new.at(".local/bin/keelboard")).unwrap();
    assert!(new.opens(&shop).unwrap().contains("is too old for"));
    assert_eq!(new.opens(&shop), None);
}

#[test]
fn of_several_sessions_at_once_one_says_it() {
    for _ in 0..10 {
        let new = Fresh::new();
        let shop = new.0.folder("shop");
        let opened = [(); 8].map(|()| send(new.hook(&shop, "SessionStart"), "{}"));
        let said = opened.map(|hook| hook.wait_with_output().unwrap());
        assert!(said.iter().all(|output| output.status.success()));
        let told = said.iter().filter(|output| !output.stdout.is_empty());
        assert_eq!(told.count(), 1);
    }
}

#[test]
fn with_nobody_at_the_session_the_line_is_not_used_up() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    for (name, value) in [
        ("CLAUDE_CODE_SESSION_ATTENDED", "0"),
        ("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
        ("CLAUDE_CODE_REMOTE", "true"),
    ] {
        let mut hook = new.hook(&shop, "SessionStart");
        hook.env(name, value);
        assert_eq!(given(hook, "{}").0, Value::Null, "{name}");
    }
    assert!(new.opens(&shop).is_some());
}

/// Nothing can be remembered there, so it would be said in each session.
#[test]
fn a_folder_that_cannot_be_written_is_no_error_and_no_line() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    fs::File::create(new.at("plugin data"))
        .unwrap()
        .write_all(b"a file")
        .unwrap();
    assert_eq!(new.opens(&shop), None);
}
