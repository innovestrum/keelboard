//! One HTTP request on a connection of its own (ADR-0015): a blocking socket, because a command makes one
//! call and ends. It follows no redirect, so a token goes to the configured address and nowhere else.
//! [`Dial`] is where TLS goes in once a board is hosted; the rest works on any [`Stream`].

use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use super::Identity;
use crate::asker::FROM;
use crate::config::Address;

const CONNECT_WITHIN: Duration = Duration::from_secs(5);
const CHUNK: usize = 64 * 1024;
const MAX_HEAD: usize = 64 * 1024;
const MAX_HEADERS: usize = 64;
/// More than the largest file a board takes (ADR-0006).
const MAX_BODY: u64 = 1 << 30;

pub(super) trait Dial: Send + Sync {
    /// Within `limit` for each address, but no longer than [`CONNECT_WITHIN`].
    fn dial(&self, limit: Duration) -> io::Result<Box<dyn Stream>>;
}

/// A connection to the board.
pub(super) trait Stream: Read + Write {
    /// How long one read or write may make no progress.
    fn give(&self, limit: Duration) -> io::Result<()>;
    /// Whether the other side has said something, or has gone, while this one is still sending.
    fn has_reply(&self) -> bool;
}

/// Without encryption, and so only to this computer.
pub(super) struct Loopback(pub Address);

