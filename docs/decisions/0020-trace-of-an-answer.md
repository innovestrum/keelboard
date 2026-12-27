# 0020: Each answer says when, from where and how it came

- Status: Accepted (owner, 2026-12-25, [#141 decision](https://github.com/innovestrum/keelboard/issues/141#issuecomment-8073479176))
- Issue: #141. What the owner decided is there: a trace in place of a lock, as small as possible
- Changed by [0021](0021-relayed-answer.md) (#145): one more `kind`, `relayed`, and one more `auth` of that name
- Changed by [0017](0017-templates.md#the-set-of-a-project-and-the-owners-yes-175) (#175, accepted, owner, 2026-12-27): an ask that changes a project's templates takes only an answer whose `via.kind` is `page`. It is still a trace and no proof: a program that sends the page's sign gets through
- Changed by #230, accepted (owner, 2026-12-27, [#19 decision](https://github.com/innovestrum/keelboard/issues/19#issuecomment-8122766499)): the board says with such an answer [what to do about it](#what-to-do-about-it-230)
- Builds on: [0008](0008-ask-format.md), [0014](0014-agent-calls.md), [0019](0019-two-doors.md). What it adds to them: [below](#what-this-moves)

## Context

At home nothing stops an agent from answering for the owner (0019). So the owner wants to see afterwards which answers are theirs. It shows slips and helps honest agents. It isn't proof against a program that wants to deceive.

## Decision

An answer keeps three facts, and no more:

| | Field | |
|---|---|---|
| When | `at` | as before |
| From where | `auth` | the door: `local` is home, `owner-key` outside (0019) |
| How | `via` | new |

| `via` | |
|---|---|
| `{"kind": "page", "browser": "Chrome, Mac"}` | the board's own page sent it. No `browser` if the board doesn't know it |
| `{"kind": "direct"}` | a call that neither the page nor a browser made |
| `{"kind": "unknown"}` | nobody knows: an answer from before this record, or one with an `Origin` and without the page's sign (below). It isn't stored, the agents' calls say it in place of a missing `via` |

**No address and no `User-Agent` is kept.** The board reads the browser's name out of the header with two short lists, seven browsers and seven systems, and stores only words of its own. An answer grows by at most about 60 bytes.

**The page's sign is a header, `Keelboard-Page: 1`,** which its script adds to every call. **Any caller can send it too.** The sign tells apart who doesn't pretend, and that is all it is for.

**A request without the sign, but with an `Origin`, is `unknown`.** Every browser sends `Origin` with a write, and `curl` or an agent's HTTP client doesn't. Such a request comes from a page of an older build that was still open during the upgrade. Marked as a program's, the owner's first answer after each upgrade would be a false alarm.

### Where it shows

- **In the event `ask.answered`,** beside `auth`.
- **In `inbox`, `mine` and a refusal that brings the answer:** `via`, always there. In the list of `mine` it stands with "later", the one answer whose text that list has, together with `at` and `auth`.
- **In the archive as one line,** in the table and with a single ask: "today, 09:12 · on the board's computer · the page in Chrome, Mac". One from a direct call stands out in the colour of a warning, and says it in words.
- **On an ask that is still open,** a direct answer is marked in the list, and beside the answer. There the owner can still change it, before an agent takes it on, or confirm it: "This is my answer" makes it ready, and it goes with "Send" like any other. A "Later" by a program says that a program put it off; without a note there is nothing in it to confirm. With one, "This is my answer" sends the note as the answer, and "Later" confirms the putting off.

"Later" is an answer too, and keeps the same. Reopening changes nothing in it: the old answer shows how it came until a new one replaces it.

**The same answer again** changes nothing, also from another browser. The same one by another way is another answer, as it already was with another `auth`: an owner who confirms on the page what a program has sent gets their own trace, and an agent gets a new `answerVersion`.

### What to do about it (#230)

An agent that had only the plugin read `"via": {"kind": "direct"}` and couldn't know what that asks of it: only `docs/agents.md` said so. So an answer that can still be settled, and came as `direct` or `unknown`, brings `next`: ask the owner in the chat before you settle or act, or, for `direct`, have them confirm it on the page. It costs a session nothing until there is such an answer. For one from before this record it says the same, because the board can't tell the two apart.

### What it doesn't show

- **An agent in the owner's browser, or at their screen and mouse, looks like the owner.** The answer comes from the page then.
- **A direct caller that sends the header, or an `Origin`,** isn't marked as one. With an `Origin` alone the archive says that it isn't known, and an open ask says nothing.
- **The browser is what it says of itself.** An iPad says that it is a Mac, and Brave and Arc say Chrome.
- **"On the board's computer" means the home door,** and that is all the board knows. A port published by mistake, or a tunnel that hides itself, comes in there too (0019).
- **Removing, reopening and deleting** aren't answers and get no `via`. The event of a removal has `auth`, as before.

### An old board after the upgrade

No schema changes and nothing is migrated: answers and events are JSON, and `via` is one more field. An old answer has none, and nothing is made up for it: the archive says "where from and how isn't known". Its time is known. A build from before opens the same files, leaves `via` where it is, and gives answers without it. An import takes an older archive as it is.

### The place for what comes next

An answer that an agent passes on for the owner (#145) gets a `kind` of its own here, with its role, quote and link beside it. In the code that is one more variant of `model::Via` and one more case in the page's `traceOf`. A reader that meets a `kind` it doesn't know treats it as `unknown`; the page does.

### What this moves

| Record | |
|---|---|
| 0001 | The same answer again changes nothing if it came the same way |
| 0008 | `via` in an answer as stored |
| 0009 | "This is my answer" on what a program has sent |
| 0014 | `via` in what the owner said |
| 0019 | "That each answer leaves a trace" is this |

`AGENTS.md` §10 and `ask-board` in this repository: an answer with `via.kind` `direct` isn't the owner's word until they have confirmed it, on the page or in the chat. Nor is a new one with `unknown`, which only the chat confirms: the page has no mark on it.

## Rejected

- **`Sec-Fetch-Site` as the sign.** No script can forge it inside a browser, but over plain HTTP to a name that isn't loopback no browser sends it. There each answer of the owner's would be marked.
- **A secret that only the page gets.** Any program can fetch the page and read it there. It would look like proof and be none.
- **The whole `User-Agent`,** or an address: more about the owner than the question needs, and behind Docker the address is always Docker's.
- **The door as a field of its own.** `auth` has it already, and two fields could disagree.
- **A table of its own for the trace.** It would have to be kept, exported and deleted beside the answer it belongs to.
- **Storing `unknown` in old answers.** A migration that writes nothing anybody knows, and it would keep an older build out.
- **Refusing direct answers.** Any caller can send the sign, so it would stop only honest ones, whose slip then leaves no trace.

## Failure and abuse cases

- A crash or kill mid-operation: `via` is in the same write as the answer and its event.
- A concurrent or repeated call: see "The same answer again".
- A hostile or malformed input: an odd or huge `User-Agent` gives no name or one of the board's own words. `via` in the body is refused, as every unknown field is. One in an archive is shown as text.
- A resource exhausted: a fixed few bytes for each answer.

## Compliance

`tests/home.rs` answers as the page does, by a direct call and as a page from before, at both doors, and compares the answer, the event, `inbox` and `mine`; it sends `User-Agent`s that try to get into the board; and it restores an export of a board made with the version before. `tests/page/home.mjs` has the archive's line and the mark in a real browser. A review refuses a field here that keeps an address or a text that the caller has written.
