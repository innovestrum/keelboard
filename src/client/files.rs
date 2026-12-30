//! The files of an ask, on the agent's disk: read whole before anything is sent, and saved for a reviewer
//! under names of our own. An ask names a file to send with `path`, in place of the `url` the board gives it;
//! in its `data`, `{"path": "a.png"}` stands where the address is to be (ADR-0017).

use std::collections::HashSet;
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{json, Map, Value};

use super::error::ClientError;
use super::text::{holds_a_key, shown};
use crate::blobs::{path_in, refs_in_ask, BlobId};
use crate::config::{MIB, MOST_MAX_PUSH_MIB};

/// What the page shows, by the end of the file's name. Sound in webm is `.weba`, in mp4 `.m4a`; `type`
/// beside `path` says anything else.
const TYPES: [(&str, &str); 16] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("webm", "video/webm"),
    ("mp4", "video/mp4"),
    ("m4a", "audio/mp4"),
    ("weba", "audio/webm"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("opus", "audio/ogg"),
    ("mp3", "audio/mpeg"),
    ("wav", "audio/wav"),
    ("wave", "audio/wav"),
    // The page offers the rest as a download, whatever it is called.
    ("", OTHER),
];
const OTHER: &str = "application/octet-stream";

/// The files of one push, in the order in which the ask names them.
#[derive(Debug, Default)]
pub(super) struct Outgoing {
    files: Vec<Named>,
    pub bytes: Vec<Vec<u8>>,
}

#[derive(Debug, PartialEq, Eq)]
struct Named {
    path: String,
    content_type: String,
}

impl Outgoing {
    /// Puts `upload:<n>` wherever `ask` has a `path`, and reads those files.
    pub fn take(ask: &mut Map<String, Value>) -> Result<Self, ClientError> {
        let mut files = Vec::new();
        let entries = ask.get_mut("files").and_then(Value::as_array_mut);
        for (i, entry) in entries.into_iter().flatten().enumerate() {
            let Some(entry) = entry.as_object_mut() else {
                continue;
            };
            let Some(path) = entry.remove("path") else {
                continue;
            };
            let wrong = |what: &str| Err(ClientError::Ask(format!("/files/{i}: {what}")));
            let Value::String(path) = path else {
                return wrong("path is the name of a file");
            };
            if entry.contains_key("url") {
                return wrong("path names a file to send, url one the board has: keep one of them");
            }
            let content_type = match entry.remove("type") {
                None => type_of(&path).to_owned(),
                Some(Value::String(given)) => given,
                Some(_) => return wrong("type is a content type, such as audio/webm"),
            };
            let file = Named { path, content_type };
            entry.insert("url".into(), upload_of(file, &mut files).into());
        }
        if let Some(data) = ask.get_mut("data") {
            take_from_data(data, &mut files)?;
        }
        let bytes = read_all(&files)?;
        Ok(Outgoing { files, bytes })
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Each with its type, by its number.
    pub fn contents(&self) -> impl Iterator<Item = (&str, &[u8])> {
        let files = self.files.iter().zip(&self.bytes);
        files.map(|(file, bytes)| (&*file.content_type, &**bytes))
    }

    /// As the first line of the push announces them.
    pub fn announced(&self) -> Value {
        let files = self.files.iter().zip(&self.bytes);
        files
            .map(|(file, bytes)| json!({ "type": file.content_type, "size": bytes.len() }))
            .collect()
    }

    /// The agent has never seen `upload:<n>`, so the reply gets the path back.
    pub fn name_downloads(&self, reply: &mut Value) {
        let downloads = reply.get_mut("downloads").and_then(Value::as_array_mut);
        for name in downloads.into_iter().flatten() {
            let n = name.as_str().and_then(|name| name.strip_prefix("upload:"));
            let n = n.and_then(|n| n.parse::<usize>().ok());
            if let Some(file) = n.and_then(|n| self.files.get(n)) {
                *name = file.path.clone().into();
            }
        }
    }
}

/// How the ask names `file`. Named twice, it goes up once.
fn upload_of(file: Named, files: &mut Vec<Named>) -> String {
    let n = files.iter().position(|known| *known == file);
    let n = n.unwrap_or_else(|| {
        files.push(file);
        files.len() - 1
    });
    format!("upload:{n}")
}

fn take_from_data(value: &mut Value, files: &mut Vec<Named>) -> Result<(), ClientError> {
    if let Some(path) = path_in(value).map(str::to_owned) {
        let content_type = match value.get("type") {
            None => type_of(&path).to_owned(),
            Some(Value::String(given)) => given.clone(),
            Some(_) => {
                let what = "/data: type is a content type, such as audio/webm";
                return Err(ClientError::Ask(what.into()));
            }
        };
        *value = upload_of(Named { path, content_type }, files).into();
        return Ok(());
    }
    match value {
        Value::Array(items) => items.iter_mut().try_for_each(|v| take_from_data(v, files)),
        Value::Object(fields) => fields
            .values_mut()
            .try_for_each(|v| take_from_data(v, files)),
        _ => Ok(()),
    }
}

/// Each file `ask` asks to send, with its field.
pub(crate) fn paths_in(ask: &Map<String, Value>) -> Vec<(String, &str)> {
    let entries = ask.get("files").and_then(Value::as_array);
    let entries = entries.into_iter().flatten().enumerate();
    let mut found: Vec<_> = entries
        .filter_map(|(n, file)| Some((format!("/files/{n}/path"), file.get("path")?.as_str()?)))
        .collect();
    let mut left: Vec<&Value> = ask.get("data").into_iter().collect();
    while let Some(value) = left.pop() {
        match (path_in(value), value) {
            (Some(path), _) => found.push(("/data".into(), path)),
            (None, Value::Array(items)) => left.extend(items),
            (None, Value::Object(fields)) => left.extend(fields.values()),
            _ => {}
        }
    }
    found
}

pub(super) fn type_of(path: &str) -> &'static str {
    let end = Path::new(path).extension().unwrap_or_default();
    let known = TYPES
        .iter()
        .find(|(name, _)| end.eq_ignore_ascii_case(name));
    known.map_or(OTHER, |(_, content_type)| content_type)
}

