//! `keelboard doctor` (ADR-0022): whether a set-up works, and whether it is closed to the network. It only
//! reads, and to an address in the network it never sends a token.

use std::env::{self, split_paths};
use std::fs;
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use super::http::{exchange, Broken, Dial, Request, Stream};
use super::text::shown;
use super::{Caller, Client, ClientError, Identity};
use crate::config::{
    has_home_bind, home_folder, switch, Address, ClientConfig, ClientConfigError, Settings,
    HOME_BIND, LANGUAGE, OUTSIDE_PORT, ROLE_NAME, WAKE,
};
use crate::hook::is_pane_on;
use crate::model::Role;
use crate::project::{self, Place, Project};

const DOCS: &str = "https://github.com/innovestrum/keelboard/blob/main/docs";
const PROGRAM: &str = "keelboard";
/// A board on this computer replies in milliseconds.
const REPLY_WITHIN: Duration = Duration::from_secs(3);
/// Nothing is sent there: a UDP socket that is connected only has the system choose its own address. Both
/// are kept for examples (RFC 5737, RFC 3849).
const ANYWHERE: [(&str, &str); 2] = [("0.0.0.0:0", "192.0.2.1:9"), ("[::]:0", "[2001:db8::1]:9")];

/// One thing that was looked at.
#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    pub about: &'static str,
    pub says: String,
    /// What to do, if it isn't as it should be.
    pub mend: Option<String>,
}

impl Finding {
    fn good(about: &'static str, says: String) -> Self {
        let mend = None;
        Finding { about, says, mend }
    }

    fn bad(about: &'static str, says: impl Into<String>, mend: impl Into<String>) -> Self {
        Finding {
            about,
            says: says.into(),
            mend: Some(mend.into()),
        }
    }
}

/// For the project of `folder`.
pub fn examine(folder: &Path) -> Vec<Finding> {
    // In a container the door is open to the container's own network, and has to be.
    if has_home_bind() {
        let says = format!("{HOME_BIND} is set, which is only for the inside of a container, and there the network is another one");
        let mend = "run `keelboard doctor` on the computer itself, where the agents work. If this is it, unset the variable, also for a board without Docker";
        return vec![Finding::bad("door", says, mend)];
    }
    let mut findings = vec![program()];
    let place = project::place(folder);
    let is_out = matches!(place, Place::LeftOut | Place::Nowhere);
    findings.extend(about_project(&place));
    let (language, wake) = (language_of(&place), wake_of(&place));
    let pane = pane_of(&place);
    let project = match place {
        Place::Own(project) => Some(project),
        Place::Member(_) => project::the_board(),
        _ => None,
    };
    let config = match ClientConfig::for_project(folder) {
        Ok(config) => config,
        Err(e @ ClientConfigError::NotConnected(_)) if is_out => {
            findings.push(Finding::good("project", e.to_string()));
            return findings;
        }
        Err(e) => {
            let mend = match e {
                ClientConfigError::NotConnected(_) | ClientConfigError::NotRunning(_) => {
                    "do that. If the board doesn't start, `keelboard start` says why".to_owned()
                }
                _ => format!("see {DOCS}/agents.md#say-which-role-it-is"),
            };
            findings.push(Finding::bad("board", e.to_string(), mend));
            return findings;
        }
    };
    let address = config.address.clone();
    let role = role(&config.caller);
    let client = Client::new(config).within(REPLY_WITHIN);
    let (board, is_there) = board(&client, &address.authority(), &role, project.as_ref());
    findings.push(board);
    if is_there {
        findings.extend(set_up_so(&client));
        findings.extend(language);
        findings.extend(wake);
        findings.push(pane);
        findings.push(door(&address, &network_addresses(), try_at));
    }
    if let Some(port) = outside_port(project.as_ref()) {
        findings.push(outside_door(port, try_at));
    }
    findings
}

