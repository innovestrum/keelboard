//! Attachments: ids, the content types the board serves inline, and the volume their bytes live on. (trial)
//! The store keeps one row per blob and decides what rotation removes (ADR-0005).

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde_json::Value;

const URL_PREFIX: &str = "/_blob/";

/// 128 bits, written as the 32 lowercase hex digits of a `/_blob/<id>` URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlobId(u128);

impl BlobId {
    /// From the operating system, because an id must be hard to guess: the cookie that opens files
    /// opens any whose id is known (ADR-0011).
    pub(crate) fn random() -> io::Result<Self> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(io::Error::other)?;
        Ok(BlobId(u128::from_ne_bytes(bytes)))
    }

    /// Exactly 32 lowercase hex digits, the schema's form.
    pub fn parse(hex: &str) -> Option<Self> {
        // Checked by hand: `from_str_radix` also takes a leading `+` and upper case.
        let ok = hex.len() == 32 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if !ok {
            return None;
        }
        u128::from_str_radix(hex, 16).ok().map(BlobId)
    }

    /// The id in a `/_blob/<32 hex>` URL.
    pub fn from_url(url: &str) -> Option<Self> {
        url.strip_prefix(URL_PREFIX).and_then(Self::parse)
    }

    /// What an ask names the blob by and the page loads it from.
    pub fn url(self) -> String {
        format!("{URL_PREFIX}{self}")
    }
}

impl fmt::Display for BlobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

/// Every blob a value names: any string in it that is exactly a `/_blob/` URL, in `data` too.
/// That is the only thing the board reads there (ADR-0008).
pub(crate) fn refs_in(doc: &Value, out: &mut HashSet<BlobId>) {
    match doc {
        Value::String(s) => out.extend(BlobId::from_url(s)),
        Value::Array(items) => items.iter().for_each(|v| refs_in(v, out)),
        Value::Object(fields) => fields.values().for_each(|v| refs_in(v, out)),
        _ => {}
    }
}

/// The path in `{"path": "a.png"}`: how `data` names a file that its client is to send (ADR-0017). A `type`
/// may stand beside it. With any other field it is data of the project's own.
pub(crate) fn path_in(value: &Value) -> Option<&str> {
    let fields = value.as_object()?;
    let is_file = fields.keys().all(|name| name == "path" || name == "type");
    fields.get("path").filter(|_| is_file)?.as_str()
}

/// Every blob an ask names. Not the reason for its withdrawal: that comes after the push, so nobody has
/// checked whether the role may name the file (ADR-0014).
pub(crate) fn refs_in_ask(ask: &Value, out: &mut HashSet<BlobId>) {
    for (field, value) in ask.as_object().into_iter().flatten() {
        if field != "withdrawReason" {
            refs_in(value, out);
        }
    }
}

/// Whether two docs are equal as JSON apart from the blob URLs in `files`, each pair of which must then
/// prove to be the same file: a push that is repeated brings its files again, under new ids.
pub(crate) fn same_but_files(a: &Value, b: &Value, files: &mut HashSet<(BlobId, BlobId)>) -> bool {
    match (a, b) {
        (Value::String(x), Value::String(y)) if x != y => {
            let pair = BlobId::from_url(x).zip(BlobId::from_url(y));
            files.extend(pair);
            pair.is_some()
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_but_files(x, y, files))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter().all(|(key, x)| {
                    let y = y.get(key);
                    y.is_some_and(|y| same_but_files(x, y, files))
                })
        }
        _ => a == b,
    }
}

/// Served as themselves; a browser shows them in `<img>`, `<audio>` or `<video>` and runs nothing.
/// SVG, HTML, PDF and the rest can carry script, so they are stored as [`OPAQUE`].
const INLINE: [&str; 11] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "audio/webm",
    "audio/ogg",
    "audio/mpeg",
    "audio/wav",
    "audio/mp4",
    "video/webm",
    "video/mp4",
];

/// What every type outside [`INLINE`] is stored and served as: a download, never rendered.
pub const OPAQUE: &str = "application/octet-stream";

/// The type a blob is stored with: the declared one if it is in the inline list, else [`OPAQUE`].
/// Parameters (`; codecs=opus`) are dropped.
pub fn stored_type(declared: &str) -> &'static str {
    let essence = declared.split(';').next().unwrap_or_default().trim();
    INLINE
        .into_iter()
        .find(|t| t.eq_ignore_ascii_case(essence))
        .unwrap_or(OPAQUE)
}

/// Whether the page may show a blob of this stored type in place, or only offer it as a download.
pub fn is_inline(stored: &str) -> bool {
    INLINE.contains(&stored)
}

/// One stored blob, as listed for export and checked by rotation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobMeta {
    pub id: BlobId,
    pub content_type: String,
    pub size: u64,
    pub stored_at: String,
}

