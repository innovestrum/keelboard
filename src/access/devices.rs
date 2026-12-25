//! Handing the sign-in on to the owner's other devices, and telling the signed-in browsers of a new
//! sign-in (ADR-0011).

use rusqlite::OptionalExtension;

use super::secret::{self, Kind, Secret};
use super::{live, Access, Result, NOW};

/// How long a code works, if nobody uses it.
const CODE_LASTS: &str = "+5 minutes";

/// What the owner takes to another device.
pub struct DeviceCode {
    pub code: Secret,
    pub expires_at: String,
}

/// What a signed-in browser should tell its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    /// Sign-ins ever made, ended ones too.
    pub made: i64,
    /// How many of those the owner hasn't been told of in this browser.
    pub unseen: i64,
    /// When the last one was made.
    pub last_made: Option<String>,
    pub code: Option<LastCode>,
}

/// What became of the last code made, for the page that shows it. A later code has another time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastCode {
    pub expires_at: String,
    pub used: bool,
}

impl Access {
    /// Makes the code that signs one other device in; the one before it stops at once. `None` if
    /// `sign_in` has ended.
    pub fn new_device_code(&mut self, sign_in: &str) -> Result<Option<DeviceCode>> {
        let Some((Kind::SignIn, made_by)) = secret::parse(sign_in) else {
            return Ok(None);
        };
        let code = Secret::random(Kind::Device)?;
        let sql = format!(
            "insert or replace into device_code(one, hash, made_by, expires_at, used)
             select 1, ?1, hash, strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{CODE_LASTS}'), 0
             from sign_ins where hash = ?2 and {} returning expires_at",
            live()
        );
        let expires_at = self.write(|tx| {
            let hashes = [code.hash(), made_by];
            let hashes = [hashes[0].as_bytes(), hashes[1].as_bytes()];
            tx.query_row(&sql, hashes, |r| r.get(0)).optional()
        })?;
        Ok(expires_at.map(|expires_at| DeviceCode { code, expires_at }))
    }

    /// As [`Access::sign_in`], with a code in place of the owner's key. It works once, and only while the
    /// sign-in that made it does: so signing that one out, all of them, or a new owner's key end it too.
    pub fn sign_in_with_code(&mut self, code: &str) -> Result<Option<Secret>> {
        let Some((Kind::Device, hash)) = secret::parse(code) else {
            return Ok(None);
        };
        let works = format!(
            "hash = ?1 and used = 0 and expires_at > {NOW} and exists(
               select 1 from sign_ins where sign_ins.hash = device_code.made_by and {})",
            live()
        );
        // Without the write lock, so that wrong codes can't hold up the rest.
        let look = format!("select exists(select 1 from device_code where {works})");
        let found = self
            .conn
            .query_row(&look, [hash.as_bytes()], |r| r.get::<_, bool>(0));
        if !self.tell_apart(found)? {
            return Ok(None);
        }
        let spend = format!("update device_code set used = 1 where {works}");
        self.new_sign_in(|tx| Ok(tx.execute(&spend, [hash.as_bytes()])? == 1))
    }

    /// Sign-ins ever made on this board.
    pub fn sign_ins_made(&self) -> Result<i64> {
        let found = self
            .conn
            .query_row("select sign_ins_made from board", [], |r| r.get(0));
        self.tell_apart(found)
    }

    /// The same for the page at the home door, which has no sign-in: what it has told of it knows itself.
    pub fn news_at_home(&self) -> Result<News> {
        let sql = "select sign_ins_made, last_sign_in_at from board";
        let found = self.conn.query_row(sql, [], |r| {
            Ok(News {
                made: r.get(0)?,
                unseen: 0,
                last_made: r.get(1)?,
                code: None,
            })
        });
        self.tell_apart(found)
    }

    /// What the browser with `sign_in` should tell; `None` if that has ended.
    pub fn news(&self, sign_in: &str) -> Result<Option<News>> {
        let Some((Kind::SignIn, hash)) = secret::parse(sign_in) else {
            return Ok(None);
        };
        let sql = format!(
            "select sign_ins_made, sign_ins_made - seen, last_sign_in_at, expires_at, used
             from sign_ins join board left join device_code
             where sign_ins.hash = ?1 and {}",
            live()
        );
        let found = self.conn.query_row(&sql, [hash.as_bytes()], |r| {
            let expires_at: Option<String> = r.get(3)?;
            let used: Option<bool> = r.get(4)?;
            Ok(News {
                made: r.get(0)?,
                unseen: r.get(1)?,
                last_made: r.get(2)?,
                code: expires_at
                    .zip(used)
                    .map(|(expires_at, used)| LastCode { expires_at, used }),
            })
        });
        self.tell_apart(found.optional())
    }

    /// The owner has seen, in the browser with `sign_in`, the notice about the first `made` sign-ins.
    /// Later ones stay to be told of, and so does everything if the board never made that many.
    pub fn note_seen(&self, sign_in: &str, made: i64) -> Result<()> {
        let Some((Kind::SignIn, hash)) = secret::parse(sign_in) else {
            return Ok(());
        };
        let written = self.conn.execute(
            "update sign_ins set seen = ?2
             where hash = ?1 and seen < ?2 and ?2 <= (select sign_ins_made from board)",
            (hash.as_bytes(), made),
        );
        self.tell_apart(written).map(drop)
    }
}
