# 0005: Blobs on the volume, rotated under a quota

- Status: Accepted (owner, 2026-12-21). *Parts and mp4* accepted (owner, 2026-12-23, [#56 decision](https://github.com/innovestrum/keelboard/issues/56#issuecomment-7977072905))
- Issue: #10

## Context

Asks name attachments as `/_blob/<32 hex>` URLs in `files`, and wherever a project puts them in `data` ([0008](0008-ask-format.md); in cruiso's format, `images`, `audio` and `maps`). In cruiso the Artifact's asset store mints the id, and the owner clears blobs no ask names by hand on the page ("Удалить файлы без вопросов", cruiso #1719). keelboard keeps them on `/data` beside the database (`AGENTS.md` §9), so something has to bound the disk (ADR-0002, failure cases). A JPEG map runs to a few MB; a screenshot or a WebM take is smaller.

## Decision

- **Layout.** Bytes in `<data dir>/blobs/<id>`, one file per blob. Metadata in a `blobs` table (id, stored content type, size, `stored_at`), migration 2. A put writes a dot-named temp file, renames it into place, then commits the row. The files of a push get their temp file before the store is locked, so that nobody waits for the disk ([0014](0014-agent-calls.md#files)). At open the store removes temp files and files without a row, and drops rows without a file. The `Volume` trait is the seam: a directory in production, memory for `open_in_memory`.
- **Ids** are 128 random bits from the operating system, so nobody can guess one: the cookie that lets the page load files opens any whose id is known ([0011](0011-keys-and-sign-in.md)). Ids from before that came from std's `RandomState` and stay as they are. Not content-addressed. A fresh id is checked against the table.
- **Rotation, on every put.** `KEELBOARD_BLOB_QUOTA_MIB` (default 1024) bounds all blobs together. A blob that no open ask and no draft names can go, the one that has been without an open ask for longest going first, until the new blob fits. That time counts from the end of its last ask (settled, withdrawn or removed) or, if no ask names it, from its upload. So a full quota can cut short the 7 days a settled ask's files stay, but never its text ([0012](0012-how-an-ask-ends.md)). A blob that an open ask or a draft names is never removed (0012). When those blobs alone leave no room, the put is refused with `Error::BlobQuota` and nothing is evicted. References are read from the docs of open asks and drafts (any string value that is exactly a `/_blob/` URL, in `data` too, but not in the reason for a withdrawal), so the asks' own writes keep no reference table in step.
- **With its ask, or after 7 days.** When an ask leaves the board, the blobs only it named go with it. A blob no ask names goes 7 days after its upload (0012).
- **Disk full** on the file (`ENOSPC`, `EDQUOT`) or on any SQLite write (`SQLITE_FULL`) is `Error::DiskFull`. A failed put leaves no file, no row and no eviction.
- **Serving.** `GET /_blob/{id}` sits behind the Host/Origin guard and the owner's sign-in (0011). Blobs are stored with their declared type only when it is on an inline list: png, jpeg, gif and webp images, webm, ogg, mpeg and wav audio, and webm video, with mp4 for both since [#56](#parts-and-mp4). Everything else, SVG, HTML and PDF included, is stored and served as `application/octet-stream` with `Content-Disposition: attachment`. So a push is never refused for its type; its reply names the files that became downloads (0014). Every blob response carries `X-Content-Type-Options: nosniff` and `Content-Security-Policy: default-src 'none'; sandbox`.
- **A write timeout.** `KEELBOARD_WRITE_TIMEOUT_SECS` (default 30) closes a connection whose response writes make no progress for that long (`src/server/stall.rs`). Without it, a client that stops reading a blob would hold its connection slot forever.
- **Outside the event log.** Attachments aren't board state: the ask that names a blob is the event, and agents' cursors don't wake on uploads.
- **Not here:** how files come in over the network. A push brings them, with limits of its own, and a role reads a draft's files through a route of the agents' ([0014](0014-agent-calls.md#files)).
- **A second route serves files,** `GET /_frame/{key}/{id}`, to the frame of a template, which can send no cookie: only those that the ask's `data` names, for as long as its key lives ([0017](0017-templates.md#in-a-sandboxed-frame)).

## Parts and mp4

- **`GET /_blob/{id}` gives a part.** One `Range` of bytes is `206` with `Content-Range`. One that begins after the end is `416`. Several ranges, another unit or a malformed value get the whole file, as RFC 9110 allows. Without this Chrome plays a clip, but every jump goes back to the start.
- **`If-Range` gets the whole file.** The board gives out no `ETag` and no date, so no value can match. It needs none: an id is never written twice, so two parts under one id are of one file.
- **The store reads only the part.** A push may bring a file of up to 953 MiB (`KEELBOARD_MAX_PUSH_MIB`), and a player asks again at every jump. Reading it whole each time would take that much memory, and hold the store's lock for as long. A range with an open end, which Chrome sends, still costs all the rest of the file: a jump near the start of a big one is no cheaper than before. A reply may be shorter than what was asked for, so a limit on one part can come later without a change for any client.
- **A file that hasn't its stored size is `500`,** in part or whole, for a role too: it is damaged, and nobody knows what its bytes are parts of. An export leaves such a file out. Damage that keeps the size isn't noticed, as before.
- **`nosniff` and the sandbox are on every reply of the route,** a `416`, `404` or `401` too, and those for a foreign `Host` or `Origin`.
- **`video/mp4` and `audio/mp4` are on the inline list.** Agents' tools write mp4: the first client's clips are all mp4. The reason for the others holds here too: a browser gives it to its player and runs nothing. What was tried, on macOS 27 with Chrome 159 and Playwright's WebKit 26.6:
  - **It plays:** H.264 and AAC, with jumps, in both. Safari and an iPhone haven't been tried. Firefox leaves H.264 to the system, and a Chromium without the licensed codecs has none. The download link beside each player stays for them.
  - **Sniffing changes nothing.** Both players go by the bytes, not by the type: an mp4 sent as `video/webm` plays too, so mp4 could reach them before this.
  - **An mp4 can name another file for its picture,** by an `http` or a `file` address. No request left either browser, and no picture of the local file showed.
  - **A playlist (HLS) sent as mp4** makes Chrome ask for the addresses in it, and the page's `media-src 'self'` refuses those off the board. An address on the board it would allow, with the owner's files cookie: that opens files only, and nothing of them gets back to the agent. WebKit doesn't play it. It is the same when it is sent as webm.
  - **mp4 files from before stay downloads.** The type is set when a file is stored. So the same push, sent again after the upgrade, isn't the same any more: it is refused with `version_required`, and with a version it corrects the ask.

## Rejected

- **Evicting open asks' blobs last instead of never.** It would delete what the owner hasn't seen yet, and that can't be undone. A refused put is visible and recoverable: settle or withdraw asks, or raise the quota.
- **Refusing a new file to keep a settled ask's.** A question that waits for an answer matters more than a look back at one that has it.
- **A reference table kept by every ask write.** Exact, but it touches every write path the contract tests pin. A board holds dozens of asks, so scanning the open ones on a put is cheap.
- **Content-addressed ids** (dedup, idempotent import). They need SHA-256 or BLAKE3, a new crate. Import (#11) keeps ids as they are anyway.
- **`getrandom` as a direct dependency.** It's already locked, but it would still be a new direct dependency, for 128 bits std already provides. *(Moved by [0011](0011-keys-and-sign-in.md): keys need it, and ids use it now.)*
- **Sniffing the bytes for the type.** The declared type is trusted only as far as the list. nosniff means a wrong declaration can only make a blob fail to display, never run.

## Failure and abuse cases

- A crash or kill mid-operation: the file is renamed into place before the row commits, and rows are deleted before their files. Whatever a crash leaves (a temp file, a file without a row, a row without a file) is reconciled at the next open.
- A concurrent or repeated call: the store lock serialises puts, and the eviction and the insert are one transaction. An id drawn twice is refused, not overwritten.
- A hostile or malformed input: an id parses only as 32 lowercase hex, never as a path. A declared type off the list is served as a download. nosniff and the CSP sandbox apply to every blob.
- A put that evicts a blob no ask names yet: files of asks that ended before the upload go first, but when there are none left, an agent that uploads two images under a full quota and then pushes the ask can lose the first one. That push is then refused (`UnknownFile`). It can't happen over the network, where a push brings its files in the same request and transaction ([0014](0014-agent-calls.md#files)). Import (#11) restores asks before their blobs for the same reason.
- A resource exhausted: the quota bounds the disk, and disk-full is a clean refusal. A client that stops reading is cut by the write timeout. One that trickles reads, a byte inside each timeout, still holds its slot, and `KEELBOARD_MAX_CONNECTIONS` bounds how many can. A blob, or the part that was asked for, is read into memory to serve it, so `KEELBOARD_MAX_PUSH_MIB` bounds what one reader costs (0014), and `KEELBOARD_MAX_CONNECTIONS` how many there are. Only the signed-in owner and roles with a token can read one.

## Compliance

The parts: `src/http/range.rs` has the header's forms, `tests/server.rs` the replies and their headers, `tests/contract.rs` a damaged and a lost file, `tests/page/check.mjs` a jump in Chrome. What was tried in WebKit was tried by hand.

`tests/contract.rs` covers the blob rules: rotation fills past the quota and checks what remains, the quota refusal evicts nothing, disk-full comes through a failing `Volume`, unsafe types are stored opaque, crash leftovers are cleared at open, and a schema-1 database is migrated. Unit tests drive a real `SQLITE_FULL` through `put_blob` on a page-capped database (`src/store.rs`) and a failed `DirVolume` write that must leave no temp file (`src/blobs.rs`). `tests/server.rs` checks the served headers (SVG as an attachment) and drives a stalled reader and a slow one against the write timeout. A new inline type is a change to this record.
