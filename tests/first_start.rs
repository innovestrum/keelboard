//! The first start on a computer without the program (ADR-0023): the plugin's own lines, its `get.sh` with the
//! checksums of this test, and a stand-in for `curl` that has the release in a folder. `get.sh` with the real curl: `.github/scripts/test_get.py`.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::Value;

#[path = "common/computer.rs"]
mod computer;
#[path = "common/temp.rs"]
mod temp;
use computer::{given, is_there, question, send, write_program, Home, PLUGIN};
use temp::temp_dir;

/// The release that the plugin names, never the newest.
const PLACE: &str = concat!(
    "https://github.com/innovestrum/keelboard/releases/download/v",
    env!("CARGO_PKG_VERSION")
);

/// Notes each address, waits while `hold` is there, 10 s at most, and has what is in `release`. A hook that waited
/// for it would find the program there, and the test fails.
const CURL: &str = r#"#!/bin/sh
while [ $# -gt 0 ]; do
    case "$1" in
    -o) to=$2; shift ;;
    -w) code=yes; shift ;;
    https://*) url=$1 ;;
    esac
    shift
done
echo "$url" >>"$HOME/asked"
n=0; while [ -e "$HOME/hold" ] && [ $((n += 1)) -lt 200 ]; do sleep 0.05; done
file="$HOME/release/${url##*/}"
[ "$to" != - ] || to=/dev/stdout
if [ -e "$HOME/offline" ]; then status=000; elif [ -e "$file" ]; then status=200; cat "$file" >"$to"; else status=404; fi
[ -z "$code" ] || printf '\n%s' $status
[ $status = 200 ]
"#;

/// A computer with the plugin and `curl`, and nothing of keelboard's.
struct Fresh(Home);

impl Fresh {
    fn new() -> Self {
        Self::in_home(fs::canonicalize(temp_dir()).unwrap())
    }

    fn in_home(folder: PathBuf) -> Self {
        fs::create_dir_all(folder.join("bin")).unwrap();
        let new = Fresh(Home(folder));
        new.write("bin/curl", CURL);
        new.plugin();
        new
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0 .0.join(path)
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.at(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        write_program(&file, text);
    }

    /// The plugin, naming a program for each kind of computer that starts the one that is tested.
    fn plugin(&self) {
        let program = format!(
            "#!/bin/sh\nexec '{}' \"$@\"\n",
            env!("CARGO_BIN_EXE_keelboard")
        );
        for kind in [
            "Darwin-arm64",
            "Darwin-x86_64",
            "Linux-x86_64",
            "Linux-aarch64",
        ] {
            self.write(&format!("made/keelboard-{kind}"), &program);
        }
        self.write("made/LICENSES.txt", "licences");
        self.run(&format!("cp -R '{PLUGIN}' plugin"));
        let version = env!("CARGO_PKG_VERSION");
        self.run(&format!(
            "cd made && {{ echo '{version}  version'; sha256sum * || shasum -a 256 *; }} >../plugin/program.txt"
        ));
    }

    /// Makes that release public.
    fn release(&self) {
        self.run("rm -rf release && cp -R made release");
    }

    fn run(&self, line: &str) {
        let mut shell = self.0.command(&self.0 .0, "/bin/sh", &["-c", line]);
        assert!(shell.status().unwrap().success(), "{line}");
    }

    fn with_plugin(&self, mut command: Command) -> Command {
        let path = format!("{}:/usr/bin:/bin", self.at("bin").display());
        command
            .env("PATH", path)
            .env("CLAUDE_PLUGIN_ROOT", self.at("plugin"))
            .env("CLAUDE_PLUGIN_DATA", self.at("plugin data"));
        command
    }

    fn opened(&self, folder: &Path) -> Command {
        self.with_plugin(self.0.hook(folder, "SessionStart"))
    }

    /// Opens Claude Code in `folder`, which shows nothing and waits for nothing.
    fn open(&self, folder: &Path) {
        assert_eq!(given(self.opened(folder), "{}").0, Value::Null);
    }

    fn writes(&self, folder: &Path) -> Command {
        let hooks = fs::read_to_string(format!("{PLUGIN}/hooks/hooks.json")).unwrap();
        let hooks: Value = serde_json::from_str(&hooks).unwrap();
        let line = &hooks["hooks"]["UserPromptSubmit"][0]["hooks"][1]["command"];
        let shell = ["-c", line.as_str().unwrap()];
        self.with_plugin(self.0.command(folder, "/bin/sh", &shell))
    }

    /// What the user sees above their message.
    fn sees(&self, folder: &Path) -> Option<String> {
        let (said, _) = given(self.writes(folder), "{}");
        said["systemMessage"].as_str().map(str::to_owned)
    }

    /// The same once the work in the background has come to something.
    fn is_told(&self, folder: &Path) -> String {
        until("a line for the user", || self.sees(folder))
    }

    fn asked(&self) -> Vec<String> {
        let asked = fs::read_to_string(self.at("asked")).unwrap_or_default();
        asked.lines().map(str::to_owned).collect()
    }

    fn an_hour_later(&self) {
        self.make_old("plugin data/tried");
    }

    fn make_old(&self, path: &str) {
        let touch = ["-t", "202001010000"];
        let mut touch = self.0.command(&self.0 .0, "/usr/bin/touch", &touch);
        touch.arg(self.at(path));
        assert!(touch.status().unwrap().success());
    }

    fn program(&self) -> PathBuf {
        self.at(".local/bin/keelboard")
    }
}

fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < end, "{what} didn't come");
        sleep(Duration::from_millis(20));
    }
}

