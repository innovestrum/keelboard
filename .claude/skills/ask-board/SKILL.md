---
name: ask-board
description: Main only. Activate whenever an owner question is about to go to chat (a new `needs-user` item, an unresumed `ESCALATE`, a merge ack) and when the owner hands over board answers.
---

Callers name the operation (**push**, **answers**, **close**, **removed**, **prune**), never the store. Only the **Store** section knows where asks live, so moving keelboard's own asks onto keelboard changes that section, and the order in **close**: there the decision is recorded before the ask is locked.

Ask shape: [`schema/question.schema.json`](../../../schema/question.schema.json). Role: always `engineering` (one coordinator here). Ids: `q<issue>-<n>`, keelboard issue numbers; the number goes in `project.issue` too.

## Store

Today: a private claude.ai Artifact running **cruiso's board page**, its own instance, not cruiso's board. The page is the same file cruiso uses; read it from cruiso, never copy it here: `gh api repos/innovestrum/cruiso/contents/.claude/skills/ask-board/board.html -H 'Accept: application/vnd.github.raw' > <scratch>/board.html`. URL: `url` in [`board.json`](board.json).

The mechanics (tool names per app, publishing to take the wake button, version-checked writes, the comment wake) are cruiso's `ask-board` **Tools** and **own** sections: read them at `innovestrum/cruiso` `main`, `.claude/skills/ask-board/SKILL.md`, and follow them with this board's URL. Skip everything there about maps, narration, images and the product role.

- **`url` is null** → bootstrap once: publish `<scratch>/board.html` as a new artifact titled `keelboard · asks` with the `db`, `assets` and `comments` capabilities, write its URL into `board.json` and commit it in a `chore(harness)` PR. Until merged, keep the URL on the issue that triggered the push.
- No artifact tools in this session → fall back to chat: the ask's `question`, options and recommendation as a numbered list, mirrored on the issue. Still write the JSON (push step 1), so it can be pushed later.

**Field names.** The ask files and every step below use keelboard's; the Artifact holds cruiso's. Translate on every write, after validating, and back on every read: `question` ↔ `ask`, `role` ↔ `coordinator`, `project.issue` ↔ `issue`. The rest of `project` and `files` stay off that page. TODO(#4): goes with the Artifact.

**Moving to keelboard** (roadmap step 3 and the self-hosting issue): each operation maps to the store calls below; `tests/contract.rs` pins their refusals.

| Op | Artifact today | keelboard |
|---|---|---|
| push | `set` on `questions/<id>`, with version on a re-push | `push` |
| answers | query `questions` open + `answers` | `unsettled` |
| close | `update` `{status: closed, closedAt}` with version | none: record the decision first, then `settle` ([ADR-0012](../../../docs/decisions/0012-how-an-ask-ends.md)) |
| drop | `delete` with versions | `settle` with the answer read, or `withdraw` with a reason; the ask goes after 7 days |
| removed | `removedAt` on the ask | `remove` (owner), seen in `unsettled`; `settle` without an answer acknowledges it |
| prune | delete `q<issue>-*` | for each ask with that `project.issue`: `withdraw` it if unanswered, else record the decision, then `settle`; acknowledge a removed one. A reopened one stays until the owner answers again; ended ones go by themselves |

## push

Run **removed** and close leftovers first. Push set = `needs-user` issues + unresumed `ESCALATE`s, minus asks open on the board and ones the owner removed. An open ask whose fields match what you'd write now is skipped; one that changed goes up under `n+1` and the old one is **closed**: an answer belongs to the ask it was given to.

1. Write each ask to `<scratch>/<issue>/ask-<id>.json`: `id` with `n` one more than any the board holds for the issue, `role: "engineering"`, `createdAt` now (UTC). Plain words in the owner's chat language; `question` one line, `context` the why in 1–3 paragraphs, each option with a one-line consequence, `recommended` set. An owner step that isn't a decision goes up with `recommended: null`.
2. **Show the thing** (`AGENTS.md` §13.4): a command's output, a sample response or a worked example in `context` as a code span, not a description of it. Validate: `uvx check-jsonschema --schemafile schema/question.schema.json <file>`.
3. **Pressure-test** with `ask-critic`: one foreground dispatch per push with every ask's path and issue. Fix each `fix` item or note on the issue why it's wrong; a fix that changes the options or `recommended` gets one more pass. Never push an unchecked ask.
4. Write each ask (Store). A refusal for a stale version → re-read those ids and redo.
5. Chat, one line per ask: `#<issue> — <question> → <url>#<id>`. On the issue: the `needs-user` label and a comment `Ask on the board: <question>`.

## answers

Only when the owner hands answers over (the page's send button wake, or "ответил" in chat); never speculatively.

1. Run **removed** and close leftovers, then read open asks and all answers. An answer whose `for` isn't its ask's `createdAt` belongs to a dropped ask.
2. Per answered ask: `choice` = the option key; `later` = parked, left open; `null` with a `note` = the owner's own answer: act on the note.
3. Unless `later`, **close** it, then act as if the owner said it in chat: resume the `ESCALATE`d agent with `choice` + `note`, or do the next step yourself.

## close

An ask leaves the board in the turn its decision lands on its issue, before it is acted on.

1. Close it (Store) with its version. Refused → re-read: one with `removedAt` goes to **removed**.
2. Re-read its answer: if it moved since you read it, the new one is the answer.
3. Answered: comment `Owner (board, <id>, <at>): <key> — <label>. <note>` on the issue and drop `needs-user` if no other ask is open on it.
4. Drop it (Store) with its versions. Refused because the answer moved → post the new decision line and drop again.

**Leftovers.** A closed ask still on the board whose answer has no `Owner (board, <id>, <at>)` line on its issue → steps 3–4, then act; with the line → drop it. The line marks an answer as acted on, so it is acted on at most once.

## removed

The owner's delete is the record, never an answer: resume nobody with it, and re-ask only if the owner raises it again. Comment `Owner (board): removed` on the issue, drop `needs-user` and drop the ask.

## prune

When `update-issue-status` closes an issue: drop its asks `q<issue>-*` and their answers.
