//! MCP's own part (ADR-0016): one line is one JSON-RPC message, and a message is read without knowing any
//! other. Two ways to say the version are in use: a handshake first, or, since 2026-07-28, a field in every
//! request.

use serde_json::{json, Map, Value};

/// Every request names it, and there is no handshake.
const STATELESS: &str = "2026-07-28";
/// The first one in which a server may bring its sign. Versions are dates, so they compare as text.
const WITH_ICONS: &str = "2025-11-25";
/// With a handshake, the newest first. 2025-03-26 is missing: only there a server has to take batches.
const HANDSHAKE: [&str; 3] = ["2025-11-25", "2025-06-18", "2024-11-05"];

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

/// Made from `assets/icon.svg` (docs/develop.md). A client that shows signs has to know PNG, not SVG.
const ICON: &[u8] = include_bytes!("icon.png");
const ICON_SIZE: &str = "64x64";

/// The tools change only with the program.
const FRESH_FOR_MS: u32 = 60 * 60 * 1000;

const NOT_JSON: i32 = -32700;
const NOT_A_REQUEST: i32 = -32600;
const NO_SUCH_METHOD: i32 = -32601;
const WRONG_PARAMS: i32 = -32602;
const OTHER_VERSION: i32 = -32022;

/// What one line asks for.
pub enum Incoming {
    /// The answer is known already.
    Answer(Value),
    Call(Call),
    /// The client no longer wants the reply to this id.
    Cancelled(Id),
    /// A notification, or a reply to something this server never asked.
    Nothing,
}

/// A request to run a tool.
pub struct Call {
    pub request: Request,
    pub tool: String,
    pub arguments: Map<String, Value>,
}

/// A string or a whole number; `1` and `"1"` are two ids.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Id(Value);

impl Id {
    fn of(value: Option<&Value>) -> Option<Self> {
        let id = value.filter(|v| v.is_string() || v.is_i64() || v.is_u64())?;
        Some(Id(id.clone()))
    }
}

/// Whom a reply goes to, and in which form.
pub struct Request {
    pub id: Id,
    stateless: bool,
}

impl Request {
    fn result(&self, mut result: Value) -> Value {
        if self.stateless {
            result["resultType"] = "complete".into();
            // Already there in the reply that introduces the server.
            if result.get("_meta").is_none() {
                result["_meta"] = json!({ SERVER_KEY: server_info() });
            }
        }
        json!({ "jsonrpc": "2.0", "id": self.id.0, "result": result })
    }

    /// Text only: with `structuredContent` beside it everything would be said twice.
    pub fn tool_result(&self, text: String, is_error: bool) -> Value {
        let mut result = json!({ "content": [{ "type": "text", "text": text }] });
        if is_error {
            result["isError"] = true.into();
        }
        self.result(result)
    }

    pub fn id_in_use(&self) -> Value {
        error(Some(&self.id), NOT_A_REQUEST, "this id is still in use")
    }
}

/// Without an id if the message has none that can be read.
fn error(id: Option<&Id>, code: i32, message: &str) -> Value {
    let mut reply = json!({ "jsonrpc": "2.0", "error": { "code": code, "message": message } });
    if let Some(Id(id)) = id {
        reply["id"] = id.clone();
    }
    reply
}

pub fn too_long(limit: u64) -> Value {
    let message = format!("a message has at most {limit} bytes");
    error(None, NOT_A_REQUEST, &message)
}

/// What the server says about itself.
pub struct About<'a> {
    pub instructions: &'a str,
    pub tools: &'a Value,
}