/// A file that is small or none of ours. The board judges a template's size, and this only stops a file that was
/// named by mistake.
const MAX_SMALL: u64 = 4 * MIB;

/// The file of a template, whole and as text.
pub(super) fn read_template(path: &Path) -> Result<String, ClientError> {
    let text = read_whole(path)?;
    String::from_utf8(text).map_err(|_| unusable(path, &"a template is text in UTF-8"))
}

/// One file by itself, with the checks of a push.
pub(super) fn read_whole(path: &Path) -> Result<Vec<u8>, ClientError> {
    let opened = Opened::new(path)?;
    if opened.meta.len() > MAX_SMALL {
        let why = format!("over {MAX_SMALL} bytes, and neither an ask nor a template is so large");
        return Err(unusable(path, &why));
    }
    opened.read()
}

/// The ask in the file `path`, for a push.
pub(crate) fn read_ask(path: &Path) -> Result<Map<String, Value>, ClientError> {
    ask_of(&read_whole(path)?, &shown(path))
}

/// The ask that `text` is, which came from `named`.
pub(crate) fn ask_of(text: &[u8], named: &str) -> Result<Map<String, Value>, ClientError> {
    let bad = |why: &str| ClientError::Ask(format!("{named}: {why}"));
    match serde_json::from_slice(text).map_err(|e| bad(&e.to_string()))? {
        Value::Object(ask) => Ok(ask),
        _ => Err(bad("an ask is a JSON object")),
    }
}

fn read_all(files: &[Named]) -> Result<Vec<Vec<u8>>, ClientError> {
    let opened: Vec<_> = files
        .iter()
        .map(|file| Opened::new(Path::new(&file.path)))
        .collect::<Result<_, _>>()?;
    // No board takes more, so none of it has to be read. A lower limit is the board's to say.
    let size = opened
        .iter()
        .fold(0_u64, |n, file| n.saturating_add(file.meta.len()));
    if size > MOST_MAX_PUSH_MIB * MIB {
        return Err(ClientError::Ask(format!(
            "/files: they take {size} bytes, and no board takes more than {MOST_MAX_PUSH_MIB} MiB in one call"
        )));
    }
    opened.into_iter().map(Opened::read).collect()
}

/// A file as it was when its size was looked up.
struct Opened<'a> {
    path: &'a Path,
    file: File,
    meta: Metadata,
}

impl<'a> Opened<'a> {
    fn new(path: &'a Path) -> Result<Self, ClientError> {
        // Before it is opened: opening a pipe would wait for somebody to write into it.
        let meta = fs::metadata(path).map_err(|e| unusable(path, &e))?;
        if !meta.is_file() {
            return Err(unusable(path, &"not a file"));
        }
        let file = File::open(path).map_err(|e| unusable(path, &e))?;
        let meta = file.metadata().map_err(|e| unusable(path, &e))?;
        if meta.len() == 0 {
            return Err(unusable(path, &"the file is empty"));
        }
        Ok(Opened { path, file, meta })
    }

