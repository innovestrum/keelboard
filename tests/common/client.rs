//! One HTTP request with exactly the headers a test gives it.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::Value;

/// Status, head and JSON body (null when there is none).
pub type Reply = (u16, String, Value);

pub fn open(addr: SocketAddr, line: &str, headers: &[&str]) -> TcpStream {
    let mut s = TcpStream::connect(addr).unwrap();
    let mut head = format!("{line} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    for h in headers {
        head.push_str(h);
        head.push_str("\r\n");
    }
    s.write_all((head + "\r\n").as_bytes()).unwrap();
    s
}

pub fn reply(mut s: TcpStream) -> Reply {
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    let body = serde_json::from_str(body).unwrap_or(Value::Null);
    (status, head.to_owned(), body)
}

pub fn assert_refused(reply: &Reply, status: u16, code: &str, case: &str) {
    let got = (reply.0, reply.2["code"].as_str().unwrap_or_default());
    assert_eq!(got, (status, code), "{case}: {reply:?}");
    assert!(reply.2["message"].is_string(), "{case}: {reply:?}");
}
