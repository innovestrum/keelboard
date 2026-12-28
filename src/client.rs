//! The agents' calls from the agent's side (ADR-0015), over the board's HTTP routes (ADR-0014). The
//! command line prints what it returns, and the MCP server (ADR-0016) hands it on.
//!
//! It may hold the role's token and passes on what others wrote: the token is in no error and no `Debug`, and
//! the texts stay data. Whoever prints them uses [`text`].

use std::io::ErrorKind;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::api::PUSH_TYPE;
use crate::blobs::BlobId;
use crate::config::{is_attended, ClientConfig};
use crate::model::{is_name_byte, with_project};
use crate::session::Claude;
use crate::store::is_id;

pub mod doctor;
mod error;
mod files;
mod http;
mod identity;
mod relay;
mod take;
pub mod text;
mod token;
mod trial;

pub use error::{Class, ClientError, Refusal};
use files::Outgoing;
pub(crate) use files::{ask_of, paths_in, read_ask};
use http::{exchange, Broken, Dial, Loopback, Reply, Request};
use identity::Identity;
pub use token::{Caller, Token, TokenError};
pub use trial::try_template;
pub(crate) use trial::{ask_paths, base64};

/// A wait that takes no answers.
const PEEK: &str = "inbox/peek";
const JSON: &str = "application/json";
/// How long a reply may show no progress. The board lets an inbox wait 25 s, and a push with files 30 s
/// for its turn.
const REPLY_WITHIN: Duration = Duration::from_secs(60);
/// How long after the first failure a call is still tried again: a restart of the board fits in.
const PATIENCE: Duration = Duration::from_secs(10);
const FIRST_PAUSE: Duration = Duration::from_millis(500);
/// Between two tries of a wait whose board is away.
const LONGEST_PAUSE: Duration = Duration::from_secs(5);
/// How long a wait whose time is over still tries to read the inbox, if it hasn't yet.
const LAST_READING: Duration = Duration::from_secs(3);
/// A wait that ends sooner than this was none, such as at a board that is stopping.
const SHORTEST_WAIT: Duration = Duration::from_secs(1);

pub type Result<T> = std::result::Result<T, ClientError>;

/// Each call blocks until its reply is there. Shared between threads, calls don't wait for each other.
pub struct Client {
    dial: Box<dyn Dial>,
    /// Goes into the `Host` header and into messages.
    host: String,
    identity: identity::Known,
    notice: Box<dyn Fn(&str) + Send + Sync>,
    limit: Option<Duration>,
}

/// What a `settle` acknowledges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settles {
    /// The answer with this `answerVersion`.
    Answer(i64),
    /// That the owner took the ask off the board.
    Removal,
}

/// How a wait ended, with the inbox as it is now.
#[derive(Debug, Clone, PartialEq)]
pub enum Waited {
    New(Value),
    TimeOver(Value),
}

/// Where an ask stands that the calling session has put up itself.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OwnAsk {
    pub id: String,
    pub state: String,
    /// There is an answer to settle.
    pub answer_version: Option<i64>,
    /// The session has got what the owner did to it.
    #[serde(default)]
    pub fetched: bool,
    /// And not only by a wake, which says no more than that there is something.
    #[serde(default)]
    pub read: bool,
    /// Another session had it before.
    #[serde(default)]
    pub taken: bool,
}

/// What a wait asks the board again and again, and what it knows by now.
struct Watch {
    call: &'static str,
    cursor: i64,
    /// The last reply.
    seen: Value,
    /// The first reading may have got a reply that was lost.
    resent: bool,
    /// Why the board doesn't reply, while it doesn't.
    away: Option<ClientError>,
    pause: Duration,
    /// The sessions that ran then. What one leaves that has gone since, the board tells at once.
    there: Vec<String>,
    /// Without one the board has one cursor for the whole role, and that only ever goes back at a restore.
    is_session: bool,
}

/// Why a [`Watch`] stops.
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    /// The owner has done something.
    News,
    /// The board was away and is back, with nothing new.
    Back,
    Over,
}

/// Why one try brought nothing.
enum Failed {
    /// The next try may work.
    Passing {
        error: ClientError,
        may_have_arrived: bool,
    },
    ForGood(ClientError),
}

