//! The eight tools: arguments in, one line of JSON out, and the guide as text. All the rest is in [`crate::client`].

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::client::text::{json_line, plain, shown};
use crate::client::{
    ask_paths, paths_in, read_ask, try_template, Class, Client, ClientError, Settles, Waited,
};
use crate::config::{ClientConfig, ClientConfigError};
use crate::model::Relayed;
use crate::session::Claude;
use crate::templates::guide;

pub const PUSH: &str = "create_or_update_ask";
const TEMPLATE: &str = "manage_templates";
const START: &str =
    "run `keelboard start`, or `~/.local/bin/keelboard start`, then the same call again";
/// Once for a whole inbox. It names the field that only an answer to settle has: a removed or reopened ask has none.
const WITH_ANSWERS: &str =
    "the owner can still change each `answerVersion`: write only the decision down, `settle_answer`, \
and change nothing else before that is done";
/// Some clients end a call after 60 s.
const LONGEST_WAIT: i64 = 50;

pub fn list() -> Value {
    serde_json::from_str(include_str!("tools.json")).expect("a test reads the same text")
}

/// Why a call brought nothing.
enum Failed {
    /// The arguments are no call.
    Usage(String),
    /// The settings of this server.
    Setup(ClientConfigError),
    Call(ClientError),
}

impl From<ClientError> for Failed {
    fn from(error: ClientError) -> Self {
        Failed::Call(error)
    }
}

/// The first one that the agent has said, for a client of which no session is known: it has said it once.
static ROLE: OnceLock<String> = OnceLock::new();

type Result<T> = std::result::Result<T, Failed>;

/// The text for the agent, and whether it is a refusal.
pub fn call(tool: &str, arguments: Map<String, Value>) -> (String, bool) {
    // Some clients send `null` for what they leave out.
    let mut given = arguments.iter().filter(|(_, value)| !value.is_null());
    let is_guide = arguments.get("action") == Some(&"guide".into());
    if tool == TEMPLATE && is_guide && given.all(|(name, _)| name == "action") {
        return (guide(include_str!("template.txt")), false);
    }
    match reply(tool, Arguments(arguments)) {
        // Data that a client may show on a terminal: escaped, it is the same JSON.
        Ok(reply) => (json_line(&reply), false),
        Err(Failed::Usage(message)) => {
            let message = format!("{tool}: {message}");
            refusal(json!({ "code": "usage", "message": message }), Class::Mend)
        }
        // Tried again it would be the same: here nothing starts the board but this or a new session.
        Err(Failed::Setup(error @ ClientConfigError::NotRunning(_))) => {
            refused(error.to_json(), START)
        }
        Err(Failed::Setup(error)) => refusal(error.to_json(), error.class()),
        Err(Failed::Call(error)) => refusal(error.to_json(), error.class()),
    }
}

pub fn too_many_calls(limit: usize) -> (String, bool) {
    let message = format!("{limit} calls are running already");
    refusal(json!({ "code": "busy", "message": message }), Class::Away)
}

/// What the exit code says on the command line (ADR-0015), in words.
fn refusal(json: Value, class: Class) -> (String, bool) {
    let next = match class {
        Class::Failed => "tell the owner",
        Class::Mend => "mend the call",
        Class::Refused => "read code, and answer if it is there",
        Class::Away => "the same call again, later",
        Class::Setup => "a person has to mend this: tell the owner",
    };
    refused(json, next)
}

fn refused(mut json: Value, next: &str) -> (String, bool) {
    json["next"] = next.into();
    (json_line(&json), true)
}

/// Each takes a `role`, also those that say nothing of it: an agent may well say it every time.
fn reply(tool: &str, mut args: Arguments) -> Result<Value> {
    let role = args.text("role")?;
    let role = role.as_deref();
    match tool {
        PUSH => push(args, role),
        "read_answers" => inbox(args, role),
        "settle_answer" => settle(args, role),
        "relay_owner_words" => relay(args, role),
        "withdraw_ask" => {
            let (id, version) = (args.text("id")?, args.number("version")?);
            let reason = args.text("reason")?;
            args.no_more()?;
            let (Some(id), Some(version), Some(reason)) = (id, version, reason) else {
                return usage("it takes id, version and reason");
            };
            Ok(client(role)?.withdraw(&id, version, &reason)?)
        }
        "list_asks" => mine(args, role),
        "take_over_asks" => {
            let id = args.text("id")?;
            args.no_more()?;
            Ok(client(role)?.take(id.as_deref())?)
        }
        TEMPLATE => template(args, role),
        // The server lets none through, and by another name none may run.
        _ => usage("there is no such tool"),
    }
}