impl Dial for Loopback {
    fn dial(&self, limit: Duration) -> io::Result<Box<dyn Stream>> {
        // Zero would be refused.
        let limit = limit.clamp(Duration::from_millis(1), CONNECT_WITHIN);
        let mut last = io::Error::other("the name has no address on this computer");
        // `localhost` is whatever the computer's own list says, so each address is looked at too.
        for addr in (&*self.0.host, self.0.port).to_socket_addrs()? {
            if !addr.ip().is_loopback() {
                continue;
            }
            match TcpStream::connect_timeout(&addr, limit) {
                Ok(stream) => return Ok(Box::new(stream)),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

impl Stream for TcpStream {
    fn give(&self, limit: Duration) -> io::Result<()> {
        // Zero would mean no limit at all.
        let limit = Some(limit.max(Duration::from_millis(1)));
        self.set_nodelay(true)?;
        self.set_read_timeout(limit)?;
        self.set_write_timeout(limit)
    }

    fn has_reply(&self) -> bool {
        if self.set_nonblocking(true).is_err() {
            return true;
        }
        let peeked = self.peek(&mut [0]);
        let silent = matches!(peeked, Err(e) if e.kind() == ErrorKind::WouldBlock);
        self.set_nonblocking(false).is_err() || !silent
    }
}

pub(super) struct Request<'a> {
    pub method: &'static str,
    /// With its query. Made of our own words, numbers and checked ids only.
    pub path: String,
    pub content_type: &'static str,
    /// Sent one after the other.
    pub body: Vec<&'a [u8]>,
}

#[derive(Debug)]
pub(super) struct Reply {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    /// The board may have given one before it, which got lost.
    pub resent: bool,
}

/// Why there is no reply.
#[derive(Debug)]
pub(super) enum Broken {
    /// Nothing was sent.
    NotConnected(io::Error),
    /// The board may have got the request, and may have done it.
    Lost(io::Error),
    /// Something else answers at this address.
    Foreign(&'static str),
}

pub(super) fn exchange(
    dial: &dyn Dial,
    host: &str,
    by: &Identity,
    request: &Request,
    limit: Duration,
) -> Result<Reply, Broken> {
    let mut stream = dial.dial(limit).map_err(Broken::NotConnected)?;
    stream.give(limit).map_err(Broken::Lost)?;
    // A failed write isn't the end: a board that refuses a push answers first and closes later.
    let sent = send(&mut *stream, host, by, request);
    let reply = receive(&mut *stream);
    match (sent, reply) {
        (Err(e), Err(Broken::Lost(_))) => Err(Broken::Lost(e)),
        (_, reply) => reply,
    }
}

fn send(stream: &mut dyn Stream, host: &str, by: &Identity, request: &Request) -> io::Result<()> {
    let mut head = format!(
        "{} {} HTTP/1.1\r\nHost: {host}\r\nAuthorization: {}\r\nConnection: close\r\n",
        request.method,
        request.path,
        by.caller.authorization()
    );
    if let Some(from) = &by.from {
        head += &format!("{FROM}: {}\r\n", from.header());
    }
    if !request.body.is_empty() {
        let length: usize = request.body.iter().map(|part| part.len()).sum();
        head += &format!(
            "Content-Type: {}\r\nContent-Length: {length}\r\n",
            request.content_type
        );
    }
    stream.write_all((head + "\r\n").as_bytes())?;
    for chunk in request.body.iter().flat_map(|part| part.chunks(CHUNK)) {
        if stream.has_reply() {
            return Ok(());
        }
        stream.write_all(chunk)?;
    }
    stream.flush()
}

fn receive(stream: &mut dyn Stream) -> Result<Reply, Broken> {
    let mut read = Vec::new();
    let mut chunk = [0; 8 * 1024];
    loop {
        let n = stream.read(&mut chunk).map_err(Broken::Lost)?;
        if n == 0 {
            return Err(cut());
        }
        read.extend_from_slice(&chunk[..n]);
        if let Some((mut reply, length, head)) = head_of(&read)? {
            reply.body = read.split_off(head);
            let left = length.saturating_sub(reply.body.len() as u64);
            let more = Read::take(&mut *stream, left).read_to_end(&mut reply.body);
            more.map_err(Broken::Lost)?;
            if (reply.body.len() as u64) < length {
                return Err(cut());
            }
            return Ok(reply);
        }
        if read.len() > MAX_HEAD {
            return Err(Broken::Foreign("its reply has no end of the headers"));
        }
    }
}

fn cut() -> Broken {
    Broken::Lost(ErrorKind::UnexpectedEof.into())
}

/// The reply without its body, how long that is and where it starts; `None` while the head isn't whole.
fn head_of(read: &[u8]) -> Result<Option<(Reply, u64, usize)>, Broken> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut head = httparse::Response::new(&mut headers);
    let parsed = head
        .parse(read)
        .map_err(|_| Broken::Foreign("its reply isn't HTTP"))?;
    let (httparse::Status::Complete(end), Some(status)) = (parsed, head.code) else {
        return Ok(None);
    };
    let header = |name: &str| {
        let found = head
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name));
        found.and_then(|h| std::str::from_utf8(h.value).ok())
    };
    if (300..400).contains(&status) {
        return Err(Broken::Foreign("it answers with a redirect"));
    }
    // The board always says it. Without it, a reply that was cut off would look like a whole one.
    let length = header("content-length").and_then(|v| v.trim().parse().ok());
    let length = length.filter(|n| *n <= MAX_BODY && header("transfer-encoding").is_none());
    let length = length.ok_or(Broken::Foreign("its reply doesn't say how long it is"))?;
    let reply = Reply {
        status,
        content_type: header("content-type").unwrap_or_default().to_owned(),
        body: Vec::new(),
        resent: false,
    };
    Ok(Some((reply, length, end)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Caller;
    use crate::model::Role;

    /// A board that has said this and closed its side: nothing can be written to it.
    struct Said(Vec<u8>);

    impl Read for Said {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            // Byte by byte, so that every border falls between two reads once.
            let n = self.0.len().min(1);
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0.drain(..n);
            Ok(n)
        }
    }

    impl Write for Said {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Stream for Said {
        fn give(&self, _: Duration) -> io::Result<()> {
            Ok(())
        }
        fn has_reply(&self) -> bool {
            false
        }
    }

    impl Dial for &'static str {
        fn dial(&self, _: Duration) -> io::Result<Box<dyn Stream>> {
            Ok(Box::new(Said(self.as_bytes().to_vec())))
        }
    }

    fn read(reply: &str) -> Result<Reply, Broken> {
        receive(&mut Said(reply.into()))
    }

    #[test]
    fn a_refusal_is_heard_even_if_the_board_took_no_more() {
        let by = Identity {
            caller: Caller::Role(Role::new("engineering").unwrap()),
            from: None,
        };
        let request = Request {
            method: "POST",
            path: "/x".into(),
            content_type: "a/b",
            body: vec![b"much"],
        };
        let say = |dial: &'static str| exchange(&dial, "h", &by, &request, Duration::ZERO);
        let refused = say("HTTP/1.1 413 Content Too Large\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(refused.unwrap().status, 413);
        let nothing = say("").unwrap_err();
        assert!(matches!(nothing, Broken::Lost(e) if e.kind() == ErrorKind::BrokenPipe));
    }

    #[test]
    fn a_reply_is_whole_or_it_is_lost() {
        let whole = "HTTP/1.1 200 OK\r\ncontent-type: a/b\r\nContent-Length: 4\r\n\r\nbody";
        let reply = read(whole).unwrap();
        assert_eq!(
            (reply.status, &*reply.content_type, &*reply.body),
            (200, "a/b", &b"body"[..])
        );
        for end in [0, 5, 40, whole.len() - 4, whole.len() - 1] {
            let cut = read(&whole[..end]);
            assert!(matches!(cut, Err(Broken::Lost(_))), "{end}: {cut:?}");
        }
    }

    #[test]
    fn what_no_board_says_is_not_taken_for_a_reply() {
        for foreign in [
            "SSH-2.0-OpenSSH_9.9\r\n\r\n".to_owned(),
            "HTTP/1.1 302 Found\r\nLocation: http://evil.example/\r\nContent-Length: 0\r\n\r\n"
                .into(),
            "HTTP/1.1 200 OK\r\n\r\nno length".into(),
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 1\r\n\r\n1".into(),
            "HTTP/1.1 200 OK\r\nContent-Length: 1073741825\r\n\r\n".into(),
            format!("HTTP/1.1 200 OK\r\nx: {}", "y".repeat(MAX_HEAD)),
        ] {
            let read = read(&foreign);
            assert!(matches!(read, Err(Broken::Foreign(_))), "{read:?}");
        }
    }
}
