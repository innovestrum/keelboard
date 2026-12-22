# 0014: The agents' five calls

- Status: Accepted (owner, 2026-12-22, [#63 decision](https://github.com/innovestrum/keelboard/issues/63#issuecomment-7935627983))
- Issue: #63
- Builds on: [0008](0008-ask-format.md), [0010](0010-tools-first.md), [0011](0011-keys-and-sign-in.md), [0012](0012-how-an-ask-ends.md). Its refusals have the form of [0009](0009-default-page-and-api.md)
- Built in two PRs: the calls, then [files](#files-second-pr) with a push

## Context

The store has every move an ask can make, and until now only a program that uses the crate could make one. The command line (#17) and the local MCP server (#15) will reach the board over HTTP. An agent pays for every word it reads and acts on what it is told, so a reply has to be short, and a refusal has to say what to do next.

## Decision

### Routes

`Authorization: Bearer kbr_…`. **The role is the one the token was made for.** No call takes it as a parameter.

| Call | Route | Body or query |
|---|---|---|
| `push` | `POST /api/agent/push` | `{id, ask}`, and `version` for a correction. `{id, version, publish: true}` puts a draft up |
| `inbox` | `GET /api/agent/inbox` | `?since=<cursor>` waits up to 25 s |
| `settle` | `POST /api/agent/settle` | `{id, answerVersion, record}`. `record` is optional. Without `answerVersion` it acknowledges a removal |
| `withdraw` | `POST /api/agent/withdraw` | `{id, version, reason}` |
| `mine` | `GET /api/agent/mine` | `?id=<id>` reads one ask whole |

A role token can't answer, reopen or delete, and the owner's sign-in can't make these calls.

### One round

```
POST /api/agent/push      {"id":"guest-orders","ask":{"title":"Guest orders at checkout","question":"Do we keep orders without an account?","options":[{"key":"a","label":"Keep and repair them"},{"key":"b","label":"Remove them"}],"refs":{"topic":"checkout"}}}
                          {"id":"guest-orders","version":1,"state":"open","long":[]}

GET  /api/agent/inbox?since=0
                          {"cursor":2,"asks":[{"id":"guest-orders","kind":"choice_with_note","answerVersion":1,"choice":"a","label":"Keep and repair them","note":"Only for orders under 500.","at":"2026-12-22T09:42:10.123Z","auth":"owner-key","refs":{"topic":"checkout"}}]}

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
- **The reply** has the ask's `version` and `state`, `long` for texts that read badly on a phone, and `replaced` for the older ask, with what the owner said to that one.

### Drafts

The five calls stay five. `push` with `"status": "draft"` makes a draft, `mine?id=` reads it as any role (its files with the second PR), and `push` with `publish` and the reviewed version puts it up. An ordinary push never publishes (0012).

### What the owner said

It looks the same in `inbox`, in `mine?id=`, in the replies and in the refusals that bring an answer. A field that would be empty is left out.

| `kind` | Means | The agent |
|---|---|---|
| `choice` | an option: `choice` is its key, `label` its text | records, settles, acts |
| `choice_with_note` | the same, and `note` | reads the note first: it can limit the choice |
| `own_words` | no option, only `note` | reads it. It may be a question back: then a new ask that `replaces` can't be used, because this one is answered. Settle it and push a new one |
| `removed` | the owner took the ask off the board | settles without `answerVersion`, never acts on it |
| `reopened` | the owner undid the lock. The old answer is shown with its `record` | waits for the new one |
| `later` | not now. Never in `inbox` | waits or withdraws |

- **`answerVersion` is there only if the answer can be settled.**
- **`corrected: true` replaces `label`** when the role changed the ask after the owner had answered. The option may say something else than the owner chose, and the board doesn't keep the old text.
- **`auth`** is how the board knew the owner (0011). `project` comes along if the answer has any.

### `inbox`

- **Everything that isn't settled, every time,** and no text of the ask but the label of the chosen option. An entry takes 200 to 300 bytes plus the owner's note. There is no limit and no paging: a cut list would look like a complete one.
- **`cursor` is the last thing the owner did to an ask of this role.** So other roles, other agents and the role's own calls wake nobody. The board waits for the client, as with the page: 25 s, then the same inbox again. #15, #17 and #23 call it again with the new cursor and need no timer.
- **The token is checked again after the wait,** before anything is read out.

### `mine`

Each ask with `id`, `version`, `state`, `refs` and `alsoAsked`, for as long as it is on the board. `state` is `draft`, `open`, `later`, `answered`, `reopened`, `settled`, `withdrawn` or `removed`. The note the owner wrote with "later" is here, because it is in no inbox. `alsoAsked` is true if another role has an open ask with the same `refs.topic`; it doesn't say which role or which ask.

`mine?id=` gives one ask with its texts: any of the role's own, or another role's as long as it is a draft.

### Refusals

`{"code", "message", …}`. Those of 0009 for a body, a busy database, a full disk and a stop apply here too. A body may be 256 KiB, so that the store judges the 64 KiB of the ask: a client that writes Cyrillic as `\u0444` sends three times what is stored.

| Status | `code` | The agent |
|---|---|---|
| 400 | `malformed` | mends the body; `message` names the field, or the place where the JSON breaks. |
| 400 | `bad_cursor`, `bad_query` | mends the query |
| 401 | `no_token` | needs a new token: none came, or it was replaced or revoked |
| 403 | `not_a_role` | used a key of the owner's |
| 403 | `wrong_role` | leaves that id alone. It isn't told whose it is |
| 403 | `needs_passkey` | can't ask this yet (#71) |
| 404 | `not_found` | has a wrong id, or the ask has left the board |
| 404 | `unknown_call` | needs a newer board; `message` has this one's version |
| 409 | `version_required`, `version_moved` | reads `mine?id=`, then names `version` |
| 409 | `id_used` | takes a new id |
| 409 | `created_at_changed`, `replaces_changed` | leaves that field as it was |
| 409 | `draft`, `not_draft` | publishes the draft, or corrects the open ask |
| 409 | `closed` | does nothing: settled or withdrawn before |
| 409 | `not_answered` | waits |
| 409 | `answer_moved` | records `answer`, the new one, and settles that. If it has no `answerVersion` (`later`, `reopened`), there is nothing to record: it waits |
| 409 | `answered` | settles `answer`, or waits if it is `reopened` |
| 409 | `already_settled` | acts only if `record` is its own link: then it was the first and lost the reply |
| 410 | `removed` | settles without `answerVersion` |
| 413 | `too_big` | moves data into a file |
| 422 | `invalid`, `too_long`, `unknown_file` | mends the field in `message`, `texts` or `field` |

Of the ask's texts a refusal repeats only the label of the option the owner chose. It names at most five mistakes, and `message` has at most 1,000 characters.

### Older and newer

**The board refuses what it doesn't know, and a client ignores what it doesn't know.** So replies and calls may gain fields, and a newer client that uses one an older board lacks gets `malformed` with its name, or `unknown_call`. Nothing is dropped silently, a query on a call that takes none and a field sent twice included. Inside an ask the last of two equal keys counts, as usual in JSON. A call never changes its meaning; a new meaning gets a new name.

### Files (second PR)

**One request carries the ask and its files.** Its first line is the JSON, then come the bytes. `uploads: [{type, size}]` in that line says where each file ends, and the ask names them `upload:0`, `upload:1`. The board gives them their ids and stores files and ask in one transaction.

| | Upload first, then name the ids | One request |
|---|---|---|
| The push is refused | files are left over | nothing was stored |
| The agent dies in between | the same | the same |
| Quota is full | the first file can go before the push names it (0005) | all fit, or none is stored |
| Whose file is it | a column and a migration | the ask says so |
| The reply is lost | sent again, a second copy stays for 7 days | sent again, compared, not stored |
| Price | | the whole push in memory, and a format of our own |

The second PR settles the largest file, the accepted types and the limits.

### What "is anybody listening?" can use (#70)

Nothing is recorded now. A call of `inbox` is the sign that somebody listens, and a waiting one that somebody does right now. The board can keep the last one per role in memory: after a restart every listener calls again within 25 s.

## Rejected

- **Version numbers in the path.** They would promise two versions side by side, and there is one board and one client, built from one source.
- **A sixth call for drafts,** or one for reading an ask. Each would be one more thing for every agent to learn.
- **A list of asks in one push.** A reply with some done and some refused is easy to misread as done.
- **`role` as a parameter that has to match the token.** It could only be wrong.
- **Leaving out `createdAt` for good.** An answer names it (0008), and it tells two asks apart on a restored board.
- **One cursor for page and agents.** Every push of one role would wake all the others.
- **multipart/form-data** for files. It needs a new crate, and the size of a file is known only at its end.
- **Files as base64 in the JSON.** A third more to send, and the whole body has to be parsed before a file can be refused.

## Failure and abuse cases

- A crash or kill mid-operation: each call is one transaction. An agent that dies before `settle` finds the answer in `inbox` again.
- A concurrent or repeated call: the first `settle` wins, and the second learns its record. A repeated `push` or publish changes nothing. An answer that arrives during a `withdraw` or `settle` comes back in the refusal.
- A hostile or malformed input: the token is checked after the body and before any store call, and unknown fields are refused. A token that ends after the check, in the moment before the store is free, still counts for that call. Another role's ask can't be read or changed, but its id shows as taken. Tokens keep honest agents apart, not programs of one user (0010).
- A resource exhausted: a waiting `inbox` holds one connection for up to 25 s, and `KEELBOARD_MAX_CONNECTIONS` bounds how many. A read costs as much as the role has asks. The role's cursor is looked up from the end of the log back to the last thing the owner did for it. With no such thing in 100,000 events that takes 5 ms, so there is no index and no migration for it.

## Compliance

`tests/agent.rs` drives the calls over a real socket: a whole round, every `kind` and `state`, every refusal of the table with nothing written, two sessions that settle at once, a lost reply, waits that others don't wake. `tests/door.rs` drives each call with every kind of key, also with the store closed, and ends tokens during a body. `tests/contract.rs` has the rules of the store: which files an ask may name, who reads what, and when a role's cursor moves. A new call goes into `api::agent::routes`, behind the same check; a new code goes into the table.