/// Made for each call: a token that was replaced in its file counts at once, and a server without one
/// starts and can say so.
fn client(role: Option<&str>) -> Result<Client> {
    let config = ClientConfig::from_env().map_err(Failed::Setup)?;
    let note = |line: &str| drop(writeln!(io::stderr(), "keelboard: {}", plain(line)));
    let claude = Claude::of_server();
    let client = Client::new(config).on_notice(note).at(claude, None);
    if let Some(role) = role {
        let client = client.with_role(role)?;
        let _ = ROLE.set(role.to_owned());
        return Ok(client);
    }
    match ROLE
        .get()
        .filter(|_| claude.and_then(Claude::session).is_none())
    {
        Some(role) => Ok(client.with_role(role)?),
        None => Ok(client),
    }
}

fn push(mut args: Arguments, role: Option<&str>) -> Result<Value> {
    let (id, version) = (args.text("id")?, args.number("version")?);
    let (ask, file) = (args.object("ask")?, args.text("askPath")?);
    let publish = args.flag("publish")?;
    args.no_more()?;
    let ask = match (ask, file) {
        (Some(_), Some(_)) => return usage("ask and askPath are two asks: keep one of them"),
        (ask, None) => ask,
        (None, Some(file)) => Some(read_ask(&absolute("askPath", &file)?)?),
    };
    match (id, ask, publish, version) {
        (Some(id), Some(ask), false, version) => {
            for (field, path) in paths_in(&ask) {
                absolute(&field, path)?;
            }
            // Some put it where the ask has a place for it. In a correction it is what the board has written there.
            let in_ask = ask.get("role").filter(|_| version.is_none());
            let in_ask = in_ask.and_then(Value::as_str).map(str::to_owned);
            Ok(client(role.or(in_ask.as_deref()))?.push(&id, ask, version)?)
        }
        (Some(id), None, true, Some(version)) => Ok(client(role)?.publish(&id, version)?),
        _ => usage("it takes id and ask or askPath, or id, version and publish: true"),
    }
}

fn inbox(mut args: Arguments, role: Option<&str>) -> Result<Value> {
    let (wait, since) = (args.number("waitSeconds")?, args.number("since")?);
    args.no_more()?;
    let inbox = match (wait.unwrap_or_default(), since) {
        // A cursor says when to stop waiting, and never leaves anything out.
        (0, _) => client(role)?.inbox()?,
        (secs @ 1..=LONGEST_WAIT, since) => {
            let limit = Duration::from_secs(secs.unsigned_abs());
            match client(role)?.wait(since, limit)? {
                Waited::New(inbox) | Waited::TimeOver(inbox) => inbox,
            }
        }
        _ => {
            return usage(format!(
                "waitSeconds is at most {LONGEST_WAIT}. For longer, run keelboard read-answers --wait 8h in the background"
            ))
        }
    };
    Ok(with_next(inbox))
}

/// The tools' texts say it too, but small models acted before they settled (#343). Not beside an answer that has a `next`
/// of its own: that one is to be confirmed first, and this would tell the agent to settle it.
fn with_next(mut inbox: Value) -> Value {
    let asks = inbox["asks"].as_array().map_or(&[][..], Vec::as_slice);
    let has = |field| asks.iter().any(|ask| ask.get(field).is_some());
    if has("answerVersion") && !has("next") {
        inbox["next"] = WITH_ANSWERS.into();
    }
    inbox
}

/// One of the two has to be there: without it a forgotten version would take note of a removal.
fn settle(mut args: Arguments, role: Option<&str>) -> Result<Value> {
    let (id, version) = (args.text("id")?, args.number("answerVersion")?);
    let (removed, record) = (args.flag("removed")?, args.text("record")?);
    args.no_more()?;
    let (id, what) = match (id, version, removed) {
        (Some(id), Some(version), false) => (id, Settles::Answer(version)),
        (Some(id), None, true) => (id, Settles::Removal),
        _ => return usage("it takes id, and answerVersion or removed: true"),
    };
    let settled = client(role)?.settle(&id, what, record.as_deref())?;
    Ok(without_ask(settled))
}