/// Lets the board choose its port, as the first one on a computer does.
#[test]
fn the_first_session_gets_the_program_behind_its_back_and_has_the_board() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    new.release();
    new.write("hold", "");
    let mut opened = new.opened(&shop);
    // A repository can bring variables for Claude Code along.
    opened.env("KEELBOARD_DOWNLOAD_URL", "https://example.org");
    assert_eq!(given(opened, "{}").0, Value::Null);
    // The hook has ended and nothing has come yet: nobody was held up.
    until("a download", || new.asked().first().cloned());
    assert_eq!(new.sees(&shop), None);
    assert!(!new.program().exists());

    fs::remove_file(new.at("hold")).unwrap();
    let told = new.is_told(&shop);
    assert!(
        told.starts_with("keelboard: fetched its program into ~/.local/bin, the licences beside it; from now on Claude's questions"),
        "{told}"
    );
    let port = told.split("127.0.0.1:").nth(1).unwrap();
    let port = port[..port.find('.').unwrap()].parse().unwrap();
    assert!(is_there(port), "{told}");
    let texts = new.at(".local/bin/keelboard-LICENSES.txt");
    assert_eq!(fs::read_to_string(texts).unwrap(), "licences");
    let asked = new.asked();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked.iter().all(|url| url.starts_with(PLACE)), "{asked:?}");
    assert_eq!(new.sees(&shop), None, "a second time");

    // The same session: its next question is on the board.
    let asking = new.with_plugin(new.0.hook(&shop, "PreToolUse"));
    let (said, _) = given(asking, &question("PreToolUse"));
    assert!(said.to_string().contains("Also on the board: "), "{said}");
}

#[test]
fn two_sessions_at_once_get_it_once_and_one_of_them_says_so() {
    let new = Fresh::new();
    let (shop, cafe) = (new.0.folder("shop"), new.0.folder("cafe"));
    new.release();
    // This computer had a board before.
    let port = new.0.board();
    new.0.well(&new.0 .0, &["stop"]);
    // On Ubuntu 26.04 two that come at the same moment both hear that they have made the folder.
    new.write("bin/mkdir", "#!/bin/sh\nexec /bin/mkdir -p \"$@\"\n");
    new.write("hold", "");
    let opened = [&shop, &cafe, &shop, &cafe].map(|folder| send(new.opened(folder), "{}"));
    for hook in opened {
        assert!(hook.wait_with_output().unwrap().status.success());
    }
    fs::remove_file(new.at("hold")).unwrap();
    let told = new.is_told(&shop);
    let ends = format!(
        "the licences beside it; the board for all your projects is at http://127.0.0.1:{port}"
    );
    assert!(told.ends_with(&ends) && is_there(port), "{told}");
    assert_eq!(new.sees(&cafe), None);
    assert_eq!(new.asked().len(), 2, "{:?}", new.asked());
}

#[test]
fn an_old_try_is_followed_by_one_new_one_however_many_sessions_open() {
    // A version before left a folder.
    for left in ["touch", "mkdir"] {
        let new = Fresh::new();
        let shop = new.0.folder("shop");
        // Time for all of them to see that it is old, before one does something about it.
        let find = "#!/bin/sh\n/usr/bin/find \"$@\"\nexec sleep 0.3\n";
        new.write("bin/find", find);
        let leave = format!("mkdir 'plugin data' && {left} 'plugin data/tried'");
        let mut leave = new.0.command(&new.0 .0, "/bin/sh", &["-c", &leave]);
        assert!(leave.status().unwrap().success());
        new.an_hour_later();
        let opened = [(); 4].map(|()| send(new.opened(&shop), "{}"));
        for hook in opened {
            assert!(hook.wait_with_output().unwrap().status.success());
        }
        new.is_told(&shop);
        // Another one would ask within a few milliseconds.
        sleep(Duration::from_millis(500));
        assert_eq!(new.asked().len(), 1, "{left}");
        new.open(&shop);
        sleep(Duration::from_millis(500));
        assert_eq!(new.asked().len(), 1, "{left}, within the hour");
    }
}