impl Client {
    pub fn new(config: ClientConfig) -> Self {
        Client {
            host: config.address.authority(),
            dial: Box::new(Loopback(config.address)),
            identity: identity::Known::new(config.caller, config.is_open),
            notice: Box::new(|_| {}),
            limit: None,
        }
    }

    /// Gets a line whenever a call takes longer because the board is away. No text of the board is in it.
    pub fn on_notice(mut self, notice: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.notice = Box::new(notice);
        self
    }

    /// For a call from a session of Claude Code, whose process `claude` is. A hook knows the session itself.
    pub(crate) fn at(mut self, claude: Option<Claude>, session: Option<&str>) -> Self {
        self.identity.at(claude, session);
        self
    }

    /// Every call from now on is one of this role, if nothing that was set says who calls.
    pub fn with_role(self, said: &str) -> Result<Self> {
        self.identity.say(said)?;
        Ok(self)
    }

    /// From now on a call that isn't a wait gives up after `limit`, second tries included.
    pub fn within(mut self, limit: Duration) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Puts up `ask`, a draft if its `status` says so, or corrects the one that has `version`. Files that an
    /// entry of its `files` or a value in its `data` names by `path` go along.
    pub fn push(
        &self,
        id: &str,
        mut ask: Map<String, Value>,
        version: Option<i64>,
    ) -> Result<Value> {
        self.identity.take_role(&mut ask, version.is_some())?;
        let files = Outgoing::take(&mut ask)?;
        let mut call = json!({ "id": self.checked(id)?, "ask": ask });
        if let Some(version) = version {
            call["version"] = version.into();
        }
        let mut reply = self.post_with("push", call, &files)?;
        files.name_downloads(&mut reply);
        Ok(self.with_page(id, reply))
    }

    /// The ids of what sessions that have ended have left with the owner's word on it, in the whole project. An older
    /// board refuses this.
    pub(crate) fn left_behind(&self) -> Result<Vec<String>> {
        let reply = self.call(&get("inbox/left".into()))?;
        let ids = reply["left"].as_array().into_iter().flatten();
        // A session can name any board, and these go to its agent.
        let ids = ids.filter_map(Value::as_str).filter(|id| is_id(id));
        Ok(ids.map(Into::into).collect())
    }

    /// [`Client::post`] with `files` behind it, if there are any.
    fn post_with(&self, call: &str, mut body: Value, files: &Outgoing) -> Result<Value> {
        if files.is_empty() {
            return self.post(call, &body);
        }
        body["uploads"] = files.announced();
        let line = body.to_string() + "\n";
        let mut body = vec![line.as_bytes()];
        body.extend(files.bytes.iter().map(Vec::as_slice));
        self.call(&Request {
            method: "POST",
            path: format!("/api/agent/{call}"),
            content_type: PUSH_TYPE,
            body,
        })
    }

    /// Where the owner sees the ask: whoever put it up can hand them the link.
    fn with_page(&self, id: &str, mut reply: Value) -> Value {
        // Only the board knows whether this project is its own one, whose asks go by their id alone.
        let address = reply.as_object_mut().and_then(|r| r.remove("address"));
        let address = address.as_ref().and_then(Value::as_str).unwrap_or(id);
        let is_own = reply.as_object_mut().and_then(|r| r.remove("ownSession"));
        if reply["state"] == "open" || reply["state"] == "proposed" {
            reply["page"] = format!("{}/#{address}", self.page()).into();
            // An older board doesn't say it, and there the plugin's hook can't wait for the answer.
            if is_own == Some(true.into()) && self.is_waited_for() {
                reply["wakes"] = true.into();
            }
        }
        reply
    }

    /// The address of the owner's page.
    pub fn page(&self) -> String {
        format!("http://{}", self.host)
    }

    /// Says how the owner calls this caller's project, and where the refs of its asks lead, as in
    /// `KEELBOARD_REF_LINKS`.
    pub fn name_project(&self, name: &str, ref_links: &str) -> Result<Value> {
        self.post("project", &json!({ "name": name, "refLinks": ref_links }))
    }

    /// What the owner wants to be asked about in this caller's project, as `rule`: empty if that no longer counts, null
    /// if there never was any.
    pub fn rule(&self) -> Result<Value> {
        self.call(&get("rule".into()))
    }