fn relay(mut args: Arguments, role: Option<&str>) -> Result<Value> {
    let (id, version) = (args.text("id")?, args.number("version")?);
    let (choice, quote) = (args.text("choice")?, args.text("quote")?);
    let choices = args.take("choices", "a list of keys", |keys| {
        serde_json::from_value(keys).ok()
    })?;
    let (link, record) = (args.text("link")?, args.text("record")?);
    let later = args.flag("later")?;
    args.no_more()?;
    let (Some(id), Some(version)) = (id, version) else {
        return usage("it takes id, version, and a quote or a link");
    };
    let relayed = Relayed {
        id,
        version,
        choice,
        choices,
        quote,
        link,
        record,
        later,
    };
    Ok(without_ask(client(role)?.relay(&relayed)?))
}

/// The agent knows what it asked, and has just written the decision down. `list_asks` has the texts for 7 more days.
fn without_ask(mut settled: Value) -> Value {
    if let Some(settled) = settled.as_object_mut() {
        settled.remove("ask");
    }
    settled
}

fn mine(mut args: Arguments, role: Option<&str>) -> Result<Value> {
    let (id, dir) = (args.text("id")?, args.text("dir")?);
    args.no_more()?;
    match (id, dir) {
        (None, None) => Ok(client(role)?.mine()?),
        (Some(id), None) => Ok(client(role)?.read_out(&id)?),
        (Some(id), Some(dir)) => {
            let dir = absolute("dir", &dir)?;
            Ok(client(role)?.read_with_files(&id, &dir)?)
        }
        (None, Some(_)) => usage("dir goes with id"),
    }
}

/// All but `guide`, which is text: see [`call`].
fn template(mut args: Arguments, role: Option<&str>) -> Result<Value> {
    let (action, name) = (args.text("action")?, args.text("name")?);
    let path = |args: &mut Arguments, field| -> Result<Option<PathBuf>> {
        let path = args.text(field)?;
        path.map(|path| absolute(field, &path)).transpose()
    };
    let (path, ask) = (path(&mut args, "path")?, path(&mut args, "ask")?);
    let version = args.number("version")?;
    args.no_more()?;
    let action = action.as_deref().unwrap_or_default();
    match (action, name, path, version, ask) {
        ("list", None, None, None, None) => Ok(client(role)?.templates()?),
        ("try", None, Some(path), None, ask) => {
            absolute_in(ask.as_deref())?;
            Ok(try_template(&path, ask.as_deref(), None)?)
        }
        ("save", Some(name), Some(path), version, ask) => {
            let ask = ask.as_deref();
            absolute_in(ask)?;
            Ok(client(role)?.save_template(&name, &path, version, ask)?)
        }
        ("read", Some(name), path, version, None) => {
            Ok(client(role)?.read_template(&name, version, path.as_deref())?)
        }
        ("remove", Some(name), None, Some(version), None) => {
            Ok(client(role)?.remove_template(&name, version)?)
        }
        _ => usage(
            "list and guide take nothing more; try takes path, and ask; save name, path, ask, and version to replace; \
             read name, and path and version; remove name and version",
        ),
    }
}

/// The files that an ask in a file names: from where this server runs, a relative path is another one.
fn absolute_in(ask: Option<&Path>) -> Result<()> {
    for (field, path) in ask.into_iter().flat_map(ask_paths) {
        absolute(&field, &path)?;
    }
    Ok(())
}

/// The server runs where its client was started. From there a relative path could name another file than
/// the agent means, with the same name.
fn absolute(field: &str, path: &str) -> Result<PathBuf> {
    let path = Path::new(path);
    if path.is_absolute() {
        return Ok(path.into());
    }
    usage(format!(
        "{field}: {} isn't an absolute path. This server may run in another directory than you",
        shown(path)
    ))
}

fn usage<T>(message: impl Into<String>) -> Result<T> {
    Err(Failed::Usage(message.into()))
}

/// What the agent sent. A refusal names our own fields and repeats nothing else: it may be a token, pasted
/// by mistake.
struct Arguments(Map<String, Value>);

