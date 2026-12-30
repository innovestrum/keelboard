# 0014: The agents' calls

- Status: Accepted (owner, 2026-12-22, [#63 decision](https://github.com/innovestrum/keelboard/issues/63#issuecomment-7935627983))
- Issue: #63
- Changed by #70, accepted (owner, 2026-12-23, [#70 decision](https://github.com/innovestrum/keelboard/issues/70#issuecomment-7974957149)): a deletion doesn't move the cursor of `inbox`, and the owner's page says [whether an agent listens](#is-anybody-listening-70)
- Changed by #95, accepted (owner, 2026-12-23, [#95 decision](https://github.com/innovestrum/keelboard/issues/95#issuecomment-7976150702)): [`inbox/peek`](#peek-95), a wait that takes no answers
- Changed by [0017](0017-templates.md) (accepted for what is built, #44): `dataLacks`, `unknown_template`, what a template made in the replies, and [`problems`](#problems-44). With #46, accepted (owner, 2026-12-23, [#46 decision](https://github.com/innovestrum/keelboard/issues/46#issuecomment-8010766831)): a sixth call, [`template`](#template-46)
- Changed by [0019](0019-two-doors.md) (#141): at the home door the role is the one the caller says, `Authorization: Role <name>`, with a refusal `no_role`. "A role token can't answer" becomes: an agent that says so can't
- Changed by [0021](0021-relayed-answer.md) (#145): a seventh call, `relay`, and with it the refusal `no_evidence`. "A role token can't answer" holds for answers of its own
- Changed by [0025](0025-one-board-for-all-projects.md) (accepted, #174): the role's project stands before it in the header, and there is one more call, `project`. The reply to a push has `address`, the id with the project in front, if the ask is of another project than the board's own
- Changed by [0026](0026-roles-and-sessions.md) (accepted, #183): a session of Claude Code has in `inbox`, `peek` and `mine` its own asks and those that sessions which are gone have left, not all of its role's. New in a reply of `inbox`: `askedBy` and `unclaimed`
- Changed by [0024](0032-a-question-in-the-chat-is-answered-there.md#what-claude-puts-up-itself-210) (accepted, owner, 2026-12-27, #210): [`peek`](#peek-95) tells a session where its own asks stand, there is `inbox/told`, and the reply to a push, a template or a rule has `ownSession: true` if a session has asked. The command line and the MCP server make `wakes` of that, or leave it out
- Changed by #230, accepted (owner, 2026-12-27, [#19 decision](https://github.com/innovestrum/keelboard/issues/19#issuecomment-8122766499)): what an agent couldn't know from the plugin alone, the replies say. New in them: `next` with an answer that [isn't known to be the owner's](0020-trace-of-an-answer.md#what-to-do-about-it-230), `unchanged` with a push that changes nothing, `staysWith` with an ask that is still another session's, `withAnotherSession` in `mine`, and a call for the hook, [`inbox/left`](0026-roles-and-sessions.md#what-a-new-session-hears-230). `ownSession` now means that the ask is the calling session's: `wakes` was promised to a session that had only pushed the same again
- Changed by [0021](0021-relayed-answer.md#put-off-elsewhere-256) (#256): `later` in `relay`, and `wrong_role` for one that another session has put up
- Changed by [0026](0026-roles-and-sessions.md#a-session-that-goes-on-in-the-place-of-another-one-299) (accepted, owner, 2026-12-28, #299): one more call, `take`, with the refusals `no_session` and `taken`. In `peek` an ask of `own` has `taken` if another session had it before
- Changed by #149: one more `kind`, `choices`, and `choices` in `relay`
- Since #351 the commands have [other names](0015-command-line-for-agents.md#the-names-351) than the calls, which keep theirs: `keelboard inbox` is `keelboard read-answers`
- Builds on: [0008](0008-ask-format.md), [0010](0010-tools-first.md), [0011](0011-keys-and-sign-in.md), [0012](0012-how-an-ask-ends.md). Its refusals have the form of [0009](0009-default-page-and-api.md)
- Built in two PRs: the calls, then [files](#files) with a push. The second adds the limits and how a push with files is read; the owner accepts them with its merge

## Context

The store has every move an ask can make, and until now only a program that uses the crate could make one. The command line (#17) and the local MCP server (#15) will reach the board over HTTP. An agent pays for every word it reads and acts on what it is told, so a reply has to be short, and a refusal has to say what to do next.

## Decision

### Routes

`Authorization: Bearer kbr_…`. **The role is the one the token was made for.** No call takes it as a parameter.

| Call | Route | Body or query |
|---|---|---|
| `push` | `POST /api/agent/push` | `{id, ask}`, and `version` for a correction. `{id, version, publish: true}` puts a draft up. With `uploads`, [files](#files) follow |
| `inbox` | `GET /api/agent/inbox` | `?since=<cursor>` waits up to 25 s |
| `settle` | `POST /api/agent/settle` | `{id, answerVersion, record}`. `record` is optional. Without `answerVersion` it acknowledges a removal |
| `relay` | `POST /api/agent/relay` | `{id, version}`, and `choice`, `quote`, `link`, `record`, or `later`: [0021](0021-relayed-answer.md) |
| `withdraw` | `POST /api/agent/withdraw` | `{id, version, reason}` |
| `mine` | `GET /api/agent/mine` | `?id=<id>` reads one ask whole, `?id=<id>&file=<file>` a file it names |
| `take` | `POST /api/agent/take` | `{}`, or `{id}` for one ask |
| `template` | `GET /api/agent/template` | the list, or `?name=<name>` and then `&version=<n>` for a file |
| | `POST /api/agent/template` | `{name, html}` asks the owner whether it may come into the project's set, with `version` in the place of the one there; `ask` is the example they see |
| | `POST /api/agent/template/remove` | `{name, version}` |

A role token can't answer, reopen or delete, and the owner's sign-in can't make these calls.

### One round

```
POST /api/agent/push      {"id":"guest-orders","ask":{"title":"Guest orders at checkout","question":"Do we keep orders without an account?","options":[{"key":"a","label":"Keep and repair them"},{"key":"b","label":"Remove them"}],"refs":{"topic":"checkout"}}}
                          {"id":"guest-orders","version":1,"state":"open","long":[]}

GET  /api/agent/inbox?since=0
                          {"cursor":2,"asks":[{"id":"guest-orders","kind":"choice_with_note","answerVersion":1,"choice":"a","label":"Keep and repair them","note":"Only for orders under 500.","at":"2026-12-22T09:42:10.123Z","auth":"owner-key","via":{"kind":"page","browser":"Chrome, Mac"},"refs":{"topic":"checkout"}}]}

   the agent writes the decision down in the project's own records

POST /api/agent/settle    {"id":"guest-orders","answerVersion":1,"record":"docs/decisions/12.md"}
                          {"id":"guest-orders","version":2,"state":"settled","ask":{…},"answer":{…}}

   the agent acts
```

### `push`

- **The board fills in `role`, `status` and `createdAt`** when the ask leaves them out. A role other than the token's is refused, not replaced. Without `createdAt`, a new ask gets the current time and a known one keeps its own. So a client that lost the reply sends the same body again, and it succeeds. The stored ask has every field of 0008.
- **`version` means a correction.** With an id the board doesn't have it is `not_found`. Otherwise a mistyped id would put a second ask before the owner.
- **One request is one ask.** Several asks in one call of the command line are several requests, so each is all or nothing by itself, and no reply says "two of three".
- **An ask may name only files that this board has and that aren't only in asks of other roles** (`unknown_file`). Otherwise a role could put another role's file on its own card and keep it from rotation. The store itself has this rule, for every caller. A file that no ask names yet is nobody's and passes: its id can't be guessed (0011).
- **The reply** has the ask's `version` and `state`, `long` for texts that read badly on a phone, and `replaced` for the older ask, with what the owner said to that one. `dataLacks` names what the example of the ask's template has and its `data` doesn't, `marks[].at: 3 of 12`; it is there only if something is missing, and it refuses nothing.

### Drafts

A draft needs no call of its own. `push` with `"status": "draft"` makes a draft, `mine?id=` reads it and [its files](#files) as any role, and `push` with `publish` and the reviewed version puts it up. An ordinary push never publishes (0012).

### What the owner said

It looks the same in `inbox`, in `mine?id=`, in the replies and in the refusals that bring an answer. A field that would be empty is left out.

| `kind` | Means | The agent |
|---|---|---|
| `choice` | an option: `choice` is its key, `label` its text | records, settles, acts |
| `choice_with_note` | the same, and `note`, or `words` or `data` from a template | reads them first: they can limit the choice |
| `choices` | the options of an ask with `several`, in `choices` and by name in `labels`; both empty: none of these ([0008](0008-ask-format.md#several-options-149)) | reads `note`, `words` and `data` first if they are there, as above |
| `own_words` | no option, only `note`, `words` or `data` | reads it. It may be a question back: then a new ask that `replaces` can't be used, because this one is answered. Settle it and push a new one |
| `removed` | the owner took the ask off the board | settles without `answerVersion`, never acts on it |
| `reopened` | the owner undid the lock. The old answer is shown with its `record` | waits for the new one |
| `later` | not now. Never in `inbox` | waits or withdraws |
| `problem` | nothing yet: the ask's template failed on the owner's page. In `inbox` only | corrects the ask, or leaves it: the owner can answer without the template |

- **`answerVersion` is there only if the answer can be settled.**
- **`corrected: true` replaces `label`** when the role changed the ask after the owner had answered. The option may say something else than the owner chose, and the board doesn't keep the old text.
- **`auth`** is how the board knew the owner (0011), and **`via`** how the answer came, always there ([0020](0020-trace-of-an-answer.md)).
- **`words` and `data` are what the ask's template made** ([0017](0017-templates.md)), and `note` stays what the owner typed. Beside them stand `askVersion`, `template` and, if the owner kept them through a correction, `madeFor`. Everything comes whole, but in the two lists, `inbox` and `mine`, `data` over 2 KiB is only announced, as `dataBytes`, and so is that of a reopened answer: `mine?id=` has it.

### `inbox`

- **Everything that isn't settled, every time,** and no text of the ask but the label of the chosen option. An entry takes 200 to 300 bytes plus the owner's note. There is no limit and no paging: a cut list would look like a complete one.
- **`cursor` is the last thing the owner did to an ask of this role.** So other roles, other agents and the role's own calls wake nobody. Neither does the owner deleting an ask that has ended: the agent would find nothing new (#70). The board waits for the client, as with the page: 25 s, then the same inbox again. #15, #17 and #23 call it again with the new cursor and need no timer.
- **The token is checked again after the wait,** before anything is read out.

### Problems (#44)

The owner's page tells the board what went wrong in an ask's template. An entry of `inbox`, and `mine?id=`, then has `"problems": {"askVersion": 1, "template": {"name": "beds"}, "seen": [{"what": "rows is not iterable", "line": 4, "when": "while loading"}]}`, up to five of them. An open ask that has no decision is in the inbox because of them, as `kind: "problem"`. There is nothing to settle. A new one ends a wait, also one that begins later: `problems` has `"new": true` until a reply of `inbox` has held it, because the page can tell it before the agent waits. After that it doesn't end the next wait at once, as with a reopened ask. `peek` says `newProblems: true` and counts none in `toSettle`. Which ones were told is kept in memory, so after a restart they are new once more. A correction clears them. The text comes from a program: it is data.

### `peek` (#95)

`GET /api/agent/inbox/peek`, with `?since=<cursor>` too, waits exactly as `inbox` does and replies `{"cursor":7,"toSettle":2}`: how many entries of the inbox can be settled, so without the reopened ones and those that are only a `problem`, and nothing of what the owner said.

- **It is for a client that waits on for the end of a sitting** ([0015](0015-command-line-for-agents.md#--quiet-time-95)) and has given its agent nothing yet. Its reply counts no answer as fetched. After a reply it had to wait for, the client counts as listening for 10 s more, also when something new had come: it calls again. So one that is killed in that moment still counts for up to 10 s.
- **It isn't a sixth call for agents:** no command and no tool has its name, and an agent never needs it.
- **For a session it has `own` too** (#210): each ask that this very session has put up and that isn't settled, `{"id":"guest-orders","state":"answered","answerVersion":3,"fetched":false,"read":false}`. `fetched` stands beside an answer and a removal, and says whether the session has got that. `read` (#292) is false too if the board has only woken it with that: a wake names the ask and not what the owner said.
- **`POST /api/agent/inbox/told`** (#210) is for a hook that hands some of it on: `{"asks":[{"id":"guest-orders","answerVersion":3}]}`, without `answerVersion` for a removal. From then on the page calls the answer fetched. The reply, `{"new":["guest-orders"]}`, names those that the session hadn't got before, by an `inbox` or in this way. What has changed meanwhile, or isn't the session's own, is left out and no error.
- **It has a path of its own,** not a parameter of `inbox`. So an older board says `unknown_call`, which already means that the board has to be newer. For a parameter it would say `bad_cursor`, and the agent would try to mend a command that is right.

### `mine`

Each ask with `id`, `version`, `state`, `refs` and `alsoAsked`, for as long as it is on the board. `state` is `draft`, `open`, `later`, `answered`, `reopened`, `settled`, `withdrawn` or `removed`. What came with "later", a note or what a template made, is here, with when and how it came (0020), because it is in no inbox. `alsoAsked` is true if another role has an open ask with the same `refs.topic`; it doesn't say which role or which ask.

`mine?id=` gives one ask with its texts: any of the role's own, or another role's as long as it is a draft.

### `template` (#46)

The rules are in [0017](0017-templates.md#the-set-of-a-project-and-the-owners-yes-175). Guide and `try` are the client's own and make no call.

- **Every role reads its project's set and proposes changes to it** (#175). The reply has `state`, `proposed` with the id of the `ask`, or `in use` and `removed` if the set is like that already. The owner answers that ask, and no call of an agent does. Files that `ask` names come behind the JSON, as with a push.
- **The list** has `name`, `version`, `about`, `example` and `interface` of each, and `ours` for keelboard's own. An `about` over 300 characters is cut with "…", and in place of an example over 2 KiB stands `exampleBytes`. A file that this version can't read says so in `about` and takes no other out of the list.
- **Saving the same file again,** or removing the same version again, succeeds and gives the same ask, until the owner has answered it. A `version` with a name the board doesn't have is `not_found`, so a mistyped name makes no second template.
- **Where an ask of a saved template is named,** in `push`, `mine`, `settle` and beside an answer, stands `template: {"name", "version"}`. It isn't a field of the ask itself.
- **A body for saving may be 4 MiB,** so that the board judges the 1 MiB of the file. The token is checked before the body is read, and once more after it.

### Refusals

`{"code", "message", …}`. Those of 0009 for a body, a busy database, a full disk and a stop apply here too. A body may be 256 KiB, so that the store judges the 64 KiB of the ask: a client that writes Cyrillic as `\u0444` sends three times what is stored.

| Status | `code` | The agent |
|---|---|---|
| 400 | `malformed` | mends the body; `message` names the field, or the place where the JSON breaks. |
| 400 | `bad_cursor`, `bad_query` | mends the query |
| 401 | `no_token` | needs a new token: none came, or it was replaced or revoked |
| 401 | `no_role` | says its role, `KEELBOARD_ROLE_NAME`: none came, or what came is no name of a role (home door, 0019) |
| 403 | `not_a_role` | used a key of the owner's |
| 403 | `wrong_role` | leaves that id alone. It isn't told whose it is. For `relay` with `later` also: another session has put it up |
| 403 | `needs_passkey` | can't ask this yet (#71) |
| 403 | `only_on_page` | asks the owner to answer on the board's page: this ask changes the project's templates, and a relayed word isn't enough (#175) |
| 404 | `not_found` | has a wrong id, or the ask has left the board; for a file, the ask doesn't name it or it is gone. For a template: no such name, or that version is gone |
| 404 | `unknown_call` | needs a newer board; `message` has this one's version |
| 409 | `version_required`, `version_moved` | reads `mine?id=`, then names `version`. For a template: another file has that name, or the version has changed. The refusal has the current one: it looks at that first, or takes another name |
| 409 | `id_used` | takes a new id |
| 409 | `created_at_changed`, `replaces_changed` | leaves that field as it was |
| 409 | `draft`, `not_draft` | publishes the draft, or corrects the open ask |
| 409 | `closed` | does nothing: settled or withdrawn before. With `later`, `relay` takes a withdrawn one, but none that was replaced |
| 409 | `not_answered` | waits |
| 409 | `answer_moved` | records `answer`, the new one, and settles that. If it has no `answerVersion` (`later`, `reopened`), there is nothing to record: it waits |
| 409 | `answered` | settles `answer`, or waits if it is `reopened`. For `relay` too: what the owner has said on the board counts, and after a reopening it waits, also if the answer is `later` |
| 409 | `already_settled` | acts only if `record` is its own link: then it was the first and lost the reply |
| 409 | `in_chat` | asks in the chat, where that question is answered ([0032](0032-a-question-in-the-chat-is-answered-there.md)) |
| 409 | `no_session` | has nothing to take over: its `inbox` has all of its role |
| 409 | `taken` | leaves the ask to the session that has taken it over, or takes it back |
| 410 | `removed` | settles without `answerVersion` |
| 413 | `too_big` | moves data into a file; makes a template smaller than 1 MiB |
| 413 | `uploads_too_big` | sends smaller or fewer files; `limit` is in bytes, or files if there were too many |
| 422 | `unknown_template` | names one of its project's set, which `message` has, or leaves `template` and `data` out |
| 422 | `no_evidence` | says in `relay` where the owner's answer is from: a quote, a link, or both |
| 422 | `newer_interface` | the template was written for a newer keelboard: a person has to update the board |
| 422 | `invalid`, `too_long`, `unknown_file` | mends the field in `message`, `texts` or `field`. In a push that brings files, an `upload:7` that wasn't sent is an `unknown_file`, and a file that the ask names nowhere is `invalid`. In one that brings none, an `upload:0` in `files` is `invalid` |
| 503 | `busy` | sends the same again: another program holds the database, other pushes with files are coming in, or the board is just ending this session in the background and nobody would hear of the answer ([0029](0029-an-answer-wakes-a-closed-session.md#sessions-of-the-desktop-app-216)) |
| 507 | `quota_full` | settles or withdraws asks that show files, or sends smaller ones |

Of the ask's texts a refusal repeats only the label of the option the owner chose. It names at most five mistakes, and `message` has at most 1,000 characters.

### Older and newer

**The board refuses what it doesn't know, and a client ignores what it doesn't know.** So replies and calls may gain fields, and a newer client that uses one an older board lacks gets `malformed` with its name, or `unknown_call`. Nothing is dropped silently, a query on a call that takes none and a field sent twice included. Inside an ask the last of two equal keys counts, as usual in JSON. A call never changes its meaning; a new meaning gets a new name.

### Files

**One request carries the ask and its files.** Its first line is the JSON, then come the bytes, one file after the other with nothing between them.

```
POST /api/agent/push
Content-Type: application/vnd.keelboard.push

{"id":"checkout-look","ask":{"title":"…","question":"…","files":[{"name":"Before","url":"upload:0"},{"name":"After","url":"upload:1"}]},"uploads":[{"type":"image/png","size":48211},{"type":"image/png","size":51077}]}
<48211 bytes><51077 bytes>
```

- **`uploads` says where each file ends,** and the ask names them by their place: `upload:0`, `upload:1`, as the `url` of an entry in `files` or as a whole value in `data`. The board gives them their ids, and the stored ask has the URLs. In a push without files, an `upload:0` in `data` is the project's own text.
- **Files and ask are one transaction.** A refused push leaves no file and evicts none. Room is made after the ask is written, so an older file that it names isn't what goes (0005).
- **The same push again is compared with the stored bytes** and stores nothing.
- **The content type** is one that no foreign page can send without a preflight, as with JSON. Without files, plain JSON does.
- **A type off the inline list is a download,** not a refusal (0005). The reply names such files in `downloads`, `["upload:1"]`, so an agent that wrote `image/pgn` finds out.
- **A reviewer opens a draft's files** with `mine?id=<ask>&file=<the 32 digits of the url>`: for any ask it may read whole, and only files that ask names. A URL in the reason for a withdrawal names no file: nobody has checked it, and it would open another role's file to anybody who has seen its id in a draft. `/_blob/` stays the owner's.

| Limit | | Why |
|---|---|---|
| All files of one push, and so the largest file | 64 MiB, `KEELBOARD_MAX_PUSH_MIB` | 25 phone screenshots of 2.5 MB fit, and a picture of 4096 × 4096 px that hardly compresses (48 MiB). A limit of its own for one file would protect nothing more. At most 953 MiB, because an export holds a file in one SQLite value (0006) |
| Files in one push | 100 | 25 pairs of before and after are 50. Each file is a sync to disk |
| Such pushes in memory at once | 2 | A third waits with its bytes unread, for as long as a body may take, then gets `busy` |

**How it reads a push:**

1. The token is checked on the headers, before any of the body. A stranger costs no memory.
2. Everything the first line says about the files is checked before their bytes are read. The line, the wait for a turn and the bytes each have the time a whole body has elsewhere.
3. The files are written and synced to disk **before** the store is locked. Inside the lock they are only renamed. Synced inside it, 100 files held the lock for 5.5 s, and the container's health check gives up after 2 s.
4. The token is checked again, then the store is asked.

A refusal goes out at once, while the client may still be sending. The board then reads on and throws away as much as the largest push, for as long as a body may take. Closing earlier would reset the connection, and a client that sends everything before it reads would never learn why.

Measured in the container on a Mac, 64 MiB of random bytes per push:

| | Time | Slowest health check meanwhile |
|---|---|---|
| 1 file | 0.3 s | 60 ms |
| 25 files | 0.7 s | 26 ms |
| 100 files | 1.9 s | 89 ms |
| The same 100 again | 2.2 s | 70 ms |

The process takes 70 MB for one such push. With two repeated ones at once it took 200 MB: each is in memory, and so is the stored file one of them is compared with.

Why one request:

| | Upload first, then name the ids | One request |
|---|---|---|
| The push is refused | files are left over | nothing was stored |
| The agent dies in between | the same | the same |
| Quota is full | the first file can go before the push names it (0005) | all fit, or none is stored |
| Whose file is it | a column and a migration | the ask says so |
| The reply is lost | sent again, a second copy stays for 7 days | sent again, compared, not stored |
| Price | | the whole push in memory, and a format of our own |

### Is anybody listening? (#70)

The owner's page says it, from two things the board keeps in memory: how many calls of `inbox` or `inbox/peek` with `since` wait now, by role, and which answers the last inbox held. An agent has to do nothing for it. **To be seen, it waits** (`keelboard inbox --wait`, or `since` again and again); an agent that only looks now and then shows as not listening. Between two waits it has 10 s. At the end of a quiet time the command hangs up and then reads `inbox`, so for the moment between the two the page can say that nobody listens. The rules and what they can get wrong: [0009](0009-default-page-and-api.md#what-becomes-of-an-answer-70).

## Rejected

- **Version numbers in the path.** They would promise two versions side by side, and there is one board and one client, built from one source.
- **A sixth call for drafts,** or one for reading an ask. Each would be one more thing for every agent to learn.
- **A list of asks in one push.** A reply with some done and some refused is easy to misread as done.
- **`role` as a parameter that has to match the token.** It could only be wrong.
- **Leaving out `createdAt` for good.** An answer names it (0008), and it tells two asks apart on a restored board.
- **One cursor for page and agents.** Every push of one role would wake all the others.
- **multipart/form-data** for files. It needs a new crate, and the size of a file is known only at its end.
- **Files as base64 in the JSON.** A third more to send, and the whole body has to be parsed before a file can be refused.
- **Refusing types off the inline list.** A `.csv` or a PDF is a real use, and the page already offers it as a download.
- **Writing the bytes straight to disk as they come.** Memory would stay flat, but a half-sent push would fill the disk past the quota, and a repeated one would have to be read back to compare it.
- **Refusing after the whole body, as the other calls do.** A stranger could make the board take in 64 MiB each time.

## Failure and abuse cases

- A crash or kill mid-operation: each call is one transaction. An agent that dies before `settle` finds the answer in `inbox` again. Files written for a push that never committed have no row, and the next start removes them.
- A concurrent or repeated call: the first `settle` wins, and the second learns its record. A repeated `push` or publish changes nothing; of two identical ones with files at once, the second finds the first one's ask. An answer that arrives during a `withdraw` or `settle` comes back in the refusal.
- A hostile or malformed input: the token is checked after the body and before any store call, and for a push with files before the body too. Unknown fields are refused. A file's type only picks an entry of our own list, and its id is ours, so neither becomes a path or a header. A token that ends after the check, in the moment before the store is free, still counts for that call. Another role's ask can't be read or changed, but its id shows as taken. Tokens keep honest agents apart, not programs of one user (0010).
- A resource exhausted: files are bounded by size, number and pushes at once, and a slow body by its timeout. Files on their way are on the disk beside the quota, up to two pushes of them. A full quota or disk refuses the whole push. A waiting `inbox` holds one connection for up to 25 s, and `KEELBOARD_MAX_CONNECTIONS` bounds how many. A read costs as much as the role has asks. The role's cursor is looked up from the end of the log back to the last thing the owner did for it. With no such thing in 100,000 events that takes 5 ms, so there is no index and no migration for it.

## Compliance

`tests/agent.rs` drives the calls over a real socket: a whole round, every `kind` and `state`, every refusal of the table with nothing written, two sessions that settle at once, a lost reply, waits that others don't wake; a `peek`, after which no answer counts as fetched; and what the owner's page says of listeners that hang up, come back, lose their token, are two or of another role. For files: every refusal with an empty directory after it, a push cut off in the middle, too slow, sent twice and twice at once, a third one that waits. For `template`: a file saved, replaced, read and removed over HTTP, each refusal, two roles, and what the replies say of an ask that keeps an older version. `tests/door.rs` drives each call with every kind of key, also with the store closed, ends tokens during a body and during a file, and has strangers send a gigabyte. `tests/contract.rs` has the rules of the store: which files an ask may name, who reads what, and when a role's cursor moves; and a push with files that fails at each step, on a disk that fills up, and by a kill before the commit. `container_smoke.sh` pushes a file and reads it back. A new call goes into `api::agent::routes`, behind the same check; a new code goes into the table.
