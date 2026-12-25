# 0001: Rust, SQLite and an event log behind one binary

- Status: Accepted (Dmytro, 2026-12-08)
- Concept: "Keelson Board: концепт і архітектура" (Claude Docs)

## Decision

- **Rust.** A minimal prototype with the page, MCP over Streamable HTTP and SQLite measured 3.1 MB binary and 5 MB RSS at start, 6.7 MB after 200 MCP calls. The same in Go measured 12.8 MB, 11 MB and 16.7 MB. Both are fine; Rust is three times lighter and its official MCP SDK (rmcp) worked first time.
- **SQLite in WAL mode**, not an experimental in-memory database. The data is small (about 2 KB per ask), so the page cache holds it all; SQLite adds durability and `VACUUM INTO` for live snapshots.
- **An append-only `events` table** with `asks` and `answers` as projections, written in one transaction. The `seq` cursor serves the page's live updates, agents' long-poll and the audit trail.
- **The cruiso ask schema unchanged.** Existing asks validate as they are; new fields come as extensions. *(This line: superseded by [0007](0007-universal-board.md).)*
- **Local first.** The first board runs on the owner's Mac; a remote deployment is tested before any public launch.

## Rules carried over from ADR-0117

A correction or a withdrawal of an existing ask names its version. A role touches only its own asks. An answer names the `createdAt` of the ask it was given to and, since #96, its version: it is refused if the role has corrected the ask since, and isn't for a settling or a reopening. The same answer to the same text again succeeds and changes nothing, if it came the same way: the owner's page and a program count as two ([0020](0020-trace-of-an-answer.md), proposed). Once the owner has reopened the ask it counts anew. Several answers can come in one write: one that is refused holds up no other, and a failure of the board saves none of them; both accepted (owner, 2026-12-23, [#102 decision](https://github.com/innovestrum/keelboard/issues/102#issuecomment-7991082383)). The owner's removal is the record and is never an answer.

How an ask ends ([ADR-0012](0012-how-an-ask-ends.md), in place of close and drop): `settle` names the answer it read, locks it, and is refused if the answer moved or is already settled. An ask with a decision can't be withdrawn. The owner can reopen a settled ask, and its old answer can't be settled again. A settled or withdrawn ask leaves the board after 7 days, or at once if the owner says so. To reopen or delete one, the owner's page names the end that the owner saw, and a later end of the same ask is refused or kept. An id that was ever used takes no new ask; a push of the same content to an open ask succeeds and changes nothing.

Replacing and drafts (ADR-0012): a new ask can withdraw an older one of its role in the same step, and is refused if that one was answered. This is the one withdrawal that names no version. A draft is for agents only. It is published at the version it was read at, and no push publishes it or turns an open ask back into a draft. It goes 7 days after its last change.

Ask rules, keelboard's own ([ADR-0008](0008-ask-format.md)): a role is a lower-case name and never `owner`; an id is up to 64 lower-case letters, digits and `-`, not starting with `-`; an ask or an answer over 64 KiB, or nested too deep to read back, is refused; so is a push that carries a field only the board writes, two options with one key, or a recommendation that names no option. A text over ten times its comfortable length is refused, and so is a `sensitive` ask while the board has no passkey. A refusal names the first five texts that are too long.

Template rules ([0017](0017-templates.md)): a push may name only a template the board has. An answer takes 4,000 characters of `words` and 16 KiB of `data` that a template made, and is refused whole over that; so is one whose words were made for another option than it has. A problem in a template is kept for the version of the ask it was seen in: it wakes the ask's role once, and a correction clears it.

Saved templates (accepted (owner, 2026-12-23, [#46 decision](https://github.com/innovestrum/keelboard/issues/46#issuecomment-8010766831))): any role may replace any template and remove any but keelboard's own, and names the version that is there; another file under a used name is refused without it, and the same file again changes nothing. An ask keeps its template's version until its role corrects it or pushes it again at its current version; then it takes the current one. A version that no ask and no answer needs is deleted, and its number never comes again. keelboard's own are version 0: a saved one can take their place, and they are back once that is removed. A file without a title or an example, over 1 MiB, or written for a newer keelboard is refused.

Blob rules: rotation never removes a blob an open ask or a draft names, a blob goes with the last ask that names it or, if none does, 7 days after its upload, a put the quota can't fit is refused, and disk-full is its own refusal. An ask may not name a file the board doesn't have, or one that only asks of other roles name. Files that come with a push are stored with the ask in one write or not at all; a push that names one that didn't come, or brings one it doesn't name, is refused ([ADR-0014](0014-agent-calls.md)) ([ADR-0005](0005-blob-storage-and-rotation.md)).