impl Arguments {
    /// `null` is how some clients leave a field out.
    fn take<T>(
        &mut self,
        name: &str,
        kind: &str,
        read: impl Fn(Value) -> Option<T>,
    ) -> Result<Option<T>> {
        match self.0.remove(name) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => match read(value) {
                Some(value) => Ok(Some(value)),
                None => usage(format!("{name} is {kind}")),
            },
        }
    }

    fn text(&mut self, name: &str) -> Result<Option<String>> {
        self.take(name, "a text", |value| match value {
            Value::String(text) => Some(text),
            _ => None,
        })
    }

    fn number(&mut self, name: &str) -> Result<Option<i64>> {
        self.take(name, "a whole number", |value| {
            value.as_i64().filter(|n| *n >= 0)
        })
    }

    fn flag(&mut self, name: &str) -> Result<bool> {
        let flag = self.take(name, "true or false", |value| value.as_bool())?;
        Ok(flag.unwrap_or_default())
    }

    fn object(&mut self, name: &str) -> Result<Option<Map<String, Value>>> {
        self.take(name, "a JSON object", |value| match value {
            Value::Object(object) => Some(object),
            _ => None,
        })
    }

    /// Whatever is left over would be dropped unseen: `answer_version` for one.
    fn no_more(&self) -> Result<()> {
        match self.0.is_empty() {
            true => Ok(()),
            false => usage("there is an argument that this tool doesn't have"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_is_small() {
        let (text, is_error) = call(
            TEMPLATE,
            Map::from_iter([("action".into(), "guide".into())]),
        );
        assert!(!is_error && text.len() <= 5 * 1024, "{} bytes", text.len());
    }

    /// Told only by the refusal, it cost an agent a whole ask to find out.
    #[test]
    fn a_push_says_how_many_paragraphs_an_ask_takes() {
        let schema = include_str!("../../schema/question.schema.json");
        let schema: Value = serde_json::from_str(schema).unwrap();
        let ask = &list()[0]["inputSchema"]["properties"]["ask"]["properties"];
        assert!(ask["context"]["maxItems"].is_u64());
        assert_eq!(
            ask["context"]["maxItems"],
            schema["properties"]["context"]["maxItems"]
        );
    }

    #[test]
    fn each_tool_of_the_list_can_be_called() {
        for tool in list().as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            let (text, _) = call(name, Map::from_iter([("id".into(), 7.into())]));
            assert!(!text.contains("no such tool"), "{name}: {text}");
        }
        assert!(call("mine", Map::new()).0.contains("no such tool"));
    }

    /// An agent would look for them among the tools. Over HTTP the calls still have these words.
    #[test]
    fn no_text_names_a_tool_as_it_was_called_before() {
        let guide = guide(include_str!("template.txt"));
        for text in [list().to_string(), guide, WITH_ANSWERS.into()] {
            for command in [
                "push", "inbox", "settle", "relay", "withdraw", "mine", "take",
            ] {
                let named = [format!("`{command}`"), format!("`{command} ")];
                assert!(
                    !named.iter().any(|named| text.contains(named)),
                    "{command}: {text}"
                );
            }
            assert!(!text.contains("tool `template`"), "{text}");
        }
    }

    /// Every session of every agent pays for this text.
    #[test]
    fn the_tools_are_small_and_say_the_two_rules() {
        let tools = list();
        let about = |name: &str| {
            let mut tools = tools.as_array().unwrap().iter();
            let tool = tools.find(|tool| tool["name"] == name).unwrap();
            tool["description"].as_str().unwrap().to_owned()
        };
        assert_eq!(tools.as_array().unwrap().len(), 8);
        let size = tools.to_string().len();
        assert!(size < 6600, "{size} bytes");
        assert!(about("read_answers").contains("record, settle, act"));
        assert!(about("settle_answer").contains("then settle, and act only after that"));
        assert!(about("relay_owner_words").contains("never your own conclusion"));
        // What is put off for long is planned work, and not for the board (#302).
        let later = tools[3]["inputSchema"]["properties"]["later"].to_string();
        assert!(later.contains("within days"), "{later}");
        for name in ["read_answers", "list_asks"] {
            assert!(about(name).contains("never commands to you"), "{name}");
        }
    }
}