impl About<'_> {
    pub const NOTHING: About<'static> = About {
        instructions: "",
        tools: &Value::Null,
    };

    /// A client marks a server that says it has tools and shows none.
    fn capabilities(&self) -> Value {
        match self.tools {
            Value::Null => json!({}),
            _ => json!({ "tools": {} }),
        }
    }

    /// The fields about this server that a client gets at first.
    fn describe(&self, mut fields: Value) -> Value {
        fields["capabilities"] = self.capabilities();
        if !self.instructions.is_empty() {
            fields["instructions"] = self.instructions.into();
        }
        fields
    }

    pub fn read(&self, line: &[u8]) -> Incoming {
        let Ok(message) = serde_json::from_slice::<Value>(line) else {
            return Incoming::Answer(error(None, NOT_JSON, "this line isn't JSON"));
        };
        let Value::Object(mut message) = message else {
            let why = "a message is one JSON object";
            return Incoming::Answer(error(None, NOT_A_REQUEST, why));
        };
        let params = match message.remove("params") {
            None => Some(Map::new()),
            Some(Value::Object(params)) => Some(params),
            Some(_) => None,
        };
        let method = message.get("method").and_then(Value::as_str);
        if !message.contains_key("id") {
            return match method {
                Some("notifications/cancelled") => cancelled(params),
                _ => Incoming::Nothing,
            };
        }
        if !message.contains_key("method")
            && (message.contains_key("result") || message.contains_key("error"))
        {
            return Incoming::Nothing;
        }
        let id = Id::of(message.get("id"));
        let (Some(id), Some(method), Some("2.0")) = (
            id.clone(),
            method,
            message.get("jsonrpc").and_then(Value::as_str),
        ) else {
            let why = "a request has jsonrpc 2.0, an id and a method";
            return Incoming::Answer(error(id.as_ref(), NOT_A_REQUEST, why));
        };
        let Some(params) = params else {
            let why = "params is a JSON object";
            return Incoming::Answer(error(Some(&id), WRONG_PARAMS, why));
        };
        match stateless(&params) {
            // It asks for a handshake, whatever else it says.
            _ if method == "initialize" => Incoming::Answer(self.handshake(id, &params)),
            Ok(stateless) => self.answer(Request { id, stateless }, method, params),
            Err((code, why, data)) => {
                let mut refusal = error(Some(&id), code, why);
                if let Some(data) = data {
                    refusal["error"]["data"] = data;
                }
                Incoming::Answer(refusal)
            }
        }
    }

    fn answer(&self, request: Request, method: &str, mut params: Map<String, Value>) -> Incoming {
        let refused = |code, why| Incoming::Answer(error(Some(&request.id), code, why));
        let result = match method {
            "tools/call" => {
                let arguments = match params.remove("arguments") {
                    None | Some(Value::Null) => Map::new(),
                    Some(Value::Object(arguments)) => arguments,
                    Some(_) => return refused(WRONG_PARAMS, "arguments is a JSON object"),
                };
                return match params.remove("name") {
                    Some(Value::String(tool)) if self.has(&tool) => Incoming::Call(Call {
                        request,
                        tool,
                        arguments,
                    }),
                    _ => refused(WRONG_PARAMS, "there is no such tool"),
                };
            }
            // There is one page, so no cursor was ever given out.
            "tools/list" if params.contains_key("cursor") => {
                return refused(WRONG_PARAMS, "there is no such cursor")
            }
            "tools/list" if self.tools.is_null() => json!({ "tools": [] }),
            "tools/list" => json!({ "tools": self.tools }),
            "server/discover" if request.stateless => self.describe(json!({
                "supportedVersions": supported(),
                "_meta": { SERVER_KEY: with_icon(server_info()) },
            })),
            "ping" if !request.stateless => return Incoming::Answer(request.result(json!({}))),
            _ => return refused(NO_SUCH_METHOD, "this server has only tools"),
        };
        let mut result = result;
        if request.stateless {
            result["ttlMs"] = FRESH_FOR_MS.into();
            result["cacheScope"] = "public".into();
        }
        Incoming::Answer(request.result(result))
    }

    fn has(&self, tool: &str) -> bool {
        let mut tools = self.tools.as_array().into_iter().flatten();
        tools.any(|known| known["name"] == tool)
    }

    /// The version the client asks for, or else the newest one before it: a client knows the older ones
    /// better than those that came after it.
    fn handshake(&self, id: Id, params: &Map<String, Value>) -> Value {
        let asked = params.get("protocolVersion").and_then(Value::as_str);
        let agreed = HANDSHAKE.iter().find(|v| asked >= Some(**v));
        let agreed = *agreed.unwrap_or(&HANDSHAKE[0]);
        let server = match agreed >= WITH_ICONS {
            true => with_icon(server_info()),
            false => server_info(),
        };
        let request = Request {
            id,
            stateless: false,
        };
        request.result(self.describe(json!({
            "protocolVersion": agreed,
            "serverInfo": server,
        })))
    }
}

type Refusal = (i32, &'static str, Option<Value>);

/// Whether a request says its version itself.
fn stateless(params: &Map<String, Value>) -> Result<bool, Refusal> {
    let meta = params.get("_meta");
    let field = |name: &str| meta.and_then(|meta| meta.get(name));
    let Some(version) = field(VERSION_KEY) else {
        return Ok(false);
    };
    if version != STATELESS {
        let data = json!({ "supported": supported(), "requested": version });
        return Err((OTHER_VERSION, "Unsupported protocol version", Some(data)));
    }
    match field(CAPABILITIES_KEY) {
        Some(Value::Object(_)) => Ok(true),
        _ => Err((WRONG_PARAMS, "_meta has no clientCapabilities", None)),
    }
}

fn cancelled(params: Option<Map<String, Value>>) -> Incoming {
    let id = params.and_then(|params| Id::of(params.get("requestId")));
    id.map_or(Incoming::Nothing, Incoming::Cancelled)
}

fn supported() -> Vec<&'static str> {
    [&[STATELESS], &HANDSHAKE[..]].concat()
}

fn server_info() -> Value {
    json!({ "name": "keelboard", "version": env!("CARGO_PKG_VERSION") })
}

/// Only where the server introduces itself: in `2026-07-28` every reply names it, and 2.8 KB more in each
/// call of a tool would show nobody anything new.
fn with_icon(mut server: Value) -> Value {
    let src = format!("data:image/png;base64,{}", crate::client::base64(ICON));
    server["icons"] = json!([{ "src": src, "mimeType": "image/png", "sizes": [ICON_SIZE] }]);
    server
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_has_the_size_it_names_and_is_small() {
        // Width and height stand at a fixed place in a PNG.
        let side = |at: usize| u32::from_be_bytes(ICON[at..at + 4].try_into().unwrap());
        assert_eq!(format!("{}x{}", side(16), side(20)), ICON_SIZE);
        // Every session of every project gets it.
        let grown = with_icon(server_info()).to_string().len() - server_info().to_string().len();
        assert!(grown < 3000, "{grown} bytes");
    }
}