/// A blob with its bytes, or the part of them that was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blob {
    pub meta: BlobMeta,
    pub bytes: Vec<u8>,
}

/// A file that comes with a push. It has no id until the board takes it (ADR-0014).
#[derive(Debug)]
pub struct Upload {
    pub declared_type: String,
    pub bytes: Vec<u8>,
    staged: Option<Staged>,
}

impl Upload {
    pub fn new(declared_type: impl Into<String>, bytes: Vec<u8>) -> Self {
        Upload {
            declared_type: declared_type.into(),
            bytes,
            staged: None,
        }
    }

    /// Writes the bytes to `dir`, a volume's [`Volume::staging`], where they stay until the board takes
    /// them or this is dropped. It may take seconds, so it belongs outside the store's lock.
    pub fn stage(&mut self, dir: &Path) -> io::Result<()> {
        let staged = Staged(temp_in(dir, BlobId::random()?));
        write_synced(&staged.0, &self.bytes)?;
        self.staged = Some(staged);
        Ok(())
    }

    pub(crate) fn staged(&self) -> Option<&Path> {
        self.staged.as_ref().map(|staged| &*staged.0)
    }
}

/// A file nobody has taken yet. After a kill the volume's `recover` removes it.
#[derive(Debug)]
struct Staged(PathBuf);

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn temp_in(dir: &Path, id: BlobId) -> PathBuf {
    dir.join(format!(".{id}.tmp"))
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Where blob bytes live. The store calls `write` before it commits the row, `remove` after it
/// commits a delete, and `recover` at open to reconcile the two after a crash.
pub trait Volume: Send {
    /// All or nothing: a failed write leaves no blob and no partial file behind.
    fn write(&mut self, id: BlobId, bytes: &[u8]) -> io::Result<()>;
    /// Where [`Upload::stage`] can write a file ahead, if that saves this volume anything.
    fn staging(&self) -> Option<PathBuf> {
        None
    }
    /// As `write`, with the bytes already in the file `staged` in [`Volume::staging`]. If it fails, `write`
    /// is still to be tried.
    fn take(&mut self, _id: BlobId, _staged: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// `None` when the blob isn't there.
    fn read(&self, id: BlobId) -> io::Result<Option<Vec<u8>>>;
    /// The bytes `part` of a blob that was stored with `size` bytes. If it has another length now, that is
    /// `InvalidData`.
    fn read_part(&self, id: BlobId, size: u64, part: Range<u64>) -> io::Result<Option<Vec<u8>>> {
        let Some(bytes) = self.read(id)? else {
            return Ok(None);
        };
        same_size(size, bytes.len() as u64)?;
        let bytes = as_indexes(&part).and_then(|part| bytes.get(part));
        let bytes = bytes.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(Some(bytes.to_vec()))
    }
    /// A blob already gone is not an error.
    fn remove(&mut self, id: BlobId) -> io::Result<()>;
    /// Drops what an interrupted write left and lists the blobs present.
    fn recover(&mut self) -> io::Result<Vec<BlobId>>;
}

fn same_size(stored: u64, found: u64) -> io::Result<()> {
    if found == stored {
        return Ok(());
    }
    let what = format!("the file has {found} bytes, {stored} were stored");
    Err(io::Error::new(io::ErrorKind::InvalidData, what))
}

fn as_indexes(part: &Range<u64>) -> Option<Range<usize>> {
    Some(part.start.try_into().ok()?..part.end.try_into().ok()?)
}

/// A directory of files named by id; a write goes to a dot-named temp file renamed into place.
pub struct DirVolume {
    dir: PathBuf,
}

impl DirVolume {
    /// Creates `dir` if missing.
    pub fn open(dir: impl Into<PathBuf>) -> io::Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        Ok(Self::at(dir))
    }

    /// `dir` as it is, for reading: a missing one holds no blobs.
    pub(crate) fn at(dir: PathBuf) -> Self {
        DirVolume { dir }
    }

    fn path(&self, id: BlobId) -> PathBuf {
        self.dir.join(id.to_string())
    }

    fn temp(&self, id: BlobId) -> PathBuf {
        temp_in(&self.dir, id)
    }
}

impl Volume for DirVolume {
    fn write(&mut self, id: BlobId, bytes: &[u8]) -> io::Result<()> {
        let temp = self.temp(id);
        let written = write_synced(&temp, bytes).and_then(|()| self.take(id, &temp));
        if written.is_err() {
            let _ = fs::remove_file(&temp);
        }
        written
    }

    fn staging(&self) -> Option<PathBuf> {
        Some(self.dir.clone())
    }

    fn take(&mut self, id: BlobId, staged: &Path) -> io::Result<()> {
        fs::rename(staged, self.path(id))
    }

    fn read(&self, id: BlobId) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.path(id)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Reads no more than `part`: a player asks for a new one at every jump, and the store is locked
    /// meanwhile (ADR-0005).
    fn read_part(&self, id: BlobId, size: u64, part: Range<u64>) -> io::Result<Option<Vec<u8>>> {
        let mut file = match fs::File::open(self.path(id)) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        same_size(size, file.metadata()?.len())?;
        let part =
            as_indexes(&part).filter(|part| part.start <= part.end && part.end as u64 <= size);
        let part = part.ok_or(io::ErrorKind::InvalidInput)?;
        file.seek(SeekFrom::Start(part.start as u64))?;
        let mut bytes = vec![0; part.len()];
        // Fails if the file has become shorter since.
        file.read_exact(&mut bytes)?;
        Ok(Some(bytes))
    }

    fn remove(&mut self, id: BlobId) -> io::Result<()> {
        match fs::remove_file(self.path(id)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Files that are neither an id nor our temp files are left alone.
    fn recover(&mut self) -> io::Result<Vec<BlobId>> {
        let mut ids = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if let Some(id) = BlobId::parse(name) {
                ids.push(id);
            } else if name.starts_with('.') && name.ends_with(".tmp") {
                // Best effort, as for the store's own leftovers.
                let _ = fs::remove_file(entry.path());
            }
        }
        Ok(ids)
    }
}

/// Blobs of an in-memory store: they go with it.
#[derive(Default)]
pub struct MemVolume {
    blobs: HashMap<BlobId, Vec<u8>>,
}

impl Volume for MemVolume {
    fn write(&mut self, id: BlobId, bytes: &[u8]) -> io::Result<()> {
        self.blobs.insert(id, bytes.to_vec());
        Ok(())
    }

    fn read(&self, id: BlobId) -> io::Result<Option<Vec<u8>>> {
        Ok(self.blobs.get(&id).cloned())
    }

    fn remove(&mut self, id: BlobId) -> io::Result<()> {
        self.blobs.remove(&id);
        Ok(())
    }

    fn recover(&mut self) -> io::Result<Vec<BlobId>> {
        Ok(self.blobs.keys().copied().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ids_parse_only_the_schema_form() {
        let id = BlobId::random().unwrap();
        assert_eq!(BlobId::parse(&id.to_string()), Some(id));
        assert_eq!(BlobId::from_url(&id.url()), Some(id));
        assert_eq!(id.url().len(), "/_blob/".len() + 32);
        for bad in [
            "",
            "0123456789abcdef0123456789abcde",
            "0123456789abcdef0123456789abcdef0",
            "0123456789ABCDEF0123456789abcdef",
            "+123456789abcdef0123456789abcdef",
            "../456789abcdef0123456789abcdef0",
        ] {
            assert_eq!(BlobId::parse(bad), None, "{bad}");
        }
        assert_eq!(BlobId::from_url(&id.to_string()), None);
    }

    #[test]
    fn random_ids_differ() {
        let ids: HashSet<BlobId> = (0..10_000).map(|_| BlobId::random().unwrap()).collect();
        assert_eq!(ids.len(), 10_000);
    }

    #[test]
    fn refs_are_found_anywhere_in_a_doc() {
        let [a, b, c, unread] = [(); 4].map(|()| BlobId::random().unwrap());
        let doc = json!({
            "files": [{ "name": "x", "url": a.url() }],
            "data": { "images": [{ "before": b.url() }], "map": { "base": c.url() }, unread.url(): 1 },
            "context": ["/_blob/not-hex", unread.to_string(), format!("see {}", unread.url())],
        });
        let mut found = HashSet::new();
        refs_in(&doc, &mut found);
        assert_eq!(found, HashSet::from([a, b, c]));
    }

    #[test]
    fn a_failed_dir_write_leaves_no_file() {
        let dir = std::env::temp_dir().join(format!("keelboard-dirvol-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut volume = DirVolume::open(&dir).unwrap();
        let id = BlobId::random().unwrap();
        // A directory where the file would go: the temp file is written, the rename fails.
        fs::create_dir(dir.join(id.to_string())).unwrap();
        assert!(volume.write(id, b"bytes").is_err());
        assert!(!volume.temp(id).exists(), "the temp file was left behind");
        fs::remove_dir(dir.join(id.to_string())).unwrap();
        volume.write(id, b"bytes").unwrap();
        assert_eq!(volume.read(id).unwrap().unwrap(), b"bytes");
        assert_eq!(volume.recover().unwrap(), [id]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_listed_types_are_served_inline() {
        assert_eq!(stored_type("image/png"), "image/png");
        assert_eq!(stored_type(" Audio/WebM; codecs=opus"), "audio/webm");
        for risky in [
            "image/svg+xml",
            "text/html",
            "application/pdf",
            "text/javascript",
            "",
            "image/png\r\nX-Evil: 1",
        ] {
            assert_eq!(stored_type(risky), OPAQUE, "{risky:?}");
        }
        assert!(is_inline("image/jpeg"));
        assert!(!is_inline(OPAQUE));
    }
}