    /// Asks the owner whether `words` are to be that from now on, or with none in them, whether nothing is.
    pub fn propose_rule(&self, words: &str) -> Result<Value> {
        Ok(self.with_its_page(self.post("rule", &json!({ "rule": words }))?))
    }

    /// Puts up the draft whose `version` was reviewed.
    pub fn publish(&self, id: &str, version: i64) -> Result<Value> {
        let call = json!({ "id": self.checked(id)?, "version": version, "publish": true });
        Ok(self.with_page(id, self.post("push", &call)?))
    }

    /// Everything the owner did that this role hasn't settled, and the cursor it stands at.
    pub fn inbox(&self) -> Result<Value> {
        self.call(&get("inbox".into()))
    }

    /// The inbox, once there is something new in it or `limit` is over. New is what came after the cursor
    /// `since`; without one, anything the agent can settle. The first reading has to reach the board within
    /// 10 s, so that a wrong address shows. After that a board that is away, or restarts, is waited for.
    pub fn wait(&self, since: Option<i64>, limit: Duration) -> Result<Waited> {
        let _waits = self.identity.waits();
        let until = Instant::now() + limit;
        let mut watch = self.watch("inbox", until)?;
        if watch.has_news(since) {
            return Ok(Waited::New(watch.seen));
        }
        loop {
            match self.next(&mut watch, until)? {
                Stop::News => return Ok(Waited::New(watch.seen)),
                Stop::Back => {}
                Stop::Over => {
                    return match watch.away.take() {
                        // The board may have come back during the last pause.
                        Some(away) => match self.once(&get("inbox".into()), SHORTEST_WAIT) {
                            Ok(inbox) => self.waited(inbox, &watch),
                            Err(Failed::ForGood(error)) => Err(error),
                            Err(Failed::Passing { .. }) => Err(away),
                        },
                        None => Ok(Waited::TimeOver(watch.seen)),
                    };
                }
            }
        }
    }

    /// The same, but once there is something new it goes on until nothing more has come for `quiet`, or
    /// `limit` is over. New to that is all the owner does. What is there at the start counts from then, and a
    /// board that is away isn't quiet. Until the end the answers stay on the board: its page tells the owner
    /// which of them an agent has.
    pub fn wait_for_quiet(
        &self,
        since: Option<i64>,
        limit: Duration,
        quiet: Duration,
    ) -> Result<Waited> {
        let _waits = self.identity.waits();
        let until = Instant::now() + limit;
        let mut watch = self.watch(PEEK, until)?;
        self.to_settle(&watch.seen)?;
        let mut news = watch.has_news(since);
        loop {
            let now = Instant::now();
            let end = if news { until.min(now + quiet) } else { until };
            match self.next(&mut watch, end)? {
                Stop::News => news = true,
                Stop::Back => {}
                // Away for longer than the quiet time.
                Stop::Over if watch.away.is_some() && Instant::now() < until => {}
                Stop::Over if Instant::now() < until => {
                    let left = until.saturating_duration_since(Instant::now());
                    match self.once(&get("inbox".into()), left.min(REPLY_WITHIN)) {
                        Ok(inbox) => return Ok(Waited::New(inbox)),
                        Err(Failed::ForGood(error)) => return Err(error),
                        Err(Failed::Passing { error, .. }) => self.lost(&mut watch, error),
                    }
                }
                Stop::Over => {
                    let last = Instant::now() + LAST_READING;
                    let last = self.patiently(&get("inbox".into()), Some(last))?;
                    let inbox = self.json_of(&last)?;
                    return match news {
                        true => Ok(Waited::New(inbox)),
                        false => self.waited(inbox, &watch),
                    };
                }
            }
        }
    }

    /// The last thing the owner did to an ask of this role. No answer counts as fetched for it.
    pub fn cursor(&self) -> Result<i64> {
        self.cursor_of(&self.call(&get(PEEK.into()))?)
    }

    /// The same, once the owner has done something after `since`, or when the board ends the wait, after 25 s.
    /// There is no second try: a board that says nothing for `limit` is away.
    pub fn next_cursor(&self, since: i64, limit: Duration) -> Result<i64> {
        self.cursor_of(&self.peek(Some(since), limit)?)
    }

    fn peek(&self, since: Option<i64>, limit: Duration) -> Result<Value> {
        let since = since.map_or_else(String::new, |since| format!("?since={since}"));
        match self.once(&get(format!("{PEEK}{since}")), limit) {
            Ok(peeked) => Ok(peeked),
            Err(Failed::ForGood(error) | Failed::Passing { error, .. }) => Err(error),
        }
    }