fn program() -> Finding {
    let about = "program";
    let Ok(this) = env::current_exe().and_then(fs::canonicalize) else {
        return Finding::bad(about, "it can't tell where it is", "install it again");
    };
    let version = env!("CARGO_PKG_VERSION");
    let name = shown(&this);
    let path = env::var_os("PATH").unwrap_or_default();
    match first_in(split_paths(&path)) {
        Some(found) if found == this => Finding::good(about, format!("{name} {version}")),
        Some(found) => Finding::bad(
            about,
            format!("this is {name}, but `keelboard` starts {}", shown(&found)),
            "remove the older one, or put the folder of the newer one first in the PATH",
        ),
        None if first_in(plugin_folder().into_iter()).as_ref() == Some(&this) => Finding::good(
            about,
            format!("{name} {version}. The plugin finds it there. A terminal needs this whole path, or its folder in the PATH"),
        ),
        None => Finding::bad(
            about,
            format!("{name} isn't on the PATH of this session, so an agent or its plugin may not find it"),
            format!("put it into ~/.local/bin, where the plugin looks too, or add {} to the PATH in the shell's profile. A terminal and the desktop app read that only when they start", shown(this.parent().unwrap_or(&this))),
        ),
    }
}

/// Where `get.sh` puts the program, and the plugin looks if the `PATH` has none.
pub(crate) fn plugin_folder() -> Option<PathBuf> {
    Some(home_folder()?.join(".local/bin"))
}

pub(crate) fn first_in(mut folders: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    folders.find_map(|folder| {
        let program = fs::canonicalize(folder.join(PROGRAM)).ok()?;
        let about = fs::metadata(&program).ok()?;
        // A shell passes over anything else.
        (about.is_file() && about.permissions().mode() & 0o111 != 0).then_some(program)
    })
}

/// What the project is called, and which folders are in it.
fn about_project(place: &Place) -> Option<Finding> {
    let says = match place {
        Place::Own(project) => format!("{}, with a board of its own", shown(project.folder())),
        Place::Member(member) => {
            let parts = member.parts().into_iter();
            let parts: String = parts
                .map(|part| format!(", one project with {}", shown(&part)))
                .collect();
            format!("{}, in {}{parts}", member.name(), shown(member.folder()))
        }
        _ => return None,
    };
    Some(Finding::good("project", says))
}

/// Known of a board that is started from here.
fn settings_of(place: &Place) -> Option<Settings> {
    match place {
        Place::Own(project) => project.for_the_board(),
        Place::Member(_) => project::the_board()?.for_the_board(),
        _ => None,
    }
}

fn language_of(place: &Place) -> Option<Finding> {
    let settings = settings_of(place)?;
    let language = settings.get(LANGUAGE).map_or("en", String::as_str);
    Some(Finding::good(
        "language",
        format!("the page speaks {language}"),
    ))
}

/// A session with a set role isn't known, and none is woken (ADR-0029).
fn wake_of(place: &Place) -> Option<Finding> {
    let of_all = switch(settings_of(place)?.get(WAKE).map_or("on", String::as_str));
    let of_this = match place {
        Place::Member(member) if member.for_a_caller().contains_key(ROLE_NAME) => return None,
        Place::Member(member) => member.wakes(),
        _ => None,
    };
    if env::var_os(ROLE_NAME).is_some_and(|name| !name.is_empty()) {
        return None;
    }
    let says = match of_this.or(of_all)? {
        true => "the owner's answer wakes a closed session of Claude Code, of a terminal or the desktop app, and it goes on in the background",
        false => "off: a closed session has the owner's answer once it is opened again",
    };
    Some(Finding::good("wake", says.into()))
}

/// It is Claude Code's, whichever board the project is on (ADR-0030).
fn pane_of(place: &Place) -> Finding {
    let says = match is_pane_on(place) {
        true => "Claude Code shows beside the chat what waits, and above the message box what the session itself has asked",
        false => "off: Claude Code shows nothing of the board beside the chat",
    };
    Finding::good("pane", says.into())
}

