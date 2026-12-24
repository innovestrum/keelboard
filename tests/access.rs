//! The keys to a board (ADR-0011): the commands that make and end them, beside a running server, and
//! what a copy or a kill leaves behind.

use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;

use keelboard::{archive, Access, AccessError, Holder, Role, Store};

#[path = "common/temp.rs"]
mod temp;
#[cfg(unix)]
#[path = "common/unread.rs"]
mod unread;

const QUOTA: u64 = 1 << 20;
const FILE: &str = "access.db";

/// A data dir with an empty board, removed at the end.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        let dir = Dir(temp::temp_dir());
        Store::open(dir.board().join("board.db"))
            .unwrap()
            .shutdown()
            .unwrap();
        dir
    }

    fn board(&self) -> PathBuf {
        let board = self.0.join("board");
        fs::create_dir_all(&board).unwrap();
        board
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn role(name: &str) -> Role {
    Role::new(name).unwrap()
}

fn configured(program: impl AsRef<OsStr>, data_dir: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_clear()
        .env("KEELBOARD_DATA_DIR", data_dir)
        .stdin(Stdio::null());
    cmd
}

fn keelboard(data_dir: &Path, args: &[&str]) -> Output {
    let mut cmd = configured(env!("CARGO_BIN_EXE_keelboard"), data_dir);
    cmd.args(args).output().unwrap()
}

/// The binary serving a board, killed at the end.
struct Server {
    child: Child,
    addr: String,
}

impl Server {
    fn start(data_dir: &Path) -> Self {
        let mut child = configured(env!("CARGO_BIN_EXE_keelboard"), data_dir)
            .env("KEELBOARD_PORT", "0")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        out.read_line(&mut line).unwrap();
        let after = line.split("listening on ").nth(1);
        let addr = after.and_then(|a| a.split(' ').next()).unwrap_or_default();
        let addr = addr.to_owned();
        Server { child, addr }
    }

    fn get(&self, path: &str) -> String {
        let mut stream = TcpStream::connect(&self.addr).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

/// The one line a successful `role-token` prints.
fn token(data_dir: &Path, role: &str) -> String {
    let out = keelboard(data_dir, &["role-token", role]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "");
    let line = text(&out.stdout).strip_suffix('\n').unwrap();
    assert!(!line.contains(char::is_whitespace), "{line:?}");
    line.to_owned()
}

/// Asked the way a server has to: of the file as it is now.
fn holder(data_dir: &Path, key: &str) -> Option<Holder> {
    Access::open(data_dir).unwrap().holder(key).unwrap()
}

fn refusal(out: &Output) -> &str {
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    text(&out.stderr)
}

#[test]
fn beside_a_running_server_a_token_works_until_it_is_replaced_or_revoked() {
    let dir = Dir::new();
    let server = Server::start(&dir.board());
    let holder = |key: &str| holder(&dir.board(), key);

    let first = token(&dir.board(), "engineering");
    let product = token(&dir.board(), "product");
    assert_eq!(holder(&first), Some(Holder::Role(role("engineering"))));

    let second = token(&dir.board(), "engineering");
    assert_eq!(holder(&first), None);
    assert_eq!(holder(&second), Some(Holder::Role(role("engineering"))));

    let listed = keelboard(&dir.board(), &["roles"]);
    let names: Vec<_> = text(&listed.stdout)
        .lines()
        .map(|l| l.split('\t').next().unwrap())
        .collect();
    assert_eq!(names, ["engineering", "product"]);

    let revoked = keelboard(&dir.board(), &["revoke", "engineering"]);
    assert!(revoked.status.success());
    assert_eq!(holder(&second), None);
    assert_eq!(holder(&product), Some(Holder::Role(role("product"))));

    let again = keelboard(&dir.board(), &["revoke", "engineering"]);
    assert!(refusal(&again).contains("role engineering has no token"));
    assert!(server.get("/api/board").starts_with("HTTP/1.1 401"));
}

#[test]
fn removing_the_file_ends_every_key() {
    let dir = Dir::new();
    let old = token(&dir.board(), "engineering");
    fs::remove_file(dir.board().join(FILE)).unwrap();
    assert_eq!(holder(&dir.board(), &old), None);
    let new = token(&dir.board(), "engineering");
    assert_eq!(holder(&dir.board(), &old), None);
    assert!(holder(&dir.board(), &new).is_some());
}

/// The lock is the import's own; that an import refuses while others share it is in `tests/archive.rs`.
#[cfg(unix)]
#[test]
fn no_key_is_made_while_an_import_runs() {
    let dir = Dir::new();
    let import = fs::File::open(dir.board()).unwrap();
    import.try_lock().unwrap();
    let out = keelboard(&dir.board(), &["role-token", "engineering"]);
    assert!(refusal(&out).contains("an import into"));
    assert!(!dir.board().join(FILE).exists());
    import.unlock().unwrap();
    token(&dir.board(), "engineering");
}

/// `/dev/full` is Linux's always-full disk.
#[cfg(target_os = "linux")]
#[test]
fn a_token_that_cannot_be_written_out_is_a_failure_that_says_what_to_do() {
    let dir = Dir::new();
    let full = fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let out = configured(env!("CARGO_BIN_EXE_keelboard"), &dir.board())
        .args(["role-token", "engineering"])
        .stdout(full)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let said = text(&out.stderr);
    assert!(said.contains("run the command again"), "{said}");
    assert!(!said.contains("kbr_"), "{said}");
}

/// The command on a terminal of its own, which `script` makes. The key and the messages come back
/// mixed, as a person sees them.
///
/// The shell around the command stays until all it said has been read: when the last program on a
/// terminal ends, macOS waits about half a second for a reader and then drops the output.
fn on_a_terminal(data_dir: &Path, command: &str) -> Output {
    const END: &str = "-- end --";
    let binary = env!("CARGO_BIN_EXE_keelboard");
    let line = format!("'{binary}' {command}; code=$?; echo '{END}'; read -r _; exit $code");
    let mut cmd = configured("script", data_dir);
    cmd.env("PATH", "/usr/bin:/bin");
    if cfg!(target_os = "macos") {
        cmd.args(["-q", "/dev/null", "/bin/sh", "-c", &line]);
    } else {
        cmd.args(["-qec", &line, "/dev/null"]);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut shown = Vec::new();
    while !String::from_utf8_lossy(&shown).contains(END) {
        if out.read_until(b'\n', &mut shown).unwrap() == 0 {
            break;
        }
    }
    // Nobody takes it if `script` ended early, and then the output says why.
    let _ = child.stdin.take().unwrap().write_all(b"\n");
    out.read_to_end(&mut shown).unwrap();
    let mut ended = child.wait_with_output().unwrap();
    ended.stdout = shown;
    ended
}

fn owner_key_on_a_terminal(data_dir: &Path) -> String {
    let out = on_a_terminal(data_dir, "owner-key");
    assert!(out.status.success(), "{out:?}");
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    let at = shown.find("kbo_").unwrap_or_else(|| panic!("{shown:?}"));
    shown[at..].split_whitespace().next().unwrap().to_owned()
}

#[cfg(unix)]
#[test]
fn the_owner_key_is_made_on_a_terminal_and_nowhere_else() {
    let dir = Dir::new();
    let holder = |key: &str| holder(&dir.board(), key);
    let first = owner_key_on_a_terminal(&dir.board());
    assert_eq!(holder(&first), Some(Holder::Owner));

    let piped = keelboard(&dir.board(), &["owner-key"]);
    assert!(refusal(&piped).contains("on a terminal only"));
    // An agent that ran it by mistake would follow the hint and print the key.
    assert!(!refusal(&piped).contains("copy"));
    assert_eq!(holder(&first), Some(Holder::Owner));

    let second = owner_key_on_a_terminal(&dir.board());
    assert_eq!(holder(&first), None);
    assert_eq!(holder(&second), Some(Holder::Owner));
}

#[cfg(unix)]
#[test]
fn copying_hands_over_the_key_alone_and_on_a_terminal_changes_nothing() {
    let dir = Dir::new();
    let holder = |key: &str| holder(&dir.board(), key);
    let first = owner_key_on_a_terminal(&dir.board());

    let shown = on_a_terminal(&dir.board(), "owner-key --copy");
    let shown = String::from_utf8_lossy(&shown.stdout).into_owned();
    assert!(shown.contains("| pbcopy"), "{shown}");
    assert!(!shown.contains("kbo_"), "the key is on the terminal");
    assert_eq!(holder(&first), Some(Holder::Owner));

    let copied = keelboard(&dir.board(), &["owner-key", "--copy"]);
    assert!(copied.status.success());
    // `holder` takes the exact key only, so nothing is around it, a line end included.
    let second = text(&copied.stdout);
    assert_eq!(holder(second), Some(Holder::Owner));
    assert_eq!(holder(&first), None);
    let said = text(&copied.stderr);
    assert!(said.contains("If you see the key here"), "{said}");
    assert!(!said.contains("kbo_"), "{said}");

    let mistyped = keelboard(&dir.board(), &["owner-key", "--copy", second]);
    assert_eq!(mistyped.status.code(), Some(2));
    assert!(!text(&mistyped.stderr).contains("kbo_"));
    assert_eq!(holder(second), Some(Holder::Owner));
}

/// The pipe breaks when the program after it doesn't start.
#[cfg(unix)]
#[test]
fn a_copy_that_nobody_takes_says_so_and_the_next_one_works() {
    let dir = Dir::new();
    let out = configured(env!("CARGO_BIN_EXE_keelboard"), &dir.board())
        .args(["owner-key", "--copy"])
        .stdout(unread::unread())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    for said in ["the one before it no longer works", "run the command again"] {
        assert!(refusal(&out).contains(said), "{out:?}");
    }
    assert!(!text(&out.stderr).contains("kbo_"));
    let next = keelboard(&dir.board(), &["owner-key", "--copy"]);
    assert_eq!(
        holder(&dir.board(), text(&next.stdout)),
        Some(Holder::Owner)
    );
}

#[test]
fn a_command_waits_for_another_write_to_the_file() {
    let dir = Dir::new();
    let open = Access::open(&dir.board()).unwrap();
    let other = rusqlite::Connection::open(dir.board().join(FILE)).unwrap();
    other.execute_batch("begin immediate").unwrap();
    let made = std::thread::scope(|s| {
        let made = s.spawn(|| token(&dir.board(), "engineering"));
        std::thread::sleep(Duration::from_millis(500));
        assert!(!made.is_finished());
        other.execute_batch("rollback").unwrap();
        made.join().unwrap()
    });
    assert!(open.holder(&made).unwrap().is_some());
}

#[test]
fn commands_that_race_to_make_the_file_all_succeed() {
    let dir = Dir::new();
    let board = dir.board();
    let names: Vec<String> = (0..8).map(|n| format!("role-{n}")).collect();
    let tokens: Vec<String> = std::thread::scope(|s| {
        let made: Vec<_> = names
            .iter()
            .map(|name| s.spawn(|| token(&board, name)))
            .collect();
        made.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let open = Access::open(&board).unwrap();
    for (name, token) in names.iter().zip(&tokens) {
        assert_eq!(open.holder(token).unwrap(), Some(Holder::Role(role(name))));
    }
}

/// Not a test of its own: the process the next one kills.
#[test]
#[ignore = "run by a_killed_owner_key_leaves_the_old_key_or_the_new_one"]
fn makes_owner_keys_until_killed() {
    let Some(dir) = std::env::var_os("KEYS_DIR") else {
        return;
    };
    let mut access = Access::open(Path::new(&dir)).unwrap();
    let mut out = std::io::stderr();
    loop {
        let key = access.new_owner_key().unwrap();
        writeln!(out, "{}", key.reveal()).unwrap();
    }
}

#[test]
fn a_killed_owner_key_leaves_the_old_key_or_the_new_one() {
    let dir = Dir::new();
    for round in 0..20 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "makes_owner_keys_until_killed"])
            .arg("--nocapture")
            .env("KEYS_DIR", dir.board())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut first = String::new();
        let mut keys = BufReader::new(child.stderr.take().unwrap());
        keys.read_line(&mut first).unwrap();
        assert!(first.starts_with("kbo_"), "{first}");
        std::thread::sleep(Duration::from_micros(700 * round));
        child.kill().unwrap();
        child.wait().unwrap();

        // Opened by keelboard first: that is what recovers a write the kill cut short.
        drop(Access::open(&dir.board()).unwrap());
        let raw = rusqlite::Connection::open(dir.board().join(FILE)).unwrap();
        let kept: i64 = raw
            .query_row("select count(*) from owner_key", [], |r| r.get(0))
            .unwrap();
        assert_eq!(kept, 1, "round {round}");
    }
}

/// Not a test of its own: the process the next one kills.
#[test]
#[ignore = "run by a_kill_never_spends_a_code_without_its_sign_in"]
fn uses_device_codes_until_killed() {
    let (Some(dir), Ok(sign_in)) = (std::env::var_os("KEYS_DIR"), std::env::var("SIGN_IN")) else {
        return;
    };
    let mut access = Access::open(Path::new(&dir)).unwrap();
    let mut out = std::io::stderr();
    loop {
        let made = access.new_device_code(&sign_in).unwrap().unwrap();
        access
            .sign_in_with_code(made.code.reveal())
            .unwrap()
            .unwrap();
        writeln!(out, "used").unwrap();
    }
}

#[test]
fn a_kill_never_spends_a_code_without_its_sign_in() {
    let dir = Dir::new();
    let mut access = Access::open(&dir.board()).unwrap();
    let key = access.new_owner_key().unwrap();
    let sign_in = access.sign_in(key.reveal()).unwrap().unwrap();
    drop(access);
    let raw = || rusqlite::Connection::open(dir.board().join(FILE)).unwrap();
    // The board keeps only the last code, so the file itself counts the used ones here.
    raw()
        .execute_batch(
            "create table spent(at text);
             create trigger spend after update of used on device_code
             begin insert into spent values('now'); end;",
        )
        .unwrap();
    for round in 0..20 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "uses_device_codes_until_killed"])
            .arg("--nocapture")
            .env("KEYS_DIR", dir.board())
            .env("SIGN_IN", sign_in.reveal())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut first = String::new();
        let mut said = BufReader::new(child.stderr.take().unwrap());
        said.read_line(&mut first).unwrap();
        assert_eq!(first, "used\n");
        std::thread::sleep(Duration::from_micros(700 * round));
        child.kill().unwrap();
        child.wait().unwrap();

        drop(Access::open(&dir.board()).unwrap());
        let count = |sql| raw().query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        let spent = count("select count(*) from spent");
        let made = count("select sign_ins_made from board");
        let rows = count("select count(*) from sign_ins");
        assert_eq!((made, rows), (spent + 1, spent + 1), "round {round}");
    }
}