    /// The whole file, unless somebody wrote to it meanwhile: half a screenshot would go up as a whole one.
    fn read(self) -> Result<Vec<u8>, ClientError> {
        let failed = |e: io::Error| unusable(self.path, &e);
        let mut bytes = Vec::new();
        let one_more = self.meta.len().saturating_add(1);
        (&self.file)
            .take(one_more)
            .read_to_end(&mut bytes)
            .map_err(failed)?;
        let after = self.file.metadata().map_err(failed)?;
        let steady = bytes.len() as u64 == self.meta.len()
            && after.len() == self.meta.len()
            && after.modified().ok() == self.meta.modified().ok();
        if !steady {
            let why = "the file changed while it was read: send it once it is written";
            return Err(unusable(self.path, &why));
        }
        // Another role can open the files of a draft, and backups keep them.
        if holds_a_key(&bytes) {
            let why = "a key of the board's is in this file, so it wasn't sent";
            return Err(unusable(self.path, &why));
        }
        Ok(bytes)
    }
}

fn unusable(path: &Path, why: &dyn std::fmt::Display) -> ClientError {
    ClientError::File {
        path: shown(path),
        why: why.to_string(),
    }
}

/// Every file `ask` names, each once: those in `files` as they come there, then the ones only `data` has.
pub(super) fn named_in(ask: &Value) -> Vec<BlobId> {
    let mut left = HashSet::new();
    refs_in_ask(ask, &mut left);
    let entries = ask["files"].as_array().into_iter().flatten();
    let shown = entries.filter_map(|entry| BlobId::from_url(entry["url"].as_str()?));
    let mut named: Vec<_> = shown.filter(|id| left.remove(id)).collect();
    let mut rest: Vec<_> = left.into_iter().collect();
    rest.sort_unstable();
    named.append(&mut rest);
    named
}

/// Saves a file under its id, with an ending from our own list: no text of the board gets into the name.
/// Written beside it first, under a name no other writer has, so a file that is there is a whole one.
pub(super) fn save(
    dir: &Path,
    id: BlobId,
    content_type: &str,
    bytes: &[u8],
) -> Result<PathBuf, ClientError> {
    let known = TYPES.iter().find(|(_, t)| *t == content_type);
    let end = known.map_or("", |(end, _)| end);
    let path = dir.join(format!("{id}.{}", if end.is_empty() { "bin" } else { end }));
    static WRITERS: AtomicU32 = AtomicU32::new(0);
    let writer = WRITERS.fetch_add(1, Ordering::Relaxed);
    let part = dir.join(format!("{id}.{}-{writer}.part", std::process::id()));
    let written = fs::create_dir_all(dir)
        .and_then(|()| fs::write(&part, bytes))
        .and_then(|()| fs::rename(&part, &path));
    match written {
        Ok(()) => Ok(path),
        Err(source) => {
            let _ = fs::remove_file(&part);
            let path = shown(&path);
            Err(ClientError::Save { path, source })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::OpenOptions;
    use std::io::Write;

    use super::*;
    use crate::blobs::{is_inline, stored_type};

    #[test]
    fn a_type_comes_from_the_name_and_is_one_the_page_shows() {
        assert_eq!(type_of("shots/Before.PNG"), "image/png");
        for (end, content_type) in &TYPES[..TYPES.len() - 1] {
            assert_eq!(type_of(&format!("a.b.{end}")), *content_type);
            assert!(is_inline(stored_type(content_type)), "{end}");
        }
        for name in ["prices.csv", "page.svg", "page.html", "png", ".png", "a."] {
            assert_eq!(type_of(name), OTHER, "{name}");
        }
    }

    /// Two reviewers with one directory: each file is whole from the moment its writer says it is there.
    #[test]
    fn writers_of_one_file_do_not_meet() {
        let dir = std::env::temp_dir().join(format!("keelboard-writers-{}", std::process::id()));
        let id = BlobId::parse(&"0a".repeat(16)).unwrap();
        let bytes = vec![7; 4 << 20];
        std::thread::scope(|threads| {
            for _ in 0..8 {
                threads.spawn(|| {
                    for _ in 0..10 {
                        let path = save(&dir, id, "image/png", &bytes).unwrap();
                        assert_eq!(fs::metadata(path).unwrap().len(), 4 << 20);
                    }
                });
            }
        });
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "a part is left");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_that_changes_while_it_is_read_is_refused() {
        let path = std::env::temp_dir().join(format!("keelboard-steady-{}", std::process::id()));
        let write = |bytes: &[u8]| fs::write(&path, bytes).unwrap();
        write(b"half");
        let opened = Opened::new(&path).unwrap();
        assert_eq!(opened.read().unwrap(), b"half");

        let grows = Opened::new(&path).unwrap();
        let mut more = OpenOptions::new().append(true).open(&path).unwrap();
        more.write_all(b" and the rest").unwrap();
        assert!(grows.read().is_err(), "a longer file went through");

        let shrinks = Opened::new(&path).unwrap();
        more.set_len(3).unwrap();
        assert!(shrinks.read().is_err(), "a shorter file went through");

        write(b"half");
        let rewritten = Opened::new(&path).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        write(b"full");
        assert!(rewritten.read().is_err(), "another file went through");
        fs::remove_file(&path).unwrap();
    }
}
