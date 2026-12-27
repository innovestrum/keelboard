# 0008: The ask format

- Status: Accepted (owner, 2026-12-21, [#42 decision](https://github.com/innovestrum/keelboard/issues/42#issuecomment-7909856586))
- Issue: #42
- Extended by #62 (accepted by the owner, 2026-12-22, [#62 decision](https://github.com/innovestrum/keelboard/issues/62#issuecomment-7931941755)): `why`, `blocks`, `refs`, `replaces`, `sensitive`, the `draft` status, and [lengths](#lengths)
- Changed by [0017](0017-templates.md) (accepted for what is built, #44): `template` and `data` on an ask, `data` in place of `project`; `words`, `data`, `wordsFor`, `template` and `madeFor` in an answer. With #46, accepted (owner, 2026-12-23, [#46 decision](https://github.com/innovestrum/keelboard/issues/46#issuecomment-8010766831)): `templateVersion` on an ask, and `version` in the `template` of an answer
- Changed by #69, accepted (owner, 2026-12-24, [#69 decision](https://github.com/innovestrum/keelboard/issues/69#issuecomment-8040939486), [what was asked](https://github.com/innovestrum/keelboard/issues/69#issuecomment-8041655395)): the page shows [refs that lead somewhere](#decision). What a push may contain stays as it is
- Changed by [0020](0020-trace-of-an-answer.md) (#141): `via` in an answer
- Changed by [0021](0021-relayed-answer.md) (#145): `relayed` as `auth` and as the `kind` of `via`
- Changed by #149: [several options in one answer](#several-options-149), `several` on an ask and `choices` in an answer. The way is the owner's (2026-12-25, [#149](https://github.com/innovestrum/keelboard/issues/149), "Owner (board, q149-1)"), the details as built accepted (owner, 2026-12-25, [#149 decision](https://github.com/innovestrum/keelboard/issues/149#issuecomment-8078924354))
- Changed by [0024](0024-every-question-on-the-board.md) (#172): in `context` the page shows what stands between two lines of ` ``` ` as code. The format stays as it is
- Changed by #205: in `why`, `context` and an option's `detail` the page [draws](0009-default-page-and-api.md#the-marks-of-a-chat-205) bold, code, headings, lists and tables. The format stays as it is
- Builds on: [0007](0007-universal-board.md), point 2, which left the exact fields, the ids and the migration to this record.

## Context

The board stored cruiso's asks: a required issue number, two fixed roles, driving maps. ADR-0007 decided on a small core plus one free project field. The page (#9), the agent tools (#15) and the role tokens (#16) build on the result, so it comes before them.

## Decision

The smallest ask:

```json
{
  "title": "Guest orders at checkout",
  "question": "Do we keep orders without an account?",
  "status": "open",
  "createdAt": "2026-12-21T09:00:00Z",
  "role": "engineering"
}
```

A full one:

```json
{
  "title": "Guest orders at checkout",
  "question": "Do we keep orders without an account?",
  "status": "open",
  "createdAt": "2026-12-21T09:00:00Z",
  "role": "engineering",
  "why": "Half of last month's checkout errors came from guest orders, and the spring sale starts in two weeks.",
  "blocks": "The new checkout page.",
  "context": [
    "Repairing guest orders takes a week. Removing them takes an hour.",
    "One order in three is a guest order."
  ],
  "options": [
    { "key": "a", "label": "Keep and repair them", "detail": "One week of work. Nothing changes for customers." },
    { "key": "b", "label": "Remove them", "detail": "One hour of work. Every customer must create an account." }
  ],
  "recommended": "a",
  "files": [
    { "name": "The error a guest sees", "url": "/_blob/0123456789abcdef0123456789abcdef" }
  ],
  "refs": { "topic": "checkout", "issue": "118", "resume": "agent-7" },
  "replaces": "guest-orders-1",
  "data": {
    "issue": 118,
    "failedOrders": [{ "order": 5012, "step": "payment" }, { "order": 5040, "step": "address" }]
  }
}
```

An answer as stored. The owner's side sends all of it except `at`, `auth` and `via`:

```json
{
  "choice": "a",
  "note": "Only for orders under 500.",
  "at": "2026-12-21T09:42:10.123Z",
  "for": "2026-12-21T09:00:00Z",
  "askVersion": 1,
  "auth": "owner-key",
  "via": { "kind": "page", "browser": "Chrome, Mac" },
  "words": "Repair order 5012.",
  "data": { "retryOrders": [5012] },
  "wordsFor": "a",
  "template": { "name": "orders" }
}
```

`words` to `template` are what the ask's template made ([0017](0017-templates.md)), and `madeFor` is there too if it was for an older version of the ask. `words` are for the owner, up to 4,000 characters, `data` is for the agent, up to 16 KiB, and `wordsFor` is the option they go with.

`askVersion` is the version of the ask that was live when the answer arrived. The owner's side sends the one the owner saw, and the board takes it only if the text is still the same ([0012](0012-how-an-ask-ends.md#what-an-answer-is-to-96)). `auth` is how the board knew the owner: `owner-key`, signed in with the owner's key ([0011](0011-keys-and-sign-in.md)), or `local`, given on the board's own computer, where nobody is asked for a key ([0019](0019-two-doors.md)). With `relayed` the board didn't know them: an agent has brought the answer from elsewhere, `note` is what it quotes, and `later` what the owner had written here before ([0021](0021-relayed-answer.md)). The events of an answer and of a removal carry it too. An answer without it is from before sign-in existed, or was given inside the program. `via` is how the answer came, from the board's page or by a direct call ([0020](0020-trace-of-an-answer.md)); without it that isn't known. The board also adds `record`, the link given with `settle`, and `reopened` after the owner reopened the ask (0012).

| cruiso's field | Now | Rule |
|---|---|---|
| `title` | `title` | required |
| `ask` | `question` | required |
| `status` | `status` | required, `open` or `draft` on a push ([0012](0012-how-an-ask-ends.md#drafts)) |
| `createdAt` | `createdAt` | required, a whole UTC time ending in `Z` |
| `coordinator` | `role` | required, any well-formed name |
| `context`, `options`, `recommended` | the same | optional |
| `images`, `audio` | `files` | optional list of `{name, url}`, each `url` a `/_blob/` URL |
| `issue`, `pr`, `from`, `maps` | gone | a project that needs them puts them in `data` |
| none | `several` | optional; with `true` the owner may choose [any number of the options](#several-options-149) |
| none | `why`, `blocks` | optional texts: why the question comes now, and what waits for the answer |
| none | `refs` | optional labels that come back with the answer |
| none | `replaces` | optional id of an older ask that this one withdraws ([0012](0012-how-an-ask-ends.md#replacing)) |
| none | `sensitive` | optional; `true` is refused until the passkey exists (#71) |
| none | `data` | optional JSON object. It was `project` until 0017 |
| none | `template` | optional name of a template that shows `data`, one the board has (`UnknownTemplate`) |
| none | `templateVersion` | the version of a saved template that the ask keeps. Only the board writes it, and a push that has it is refused. Without it the template is keelboard's own ([0017](0017-templates.md#an-ask-keeps-its-look)) |
| `closedAt`, `removedAt`, `removedFrom` | `settledAt`, `withdrawnAt`, `withdrawReason`, `replacedBy`, `removedAt` | only the board writes them ([0012](0012-how-an-ask-ends.md)) |
| answer `marks` | answer `data` | optional JSON object; alone it is an answer, unless it is empty |

- **`data` is stored and returned, never interpreted.** It comes back equal as JSON; key order isn't kept. A number beyond 64 bits loses precision: send it as text. **One exception:** the scan that keeps rotation away from the blobs of open asks and drafts ([0005](0005-blob-storage-and-rotation.md)) reads `data` too. A string value that is exactly a `/_blob/<id>` URL keeps that blob while the ask is open or a draft. A URL inside a longer text, or used as a key, keeps nothing. Neither does one in an answer. When a push brings files, a string value that is exactly `upload:<n>` is replaced by the URL of that file ([0014](0014-agent-calls.md#files)); without files it stays as it is.
- **`refs` are labels, `data` is content.** `refs` come back with an answer without the ask's text; `data` travels only with the whole ask. An entry has a name of up to 32 letters, digits, `_` and `-`, starting with a letter, and a text of up to 200 characters. There are at most 10. Only texts, because `118` and `"118"` would look the same and not match.
- **Two asks are on the same ref when their `refs.topic` is the same text.** The board compares no other entry, and an ask without a `topic` stands alone. `mine` (#63) and grouping on the page (#69) use this rule.
- **The owner may see the `topic`,** above asks that share it and stand together in a wide window (#69). So it says nothing private, and nothing that the ask doesn't say as well. **Any other ref shows only if it leads somewhere:** its text is a web address itself, or `KEELBOARD_REF_LINKS` has one for its name. The rest, such as the agent's own `resume`, isn't shown. How the page makes a link of it, and of which it makes none: [0009](0009-default-page-and-api.md#where-a-ref-leads).
- **`why` and `blocks` are plain text,** shown at the top of the description as "Why now" and "Waits for your answer". Without them the page has no extra line. An empty one is refused.
- **`sensitive` marks spending, a release, a deletion or a public statement.** Only the owner's passkey may answer such an ask ([0010](0010-tools-first.md), point 5). While the board has none, a push with `true` is refused whole, as a draft too (`NeedsPasskey`). An answer is refused as well, in case such an ask comes in through an archive.
- **A push names only files that the board has,** and none that only asks of other roles name (`UnknownFile`, [0014](0014-agent-calls.md)). A file can still go missing later, for example on a damaged volume.
- **Files are core, in one list.** The default page has to show pictures and can't look into `data`. The stored content type already says whether a file is a picture, a sound or a download.
- **The project picks ids:** `^[a-z0-9][a-z0-9-]{0,63}$`, so `guest-orders` and `q42-1` both work. A push of other content to an id in use without its version is `VersionRequired`; the same content succeeds and changes nothing, so a retry after a lost reply can't create a second ask. An id whose ask was settled, withdrawn or removed is never used again (0012). It stays in the event log for good, so it shouldn't say anything private. `next_id` is gone. `list` returns asks in the order they arrived.
- **Over HTTP the board fills in** `role`, `status` and `createdAt` if a push leaves them out (0014).
- **Roles:** `^[a-z][a-z0-9-]{0,31}$`. One spelling per name: no upper case, spaces or Unicode lookalikes. No `_`, so #16 can turn a name into a variable name without clashes. `owner` is refused because the event log writes the owner under that name. Until #16, a mistyped name creates a role nobody reads. Events carry `role`, no longer `coordinator`.
- **`prune` is gone:** the core knows no issues. A settled or withdrawn ask leaves the board by itself (0012).
- **64 KiB for a whole ask and 64 KiB for a whole answer,** measured on the stored JSON. Over it is `Error::TooBig { id, size, limit }`. The check runs on push and answer only, so an ask at the limit can still be settled, withdrawn and removed. Bigger data goes in as a file. Raising the limit later breaks nobody.
- **`Invalid` now covers:** a push that carries a field only the board writes (with `removedAt` the ask was stored as open and refused every answer), two options with one key, a `recommended` that names no option, `several` without options, and JSON nested deeper than the board can read back (128 levels). One such ask would fail every later `list`.

### Several options (#149)

```json
{"title": "Pages to translate", "question": "Which pages do we translate first?", "several": true,
 "options": [{"key": "a", "label": "Home page"}, {"key": "b", "label": "Plant pages"}, {"key": "c", "label": "Checkout"}]}

{"choice": null, "choices": ["a", "c"], "note": "Checkout first.", …}
```

- **One field on the ask, one in the answer.** Without `several` nothing changes, for the owner or for a client.
- **`choices` stands in place of `choice`:** a list of keys, each once, in the order of the ask. The board puts them in that order, so the same boxes are the same answer.
- **An empty list is an answer: none of these.** The owner has to say so, with a row of its own on the page. An ask with nothing marked has no answer.
- **"Later" and the owner's own words are as ever:** `choice: "later"`, or `choice: null` without `choices`. "Later" keeps the note and forgets the boxes, as it forgets a choice.
- **The two don't mix.** `choice` with an option's key for an ask that takes several is refused (`Invalid`), and so is `choices` for any other, for an answer and for `relay`. Read as the other one, half of what the owner said would be lost.
- **`recommended` still names one option.** There is no least and no most: the question can say it, and the owner can write a note.
- **Its options are chosen in the page's own list only.** A template beside it shows its data and gets no options ([0017](0017-templates.md#the-options-stand-once)).

### Lengths

Counted in characters, so a Cyrillic text may be as long as an English one. Up to the comfortable length a push says nothing. Over it the push succeeds and lists the long texts (`Pushed::long`). Over ten times the comfortable length it is refused (`TooLong`), and the error names the first five of them with field, length and limit.

| Text | Comfortable | Lines on a phone | Refused over |
|---|---|---|---|
| `title` | 90 | 4 | 900 |
| `question`, `blocks` | 200 | 5 | 2000 |
| `why` | 300 | 7 | 3000 |
| a paragraph of `context` | 600 | 13 | 6000 |
| an option's `label` | 80 | 3 | 800 |
| an option's `detail` | 300 | 8 | 3000 |
| a file's `name` | 100 | 3 | 1000 |

The lines were measured on the default page at 375 px. Title, question, `why` and `blocks` at their comfortable length fit on one screen together, if the ask has nothing between them: since #67 `context`, a template and files stand above the question there.

Only a push checks lengths. An ask from before this rule can have longer texts: it migrates, imports, settles and reopens as before. A correction has to shorten them, and a repeated push of such an ask is refused too: its first push came from an older build. The 64 KiB for a whole ask stay, and they count bytes, because they protect the disk.

### Existing boards and archives

Migration 3 is SQL. It renames the fields and moves the ones that left the core into `project` as they are, pictures and sounds included; an answer's `marks` become `project.marks`. Ids, versions, times, events and the cursor stay. An import runs an older archive through the same migration ([0006](0006-export-archive-format.md)).

Migration 5 changes no data. It raises the schema number, so that an older build, which doesn't know drafts and would show them to the owner, refuses the database.

Migration 6 renames `project` to `data` in asks and answers, and migration 7 adds the table of saved templates and changes no ask ([0017](0017-templates.md)).

Migration 8 changes no data either. An older build knows nothing of `choices`: it would drop them without a word and take the answer for one in the owner's own words. So the number goes up with the upgrade, and not with the first such answer: the backup before a migration is made at a start ([0013](0013-backups.md)), and nobody has to know which board has such an answer already.

An older build refuses a migrated database, so going back needs an export made before the upgrade. The default page won't show pictures of migrated asks, because they are in `data`. An answer whose `marks` were nested to within a level or two of the 128-level limit wouldn't read back after the move. No command or route could store an ask or an answer before this, so either exists only in development.

## Rejected

- **Pictures in `data` only.** The default page couldn't show them.
- **Separate lists for pictures and sounds, or `before`/`after` pairs.** The content type tells the first apart; the second is two files with names, and a project page can pair them through `data`.
- **Ids made by the board.** A retried push would create a second ask.
- **A fixed list of roles in the configuration.** #16's tokens will be that list.
- **Free text as a role name.** `Engineering` and `engineering` would be two roles that look like one.
- **A limit on `data` only.** Long context and notes had no bound either.
- **Refusing old databases.** Little code saved, and boards lost.
- **Any shared entry in `refs` makes two asks belong together.** One entry that every ask has, such as the repository, would join them all.
- **Numbers in `refs`.** See above.
- **A field of its own for the address of a ref** (#69). A text can be the address already, and a number needs one only once, in the board's settings.
- **A hard limit at the comfortable length,** as `title` and `question` had. An agent would cut a sentence to pass, and the owner would read the worse text.
- **Accepting `sensitive` and leaving the ask unanswerable.** The owner would see a question they can't answer, and the agent would wait.

- **A template with a box for each option** in place of `several` (#149). The format would have stayed as it is. Built and shown: the options stand in another place, the numbers don't reach them, the archive says "In your own words", an agent writes options in two ways, and there is no room for a table or pictures beside them.
- **`choice` as a list, or as one text `"a,c"`** (#149). A client that knows one key would find no option of that name, or fail on the type. A field of its own shows that something is new.
- **`choices` for every answer** (#149). Each client would have to change for asks that stay as they were.
- **The answer in `words` and `data`** (#149). These are the template's, and one can stand beside the options.

## Failure and abuse cases

- A crash or kill mid-operation: the migration and its version number are one transaction. The next start finds the old board and repeats it.
- A concurrent or repeated call: the second push of one id is refused. On a board restored from an older export an id can hold another ask than the page last saw. An answer names the `createdAt` it was given to, so it can't land on the wrong one.
- A hostile or malformed input: ids and role names are safe in URLs and logs. `data` is data, never run and never shown as HTML. In an answer it and `words` come from a template's script, so the page has to show both before the owner sends them. In an older archive a broken ask or answer is `Damaged`: docs are parsed before the migration, because SQLite also accepts JSON5 and its own binary JSON.
- A resource exhausted: 64 KiB per ask and per answer. The number of asks has no limit, as before.

## Compliance

`tests/contract.rs` covers each rule above, and migrates a database written by the last build before this change (`tests/fixtures/schema-2.sql`, and `schema-5.sql` for migration 6): every ask and answer, rotation, and a failure halfway. `tests/archive.rs` imports archives of schemas 1 and 2. A unit test in `src/archive/import.rs` pins the table definitions SQLite writes during the migration, because an import compares them. A new core field, or code that reads `data`, changes this record.
