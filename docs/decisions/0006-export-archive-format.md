# 0006: An export is one SQLite file

- Status: Accepted (owner, 2026-12-21)
- Issue: #11

## Context

Step 2 closes on export → import restoring every ask, answer and the event cursor on a fresh volume (`docs/roadmap.md`). `VACUUM INTO` gives the live snapshot (ADR-0001), but blobs are files beside the database (ADR-0005), so something has to carry both. The concept sketched a `tar.zst` with a manifest.

Neither std nor `Cargo.lock` has tar or a compressor. Measured on this code (release profile, macOS arm64), `tar` 0.4 and `zstd` 0.13 take the lock from 122 to 131 packages and the binary from 1,577,648 to 1,977,568 bytes (+25%). Blobs, the bulk of a board, are already compressed formats.

## Decision

- **Format.** The archive is a SQLite database: the `VACUUM INTO` snapshot as it is, plus `blob_bytes(id, bytes)`. `application_id` is `KBA1`, the archive layout; `user_version` is the store's schema version, as in the live database. A changed layout takes a new `application_id`. No new crate.
- **Rows are opaque.** Ask and answer docs and event payloads are copied as text and only checked to parse as JSON, before a migration rewrites any ([0008](0008-ask-format.md)). The archive doesn't depend on roles, ids or ask fields.
- **Export** (`keelboard export <file>`) reads beside a running server and blocks none of its writes. It doesn't open the database as a store, because that reconciles `blobs/` and would delete a file whose put hasn't committed. It writes a temp file beside the target and links it into place, which fails on a name already taken. A filesystem without hard links gets a check and a rename.
- **A blob rotated out between the snapshot and its copy** is left out with its row, as if the snapshot were taken after the rotation. That would be wrong if an ask open in the snapshot names the blob, which takes a settle, a withdrawal, a removal or a correction during the export: then the snapshot is retaken, up to five times. A put after the snapshot isn't in the archive.
- **A blob already missing or cut short on the volume** is left out and named on stderr. One bad file must not block a backup.
- **Import** (`keelboard import <file>`) takes an empty data dir (`lost+found` aside), builds the board in `.import/` inside it, reads every row back, then renames `blobs/` and last `board.db` into place. An older schema is migrated on the way in; a newer one is refused. Ids stay as they are.
- **Blobs over `KEELBOARD_BLOB_QUOTA_MIB` refuse the import.** Rotating them would drop attachments from a backup.
- **A lock on the data dir** (`flock` on the directory, std's `File::try_lock`): shared by a server for its life and by a command for keys while it runs ([0011](0011-keys-and-sign-in.md)), exclusive for an import. `.import/` without a `board.db` marks an unfinished import: the server refuses to start on it, the next import clears it.

- **The board's own backups** are the same file ([0013](0013-backups.md)): readable by its user only, and read back in full before they get their name.

## Rejected

- **`tar.zst`.** The cost above, for a format whose entries are paths and links an import must then defend against. It would add a compressed size and `tar` as a reader; `sqlite3` reads this one.
- **A directory** (`board.db` and `blobs/`). Not one file to move, and a half-copied one looks whole.
- **Adopting the archive as the live database.** Faster, but its triggers, views and page layout would come from an untrusted file.
- **Holding the write lock while blobs are copied.** No race to handle, but the server's writes would fail for as long as up to a gigabyte takes to copy.
- **Overwriting the target of an export.** A mistyped name would destroy the last good backup.
- **An argument parser crate** for two subcommands with one operand each.

## Failure and abuse cases

- A crash or kill mid-operation: export leaves a `.<name>.<pid>.tmp` beside the target and never a partial target. Import leaves `.import/`, handled as above. After the last rename the board is complete; if only the final sync fails, the error says so.
- A concurrent or repeated call: an import is refused while a server or another import holds the data dir, and on a data dir that has a board. The lock doesn't reach across machines or between a Mac host and a container's VM, as SQLite's own locks don't. If locking itself fails, as on a filesystem that can't lock a directory, the server starts with a warning and an import is refused. A one-off lock error at a server's start leaves that server unguarded: until it creates `board.db`, an import could take the same empty directory.
- A write that meets an export: a read that catches a commit halfway takes SQLite's write lock for a moment to read again. The store therefore starts every transaction with `BEGIN IMMEDIATE`, where SQLite waits for that lock; a deferred transaction that has already read is refused at once. The wait ends at the connection's busy timeout (rusqlite's default, 5 s in 0.43): a write still waiting then fails as busy and keeps nothing. In the server the board waits those 5 s itself and leaves the store free meanwhile ([0009](0009-default-page-and-api.md)). An export's read is done long before that.
- A hostile or malformed input: the header is checked before SQLite opens the file, the table definitions against our migrations before any table is read, then `quick_check`. Rows are copied into our own database. Blob ids parse only as `BlobId`, sizes must match the bytes, and types go through the inline list again. There are no paths in the format. Ask docs are not checked against the question schema or their own columns: an import trusts its archive for what the asks say, and clients treat that text as data (`AGENTS.md` §7).
- A resource exhausted: disk-full is `Error::DiskFull` and leaves the target empty. Blob bytes are bounded by the quota; the rest by the archive's own size, since nothing in it expands. One blob is in memory at a time. SQLite holds at most 10^9 bytes in one value, so a larger blob would fail the export; `KEELBOARD_MAX_PUSH_MIB`, which bounds the largest file ([0014](0014-agent-calls.md#files)), stops at 953 MiB for that reason.
- Bit rot: SQLite pages carry no checksum. A changed byte inside a blob, or one that leaves a doc valid JSON, isn't noticed. A checksum can be added later as a new archive layout.

## Compliance

`tests/archive.rs`: the round trip compares every read a client has and the next `seq`; exports run against a thread that writes and rotates; a real SIGKILL lands mid-import; one list holds the hostile edits. The export race and a full disk are driven through an injected `Volume` in `src/archive/`. A migration needs no change there, unless a new table must not travel.
