//! The `Range` header of a request for a file (RFC 9110, section 14): a media player reads a file in
//! parts. From a server that can't give them Chrome plays, but any jump goes back to the start.
//!
//! One range of bytes is served. Everything else gets the whole file, as the RFC allows: several ranges,
//! another unit, a value that is no range.

use std::ops::Range;

use axum::http::{header, HeaderMap, Method};

/// What to send of a file.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Wanted {
    Whole,
    Part(Range<u64>),
    /// The range begins after the end of the file.
    Outside,
}

/// The header, if it counts. Only `GET` knows ranges. `If-Range` names the version that the client has
/// begun to read, by a mark that the board never gives out, so it can't be the one that is stored.
pub(super) fn asked(method: &Method, headers: &HeaderMap) -> Option<String> {
    let mut given = headers.get_all(header::RANGE).iter();
    let (Some(range), None) = (given.next(), given.next()) else {
        return None;
    };
    let counts = method == Method::GET && !headers.contains_key(header::IF_RANGE);
    counts.then(|| range.to_str().ok().map(Into::into))?
}

/// What `range` means for a file of `size` bytes.
pub(super) fn wanted(range: Option<&str>, size: u64) -> Wanted {
    range.and_then(|r| parse(r, size)).unwrap_or(Wanted::Whole)
}

fn parse(range: &str, size: u64) -> Option<Wanted> {
    let (unit, range) = range.split_once('=')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let part = match range.split_once('-')? {
        ("", last) => match number(last)? {
            0 => return Some(Wanted::Outside),
            // No `Content-Range` can say "all of nothing".
            _ if size == 0 => return None,
            last => size.saturating_sub(last)..size,
        },
        (first, "") => number(first)?..size,
        (first, last) => {
            let (first, last) = (number(first)?, number(last)?);
            if last < first {
                return None;
            }
            first..size.min(last.saturating_add(1))
        }
    };
    Some(if part.start < size {
        Wanted::Part(part)
    } else {
        Wanted::Outside
    })
}

/// Digits only: `parse` alone would take a `+`. One too big for the type is past the end of any file.
fn number(digits: &str) -> Option<u64> {
    let ok = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    ok.then(|| digits.parse().unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_range_is_a_part_or_outside() {
        for (range, part) in [
            ("bytes=0-", 0..1000),
            ("bytes=0-1", 0..2),
            ("bytes=999-", 999..1000),
            ("bytes=200-299", 200..300),
            ("bytes=200-5000", 200..1000),
            ("bytes=200-99999999999999999999999", 200..1000),
            ("bytes=-500", 500..1000),
            ("bytes=-5000", 0..1000),
            ("Bytes=0-0", 0..1),
        ] {
            assert_eq!(wanted(Some(range), 1000), Wanted::Part(part), "{range}");
        }
        for range in [
            "bytes=1000-",
            "bytes=1000-1001",
            "bytes=99999999999999999999999-",
            "bytes=-0",
        ] {
            assert_eq!(wanted(Some(range), 1000), Wanted::Outside, "{range}");
        }
    }

    #[test]
    fn anything_else_is_the_whole_file() {
        for range in [
            "bytes=0-1,5-6",
            "bytes=0-1,",
            "bytes=2-1",
            "bytes=-",
            "bytes=",
            "bytes",
            "",
            "bytes=+1-2",
            "bytes=1-+2",
            "bytes= 0-1",
            "bytes=0-1-2",
            "bytes=--1",
            "bytes=a-b",
            "bytes=0x0-0x1",
            "seconds=0-1",
        ] {
            assert_eq!(wanted(Some(range), 1000), Wanted::Whole, "{range}");
        }
        assert_eq!(wanted(None, 1000), Wanted::Whole);
    }

    #[test]
    fn an_empty_file_has_no_part() {
        assert_eq!(wanted(Some("bytes=0-"), 0), Wanted::Outside);
        assert_eq!(wanted(Some("bytes=-1"), 0), Wanted::Whole);
    }
}