    /// The asks of this very session that aren't settled, and the cursor: at once, or as with
    /// [`Client::next_cursor`]. `None` from an older board.
    pub(crate) fn own_asks(
        &self,
        since: Option<i64>,
        limit: Duration,
    ) -> Result<(i64, Option<Vec<OwnAsk>>)> {
        let mut peeked = self.peek(since, limit)?;
        let cursor = self.cursor_of(&peeked)?;
        let own = peeked.get_mut("own").map(Value::take);
        let own = own.map(serde_json::from_value).transpose();
        let own =
            own.map_err(|_| self.no_board("it doesn't say where the session's asks stand"))?;
        Ok((cursor, own))
    }

    /// Whether the owner's answer has the calling session go on once it is closed (ADR-0029). Not known to do so is no.
    pub(crate) fn wakes_closed(&self) -> bool {
        let reply = self.call(&get("wakes".into()));
        reply.is_ok_and(|reply| reply["wakes"] == true)
    }

    /// Says that the session is handed what the owner did to `asks`, and returns the ids of those that it didn't
    /// have yet.
    pub(crate) fn tell(&self, asks: &[OwnAsk]) -> Result<Vec<String>> {
        let told = |ask: &OwnAsk| json!({ "id": ask.id, "answerVersion": ask.answer_version });
        let told: Vec<_> = asks.iter().map(told).collect();
        let body = json!({ "asks": told }).to_string();
        let reply = self.patiently(&post("inbox/told", &body), None)?;
        if reply.resent {
            // The first try may be what they were told by. Better twice than never.
            return Ok(asks.iter().map(|ask| ask.id.clone()).collect());
        }
        let reply = self.json_of(&reply)?;
        let new = reply["new"].as_array().into_iter().flatten();
        Ok(new.filter_map(|id| Some(id.as_str()?.to_owned())).collect())
    }

    /// Whether the board knows of which session these calls are.
    pub(crate) fn is_session(&self) -> bool {
        self.identity.is_session()
    }

    /// Whether a hook of the plugin wakes the calling session with the answer to what it has asked.
    pub(crate) fn is_waited_for(&self) -> bool {
        self.identity.is_waited_for() && is_attended()
    }

    /// The first reading of a wait.
    fn watch(&self, call: &'static str, until: Instant) -> Result<Watch> {
        let there = self.identity.there();
        let first = until.min(Instant::now() + PATIENCE);
        let first = self.patiently(&get(call.into()), Some(first))?;
        let seen = self.json_of(&first)?;
        Ok(Watch {
            call,
            cursor: self.cursor_of(&seen)?,
            seen,
            resent: first.resent,
            away: None,
            pause: FIRST_PAUSE,
            there,
            is_session: self.identity.is_session(),
        })
    }