/// What the owner can change about its asks. Nothing of an older board, which doesn't know the calls.
fn set_up_so(client: &Client) -> Vec<Finding> {
    let mut findings = Vec::new();
    if let Ok(reply) = client.rule() {
        let says = match reply["rule"].as_str() {
            None | Some("") => "none, so agents ask what they take for the owner's decision".into(),
            Some(words) => format!("the owner wants to be asked about this: «{words}»"),
        };
        findings.push(Finding::good("rule", says));
    }
    if let Ok(reply) = client.templates() {
        let names = reply["templates"].as_array().into_iter().flatten();
        let names: Vec<_> = names.filter_map(|one| one["name"].as_str()).collect();
        findings.push(Finding::good("templates", names.join(", ")));
    }
    findings
}

fn role(caller: &Caller) -> String {
    let role = match caller {
        Caller::Role(role) => format!("this project's agents ask as {role}"),
        Caller::Token(_) => "this project's agents come with a token".to_owned(),
    };
    match caller.project() {
        Some(project) => format!("{role}, in the project {project}"),
        None => role,
    }
}

/// The second is whether a board is there at all.
fn board(client: &Client, address: &str, role: &str, project: Option<&Project>) -> (Finding, bool) {
    let about = "board";
    let is_ours = project.is_some_and(Project::is_ours);
    let changes = match project.is_some_and(Project::is_the_board) {
        true => "keelboard board",
        false => "keelboard connect",
    };
    match client.mine() {
        Ok(said) if said["asks"].is_array() => {
            let says = format!("http://{address} answers, and {role}");
            let found = other_version(client, is_ours);
            (found.unwrap_or_else(|| Finding::good(about, says)), true)
        }
        Err(e @ ClientError::Refused(_)) => {
            let mend = format!("the address may be that of the outside door, which takes tokens only, or the board is older than this program: {DOCS}/run.md#upgrade");
            (Finding::bad(about, e.to_string(), mend), true)
        }
        Ok(_) | Err(ClientError::NotABoard { .. }) => {
            let says = format!("what answers at http://{address} is no keelboard");
            let mend = format!("another program has its port: `{changes} KEELBOARD_PORT=<another port>`, or in Docker another one in its -p");
            (Finding::bad(about, says, mend), false)
        }
        Err(e) => {
            let mend = match is_ours {
                true => "it runs and doesn't reply: `keelboard stop`, then `keelboard start`",
                false => "start it where it runs, in Docker with `docker start keelboard` or what its container is called",
            };
            (Finding::bad(about, e.to_string(), mend), false)
        }
    }
}

/// A board goes on with the program that it was started with.
fn other_version(client: &Client, is_ours: bool) -> Option<Finding> {
    let this = env!("CARGO_PKG_VERSION");
    let board = client.version().ok()??;
    let says = format!("it runs keelboard {board}, and this program is {this}");
    let mend = match is_ours {
        true => {
            "`keelboard stop`, then `keelboard start`. Whoever waits for an answer goes on waiting"
                .to_owned()
        }
        false => format!("bring the older one up to date: {DOCS}/run.md#upgrade"),
    };
    (board != this).then(|| Finding::bad("board", says, mend))
}

/// What this computer is called in its networks. One is enough: a port that is open to a network is open
/// at every address of the computer, unless somebody chose one.
fn network_addresses() -> Vec<IpAddr> {
    let own = |(from, to): (&str, &str)| -> io::Result<IpAddr> {
        let socket = UdpSocket::bind(from)?;
        socket.connect(to)?;
        Ok(socket.local_addr()?.ip())
    };
    let known = ANYWHERE.into_iter().filter_map(|way| own(way).ok());
    known
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
        .collect()
}

/// How a door takes somebody who has no key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Open,
    /// It refuses.
    Closed,
    /// No door is there.
    Nobody,
    /// Nothing is known: a filter may have dropped the call, which stops no one else.
    Unknown,
}

