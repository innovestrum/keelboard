# 0021: An agent relays an answer that the owner gave elsewhere

- Status: Accepted (owner, 2026-12-25, [#145 decision](https://github.com/innovestrum/keelboard/issues/145#issuecomment-8076442303))
- Issue: #145. What the owner decided is there: an agent confirms nothing without them, but it may put up an answer they have given in another chat or channel, with evidence
- Builds on: [0012](0012-how-an-ask-ends.md), [0014](0014-agent-calls.md), [0020](0020-trace-of-an-answer.md). What it changes in them: [below](#what-this-moves)

## Context

The owner often answers where they are at that moment, in a chat or by voice. The agent could only take the ask back then. The board said "withdrawn" with a reason, and the choice was nowhere on it.

## Decision

### One call, `relay`

```
POST /api/agent/relay     {"id":"guest-orders","version":1,"choice":"a","quote":"Keep them, but only under 500","link":"https://chat.example/t/7","record":"docs/decisions/12.md"}
                          {"id":"guest-orders","version":2,"state":"settled","ask":{…},"answer":{"kind":"choice_with_note","answerVersion":1,"choice":"a","label":"Keep and repair them","note":"Keep them, but only under 500","at":"…","auth":"relayed","via":{"kind":"relayed","role":"engineering","link":"https://chat.example/t/7"},"record":"docs/decisions/12.md"}}
```

| Field | |
|---|---|
| `id`, `version` | the ask as the agent knows it. The owner has answered that text |
| `choice` | the key of an option. Without it and `choices` the quote is the answer |
| `choices` | in place of `choice` for an ask with `several`: a list of keys, empty for none of them (#149, proposed) |
| `quote` | the owner's own words, up to 4,000 characters |
| `link` | where they said it, up to 500 characters: an address, or a text such as "the team's chat, 9:12" |
| `record` | where the decision is written down, as with `settle` |

- **Evidence is a quote, a link, or both.** Without either it is refused (`no_evidence`). The board checks that it is there, not that it is true.
- **Only what the owner has really said,** never what an agent concludes from it. The command's help and the tool's text say so.
- **Answered and settled in one write.** The agent has the answer already, so nothing is left to fetch. It writes the decision down first and acts after the call, as with `settle`.
- **The quote is the answer's `note`.** So the page and `mine` show it with no field of its own, and `kind` says by itself that it may limit the choice.

### How it is marked: `auth` and `via`

Both, because they answer two questions:

- **`"auth": "relayed"`.** `auth` says how the board knew the owner, and here it didn't. A client that looks at nothing else takes `local` and `owner-key` for the owner's word, so neither may stand here. A missing `auth` would do as well, but it would look like an old answer.
- **`"via": {"kind": "relayed", "role", "link"}`** is the place that 0020 has kept: who has put it here, and from where.

The two can't disagree: one function writes both, and no caller can send either. A page or agent from before this record finds an `auth` and a `kind` it doesn't know, and by 0020 treats that as `unknown`: not the owner's word until the owner has confirmed it.

### What wins

- **An answer given on the board.** Relaying is then refused with that answer (`answered`). "Later" is no decision, so it doesn't stand in the way. What the owner wrote with it isn't lost: it stands as `later` in the answer, in the reply and in `mine?id=`, because it is in no inbox and can say more than the answer from the chat. The agent reads it before it acts, and a reopening puts it back into the owner's form.
- **A reopening.** "Reopen" is how the owner says "I never said that". The ask comes back through `inbox` as `reopened` and wakes an agent that waits. **Relaying is refused from then on:** otherwise an agent could lock the ask again with the same quote. That holds for the ask for good, also after a "later": the event log knows the reopening. The refusal is `answered`, and the agent waits. The next answer is given on the board, also if the owner has said it in the chat once more.
- **The first of two.** The second gets `already_settled` with the first one's `record`, as with `settle`. That is also how an agent whose reply was lost recognises its own, so it should send a `record`. Without one it can't tell, and doesn't act.

### On the page

- **The archive** shows the choice as with any answer, then the owner's words in quotation marks, "today, 09:12 · relayed by the agent engineering", and "Where you said it: …". The time is when it came to the board.
- **`link` becomes a link only if it is a plain `http` or `https` address,** with no user name in it and not to this board. Otherwise it is text.
- **An open ask that ends this way** says which agent has put an answer there, and that the owner can reopen it. What they were writing isn't lost ([0009](0009-default-page-and-api.md)).
- **A reopened one** says what the agent had put there, to be read only. The form has only what the owner had written here with "Later", and there is no "Same answer again": an agent's words must not go out as the owner's own.
- **No warning colour.** A relayed answer is the agreed way; a direct one (0020) is a slip.

### Refusals

| Status | `code` | The agent |
|---|---|---|
| 422 | `no_evidence` | brings the quote or the link, or asks the owner |
| 422 | `invalid` | mends it: an empty or too long text, an option the ask doesn't have ("later" is none), or neither an option nor a quote |

All others are those of 0014: `wrong_role`, `not_found`, `version_moved`, `answered`, `already_settled`, `closed`, `draft`, `removed`, `needs_passkey`.

### What it doesn't show

- **An agent can make a quote up,** or take an unclear sentence for a yes. The owner sees it only if they look into the archive.
- **It gives an agent no new power.** Without the board it could act on a made-up answer just as well, and at the home door nothing stops it from answering as the page does (0019). This way there is a line that says who it was.
- **The board opens no link and reads no chat.**

### An old board after the upgrade

No schema change, nothing is migrated. A build from before opens the same files and shows a relayed answer with its note and "where from and how isn't known". A newer client gets `unknown_call` from an older board.

### What this moves

| Record | |
|---|---|
| 0008 | `auth` can be `relayed` |
| 0010 | A role token still doesn't answer for the owner. It may bring their answer from elsewhere, marked as such |
| 0012 | One more move: an open ask with no answer or "later" → settled, by its role |
| 0014 | One more call |
| 0015, 0016 | One more command and tool. The tools' texts take 5.6 KB, and the test's limit goes from 4,800 to 5,600 bytes |
| 0020 | One more `kind` |

`AGENTS.md` §10 and `ask-board` in this repository use it in place of `withdraw` when the owner has answered in the chat. A deletion, spending, a release and a public statement stay in the chat.

## Rejected

- **Only one of `auth` and `via`.** With `via` alone, `auth` would have to name a door that the owner didn't come in by. With `auth` alone, role and link would need a place of their own, and 0020 has one.
- **`answer` and then `settle`,** two calls. An agent that dies in between leaves an answer that looks as if somebody still had to act on it.
- **Left open for the owner to confirm.** They would answer the same question twice, which is what this is to end.
- **A field `quote` beside `note` in the answer.** Every reader would have to learn it, and one that doesn't would miss what limits the choice.
- **The same relaying again succeeds.** With two sessions both would act.
- **A setting that turns it off.** The owner asked to keep it small.

## Failure and abuse cases

- A crash or kill mid-operation: answer, settling and event are one transaction.
- A concurrent or repeated call: the first one stands, also against an answer that the owner sends at that moment.
- A hostile or malformed input: quote and link are text on the page, never HTML. The event `ask.relayed` has the role and the versions, no quote and no link: the log outlives the ask and holds no text (0012). Unknown fields are refused, so nobody can send an `auth`.
- A resource exhausted: the limits above. The ask leaves after 7 days, as any settled one.

## Compliance

`tests/contract.rs` has each refusal with nothing written, the race with the owner's answer and between two sessions, a reopening that the same call can't undo, and a write that fails halfway. `tests/agent.rs` drives the call over HTTP, `tests/door.rs` with every kind of key. The check "a relayed answer shows …" in `tests/page/check.mjs` has the archive, a hostile quote and a link that is none. A review refuses a relayed answer whose `auth` is one of the owner's.