#[test]
fn an_export_carries_no_keys_and_a_restored_board_starts_without_any() {
    let dir = Dir::new();
    let made = token(&dir.board(), "engineering");
    let file = dir.0.join("archive");
    archive::export(&dir.board(), &file).unwrap();
    let bytes = fs::read(&file).unwrap();
    for trace in ["role_tokens", "kbr_"] {
        assert!(!bytes.windows(trace.len()).any(|w| w == trace.as_bytes()));
    }

    let restored = dir.0.join("restored");
    archive::import(&restored, QUOTA, &file).unwrap();
    assert!(!restored.join(FILE).exists());
    assert_eq!(
        Access::open(&restored).unwrap().holder(&made).unwrap(),
        None
    );

    // Old keys beside no board: neither side takes them for part of a new one.
    fs::remove_file(restored.join("board.db")).unwrap();
    fs::remove_dir_all(restored.join("blobs")).unwrap();
    let refused = archive::import(&restored, QUOTA, &file).unwrap_err();
    assert!(refused.to_string().contains(FILE), "{refused}");
}

#[test]
fn a_directory_without_a_board_gets_no_keys() {
    let dir = Dir::new();
    let empty = dir.0.join("empty");
    fs::create_dir(&empty).unwrap();
    for at in [&empty, &dir.0.join("missing")] {
        let out = keelboard(at, &["role-token", "engineering"]);
        assert!(refusal(&out).contains("no board in"));
    }
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);
    assert!(!dir.0.join("missing").exists());
}