    /// Waits for the owner until `until`, and for a board that is away.
    fn next(&self, watch: &mut Watch, until: Instant) -> Result<Stop> {
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(Stop::Over);
            }
            let asked = Instant::now();
            let there = self.identity.there();
            let has_one_gone = watch.there.iter().any(|id| !there.contains(id));
            // The board answers this at once. A wait would tell nothing until it is over: not of a board that is
            // back, nor of what a session has left.
            let is_plain = watch.away.is_some() || has_one_gone;
            let read = match is_plain {
                true => watch.call.into(),
                false => format!("{}?since={}", watch.call, watch.cursor),
            };
            match self.once(&get(read), left.min(REPLY_WITHIN)) {
                Ok(seen) => {
                    let back = watch.away.take().is_some();
                    if back {
                        (self.notice)("the board is back");
                    }
                    watch.pause = FIRST_PAUSE;
                    let cursor = self.cursor_of(&seen)?;
                    let is_new = watch.take_in(seen, cursor, is_plain);
                    watch.there = there;
                    if is_new {
                        return Ok(Stop::News);
                    }
                    if asked.elapsed() < SHORTEST_WAIT {
                        sleep(SHORTEST_WAIT.min(left));
                    }
                    if back {
                        return Ok(Stop::Back);
                    }
                }
                Err(Failed::ForGood(error)) => return Err(error),
                // The board was there, and the time ran out while it waited for the owner.
                Err(Failed::Passing { .. }) if watch.away.is_none() && Instant::now() >= until => {}
                Err(Failed::Passing { error, .. }) => {
                    self.lost(watch, error);
                    let left = until.saturating_duration_since(Instant::now());
                    sleep(watch.pause.min(left));
                    watch.pause = (watch.pause * 2).min(LONGEST_PAUSE);
                }
            }
        }
    }

    fn lost(&self, watch: &mut Watch, why: ClientError) {
        if watch.away.replace(why).is_none() {
            (self.notice)("the board is away, still waiting");
        }
    }

    /// How a wait ended with this `inbox`.
    fn waited(&self, inbox: Value, watch: &Watch) -> Result<Waited> {
        let cursor = self.cursor_of(&inbox)?;
        Ok(
            match watch.has_moved(cursor, &inbox) || watch.has_more(&inbox) {
                true => Waited::New(inbox),
                false => Waited::TimeOver(inbox),
            },
        )
    }

    /// Locks an answer, or acknowledges a removal. `record` says where the decision is written down.
    pub fn settle(&self, id: &str, what: Settles, record: Option<&str>) -> Result<Value> {
        let mut call = json!({ "id": self.checked(id)? });
        if let Settles::Answer(version) = what {
            call["answerVersion"] = version.into();
        }
        if let Some(record) = record {
            call["record"] = record.into();
        }
        self.post("settle", &call)
    }

    pub fn withdraw(&self, id: &str, version: i64, reason: &str) -> Result<Value> {
        let call = json!({ "id": self.checked(id)?, "version": version, "reason": reason });
        self.post("withdraw", &call)
    }

    /// The role's own asks, without their texts.
    pub fn mine(&self) -> Result<Value> {
        self.call(&get("mine".into()))
    }

    /// The number of the board's program. It says it when it refuses a call that it doesn't know (ADR-0023).
    pub fn version(&self) -> Result<Option<String>> {
        match self.call(&get("version".into())) {
            Err(ClientError::Refused(refusal)) if refusal.code == "unknown_call" => {
                let (_, rest) = refusal
                    .message()
                    .split_once("keelboard ")
                    .unwrap_or_default();
                let version = rest.split([',', ' ']).next();
                Ok(version.filter(|v| !v.is_empty()).map(Into::into))
            }
            other => other.map(|_| None),
        }
    }

    /// One ask with its texts: an own one, or another role's draft.
    pub fn read(&self, id: &str) -> Result<Value> {
        self.call(&get(format!("mine?id={}", self.checked(id)?)))
    }

    /// The same for the agent itself, which then has the answer.
    pub fn read_out(&self, id: &str) -> Result<Value> {
        let reply = self.read(id)?;
        let is_removed = reply["state"] == "removed";
        if self.is_session() && (is_removed || reply["state"] == "answered") {
            let answer_version = reply["answer"]["answerVersion"].as_i64();
            // Without it the hook tells the agent once more.
            let _ = self.tell(&[OwnAsk {
                id: self.checked(id)?.to_owned(),
                state: String::new(),
                answer_version: answer_version.filter(|_| !is_removed),
                fetched: false,
                read: false,
                taken: false,
            }]);
        }
        Ok(reply)
    }

    /// The same, and its files saved in `dir`. `saved` in the reply says which is where, and which one the
    /// board no longer has.
    pub fn read_with_files(&self, id: &str, dir: &Path) -> Result<Value> {
        let mut reply = self.read_out(id)?;
        let mut saved = Vec::new();
        for file in files::named_in(&reply["ask"]) {
            saved.push(match self.file(id, file)? {
                Some(Reply {
                    content_type, body, ..
                }) => {
                    let path = files::save(dir, file, &content_type, &body)?;
                    json!({ "url": file.url(), "path": path.to_string_lossy() })
                }
                None => json!({ "url": file.url(), "missing": true }),
            });
        }
        reply["saved"] = saved.into();
        Ok(reply)
    }

    /// The templates that an ask of this project can name, each with what it is for and an example of its data.
    pub fn templates(&self) -> Result<Value> {
        self.call(&get("template".into()))
    }

    /// The file of a template, the current one or `version`, as `html` in the reply; or saved as `out`.
    pub fn read_template(
        &self,
        name: &str,
        version: Option<i64>,
        out: Option<&Path>,
    ) -> Result<Value> {
        let version = version.map(|version| format!("&version={version}"));
        let query = format!(
            "template?name={}{}",
            self.checked(name)?,
            version.unwrap_or_default()
        );
        let mut reply = self.call(&get(query))?;
        if let Some(out) = out {
            let html = reply["html"].take();
            let html = html
                .as_str()
                .ok_or_else(|| self.no_board("it sent no template"))?;
            let saved = trial::save(out, html)?;
            if let Some(fields) = reply.as_object_mut() {
                fields.remove("html");
                fields.insert("saved".into(), saved.to_string_lossy().into());
            }
        }
        Ok(reply)
    }

    /// Asks the owner whether the file `path` may come into the project's set as `name`, or take the place of the
    /// one that is there at `version`. They see it with the ask in the file `example`, or with its own example.
    pub fn save_template(
        &self,
        name: &str,
        path: &Path,
        version: Option<i64>,
        example: Option<&Path>,
    ) -> Result<Value> {
        let mut call = json!({ "name": self.checked(name)?, "html": files::read_template(path)? });
        if let Some(version) = version {
            call["version"] = version.into();
        }
        let mut files = Outgoing::default();
        if let Some(example) = example {
            let mut ask = trial::example_in(example)?;
            files = Outgoing::take(&mut ask)?;
            call["ask"] = ask.into();
        }
        Ok(self.with_its_page(self.post_with("template", call, &files)?))
    }

    /// Asks the owner whether the template may go out of the project's set.
    pub fn remove_template(&self, name: &str, version: i64) -> Result<Value> {
        let call = json!({ "name": self.checked(name)?, "version": version });
        Ok(self.with_its_page(self.post("template/remove", &call)?))
    }

    fn with_its_page(&self, reply: Value) -> Value {
        let id = reply["ask"].as_str().unwrap_or_default().to_owned();
        self.with_page(&id, reply)
    }

    fn file(&self, ask: &str, file: BlobId) -> Result<Option<Reply>> {
        let request = get(format!("mine?id={}&file={file}", self.checked(ask)?));
        match self.patiently(&request, None) {
            Ok(reply) => Ok(Some(reply)),
            Err(ClientError::Refused(refusal)) if refusal.code == "not_found" => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// An id that can stand in a query as it is. Every call asks here first: a key pasted in its place would
    /// come back in the board's refusal. The id of an ask of this project can have the project in front, as in the
    /// link to it.
    fn checked<'a>(&self, id: &'a str) -> Result<&'a str> {
        let (project, short) = with_project(id).unwrap_or((None, id));
        let id = match project.as_ref() == self.identity.project() {
            true => short,
            false => id,
        };
        if !id.is_empty() && id.bytes().all(is_name_byte) {
            return Ok(id);
        }
        let rule = "an id has only lower-case letters, digits and -";
        Err(ClientError::Ask(rule.into()))
    }

    fn post(&self, call: &str, body: &Value) -> Result<Value> {
        self.call(&post(call, &body.to_string()))
    }

    fn call(&self, request: &Request) -> Result<Value> {
        let reply = self.patiently(request, None)?;
        let mut json = self.json_of(&reply)?;
        if reply.resent && json["staysWith"].is_null() {
            // The first try may be what the board had already.
            json.as_object_mut().and_then(|r| r.remove("unchanged"));
        }
        Ok(json)
    }

    /// Sends `request`, and the same bytes again while the board is away or busy. The board takes every call
    /// twice (ADR-0014): it changes nothing, or is refused with what the first one did. No try goes on
    /// after `until`.
    fn patiently(&self, request: &Request, until: Option<Instant>) -> Result<Reply> {
        let until = until.or_else(|| self.limit.map(|limit| Instant::now() + limit));
        let left = || until.map(|until| until.saturating_duration_since(Instant::now()));
        let mut first_failure = None;
        let mut pause = FIRST_PAUSE;
        let mut lost = None;
        loop {
            let (error, may_have_arrived) =
                match self.attempt(request, left().unwrap_or(REPLY_WITHIN)) {
                    Ok(mut reply) => {
                        reply.resent = lost.is_some();
                        return Ok(reply);
                    }
                    Err(Failed::ForGood(e)) => return Err(resent(e, lost.is_some())),
                    Err(Failed::Passing {
                        error,
                        may_have_arrived,
                    }) => (error, may_have_arrived),
                };
            let since = *first_failure.get_or_insert_with(Instant::now);
            let over = left().is_some_and(|left| left <= pause);
            if over || since.elapsed() + pause > PATIENCE {
                // That one of the tries may have worked matters more than why the last one didn't.
                return Err(lost.unwrap_or(error));
            }
            if pause == FIRST_PAUSE {
                (self.notice)("no reply from the board yet, trying again");
            }
            if may_have_arrived {
                lost = Some(error);
            }
            sleep(pause);
            pause *= 2;
        }
    }

    fn once(&self, request: &Request, limit: Duration) -> std::result::Result<Value, Failed> {
        let reply = self.attempt(request, limit)?;
        self.json_of(&reply).map_err(Failed::ForGood)
    }

    fn attempt(&self, request: &Request, limit: Duration) -> std::result::Result<Reply, Failed> {
        let reply = match exchange(
            &*self.dial,
            &self.host,
            &self.identity.now(),
            request,
            limit,
        ) {
            Ok(reply) => reply,
            Err(Broken::Foreign(why)) => return Err(Failed::ForGood(self.no_board(why))),
            Err(Broken::NotConnected(source)) => {
                let address = self.host.clone();
                return Err(Failed::Passing {
                    error: ClientError::Unreachable { address, source },
                    may_have_arrived: false,
                });
            }
            Err(Broken::Lost(source)) => return Err(self.no_reply(source)),
        };
        if reply.status == 200 {
            return Ok(reply);
        }
        Err(self.refusal(&reply))
    }

    fn refusal(&self, reply: &Reply) -> Failed {
        let body = serde_json::from_slice(&reply.body).ok();
        let mut body: Map<String, Value> = body.unwrap_or_default();
        let Some(code) = Map::get(&body, "code").and_then(Value::as_str) else {
            // From something between here and the board, which is away.
            if matches!(reply.status, 502..=504) {
                return self.no_reply(ErrorKind::ConnectionAborted.into());
            }
            let why = format!("it answers {} without a code", reply.status);
            return Failed::ForGood(self.no_board(why));
        };
        let code = code.to_owned();
        // A name that this program sends is well-formed, so the board doesn't know what stands in front of it.
        if let (Some(project), "no_role") = (self.identity.project(), &*code) {
            let older = format!("the board is older than this program and knows no projects, such as {project}: bring it up to date");
            body.insert("message".into(), older.into());
        }
        let refusal = Refusal {
            status: reply.status,
            code,
            body,
        };
        match refusal.is_passing() {
            true => Failed::Passing {
                error: ClientError::Refused(refusal),
                may_have_arrived: false,
            },
            false => Failed::ForGood(ClientError::Refused(refusal)),
        }
    }

    fn no_reply(&self, source: std::io::Error) -> Failed {
        let address = self.host.clone();
        Failed::Passing {
            error: ClientError::NoReply { address, source },
            may_have_arrived: true,
        }
    }

    fn no_board(&self, why: impl Into<String>) -> ClientError {
        ClientError::NotABoard {
            address: self.host.clone(),
            why: why.into(),
        }
    }

    fn json_of(&self, reply: &Reply) -> Result<Value> {
        let value = serde_json::from_slice::<Value>(&reply.body).ok();
        let value = value.filter(Value::is_object);
        value.ok_or_else(|| self.no_board("its reply isn't a JSON object"))
    }

    fn cursor_of(&self, inbox: &Value) -> Result<i64> {
        let cursor = inbox.get("cursor").and_then(Value::as_i64);
        cursor.ok_or_else(|| self.no_board("its inbox has no cursor"))
    }

    fn to_settle(&self, peeked: &Value) -> Result<u64> {
        let count = peeked.get("toSettle").and_then(Value::as_u64);
        count.ok_or_else(|| self.no_board("it doesn't say how much there is to settle"))
    }
}