fn door(
    url: &Address,
    network: &[IpAddr],
    try_at: impl Fn(&Address, SocketAddr) -> Way,
) -> Finding {
    let about = "door";
    let here: IpAddr = url.host.parse().unwrap_or(Ipv4Addr::LOCALHOST.into());
    let name = url.authority();
    match try_at(url, SocketAddr::new(here, url.port)) {
        Way::Open => {}
        Way::Closed => {
            let says = format!("http://{name} asks for a key, so it isn't the home door, and that one wasn't looked at");
            let mend = "run it once more with the home door in KEELBOARD_URL, such as http://127.0.0.1:8080, and without a token";
            return Finding::bad(about, says, mend);
        }
        Way::Nobody | Way::Unknown => {
            let says = format!("it couldn't look whether the board is open to your network: http://{name} has stopped replying");
            return Finding::bad(about, says, "run it again");
        }
    }
    if network.is_empty() {
        let says = "it couldn't look whether the board is open to your network: this computer is in none now";
        return Finding::bad(about, says, "run it again once there is a network");
    }
    let tried = network.iter().map(|ip| SocketAddr::new(*ip, url.port));
    let tried: Vec<_> = tried.map(|at| (at, try_at(url, at))).collect();
    let that_are = |way: Way| {
        let found = tried.iter().filter(|(_, found)| *found == way);
        let found: Vec<_> = found.map(|(at, _)| at.to_string()).collect();
        found.join(" and ")
    };
    let (open, unknown) = (that_are(Way::Open), that_are(Way::Unknown));
    if !open.is_empty() {
        let port = url.port;
        return Finding::bad(
            about,
            format!("OPEN TO YOUR NETWORK: whoever reaches {open} can read the board and answer for you, without a key"),
            format!("start the container again with `-p 127.0.0.1:{port}:8080` in place of `-p {port}:8080`; without Docker leave out {HOME_BIND}: {DOCS}/run.md#who-gets-in"),
        );
    }
    if !unknown.is_empty() {
        let says = format!(
            "it couldn't look whether the board is open to your network: no reply from {unknown}"
        );
        let mend = "something here may keep programs from the network, such as an agent's sandbox: run it in a terminal of your own";
        return Finding::bad(about, says, mend);
    }
    let tried: Vec<_> = tried.iter().map(|(at, _)| at.to_string()).collect();
    let tried = tried.join(" and ");
    Finding::good(
        about,
        format!("closed to your network: nobody gets in without a key at {tried}"),
    )
}

/// The one for other devices, if the project's board has it or a variable names it.
fn outside_port(project: Option<&Project>) -> Option<u16> {
    let named = env::var(OUTSIDE_PORT).ok();
    let known = || project?.for_a_caller().remove(OUTSIDE_PORT);
    named.or_else(known)?.parse().ok()
}

fn outside_door(port: u16, try_at: impl Fn(&Address, SocketAddr) -> Way) -> Finding {
    let about = "outside door";
    let host = Ipv4Addr::LOCALHOST;
    let address = Address {
        host: host.to_string(),
        port,
    };
    let name = address.authority();
    match try_at(&address, SocketAddr::new(host.into(), port)) {
        Way::Closed => Finding::good(about, format!("http://{name} asks for a key")),
        Way::Open => Finding::bad(
            about,
            format!("http://{name} ASKS FOR NO KEY: that is a home door, and no tunnel may lead to it"),
            format!("take away what leads there from other devices, and give this door a port of its own: {DOCS}/run.md#let-other-devices-in"),
        ),
        Way::Nobody | Way::Unknown => Finding::bad(
            about,
            format!("nobody replies at http://{name}, so other devices don't get in"),
            format!("see {DOCS}/run.md#let-other-devices-in"),
        ),
    }
}

/// As a program elsewhere would try it: it says the name that the home door answers to, and a role.
fn try_at(home: &Address, at: SocketAddr) -> Way {
    let request = Request {
        method: "GET",
        path: "/api/agent/mine".into(),
        content_type: "",
        body: Vec::new(),
    };
    let somebody = Identity {
        caller: Caller::Role(Role::new("doctor").expect("this name is well-formed")),
        from: None,
    };
    let host = home.authority();
    match exchange(&Network(at), &host, &somebody, &request, REPLY_WITHIN) {
        Ok(reply) if reply.status >= 500 => Way::Unknown,
        Ok(reply) if reply.status == 200 && is_board(&reply.body) => Way::Open,
        // A refusal, or another service.
        Ok(_) | Err(Broken::Foreign(_)) => Way::Closed,
        Err(Broken::NotConnected(e)) if e.kind() == ErrorKind::ConnectionRefused => Way::Nobody,
        Err(_) => Way::Unknown,
    }
}

