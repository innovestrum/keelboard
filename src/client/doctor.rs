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
use super::{Caller, Client, ClientError};
use crate::config::{has_home_bind, Address, ClientConfig, HOME_BIND};
use crate::model::Role;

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

/// `project` is the folder that the agents' role is named after if no setting names one.
pub fn examine(project: &Path) -> Vec<Finding> {
    // In a container the door is open to the container's own network, and has to be.
    if has_home_bind() {
        let says = format!("{HOME_BIND} is set, which is only for the inside of a container, and there the network is another one");
        let mend = "run `keelboard doctor` on the computer itself, where the agents work. If this is it, unset the variable, also for a board without Docker";
        return vec![Finding::bad("door", says, mend)];
    }
    let mut findings = vec![program()];
    let config = match ClientConfig::for_project(project) {
        Ok(config) => config,
        Err(e) => {
            let mend = format!("see {DOCS}/agents.md#say-which-role-it-is");
            findings.push(Finding::bad("board", e.to_string(), mend));
            return findings;
        }
    };
    let address = config.address.clone();
    let (board, is_there) = board(config);
    findings.push(board);
    if is_there {
        findings.push(door(&address, &network_addresses(), try_at));
    }
    findings
}

fn program() -> Finding {
    let about = "program";
    let Ok(this) = env::current_exe().and_then(fs::canonicalize) else {
        return Finding::bad(about, "it can't tell where it is", "install it again");
    };
    let version = env!("CARGO_PKG_VERSION");
    let path = env::var_os("PATH").unwrap_or_default();
    let again = "open a new terminal, or quit and reopen the desktop app: both read the PATH only when they start";
    match first_in(split_paths(&path)) {
        Some(found) if found == this => {
            Finding::good(about, format!("{} {version}", shown(&this)))
        }
        Some(found) => Finding::bad(
            about,
            format!(
                "this is {}, but `keelboard` starts {}",
                shown(&this),
                shown(&found)
            ),
            "remove the older one, or put the folder of the newer one first in the PATH",
        ),
        None => Finding::bad(
            about,
            format!("{} isn't on the PATH of this session, so an agent or its plugin may not find it", shown(&this)),
            format!(
                "{again}. If that doesn't help, add {} to the PATH in the shell's profile (~/.zprofile on a Mac, ~/.profile on Linux) and do it again",
                shown(this.parent().unwrap_or(&this))
            ),
        ),
    }
}

fn first_in(mut folders: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    folders.find_map(|folder| {
        let program = fs::canonicalize(folder.join(PROGRAM)).ok()?;
        let about = fs::metadata(&program).ok()?;
        // A shell passes over anything else.
        (about.is_file() && about.permissions().mode() & 0o111 != 0).then_some(program)
    })
}

/// The second is whether a board is there at all.
fn board(config: ClientConfig) -> (Finding, bool) {
    let about = "board";
    let address = config.address.authority();
    let role = match &config.caller {
        Caller::Role(role) => format!("this project's agents ask as {role}"),
        Caller::Token(_) => "this project's agents come with a token".to_owned(),
    };
    match Client::new(config).within(REPLY_WITHIN).mine() {
        Ok(said) if said["asks"].is_array() => {
            let says = format!("http://{address} answers, and {role}");
            (Finding::good(about, says), true)
        }
        Err(e @ ClientError::Refused(_)) => {
            let mend = format!("the address may be that of the outside door, which takes tokens only, or the board is older than this program: {DOCS}/run.md#upgrade");
            (Finding::bad(about, e.to_string(), mend), true)
        }
        Ok(_) | Err(ClientError::NotABoard { .. }) => {
            let says = format!("what answers at http://{address} is no keelboard");
            let mend = format!("give the board another port, and its address in KEELBOARD_URL: {DOCS}/setup.md#a-second-board");
            (Finding::bad(about, says, mend), false)
        }
        Err(e) => {
            let mend = format!("start it: `docker start keelboard`, or what its container is called. If there is none yet: {DOCS}/setup.md");
            (Finding::bad(about, e.to_string(), mend), false)
        }
    }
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
    Closed,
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
        Way::Unknown => {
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
    let closed = that_are(Way::Closed);
    Finding::good(
        about,
        format!("closed to your network: nobody gets in without a key at {closed}"),
    )
}

/// As a program elsewhere would try it: it says the name that the home door answers to, and a role.
fn try_at(home: &Address, at: SocketAddr) -> Way {
    let request = Request {
        method: "GET",
        path: "/api/agent/mine".into(),
        content_type: "",
        body: Vec::new(),
    };
    let somebody = Caller::Role(Role::new("doctor").expect("this name is well-formed"));
    let host = home.authority();
    match exchange(&Network(at), &host, &somebody, &request, REPLY_WITHIN) {
        Ok(reply) if reply.status >= 500 => Way::Unknown,
        Ok(reply) if reply.status == 200 && is_board(&reply.body) => Way::Open,
        // A refusal, or another service.
        Ok(_) | Err(Broken::Foreign(_)) => Way::Closed,
        Err(Broken::NotConnected(e)) if e.kind() == ErrorKind::ConnectionRefused => Way::Closed,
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
        use Way::{Closed, Open, Unknown};
        let good = seen(Open, &[Closed, Closed]);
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
        ] {
            let unseen = seen(here, ways);
            assert!(unseen.mend.is_some(), "{here:?} {ways:?}: {unseen:?}");
            assert!(!unseen.says.contains("closed"), "{unseen:?}");
        }
    }
}