fn post<'a>(call: &str, body: &'a str) -> Request<'a> {
    Request {
        method: "POST",
        path: format!("/api/agent/{call}"),
        content_type: JSON,
        body: vec![body.as_bytes()],
    }
}

fn get(call: String) -> Request<'static> {
    Request {
        method: "GET",
        path: format!("/api/agent/{call}"),
        content_type: JSON,
        body: Vec::new(),
    }
}

/// A refusal of the second try can be about what the first one did, and only the caller can tell.
fn resent(error: ClientError, may_have_arrived: bool) -> ClientError {
    match error {
        ClientError::Refused(mut refusal) if may_have_arrived => {
            refusal.body.insert("resent".into(), true.into());
            ClientError::Refused(refusal)
        }
        other => other,
    }
}

impl Watch {
    /// Whether the first reading has something for whoever last heard of the cursor `since`.
    fn has_news(&mut self, since: Option<i64>) -> bool {
        let Some(since) = since else {
            return has_work(&self.seen, self.resent);
        };
        // The board knows what this session was told of what another one has left.
        let is_untold = self.seen["newLeft"] == true
            || entries(&self.seen)
                .any(|ask| ask["askedBy"].is_string() && (self.resent || ask["new"] == true));
        let cursor = std::mem::replace(&mut self.cursor, since);
        let has_moved = self.has_moved(cursor, &self.seen);
        self.go_to(cursor);
        is_untold || has_moved
    }