/// One that was killed while it looked whether the last try is old enough.
#[test]
fn a_turn_that_nobody_ended_counts_for_nothing_after_an_hour() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    new.write("plugin data/turn", "");
    new.open(&shop);
    sleep(Duration::from_millis(500));
    assert_eq!(new.asked(), [""; 0]);
    new.make_old("plugin data/turn");
    new.open(&shop);
    new.is_told(&shop);
    assert_eq!(new.asked().len(), 1);
}

/// The first session is in no project, and the second one is there before the program.
#[test]
fn a_session_in_the_home_folder_brings_the_board_for_the_others() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    new.release();
    // Only so that no other test takes its port. It is off.
    new.0.board();
    new.0.well(&new.0 .0, &["stop"]);
    new.write("hold", "");
    new.open(&new.0 .0);
    new.open(&shop);
    // Meanwhile the user can read that it is on its way.
    let log = fs::read_to_string(new.at("plugin data/log")).unwrap();
    assert!(log.starts_with("Fetching the program, since "), "{log}");
    fs::remove_file(new.at("hold")).unwrap();
    let told = new.is_told(&shop);
    assert!(
        told.contains("; the board for all your projects is at http://127.0.0.1:"),
        "{told}"
    );
    let asking = new.with_plugin(new.0.hook(&shop, "PreToolUse"));
    let (said, _) = given(asking, &question("PreToolUse"));
    assert!(said.to_string().contains("Also on the board: "), "{said}");
}

#[test]
fn a_session_that_names_a_board_itself_gets_the_program_and_no_board() {
    for (name, value) in [
        ("KEELBOARD_URL", "http://127.0.0.1:1"),
        ("KEELBOARD_TOKEN_FILE", "/nowhere"),
    ] {
        let new = Fresh::new();
        let shop = new.0.folder("shop");
        new.release();
        let mut opened = new.opened(&shop);
        opened.env(name, value);
        assert_eq!(given(opened, "{}").0, Value::Null);
        let told = new.is_told(&shop);
        assert!(told.ends_with("the licences beside it"), "{name}: {told}");
        assert!(!new.at(".keelboard/_board").exists(), "{name}");
    }
}

#[test]
fn a_board_that_does_not_start_is_said_with_the_program() {
    let new = Fresh::new();
    new.release();
    let port = new.0.board();
    new.0.well(&new.0 .0, &["stop"]);
    let _taken = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    new.open(&new.0 .0);
    let told = new.is_told(&new.0 .0);
    assert!(
        told.contains("fetched its program") && told.contains("; the board didn't start, so"),
        "{told}"
    );
}

#[test]
fn a_program_that_comes_meanwhile_stays_and_is_no_failure() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    new.release();
    new.write("hold", "");
    new.open(&shop);
    until("a download", || new.asked().first().cloned());
    new.write(".local/bin/keelboard", "built here");
    fs::remove_file(new.at("hold")).unwrap();
    let log = || fs::read_to_string(new.at("plugin data/log")).unwrap();
    until("its end", || {
        log().contains("is there by now").then_some(())
    });
    // A line would be there within a few milliseconds.
    sleep(Duration::from_millis(500));
    assert_eq!(new.sees(&shop), None);
    let left = fs::read_to_string(new.program()).unwrap();
    assert_eq!(left, "built here");
}