fn is_board(body: &[u8]) -> bool {
    let said: Option<Value> = serde_json::from_slice(body).ok();
    said.is_some_and(|said| said["asks"].is_array())
}

/// The one address that may be another than this computer's own, so no token goes there.
struct Network(SocketAddr);

impl Dial for Network {
    fn dial(&self, limit: Duration) -> io::Result<Box<dyn Stream>> {
        Ok(Box::new(TcpStream::connect_timeout(&self.0, limit)?))
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    /// The door at 127.0.0.1:1, from a network where each address takes a stranger as `ways` says.
    fn seen(here: Way, ways: &[Way]) -> Finding {
        let home = Address {
            host: "127.0.0.1".into(),
            port: 1,
        };
        let network: Vec<IpAddr> = (1..=ways.len())
            .map(|n| format!("192.0.2.{n}").parse().unwrap())
            .collect();
        door(&home, &network, |_, at| {
            let known = network.iter().position(|ip| *ip == at.ip());
            known.map_or(here, |at| ways[at])
        })
    }

    /// What it makes of an address where every caller gets `reply`.
    fn at_one_that_says(reply: &'static str) -> Way {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let _ = stream.write_all(reply.as_bytes());
        });
        let home = Address {
            host: "127.0.0.1".into(),
            port: at.port(),
        };
        let way = try_at(&home, at);
        served.join().unwrap();
        way
    }

    #[test]
    fn only_a_refusal_means_closed() {
        for (reply, way) in [
            (
                "HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\n{\"asks\":[]}",
                Way::Open,
            ),
            (
                "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n",
                Way::Closed,
            ),
            (
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi",
                Way::Closed,
            ),
            ("SSH-2.0-OpenSSH_9.9\r\n\r\n", Way::Closed),
            // A board that is busy or stopping, and a filter that cuts the call off.
            (
                "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n",
                Way::Unknown,
            ),
            ("", Way::Unknown),
        ] {
            assert_eq!(at_one_that_says(reply), way, "{reply:?}");
        }
    }

    #[test]
    fn a_door_is_only_said_to_be_closed_if_it_was_seen() {
        use Way::{Closed, Nobody, Open, Unknown};
        let good = seen(Open, &[Closed, Nobody]);
        assert!(
            good.mend.is_none() && good.says.starts_with("closed"),
            "{good:?}"
        );
        for ways in [&[Open][..], &[Closed, Open], &[Unknown, Open]] {
            assert!(seen(Open, ways).says.starts_with("OPEN"), "{ways:?}");
        }
        for (here, ways) in [
            (Open, &[][..]),
            (Open, &[Unknown]),
            (Open, &[Closed, Unknown]),
            // Another door than the one that needs looking at.
            (Closed, &[Closed]),
            (Unknown, &[Closed]),
            (Nobody, &[Closed]),
        ] {
            let unseen = seen(here, ways);
            assert!(unseen.mend.is_some(), "{here:?} {ways:?}: {unseen:?}");
            assert!(!unseen.says.contains("closed"), "{unseen:?}");
        }
    }

    #[test]
    fn the_outside_door_is_well_only_if_it_is_there_and_refuses() {
        let seen = |way: Way| outside_door(1, |_, _| way);
        assert!(seen(Way::Closed).mend.is_none());
        assert!(seen(Way::Open).says.contains("ASKS FOR NO KEY"));
        for way in [Way::Nobody, Way::Unknown] {
            let missing = seen(way);
            assert!(missing.mend.is_some() && missing.says.starts_with("nobody"));
        }
    }
}