    /// Goes on from a reply. True if it has something that the one before hadn't.
    fn take_in(&mut self, seen: Value, cursor: i64, is_plain: bool) -> bool {
        let is_new = self.has_more(&seen);
        let has_moved = self.has_moved(cursor, &seen);
        self.seen = seen;
        if is_plain {
            self.go_to(cursor);
            return is_new || has_moved;
        }
        // To the reader of a cursor the board gives a lower one only after a restore.
        let known = std::mem::replace(&mut self.cursor, cursor);
        is_new || cursor != known
    }

    /// Whether a reading at `cursor`, which didn't say what is known here, tells of something new. A session's goes
    /// back also when another one has settled what both were told of, and that is no news. After a restore there may
    /// be some, so what it has asked itself and not settled counts then: better told twice than never.
    fn has_moved(&self, cursor: i64, seen: &Value) -> bool {
        let is_restored = || !self.is_session || has_own_work(seen);
        cursor > self.cursor || (cursor < self.cursor && is_restored())
    }

    /// The higher one stays: asked with it, a board that has never got so far says so at once.
    fn go_to(&mut self, cursor: i64) {
        self.cursor = match self.is_session {
            true => self.cursor.max(cursor),
            false => cursor,
        };
    }

    fn has_more(&self, seen: &Value) -> bool {
        left(seen).any(|id| left(&self.seen).all(|had| had != id))
    }
}