#[test]
fn a_file_that_holds_something_else_is_refused_and_left_alone() {
    let dir = Dir::new();
    let path = dir.board().join(FILE);
    let refused = || Access::open(&dir.board()).err().unwrap();

    fs::write(
        &path,
        "not a database, but long enough to have a header".repeat(9),
    )
    .unwrap();
    assert!(matches!(refused(), AccessError::Damaged(_)));

    fs::remove_file(&path).unwrap();
    archive::export(&dir.board(), &path).unwrap();
    let archived = fs::read(&path).unwrap();
    assert!(matches!(refused(), AccessError::Damaged(_)));
    assert_eq!(fs::read(&path).unwrap(), archived);

    fs::remove_file(&path).unwrap();
    drop(Access::open(&dir.board()).unwrap());
    let raw = rusqlite::Connection::open(&path).unwrap();
    raw.pragma_update(None, "user_version", 4).unwrap();
    assert!(matches!(
        refused(),
        AccessError::NewerSchema { found: 4, .. }
    ));
}

#[test]
fn the_file_holds_no_token_as_text_and_refusals_repeat_none() {
    let dir = Dir::new();
    let made = token(&dir.board(), "engineering");
    let stored = fs::read(dir.board().join(FILE)).unwrap();
    assert!(!stored.windows(20).any(|w| w == &made.as_bytes()[4..24]));

    let mistaken = keelboard(&dir.board(), &["revoke", &made]);
    assert_eq!(mistaken.status.code(), Some(2));
    assert!(!text(&mistaken.stderr).contains(&made[4..]));
}

#[cfg(unix)]
#[test]
fn only_the_boards_user_can_read_the_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Dir::new();
    token(&dir.board(), "engineering");
    let mode = fs::metadata(dir.board().join(FILE))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}