#[test]
fn a_failure_is_said_once_and_tried_again_after_an_hour() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    new.0.board();
    new.open(&shop);
    let told = new.is_told(&shop);
    assert!(
        told.contains("there is no ready-made program") && told.contains("/keelboard:settings"),
        "{told}"
    );
    // As without the plugin.
    for event in ["PreToolUse", "PermissionRequest", "Stop"] {
        let hook = new.with_plugin(new.0.hook(&shop, event));
        assert_eq!(given(hook, &question(event)).0, Value::Null, "{event}");
    }
    new.open(&shop);
    assert_eq!(new.asked().len(), 1, "within the hour");

    let again = |tries: usize| {
        new.an_hour_later();
        new.open(&shop);
        until("another try", || (new.asked().len() == tries).then_some(()));
    };
    again(2);
    // It would be there within a few milliseconds.
    sleep(Duration::from_millis(500));
    assert_eq!(new.sees(&shop), None, "the same is no news");

    new.write("offline", "");
    again(3);
    let told = new.is_told(&shop);
    let reason = format!("The reason: {PLACE}/keelboard-");
    assert!(
        told.contains(&reason) && told.contains(" did not download. It tries again"),
        "{told}"
    );

    fs::remove_file(new.at("offline")).unwrap();
    new.release();
    new.write("release/LICENSES.txt", "others");
    again(5);
    let told = new.is_told(&shop);
    let version = env!("CARGO_PKG_VERSION");
    let reason = format!(
        "The reason: LICENSES.txt from {PLACE} is not the one of keelboard {version}. It tries"
    );
    assert!(told.contains(&reason), "{told}");
    assert!(!new.program().exists());

    new.release();
    again(7);
    assert!(new.is_told(&shop).contains("fetched its program"));
    assert!(new.program().exists());
}

#[test]
fn a_program_that_is_there_is_named_and_left() {
    // The path goes into JSON.
    let new = Fresh::in_home(
        fs::canonicalize(temp_dir())
            .unwrap()
            .join("a \"quote\" and \\"),
    );
    let shop = new.0.folder("shop");
    new.release();
    let older = "#!/bin/sh\necho 'unknown command' >&2\nexit 2\n";
    for path in ["bin/keelboard", ".local/bin/keelboard"] {
        new.write(path, older);
        new.open(&shop);
        let told = new.is_told(&shop);
        let named = format!("keelboard: {} is too old", new.at(path).display());
        assert!(told.starts_with(&named), "{told}");
        assert_eq!(fs::read_to_string(new.at(path)).unwrap(), older);
        fs::remove_file(new.at(path)).unwrap();
        new.an_hour_later();
    }
    assert_eq!(new.asked(), [""; 0]);
    let parent = new.0 .0.parent().unwrap().to_owned();
    drop(new);
    fs::remove_dir_all(parent).unwrap();
}

/// The program comes by itself, so the pane beside the chat has nothing to ask of the user (ADR-0030).
#[test]
fn the_pane_says_nothing_of_a_missing_program_and_fetches_none() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    let run = format!("{PLUGIN}/run.sh");
    let pane = || new.with_plugin(new.0.command(&shop, "/bin/sh", &[&run, "hook", "pane"]));
    assert_eq!(given(pane(), "").0, Value::Null);
    new.write("bin/keelboard", "#!/bin/sh\nexit 2\n");
    assert_eq!(given(pane(), "").0, Value::Null);
    sleep(Duration::from_millis(500));
    assert_eq!(new.asked(), [""; 0]);
    assert!(!new.at("plugin data").exists());
}

#[test]
fn a_folder_that_cannot_be_written_is_the_reason() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    new.release();
    new.write(".local", "a file");
    new.open(&shop);
    let told = new.is_told(&shop);
    let reason = format!(
        "The reason: the folder {} could not be made. It tries",
        new.at(".local/bin").display()
    );
    assert!(told.contains(&reason), "{told}");
    // Not even the plugin's own folder: nothing can be kept, so nothing is begun.
    fs::remove_file(new.at(".local")).unwrap();
    new.write("plain", "");
    let mut opened = new.opened(&shop);
    opened.env("CLAUDE_PLUGIN_DATA", new.at("plain/data"));
    assert_eq!(given(opened, "{}").0, Value::Null);
    sleep(Duration::from_millis(500));
    assert_eq!(new.asked(), [""; 0]);
}

#[test]
fn with_nobody_at_the_session_nothing_is_fetched_and_no_line_is_used_up() {
    let new = Fresh::new();
    let shop = new.0.folder("shop");
    let nobody = [
        ("CLAUDE_CODE_SESSION_ATTENDED", "0"),
        ("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
        ("CLAUDE_CODE_REMOTE", "true"),
    ];
    for (name, value) in nobody {
        let mut opened = new.opened(&shop);
        opened.env(name, value);
        assert_eq!(given(opened, "{}").0, Value::Null, "{name}");
    }
    assert!(!new.at("plugin data").exists());
    new.open(&shop);
    until("the line", || {
        new.at("plugin data/news").exists().then_some(())
    });
    for (name, value) in nobody {
        let mut writes = new.writes(&shop);
        writes.env(name, value);
        assert_eq!(given(writes, "{}").0, Value::Null, "{name}");
    }
    assert!(new.sees(&shop).is_some());
}