/// Whether an inbox or a [`PEEK`] has something to settle that the caller has asked itself.
fn has_own_work(seen: &Value) -> bool {
    let is_own = |ask: &Value| ask["askedBy"].is_null() && ask["kind"] != "reopened";
    // An older board tells no difference.
    let peeked = seen.get("ownToSettle").or_else(|| seen.get("toSettle"));
    entries(seen).any(is_own) || peeked.and_then(Value::as_u64) > Some(0)
}

fn entries(inbox: &Value) -> impl Iterator<Item = &Value> {
    inbox["asks"].as_array().into_iter().flatten()
}

/// The ids of what sessions that are gone have left, by an inbox or a [`PEEK`].
fn left(seen: &Value) -> impl Iterator<Item = &str> {
    let told = entries(seen).filter(|ask| ask["askedBy"].is_string());
    let peeked = seen["left"].as_array().into_iter().flatten();
    told.map(|ask| &ask["id"])
        .chain(peeked)
        .filter_map(Value::as_str)
}

/// Whether an agent has something to do. A reopened ask stays in the inbox until the owner answers again,
/// and one whose template has a problem until it is corrected: neither may end every later wait at once. A
/// problem that no inbox has held yet does: the page can tell it before the agent begins to wait. If an inbox
/// was lost on the way (`resent`), the board takes its problems for told, and nobody has read them.
fn has_work(inbox: &Value, resent: bool) -> bool {
    let is_work = |ask: &Value| {
        let problems = &ask["problems"];
        problems["new"] == true
            || (resent && problems.is_object())
            || (ask["kind"] != "reopened" && ask["kind"] != "problem")
    };
    let peeked = || inbox["toSettle"].as_u64() > Some(0) || inbox["newProblems"] == true;
    entries(inbox).any(is_work) || peeked()
}
