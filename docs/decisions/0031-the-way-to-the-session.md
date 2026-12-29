# 0031: From an ask to its session in the desktop app

- Status: Accepted (owner, 2026-12-28, [#307](https://github.com/innovestrum/keelboard/issues/307))
- Issue: #307. The owner tried a page of links with four sessions that waited: "works, cool, I want such a jump in the other questions too" (chat, 2026-12-28, translated)
- Builds on: [0009](0009-default-page-and-api.md), [0019](0019-two-doors.md), [0026](0026-roles-and-sessions.md), [0029](0029-an-answer-wakes-a-closed-session.md)
- Changed by #305 (accepted, owner, 2026-12-29, [#305](https://github.com/innovestrum/keelboard/issues/305)): the name of the session is the link, in place of a button "Open the session". On the owner's screen that wrapped onto a line of its own and pushed the title down
- Changed by #317 (accepted, owner, 2026-12-29, [#317](https://github.com/innovestrum/keelboard/issues/317)): under "Waits in the chat" the whole row is the link, not the name in it
- Changes: 0009, the way there on an ask and the key Alt (⌥) and O; 0029, one more field in what the hooks write down

## Context

The page says who asks, and the owner then looks for that session in the app. Of 89 questions of two days 85 came from sessions of the app.

The app shows a session at `claude://claude.ai/epitaxy/<id>`, where the id is the app's own, `local_` and a UUID, and not the one of Claude Code. All that the app starts has it in `CLAUDE_CODE_HOST_SESSION_ID`: looked at in the running hooks and MCP servers of ten sessions (app 20.9373.0, Claude Code 2.1.358). Neither the address nor the variable is documented.

## Decision

- **The hooks write the id into the session's record** (0026), beside what a wake takes (0029), if the app has started the session and somebody is at it. The agents say nothing, and no ask keeps it.
- **`GET /api/board` has it as `appSession`** on each ask, open or ended, whose session is known by such an id. It goes by the session that has the ask now, so it follows a `take` by itself, and an ended ask keeps it for as long as it is on the board and the record is there: that is kept for 30 days after the last turn in the session.
- **A line of a session that waits in its chat** (0032) goes by the session that the hook names in its `refs`, where the board isn't told who calls: with a set role or a token (#320). An ask of such a caller has no `appSession`. It is the role's, which other sessions share (0026).
- **Only an id of that form,** `local_` and a UUID. The page puts it behind a fixed address. So no text of an agent becomes a link here, and what is missing or looks otherwise is no link. If the app changes its address or its ids, the link goes or leads nowhere, and all else stays as it is.
- **At the home door only.** The app is on that computer, and nobody outside needs to know the id.
- **On the page the name of the session is the link,** underlined and with a small ↗ behind it, wherever the page says who asks: above the title of an ask, and below that of one in the archive. In the list the row itself opens the ask, so there it is text. Of a session that [waits in its chat](0032-a-question-in-the-chat-is-answered-there.md) the whole row is the link (#317), with [the same arrow at its end](0009-default-page-and-api.md#the-lower-part-of-the-list-312). A screen reader hears the name and what the link does, "Engineering, open the session". Where nothing but the project's name is known, and that stands there already, the link says "Open the session". The name is text of an agent or the owner, and no part of the address. A thumb gets 44 px of it, over the room around the line; on such a screen the title below stands 9 px lower than without a link.
- **Enter presses it** when it has the focus. Alt (⌥) with O does it from anywhere on the page, not O alone: that would lead somebody out of the browser who starts to write. From the frame of a template the key only leads to the link, as with the others (0017).
- **Chrome asks "Open Claude?" first.** That is the browser's, and the page can't answer it.
- **The page stays, and so does what is written in it.** To a browser the link is an address to which it leaves the page: with an unsent answer it would ask whether the owner wants to leave. For one second after the press the page doesn't have it ask. Its live updates go on.

### Which sessions have none

- One in a terminal or an editor, one on another computer, and any that a board in Docker has: it doesn't see the records.
- `claude -p` out of a session of the app. It inherits that one's id, but nobody is at it.
- One that the owner has gone on with in a terminal, from then on. One that goes on in the background (0029) is still the app's and keeps its link.
- **One that was open before the program knew of this,** until the next message in it or the end of its next turn. Then the hook writes the id down, and the page has the link within 25 seconds. One that is never written in again gets none.

## Rejected

- **A button beside "Explain better",** as it was for a day: with two of them the line wraps, and the title moves with it.
- **The id in each ask, or said by the agent:** every client would have to send it, and an ask that another session takes would lead to the old one.
- **To look for the session in the app's own files:** a second thing that the app can change, and a search.
- **A setting for the address:** nobody could say what to put there, and an address of anybody's choice is what the fixed one rules out.
- **The link in a frame that nobody sees,** so that the page isn't left: the page's policy would have to let that address in.

## Failure and abuse cases

- **A crash or kill mid-operation:** a record is renamed into place, so it is the old or the new one.
- **A concurrent or repeated call:** the hooks of a session write the same id. A second press shows the same session.
- **A hostile or malformed input:** a repository can bring variables along. The most that one can do is to name another session of the owner's own app, which a press then shows. A page of an agent in its frame can neither read the id nor press the link.
- **A resource exhausted:** each reading of the board reads the records, one small file for each session, as it does already for the wake.

## Limits, and what isn't known

- A Claude Code that somebody starts by hand in the shell of a session of the app inherits the id, and also the variable that says who has started it (tried with 2.1.358). Nothing tells the two apart, so its link leads to the session that it was started from.
- Not tried: what the app shows for a session that was deleted or archived in it, or after `/clear`, where an older ask may lead to a chat that no longer shows the question; and whether other browsers than Chrome ask first.

## Compliance

`tests/wake.rs` has the hooks and the real board: each way to put up an ask, who has no link, `take`, a settled ask, an update, a copy in the background, and the outside door. `tests/page/session.mjs` has the link, a name that is hostile, long or missing, the key, a frame that makes the key up, a half-written answer, the widths and the languages; it follows no link to the app but one of a scheme that nobody has. A review refuses any address made of something else than this id.
