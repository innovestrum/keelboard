# 0009: The default page and what it calls

- Status: Accepted (owner, 2026-12-21, [#9 decision](https://github.com/innovestrum/keelboard/issues/9#issuecomment-7921535172))
- Issue: #9
- Changed by #16: the sign-in ([0011](0011-keys-and-sign-in.md))
- Changed by #83: two routes, `signIns` and a poll that wakes on a sign-in ([0011](0011-keys-and-sign-in.md#adding-a-device-and-the-notice-83))
- Changed by #78, accepted (owner, 2026-12-22, [#78 decision](https://github.com/innovestrum/keelboard/issues/78#issuecomment-7952723026)): `backups`, a poll that wakes when they stop or work again, and the notice about it ([0013](0013-backups.md#on-the-owners-page-78))
- Changed by #70, accepted (owner, 2026-12-23, [#70 decision](https://github.com/innovestrum/keelboard/issues/70#issuecomment-7974957149)): `reopen` and `delete`, `listening`, `fetchedAt` and `beside` in what the page reads, [what the page says of an answer](#what-becomes-of-an-answer-70), and [the archive](#the-archive-70)
- Changed by #96, accepted (owner, 2026-12-23, [#96 decision](https://github.com/innovestrum/keelboard/issues/96#issuecomment-7975986603)): `version` on an ask, `askVersion` in an answer, `ask_corrected`, and [what the page does when a question changes](#when-the-question-changes-96)
- Changed by [0017](0017-templates.md) (#44), accepted (owner, 2026-12-23, [#44 decision](https://github.com/innovestrum/keelboard/issues/44#issuecomment-7993793162)): what an answer takes, the routes for problems and for a frame, `data` in what the page reads, `frame-src` in its policy
- Changed by #66, accepted (owner, 2026-12-23, [#66 decision](https://github.com/innovestrum/keelboard/issues/66#issuecomment-8007313647)): `files` and `ours` on the route for a frame, and pictures, clips and sounds only in frames ([0017](0017-templates.md#our-own-templates))
- Changed by #149: [boxes where several options can be chosen](#several-options-149)
- Changed by #219: [a button that sends a question back](#a-question-that-isnt-clear-219) when the owner doesn't understand it, and the keys Alt (⌥) and E
- Changed by #225, accepted (owner, 2026-12-27, [#225 decision](https://github.com/innovestrum/keelboard/issues/225#issuecomment-8121990299)): [the button that removes an ask stands in the list](#the-button-that-removes-an-ask-225), and "Take back" always in its row
- Changed by #244, accepted (owner, [the look](https://github.com/innovestrum/keelboard/issues/244#issuecomment-8132380677), 2026-12-27, and [the key](https://github.com/innovestrum/keelboard/issues/244#issuecomment-8133042965), 2026-12-28, and [the ask that ends by itself](https://github.com/innovestrum/keelboard/issues/244#issuecomment-8133640312), 2026-12-28): [the way on after a choice, and the end of a sitting](#the-end-of-a-sitting-244), [an ask that ends by itself](#an-open-ask-that-ends-by-itself-244), and in [the keyboard](#the-keyboard-68) Space for "Next ask"
- Changed by #252, accepted (owner, 2026-12-28, [#252 decision](https://github.com/innovestrum/keelboard/issues/252#issuecomment-8133857273), [with asks put off](https://github.com/innovestrum/keelboard/issues/252#issuecomment-8135112651)): [the picture where no ask is open](#the-picture-where-no-ask-is-open-252)
- Changed by #263, asked for by the owner ([their words](https://github.com/innovestrum/keelboard/issues/263), 2026-12-28): that picture plays each time the last ask is done, and not only after an answer or "Later"
- Changed by #205: [bold, code, headings, lists and tables in a text are drawn](#the-marks-of-a-chat-205)
- Changed by #102, accepted (owner, 2026-12-23, [#102 decision](https://github.com/innovestrum/keelboard/issues/102#issuecomment-7991082383)): `POST /api/answers`, `autoSendSecs`, and [one button for all that is prepared](#one-button-for-all-that-is-prepared-102) in place of one on each card
- Changed by #67, accepted (owner, 2026-12-24, [#67 decision](https://github.com/innovestrum/keelboard/issues/67#issuecomment-8013042930)): [the list, the question and the answer side by side](#the-list-the-question-and-the-answer-67), one ask open at a time, and where the button for all stands
- Changed by #68, accepted (owner, 2026-12-24, [#68 decision](https://github.com/innovestrum/keelboard/issues/68#issuecomment-8015962378) and [which keys lead to another ask](https://github.com/innovestrum/keelboard/issues/68#issuecomment-8016060014)): [the keyboard](#the-keyboard-68)
- Changed by #69, accepted (owner, 2026-12-24, [#69 decision](https://github.com/innovestrum/keelboard/issues/69#issuecomment-8040939486), [what was asked](https://github.com/innovestrum/keelboard/issues/69#issuecomment-8041655395)): `refLinks` in what the page reads, and [roles, topics, addresses and refs](#roles-topics-addresses-and-refs-69), and [the language](#the-language-69)
- Changed by #118, accepted (owner, 2026-12-24, [#118 decision](https://github.com/innovestrum/keelboard/issues/118#issuecomment-8040939028)): [one grid, and the middle of a wide window](#one-grid-and-the-middle-of-a-wide-window-118), with wider outer columns than #67 had
- Changed by #123, accepted (owner, 2026-12-25, [#123 decision](https://github.com/innovestrum/keelboard/issues/123#issuecomment-8050835500)): [the place of the pictures](#the-place-of-the-pictures-123) of `gallery` and of `files`, and in [the keyboard](#the-keyboard-68) Backspace, N in the full window, and the right button that closes it
- Changed by #268, accepted (owner, 2026-12-28, [#268 decision](https://github.com/innovestrum/keelboard/issues/268#issuecomment-8148029978)): [a picture for each option](#a-picture-for-each-option-268) has the recommended one large and the others beside or below it, in place of the row of #123
- Changed by [0019](0019-two-doors.md) (#141): what is said here of the sign-in holds for the outside door. At home nobody signs in, `signIns` is `null` unless the outside door is open, and an answer has `auth: local`
- Changed by #153, accepted (owner, 2026-12-25, [#153 decision](https://github.com/innovestrum/keelboard/issues/153#issuecomment-8073722205)): [an ask that has ended leaves the list by itself](#an-ask-that-has-ended-leaves-the-list-153), and the open one has "Dismiss"
- Changed by [0025](0025-one-board-for-all-projects.md) (accepted, #174): `projects` in place of `name` and `refLinks`. With several projects the page has a mark for each, shows and sends those of one alone, and gives each its archive; there "Updates by itself" makes room for the marks
- Changed by [0021](0021-relayed-answer.md) (#145): an answer that an agent has relayed, in the archive and on an ask that ends with one
- Changed by [0031](0031-the-way-to-the-session.md) (#307): `appSession` in what the page reads at home, the name of a session as the link to it (#305), and the keys Alt (⌥) and O
- Changed by #312, accepted (owner, 2026-12-29, [#312](https://github.com/innovestrum/keelboard/issues/312)): [the lower part of the list](#the-lower-part-of-the-list-312) has what needs no decision, the asks that wait have the room first, and the legend of [the keyboard](#the-keyboard-68) goes by its own width
- Changed by #316, accepted (owner, 2026-12-29, [#316](https://github.com/innovestrum/keelboard/issues/316)): in [the list](#the-lower-part-of-the-list-312) "Waits in the chat" stands straight below the asks that wait, and "Answers sent" is folded at the bottom
- Changed by #317, accepted (owner, 2026-12-29, [#317 decision](https://github.com/innovestrum/keelboard/issues/317#issuecomment-8172564716)): [the way home](#the-way-home-317), a house before the name and the key H, and [the place without an open ask](#the-picture-where-no-ask-is-open-252) names the sessions that wait in their chats. In [the list](#the-lower-part-of-the-list-312) these are one quiet block, and each row is the way there
- Changed by #220, accepted (owner, 2026-12-29, [#220](https://github.com/innovestrum/keelboard/issues/220)): in [the list](#the-lower-part-of-the-list-312) each line of "Waits in the chat" has a sign of what it is, and its text unfolds under the mouse and the keyboard. `kind` in `inChat`
- The agents' calls beside these routes, and their refusals: [0014](0014-agent-calls.md)
- Builds on: [0004](0004-axum-tokio-http-server.md), [0007](0007-universal-board.md), [0008](0008-ask-format.md)
- Changed by [0030](0030-beside-the-chat.md): `GET /api/waiting`, a part of the board for the plugin, and `GET /open` at home

## Context

The default page needs to read the board, learn about changes without a reload, and send the owner's answers. These are the first routes that take a request body and the first that let anyone change the board over the network. The page then shows text that agents wrote, next to buttons that act as the owner.

## Decision

### Routes

| Route | Answer |
|---|---|
| `GET /api/sign-in` | `{"hasOwnerKey": true}`. Open to anybody, so that the form can say how to make a key |
| `POST /api/sign-in` | Body `{key}` or `{code}`. `{"signIn": "kbs_…"}`, and the cookie for files |
| `POST /api/sign-out` | Body `{everywhere}`. `204` |
| `POST /api/device-code` | Body `{}`. `{"code": "kbd_…", "expiresAt": "…"}`, for one other device |
| `POST /api/sign-ins/seen` | Body `{made}`: the owner has seen the notice about that many sign-ins. `204` |
| `GET /api/board` | Every ask but drafts, and the answers given to them. A removed one has `removedAt`, and also `settledAt` once its agent has seen that |
| `GET /api/board?since=<cursor>` | The same, as soon as the cursor is another one; after 25 s in any case. `&signIns=<made>&beside=<count>` after it: also as soon as there was another sign-in, or anything else beside the asks has changed: `backups`, `listening` or a `fetchedAt` |
| `POST /api/answers` | Body `{"answers": {"<id>": <as in the next line>}}`. `{"saved": {"<id>": <answer>}, "refused": {"<id>": {code, message}}}` (#102) |
| `POST /api/asks/{id}/answer` | Body `{choice, note, for, askVersion}`, and `{words, data, wordsFor, template, madeFor}` if a template made something. The saved answer. The page uses it for "Later" |
| `POST /api/asks/{id}/problem` | Body `{for, askVersion, problem: {what, line, when}}`: what went wrong in the ask's template, for its agent. `204`, also when it is known already or for an older version |
| `POST /api/asks/{id}/frame` | Body `{for, askVersion}`. `{"url": "/_frame/<key>/", "ours": <bool>}`, where the ask's template runs in a sandboxed frame; `ours` if it is built into keelboard. With `"files": true` it is our `gallery` with the ask's `files` (#66). It needs the `Origin` that a browser sends with a `POST` |
| `POST /api/asks/{id}/remove` | Body `{for}`. `204`, also when the ask was removed before |
| `POST /api/asks/{id}/reopen` | Body `{endedAt}`: the `settledAt` the owner saw. `204`, also when the ask is open already |
| `POST /api/asks/delete` | Body `{"asks": {"<id>": "<endedAt>"}}`: one or many, each with the `settledAt` or `withdrawnAt` the owner saw. `{"kept": ["<id>"]}`, the ones that are on the board and no longer have that end |

`GET /api/board` answers:

```json
{
  "now": "2026-12-21T09:41:00.000Z",
  "cursor": 42,
  "asks": [
    {
      "id": "guest-orders",
      "project": "guest-shop",
      "version": 1,
      "title": "Guest orders at checkout",
      "question": "Do we keep orders without an account?",
      "status": "open",
      "createdAt": "2026-12-21T09:00:00Z",
      "role": "engineering",
      "options": [{ "key": "a", "label": "Keep and repair them" }],
      "files": [{ "name": "The error a guest sees", "url": "/_blob/0123456789abcdef0123456789abcdef", "kind": "picture" }],
      "template": "table",
      "data": { "head": ["", "Weeks"], "rows": [["Keep them", "1"]], "options": ["a"] }
    }
  ],
  "answers": {
    "guest-orders": { "choice": "a", "note": "", "at": "2026-12-21T09:40:10.123Z", "for": "2026-12-21T09:00:00Z", "askVersion": 1, "auth": "owner-key", "via": { "kind": "page", "browser": "Chrome, Mac" }, "fetchedAt": "2026-12-21T09:40:10.131Z" }
  },
  "listening": { "engineering": "yes" },
  "beside": 1798018871402,
  "autoSendSecs": 180,
  "projects": { "guest-shop": { "name": "Guest shop", "refLinks": { "issue": "https://tracker.example/issues/{}" }, "seen": 0, "letters": "GS" } },
  "signIns": {
    "count": 2,
    "latest": "2026-12-21T08:12:44.501Z",
    "made": 7,
    "unseen": 1,
    "lastMade": "2026-12-21T09:38:02.118Z",
    "code": { "expiresAt": "2026-12-21T09:43:01.007Z", "used": true }
  },
  "backups": {
    "state": "stopped",
    "lastGood": { "at": "2026-12-19T13:05:00Z" },
    "why": "full",
    "newestDamaged": false,
    "ownDisk": false
  }
}
```

- **A draft never appears** ([0012](0012-how-an-ask-ends.md#drafts)). `cursor` skips what happens to drafts, so it can be behind the event log.
- An ask has the fields of ADR-0008, with three changes. `id` is added, and `version`: the one that its last push gave it. Settling and reopening move the version that agents read, and not this one, so here another version is always another text. Each file gets a `kind`: `picture`, `sound`, `video`, `download` or `missing`. `data` goes to the page as it is: it shows it as text where no template draws it.
- **`for` is the `createdAt` of the ask the owner saw**, in an answer and in a removal. On a restored board an id can hold another ask, so without it a click on an old card could remove a question the owner never saw.
- **`askVersion` is the `version` of the ask the owner saw.** Required: a page that leaves it out can't tell of a correction.
- **What a template made comes with the answer:** `words`, `data` and what they were made for ([0017](0017-templates.md)). A page may send only what it has shown the owner. Any other field is refused.
- **`signIns`**: `count` browsers are signed in now, the last of them since `latest`. `made` counts every sign-in there ever was, `lastMade` is the time of the last one, and `unseen` of them this browser's owner hasn't been told of. `code` is the last device code, if there was one: until when it works, and whether it was used.
- **`backups`**: `state` is `unknown` after a start until a round has settled it, as a rule the first one, then `working` or `stopped`. `lastGood` is `{at}`, `"none"` or `"unknown"`. The rest comes only with `stopped`: `why` is `missing`, `notWritable`, `full`, `stuck` (one has run for over 2 hours) or `failed` (the log has the cause); `newestDamaged` says that the newest one can't be restored; `ownDisk` that they go to the board's own disk, not to a folder the owner chose.
- **`listening`**: whether an agent listens, for each role that has an open ask on the page: `yes`, `no` or `unknown`. **`fetchedAt`** stands in an answer once a reply of `inbox` has held it. **`beside`** counts the changes of what no cursor counts. The page gives it back, so one made between two polls isn't missed. It starts at the time of the start, so a page never takes the count of the process before for this one's.
- **`autoSendSecs`** is `KEELBOARD_AUTO_SEND_SECS`: how long the owner has to be away before the page sends by itself, if they want that (#102).
- **`projects`**, by key: what each is called, and `refLinks`, [where a ref leads](#where-a-ref-leads), by its name (#69). `letters` are those of its mark, and `seen` is its place in the order in which the board first saw them; a name can be null. An ask has the key of its own in `project`, empty for one on a board without `KEELBOARD_PROJECT_NAME`. With one project the page has its name at the top (0025).
- **In `listening`** a role of another project than the board's own has that in front, `garden-shop:engineering`. An ask of a session has `listening` itself: another session of the role isn't told of its answer ([0026](0026-roles-and-sessions.md)). **`who`** on an ask is what the page calls whoever asks, and `noRole` says that nobody has said a role.

### Long-poll

- A poll compares its cursor with the last one the board announced. It doesn't wait for the next announcement, so a change that came between two polls isn't missed. Every store call announces the page's cursor it leaves behind, so later writers (the agent tools, uploads) wake the page with no extra code.
- A sign-in, a device code and a seen notice don't move the cursor, so they wake the page by a signal of their own. A sign-in made between two polls has no poll to wake: the next one is answered at once, because its `signIns` is behind.
- A change of `backups` or `listening` wakes the page the same way. Whether a listener has stayed away is a matter of time alone, so a waiting poll looks once a second, in memory, and at the locks of the sessions if asks of any are on the page ([0029](0029-an-answer-wakes-a-closed-session.md)).
- After a failed poll the page reads the whole board, so it says at once when the connection is back.
- The wait is fixed at 25 s, well under the 60 s after which nginx, for one, cuts a silent request.
- A stop answers the waiting polls at once. Otherwise every stop with an open page would use up the whole drain.
- Each waiting poll holds one connection. With `KEELBOARD_MAX_CONNECTIONS=1` a page could delay its own answer by 25 s, so [run.md](../run.md#configure) asks for at least 2.

### One answer is one event

Each saved answer is an `ask.answered` event with the ask's id and role, in the same transaction as the answer. "Later" is one too. That event is what agents wake on (#15, #23, #24).

**This departs from the concept**, in which the owner sends all answers together, as one `answers.submitted` event. That event would only repeat what the log already says, and an answer has always reached its agent without it. `Store::submit` is gone. Logs that contain the event still open and import. The price: a client that wants one wake for five answers has to group them itself. *(Moved by [0010](0010-tools-first.md): the board is to send one wake per role; each answer stays its own event.)* *(#102: the page sends what is prepared with one call, saved in one write. A waiting `inbox` then ends once, with all of it. Each answer is still its own event.)*

### Who may call

- **Only the signed-in owner** ([0011](0011-keys-and-sign-in.md#the-check-second-pr)). `/api` takes the sign-in in `Authorization: Bearer`, `/_blob/{id}` takes that or the files cookie. The check comes after the body has been read and before any store call. A poll checks again after its wait. Only `/api/sign-in` and the page's own files are open.
- **Requests from other pages are refused.** The Origin check of 0004 ignores ports, so a page on another local port would pass it. `/api` and `/_blob` therefore refuse a request whose `Sec-Fetch-Site` is anything but `same-origin` or `none`. A write must also be `application/json`: a page of another origin can't send that without a preflight, and the server approves none. This second check still holds where the browser sends no `Sec-Fetch-Site`, for example over plain HTTP to a Tailscale name.

### Limits

- 64 KiB per body, the same as for a stored answer, and 256 KiB on the owner's own calls, for several answers at once (#102). A larger body is read on and thrown away up to 1 MiB, because closing on a client that is still sending resets the connection, and the client never hears why. For the same reason the body is read before any refusal is sent.
- `KEELBOARD_BODY_TIMEOUT_SECS` (default 30) for the whole body.
- A write that meets another process's lock on the database is tried again for 5 s, SQLite's own default wait. Between tries the store is free, so health checks and polls go on.

### Refusals

`{"code": "...", "message": "..."}`. The page chooses its words by `code`; `message` is for a developer.

| Status | `code` | When |
|---|---|---|
| 400 | `bad_cursor` | `since` or `signIns` isn't a number, or there is another parameter |
| 400 | `malformed` | Not JSON, a field missing, unknown or of the wrong type |
| 401 | `signed_out` | No sign-in, or one that has ended. The owner's key itself is none |
| 401 | `wrong_key` | On `sign-in`: anything but the owner's key, always with the same reply |
| 401 | `wrong_code` | On `sign-in`: a device code that was used, replaced, never made, or has ended, always with the same reply |
| 403 | `not_owner` | A role token |
| 403 | `foreign` | Another page sent it |
| 403 | `needs_passkey` | The ask is `sensitive`, and the board has no passkey yet (#71). No such ask can be pushed, so only one from an archive gets here |
| 404 | `not_found` | No such ask; it has left the board |
| 408 | `too_slow` | The body took longer than the timeout |
| 409 | `closed` | The agent has settled or withdrawn the ask ([0012](0012-how-an-ask-ends.md)) |
| 409 | `stale` | The id now holds another ask than the one in `for` |
| 409 | `ask_corrected` | The agent has corrected the ask since the version in `askVersion`. `version` has the one of now. It comes before `invalid`: an option that is gone is a sign of the same |
| 409 | `in_chat` | It waits in the chat of its session, and takes no answer here ([0032](0032-a-question-in-the-chat-is-answered-there.md)) |
| 409 | `end_moved` | On `reopen`: the ask was reopened and settled once more since |
| 410 | `removed` | The owner has removed the ask |
| 413 | `too_big` | The body is over its limit, or the answer as stored over 64 KiB, or its `data` over 16 KiB |
| 415 | `not_json` | The body isn't `application/json` |
| 422 | `empty` | Neither a choice nor a note, words or data |
| 422 | `invalid` | The ask has no such option, or the words were made for another one. On `frame`: it names no template, or has no file to show |
| 422 | `too_long` | `words` are over 4,000 characters |
| 422 | `unknown_template` | On `frame`: the ask names a template that this board doesn't have, as after an import |
| 500 | `internal` | Anything else; the log has the cause |
| 503 | `busy` | Another process held the database for over 5 s. Not saved, try again |
| 503 | `stopping` | The board is stopping. Not saved, try again |
| 507 | `disk_full` | The disk is full. Not saved |

On `/api/answers` the refusals of one ask stand under its id, in a reply with `200`. Any other status means that none was saved.

The Host and Origin refusals of 0004 come first and stay plain text.

### The page

Its files are in `src/page/`, built into the binary: `index.html` at `/`, one stylesheet, and the scripts that page loads, one per part. Plain HTML, CSS and JavaScript, no framework and no build step.

- **Ask text is only ever text.** The script puts it in through `textContent`. File addresses come from asks too, so only `/_blob/<id>` becomes a download. An agent's `record` can become a link, under [the rules below](#what-becomes-of-an-answer-70), and so can [a ref](#where-a-ref-leads). Behind that stands a Content-Security-Policy: scripts, styles, requests and frames from the board itself only, no picture, clip or sound, since those are shown in frames (#66), no inline script, no HTML from a string (`require-trusted-types-for`), no frame around the page. It is the second barrier: a browser that doesn't know a rule ignores it.
- **The page holds the sign-in, so this policy is what protects it.** A script that did run could read it, but not send it out by a request, a picture, a style, a frame or a form. It could still open another address with it, which no such policy prevents.
- **Code of an agent runs only in the frame of a template,** which has no origin and so neither the sign-in nor the page ([0017](0017-templates.md#in-a-sandboxed-frame)).
- **The form is an ordinary one for a password manager:** a password field with `current-password`, and a user name, "owner". The script sends the key, so `form-action 'none'` doesn't get in the way. The field has no `name` and the form is a `POST`, so the key can't get into an address if the script ever fails.
- **A sign-in that ends takes the board off the page,** in every tab of the browser. Another browser notices at its next request, at most 25 s later while it is visible.
- **A card is one question:** an id and its `createdAt`. Another question under the same id, as on a restored board, is a new, empty card.
- **The owner's text isn't lost silently.** Text not yet sent is kept in `sessionStorage`, so it survives a reload of the tab and the end of a sign-in, "Sign out" included. It goes with the tab. When its ask is settled, withdrawn, replaced or gone, the text stays on the page with the reason until the owner dismisses it.
- **After each write the page reads the whole board again,** because a poll already on its way may carry the state from before the write.
- **A hidden tab doesn't poll,** so it holds no connection and shows a new ask only when the owner comes back to it. A failed poll is tried again after 1, 2, 5, 10, then every 30 s.
- **The notice that backups have stopped** stands below the one about a new sign-in, so it never pushes that away. It has no button: it goes when a backup has worked. It doesn't move the text the owner is writing, and nothing of it is fixed to the screen.
- "Later" sends the note with it, if there is one.
- **"Why now" and "Waits for your answer"** stand at the top of the description, if the ask says so (#67).
- **A withdrawn ask** shows the agent's reason. A replaced one says that the agent has replaced it with a newer one.
- **An answered card names the option by its text,** "Answered: Keep and repair them", because the options don't show their letters. Once the ask was corrected after the answer, it says "Answered before the question changed" (#96): the option may say something else now, or be gone. The archive says the same and marks no option.
- It needs a browser from 2024 or newer (`AbortSignal.any`).

### When the question changes (#96)

An agent may correct an open ask, and the letter the owner has picked may then stand for something else. Before this, such a pick went out with the new text.

- **The page keeps the option and the note, each with the version it was made for,** over a reload too. If one is older than the ask, the card says "The question has changed since you marked this", names what is old, and what the option said when it was chosen. It isn't sent.
- **Two ways out:** "Checked, keep it" makes it an answer to the ask as it stands, and sends nothing by itself. "Remove all" empties the form, and "Undo" brings it back until the owner goes on or reloads.
- **An option chosen now is new. The note stays old until it is checked,** also when the owner writes on: the correction may have come in the middle of a word.
- **An option that is gone** can't be kept. The card names it by its old text and asks for another one. A note beside it can be kept alone.
- **"Later" still works.** What is old isn't sent along and stays in the tab.
- **An answer that was sent before the correction** stands, and the agent sees `corrected: true` as before (0014). The card says so, and doesn't send the same answer again before it is checked. This holds for a reopened ask too. That it was checked outlives a reload (#102).
- **With nothing prepared** the new text shows, and nothing is asked.
- **A correction that meets an answer on its way** is caught by the board, with `ask_corrected`. The page reads the board again and shows the same as above.
- **A page of an older build, open during an upgrade,** sends no `askVersion`. It gets `malformed` and says "Your answer was not saved. Reload the page and try again." The reload keeps its text, and the new page compares the ask it was written for with the one of now.

### The list, the question and the answer (#67)

The page was one narrow column of cards, also on a wide screen: a picture was small, and its question was below it. The owner uses the page on a computer and wants it compact.

- **From 760 px three columns,** each with its own scrolling: the list of asks; in the middle the description, the template and the files; and on the right the question, the options, the note and "Send". So a long text or a high picture never pushes the answer away. The outer two grow with the window up to 270 and 360 px, and from 1900 px they have 300 and 420 px (#118); the middle has the rest.
- **Below 760 px one column,** with the list as a strip to swipe on top. It scrolls away with the page. The rest stands [below the open ask](#the-lower-part-of-the-list-312) (#312).
- **One ask is open.** The others are rows in the list, each with its state. What was marked in one stays when the owner goes to another, but its template stops (0017).
- **"Send" and "Later" go on** to the next ask with nothing prepared, and so does "Next ask". That an answer went is then in the number of ["Answers sent"](#the-lower-part-of-the-list-312) and on the button; whether an agent listens stands in the ask that opens, and in the one that was sent when the owner goes back. What the page sends by itself leads to no other ask, and in the archive the owner stays in the archive. After the last answer: [the end of a sitting](#the-end-of-a-sitting-244).
- **The keyboard and a screen reader** have the order of the eye: list, question, answer, button. Opening an ask puts the focus on its title.
- **What arrives moves nothing** that the owner reads or types: a new ask is a row in the list, and each column keeps its place. Only what the board has to say of the open ask itself, or of the board, comes in above: after a correction of something marked, a box above the options, which pushes them down; how an ask has ended, above the question; and a notice, such as a new sign-in, above both columns. A text that is being written stays where it is even then.
- **An answer from another device** to an ask that is prepared here shows in the list too, as "Answered elsewhere": sending would replace it.
- **An open ask that leaves the board** [gives way to the next one](#an-open-ask-that-ends-by-itself-244) (#244; before that it stayed until the owner went on). One with a text that wasn't sent stays, and says "Not sent" in the list.
- **In one column a text of over about 13 lines folds** to 9, with "Show all of the text". The question, the options and what they lead to never fold. Beside the answer nothing does.

### The lower part of the list (#312)

In the owner's list three asks put off took more room than the three that waited, and so did what only wants their attention in a chat.

- **At the top stands all that waits for the owner** (#316): the asks, whole, what has just ended, and straight below, with room between them and no line, "Waits in the chat" ([0032](0032-a-question-in-the-chat-is-answered-there.md)). By #312 that group stood at the bottom, unless no ask waited.
- **At the bottom, under a line, stands the rest:** first "For later", then "Answers sent", straight above "Archive", where these go next. Each group has its number.
- **"For later" has one line for each ask,** with the project's mark and the title, cut at the end, in the quiet colour. No tag "Later", no name of who asks, no topic. The one that was put off last comes first. Four show, and "Show 2 more" opens the rest until it is pressed again.
- **"Answers sent" is folded into its heading,** whatever room there is (#316): nothing in it waits for the owner, and an agent can take long to take an answer on. A press on the heading opens it, with the same lines, the last one sent first, until it is pressed again. What was answered stands in no line: a pointer that rests on it is told, and a screen reader is.
- **Always in sight** are the open one, one with something begun, not sent or refused, one that a program answered, one that the keyboard is on, and one put off that its agent has changed since. Under "For later" they take the place of the last of the four, so nothing moves while the owner goes through them by keys. What such a one has to say, "Ready" say, stands at the end of its line. While the owner is at the list, and for 5 s after, as many of them stay as there were: a press on another row moves no line under the pointer.
- **An ask that its agent changes after the answer waits again,** and is counted (#316). The answer stands, and its line says "Answered before the question changed"; what the owner has to check [is named in the ask](#when-the-question-changes-96). The list [beside the chat](0030-beside-the-chat.md) goes by the same. Before, it stayed under "Answers sent", also one that came back mended after ["Explain better"](#a-question-that-isnt-clear-219).
- **"Waits in the chat" is one quiet block** (#317): a light tint without a border, its heading in it, and more room above it than between two asks, 28 px. Each session has two short lines there, smaller than an ask's and both cut at the end until the mouse or the keyboard is there: the question, and below it, in the quiet colour, the project's mark and the name. The mark stands there whenever the rows of the asks have theirs. No line divides two sessions. There is no limit: each of these sessions stands still. An ask that comes in moves them down, as it does the asks below it.
- **The whole row is the way to the session,** with one arrow at its end, and lights up under the pointer and the keyboard. A screen reader hears the question, whose it is, and "open the session". A session without a way there has no arrow, and its row is text.
- **The × stands beside the arrow and never in its place,** because what it takes off is gone. With a mouse it comes when the pointer or the keyboard is at the row, and the arrow stays where it is. The arrow's place is kept free in a row without one too, on a board at home: the way there can come and go. To a finger both are always there, with 44 px each. Only on a tablet the × has the end of every row, and the arrow a small place before it, on the second line: in a row without one the name takes that place. On a computer that has a mouse and is touched as well the × comes with the tap itself, so that tap does nothing on it.
- **A sign in front of each line says what it is** (#220): a fingerprint out of arcs for a permission, a cursor that clicks for a step that the owner takes somewhere else first, an eye out of an arc and a dot for a question. The owner chose them from drawings (2026-12-29). They have the colour of the text, and one detail of each that of the accent. The same words stand under the mouse and are heard by a screen reader: "Needs your permission", "A step for you", "Question". A kind that the page doesn't know is a question.
- **The text unfolds in its place** (#220) once the mouse has rested on the row for 0.4 s, and at once with the keyboard. It then has the whole width, and the arrow and the × stand beside the name, below it. The mouse on its way over the rows opens none, nor does one that rests on a ×, which would get away from under it.
- **Nothing leaves the place under the mouse** (#220). What is unfolded stays so until the mouse has left the list, since the rows below would come up. For the same reason a line that ends by itself in that time stays, pale and without a press, until the list has rested, as an ask does. What the owner takes off goes at once.
- **The signs cost no height** (owner, #220): there is little room from top to bottom. They are 20 px, on the middle of the two lines, and a row is as high as without them: 40 px, 24 in one line, 44 for a finger. So the text's line is 16 px, as the name's.
- **On a phone the text is whole from the start,** in as many lines as it needs: nothing rests on it there, and the page scrolls. On a tablet it is cut in one line: the list has no height to give. So that it has all the room up to the ×, the arrow, which is only a sign in the row's link, stands small on the second line there, and the × at the end, with its 44 px.
- **A `❓`, `❔` or `👉` that the question begins with isn't shown,** here and in [the place without an open ask](#the-picture-where-no-ask-is-open-252): it is a sign for the chat. If nothing else is said it stays. The store keeps the question as it was asked, and `inChat` has it without the sign.
- **The asks that wait have the room first.** If the list is higher than its place, "For later" folds to its heading, which is then the button that opens it. If that isn't enough, "Waits in the chat" gets one line for each: the mark, the question, the arrow and the ×. With the first of these steps the room above that block shrinks to 16 px. Only then the list scrolls. What has ended isn't counted in: it leaves in a moment. Nor is what the owner has opened.
- **The page tries these three and takes the first that fits,** because CSS can't. It does so again when the list or the window changes, but not while the owner is at the list or in a text, nor in the 5 s after a key or a press. Then the list scrolls for that long.
- **An ask that has just ended stands with the asks** and not among those put off: how it ended is a tag, and their lines have none. Under the owner's pointer it keeps its place, as [before](#an-ask-that-has-ended-leaves-the-list-153), and one that was folded away stays so.
- **On a phone the strip has the asks that wait.** The three groups stand below the open ask, where "Waits in the chat" stood before, with 44 px for each line: above it they would take height from the question. There only "Answers sent" folds, because the page scrolls.
- **The whole title** is there for a pointer that rests on it, and for a screen reader.

### The way home (#317)

From the archive a small link led back, and from an ask that was sent or put off nothing did.

- **A house stands before the name** at the top of the list, where a folder or the sign of the archive stood, and is a button of its own. With one project it stands there too. It is in the same place wherever the owner is, and takes no height. At home it is quiet; elsewhere it has the colour of a link and a ground.
- **It leads to the ask that was open last and still waits,** also if the page had opened it by itself, else to the first that waits, else to the empty place. If something is begun, refused or to be checked in another ask, that one comes before the empty place: it would [open there by itself](#the-end-of-a-sitting-244).
- **A chosen project or role stays chosen.** With all projects shown it is all of them, also out of the archive of one.
- **What was put off or sent still doesn't open by itself.** What the owner has begun to write stays where it is.
- **`H` does the same,** and so it does out of the frame of a template: it opens an ask or moves the focus, and marks nothing.
- **"Archive" stays what it is in the archive,** with its number, and leads from one ask to the table. "Back to the archive" stays on one ask, because it leads somewhere else than the house. The link above the table is gone.
- **`A` is another way than `H`:** it goes back to whatever was open before the archive, also to a sent ask. Out of the archive of another project it leads to an ask of that one, as before.

### One grid, and the middle of a wide window (#118)

#67 was judged on pictures of a window 1440 px wide. The owner's has about 2000: the text took half of the middle, the other half was empty, and the pictures began below the screen.

- **From 1720 px what is shown stands beside a long text** (for `gallery` and `files` see [below](#the-place-of-the-pictures-123)), from 2200 px beside any. Below that a picture beside the text would be smaller than below it, so it goes beside only a text that would push it out of sight. Long is over about 13 lines, as where a text folds on a phone. The page counts letters for that, not lines as drawn: those depend on where the text stands.
- **Beside each other the shorter of the two stays in sight** while the other scrolls. One that is higher than the window goes along until its end is there, so all of it can be reached. One below the other, both scroll as any page does.
- **A long text without pictures stands in columns** of a readable width, two from 1600 px and three from about 2140 px. A paragraph of up to 13 lines isn't split. A short text stays in one column: two sentences side by side are read as two things.
- **One set of sizes** for the room between things: 4, 8, 12, 16 and 24 px, `--xs` to `--xl` in `board.css`.
- **One left and one right edge** in each column. What stands in a column has its width from the window and not from what a scrollbar leaves, so nothing moves when one comes or goes.
- **The first lines of the three columns stand on one line,** and from 1280 px the list ends where the answer does.
- **"Next ask", "Later" and "Take back" stand in one row,** in this order at every width and equally wide. "Take back" is always there (#225): pale, and nothing to press or to reach by Tab, until there is something to take back. So nothing moves with the first choice. From 760 to 1440 px "Later" is narrower, because "Следующий" and "Put it back" need more than a third. "Same answer again" or "This is my answer" has a row of its own.
- **"Recommended" is green text without a box:** a box starts left of its letters, and the label above doesn't.

**Known limits:** At 1440 px pictures still stand below a long text, because both don't fit beside each other. A very short ask leaves room below it, and in a wide window beside it. A text whose columns don't fit the window goes on below in a second row of columns only in a browser that knows `column-wrap`; in others they are as high as the text needs.

### The marks of a chat (#205)

The hook copies a dialog's question from the chat as it is ([0018](0018-claude-code-plugin.md)), and the board showed its marks: `**Place**`, and a table as lines of `|`.

- **Drawn in `why`, `context` and an option's `detail`,** on the card and in the archive: `**bold**`, `` `code` ``, headings with `#`, lists with `-`, `*` or numbers, also one in another, and tables. Between two lines of ` ``` ` stands code, as before.
- **All else stays text:** `*italics*`, quotations, links, pictures, HTML, and the marks in a title, a question, `blocks` and a label. No address in a text becomes a link.
- **In doubt it stays text too.** A list has two items or more, a table its line of `---`, and bold or code begins in no word and no path. So `*.rs`, `2 * 3 * 4`, a lone `|` and "3." at the start of a line stay as they were. Beside lines with `+` a `-` is a minus, for and against or old and new, so no list is drawn there. Where a piece of code has no end, all after the last whole one stays text.
- **Only for the eye:** what is stored, and what an agent reads, is the text as it was written. Each piece goes into its element as text, never as HTML.
- **A table isn't split over two columns, nor a list that fits into one.** A table that is wider than its place, or higher than the window, scrolls in itself.

**Code (#326).** The owner found it hard to read, saw it drawn before and after in both themes, and took this with our own renderer. A library is a thought for later: none of those weighed (20 to 138 KB beside the page's 361) mended by itself what looked bad.

- **A piece in single backticks is a block when it stands alone on its line or has more than 60 letters,** about a line of a column of 440 px. That goes by the text and is never measured. In an item of a list only a long one is; in a table, a heading and in bold none; nor one in brackets or before a "?", which it would tear apart. A "." or "," right behind a block isn't drawn, as it would begin a line.
- **A button copies the block as it was written.** By the HTML standard a press on a button in an option's `<label>` chooses nothing, so options have it too. Over plain HTTP, at the outside door, a browser gives no clipboard: the code is selected, and the button says so. "Add a device" copies by the same function.
- **Colours only where they are likely to be right, since a wrong one is worse than none.** One regular expression for all languages colours comments, strings, numbers and common words, in a block that names a language it knows, or without a name where two lines end as only code does (`;`, `{`, `}`). `text`, output, figures, `diff` and YAML, whose texts have no quotes, get none. A piece from a text has them for strings, and with a `;` for words.
- **No input is read again and again:** a quotation or a comment without an end matches too, and a quotation then stays without a colour. A test holds that with 64 KiB of the worst.
- **Code wraps.** What gets no colours may be a drawing or have columns, so it keeps its lines and scrolls in the block.

**Known limits:** It is no parser: behind a regular expression with a quote in it, or in an f-string of Python with quotes within its quotes, a colour can be wrong. A letter in Rust and a word before a dot, as in `this.x`, have none, and what stands behind a `/*` or `//` in a piece from a text has none either. In a block without a name Rust is known only by a lifetime or a `loop` with a label. A quotation of JavaScript that begins as one of these, as `'static/'`, is taken for Rust there, and the words in its '…' can get colours. Brackets in brackets don't hold a long piece back. The name that a screen reader reads for an option ends with that of the button, if its detail has a block.

### The place of the pictures (#123)

By the rules of #118 the pictures of an ask with three of them took a tenth of the middle in the owner's window of 2250 px, and the room below them was empty. The first fix, one large picture beside the text, was turned down on an ask with only a title: its empty column took a third of the middle.

- **One picture is large, and a row of small ones stands with it,** unless [each option has a picture](#a-picture-for-each-option-268). ← →, a click on a small one, or the choice of its option brings another one out. Changing the large one chooses nothing. The options stand with their small pictures, and the caption of the large one only below that.
- **The page looks for the place, for each ask.** It measures the room with the text in a low strip above (the title left and the text beside it, or both below each other) and with the text in a column beside. The gallery tries the row below the large picture and beside it in each, and one line of equal ones, and takes the arrangement in which the pictures are largest. It goes by all of them, so the next picture of another shape moves nothing.
- **Within 5% of the area it is a tie.** Then the text goes above and the row below, so that asks don't differ for a few pixels.
- **A text above is read whole, without scrolling in it.** One that would take over a quarter of the column's height stands beside, if the pictures are still larger there than in tiles. By size alone some long texts would go above; the owner wants those beside.
- **One line of equal ones** stands in place of a large one if none would gain much by it: phone screenshots, small ones, a single one.
- **The arrangement lasts for as long as the window has its size,** also when the ask is corrected or opened again. The text shows once its place is known: usually in under a tenth of a second, and after 1.5 s at the latest, in the place that it will most likely keep. A picture that isn't there after 1 s gets the room of a wide screen.
- **From 760 px,** where there are three columns. Below that, and for everything but our own `gallery` alone in its ask, the rules of #118 stay: a table, `compare`, a template of an agent, `files` beside a template.
- **The order for the keyboard and a screen reader** is the same whatever stands where: title, text, large picture, row, answer.

Measured with five pictures of 16:9 under a title: 1126 × 633 at 1806 × 1018, and 1480 × 833 at 2250 × 1115, where the owner's three had 290 px each before.

**Known limits:** No picture is drawn larger than its own pixels, so small ones and phone screenshots leave room around them. A long text gains the pictures little, and at 1440 px it leaves them 376 px. In small tiles an option shows its name only; the page's list has the rest. When a correction makes the text longer, the pictures move down at once and get their new height a moment later.

### A picture for each option (#268)

With three pictures, one for each option, a window of 1280 × 800 showed the first one large and once more in the row, the second cut off and the third not at all: the arrangement of #123 goes by the size of the large one. In the trials of #266 all who had to search for something looked at such an ask. The owner chose on working pages: this look, all equal, or the row of #123 never cut off.

- **It applies to two to six pictures or clips that each belong to an option,** with nothing else among them. A set in which one belongs to none, one with a sound, seven or more, and `files` stay with the rules of #123.
- **The recommended one is large, the others stand in a column beside it or in a row below, each only once.** All of them, with their options, are whole in the first screen, if the text leaves room for it at all. The rest of #123 holds: the page offers the places, the gallery takes one, and it lasts as long as the window has its size.
- **None is large where none is recommended:** size would say something that the agent didn't. Then all are equal, in as many columns as make them largest, with one row before several. So are two pictures, a set whose recommended picture is lost, and one in which a large one would leave the others less than 0.6 of the width that they have as equals: often six, or a long text at 1280 px.
- **← → or a click on a small one changes places with the large one,** and nothing else moves: each place is as high as the longest text needs. Choosing moves nothing, since all are in sight. F and a click on the large one open the full window. An ask that is opened again starts with the recommended one, whatever is chosen.
- **A short text stands above the pictures here too,** unless they get much larger beside it.
- **The caption** shows below the large one, and at a small one when the pointer rests on it. One that repeats the name of its option is left out. Among equal ones each has its own.
- **A small clip has no controls,** for which it has no room, but a sign that brings it out.
- **On a phone** the recommended one is as wide as the screen and the others stand below it in twos; equal ones are a list, each beside its option. Equal ones with a clip among them keep the strip to swipe, which gives its controls room.
- **For the keyboard and a screen reader** they stay in the order of the options, whichever is large.

Measured with three plans of 800 × 660 at 1280 × 800: 425 px and twice 212 px wide, before 286 px and one of 186 px whole.

**Known limits:** Drawings to one scale are harder to compare at two sizes, and size speaks for the recommendation. In a wide window the large one is smaller than by #123: a photo of 16:9 at 1806 × 1018 has 725 px in place of 1126. Of small tiles the page's list has what the options lead to. With texts that leave no room for the pictures they stand in tiles below, to scroll to.

### One button for all that is prepared (#102)

With "Send answer" on each card every press started an agent, on answers the owner might still change. The agent can wait for a quiet time (0015), but it can't tell reading from being done. The owner asked for one button in sight, and for sending by itself after 3 minutes away, if wanted.

- **Prepared** is an option chosen, a note written, or both, for the ask as it stands and different from what the agent has. The card says "Ready", which takes no more room than "Waiting" did, so the first choice moves nothing. A changed answer counts; one that is the same as before doesn't, unless the owner says so: "Same answer again" on a reopened ask, "This is my answer" on a note that went with "Later" or on what a program has sent ([0020](0020-trace-of-an-answer.md)), "Checked, keep it" after a correction. Choosing an option on a reopened ask says so too, also if it is the old one. "Take back" goes back to nothing or to what was sent, and the same button puts it back. "Clear choice" takes out only the option; it shows once there is a note or an earlier answer, because until then it would do the same.
- **"Next ask"** opens the next one with nothing prepared. With none left it isn't there: "Done" in its place looked like an answer and sent none (#195). It [stands out](#the-end-of-a-sitting-244) once the open ask is prepared (#244).
- **The control is one shape of two buttons:** "Send 2 answers", and a clock that opens a small popup with the option to send by itself and the time left. It opens for a pointer, the keyboard focus, Enter and a tap, and closes on Escape and on a click beside it. With the option on, the clock is a full disc with the word "auto" beside it, and its name says so: somebody who can't see that it is on would be surprised by answers that leave.
- **Below 760 px it has a zone of its own,** one row at the bottom of the screen in every state, also with nothing prepared, so it never makes the page jump. The page ends above it. What gets the focus is scrolled clear of it; of a text field that is the line being written.
- **From 760 px it stands under the answer,** at the end of that column, and doesn't scroll with it (#67).
- **While the answer is below the screen** the zone says what is chosen, or why it can't go yet, in place of "To the options", and leads there (#67).
- **With a phone's keyboard open** the zone stays under the keyboard, and the room above belongs to the text. The button is back once the keyboard is closed. This was tried in Chrome on a computer, not on a real phone.
- **What stays here is said beside the button** while it applies. The zone has a few words, so that they and the longest button fit one row at 320 px: "1 not sent" (refused), "1 no reply", "1 to check" (the question has changed; also for a mix). They lead to the card, which gives the reason, and with several from one to the next. In the wide page a box names each ask with its reason.
- **What has to be checked isn't counted** on the button.
- **"Later" and "Remove ask" act at once.** Neither is something an agent starts to work on. So does ["Explain better"](#a-question-that-isnt-clear-219), on which one is to start.
- **After sending** the button says "2 answers sent", or "2 sent at 14:05" if it went by itself, until the owner goes on. A screen reader hears the titles, and each refused one with its reason. What was refused stays as it was prepared; an option alone too, for example when the ask has ended. The focus stays on the button, unless the owner is writing somewhere. Without a reply the page says that it doesn't know, and the next reading of the board tells.
- **Whether an agent listens** stays with each ask, before and after.

**By itself,** if the owner switches it on. This browser remembers it.

- **The time** counts from the last move of a pointer, press, touch, turn of the wheel or key in any tab of this board in this browser. It starts again when the tab is hidden or shown, and once a lost connection is back.
- **A computer that slept** is no owner who was quiet. At each tick the page compares two clocks, one of which stands still in a sleep on most systems, and takes a tick that is much too late for a sleep as well. A phone stops the page when its screen goes dark, so there it sends by itself only while the page is in sight.
- **Before it sends, it reads the board,** also in a hidden tab, which knows nothing of the last minutes. A tab therefore doesn't overwrite by itself what another tab or device had sent by then. What another device sends in the moment between this reading and the sending is still replaced, as when two devices send at once. The time ends in all tabs at once, so they go one after the other: if two hold something for one ask, the first one is sent, and the other waits for a press. Over plain HTTP to another computer a browser offers no such turn, and two tabs that are ready within the same moment can still both send; then the later one wins, as between two devices.
- **Not by itself:** a `sensitive` ask, what has to be checked, what was refused or got no reply at the last try (also after a reload, and also if that try was "Later" or a removal), and what was answered elsewhere since it was prepared. These wait for a press, and the popup says so.
- **A half-written note goes too.** The page can't tell it from a finished one, and a note is often the last thing before the owner leaves. Any key starts the time again, and the answer can be changed until the agent takes it on.
- **It moves nothing:** no other ask opens and no focus changes, because the owner may be reading.
- **The time is shown as text** in the popup, by the minute and at the end by ten seconds. The button fills slowly as well, but not for somebody who has asked for less motion: they see "auto" on the button, and the time in the popup. A screen reader hears it once, near the end. **Whoever reads with one without pressing a key** looks like somebody away, which is one reason why the option is off at first.
- **The browser asks before it closes a tab** with something unsent. It asks at a reload too, though the text survives that: no browser tells the two apart. Safari on a phone never asks.

**One write.** Either every answer that isn't refused is saved, or none. The same answer to the same text again, by the same way ([0020](0020-trace-of-an-answer.md)), changes nothing, wakes nobody and is reported as saved, so a call whose reply was lost can be repeated. The one exception to one write: if everything together is over 256 KiB, the page sends it in halves, so a waiting agent can be woken with the first of them. Before, it became a new version, and an agent's `settle` of the first one was refused.

### A question that isn't clear (#219)

The owner had typed "explain it better" by hand, and asked for a button that everybody sees at once.

- **"Explain better" always stands above the title, on the line that says who asks:** so it is where one reads what isn't clear, and says who is to explain it. "The agent that asked explains it again, more simply." is its description, for a pointer and a screen reader. A thumb gets 44 px. Without room beside the text it stands below that: with several projects on a phone, and on a computer where a title with a picture has the text beside it. The column is as wide as the title there, and the time, which gets longer, must not widen it.
- **Small, 28 px high, but plainly a button:** a grey surface, the frame of "Next ask", and a speech bubble with a question mark in blue. With a faint frame and no surface the owner didn't take it for one. All in blue it would look chosen. After the press, when there is nothing more to press, the surface goes.
- **For Tab it comes before the title,** as for the eye. Where the page puts the focus on an ask it is on the title, and Tab leads on from there to the options as before. On a page that has just loaded the focus is on no ask: who goes by Tab through the list then comes to the button before the options, and sees the focus on it.
- **One press sends an answer in own words,** "Explain it better, I don't understand the question." in the language of the page, with the note behind it. To an agent it is `own_words` like any other (0014), and to the hook of a dialog an answer as from the chat (0018). There is no kind or field for it.
- **It goes at once, without "Send":** the owner can't go on with this ask before the agent has. The next ask opens, as after "Later".
- **What was chosen doesn't go and isn't marked any more.** The agent would take it for the decision, and the next sending would replace the request with it. Words from a template go along if they belong to no option. Else they stay, with the way back to their option. So do a note and words that were made for an older text of the ask.
- **Pressed by mistake** it can be changed like any answer, until the agent takes it on. The sentence isn't in the note then: with whatever the owner answers, an agent must not read that the question isn't clear.
- **After it** the button says "Asked to explain" and does nothing more, until the owner writes something or the agent corrects the ask. An ask about a template or a rule can't be corrected: there the agent settles it and proposes anew.
- **From the frame of a template the key only leads to the button.** An agent's code could make the key up.

### The button that removes an ask (#225)

"Remove ask" stood beside "Take back" in the same grey, and the owner found the two very easy to mix up. One undoes what is prepared, the other takes the whole ask off the board, for good.

- **A small bin in the row of the list,** at the right end of its second line: on the open ask, and with a mouse on the one that it points at. With a finger only the open ask has it. An ask that has ended has none.
- **It asks once more in the same place,** "Remove without answering?" or "Remove with its answer?". Where that has no room in one line it takes two, in the height of the second line, so no row gets higher. On a phone it then has the whole width of its card.
- **A press on the bin of another ask opens nothing** and leaves what is prepared where it is. While it asks, the row of that ask has a red frame. A screen reader hears the title with the question.
- **The second press goes by the ask, not by the place.** The list may move between the two, with an answer from another device say. What has slid under the pointer is then asked about at most. The question ends with Escape, a press anywhere else, the way to another ask, and when its ask changes, gets an answer, ends or leaves the list. The second click of a double click doesn't count, nor does a held Enter.
- **What the board refused, or gave no reply to,** is said in the row as "Not removed", because the ask may not be the open one. The reason stands in the ask.
- **By keyboard it is one stop,** behind the row of the open ask. It has no key: a letter that removes would be pressed by accident. The bin of an ask that isn't open doesn't take the focus from where it is, also not in the note, so no later Enter presses it. Only out of the frame of a template it goes to the title of what is open: in there the page wouldn't hear of Escape.
- **A thumb gets 44 px in the corner of the card.** That card is open already, so a press beside the bin would do nothing else there. A swipe that begins on it still moves the list.
- **A row without a second line,** in a list of one project, under "For later" or under "Answers sent", has the bin at the end of the title. Only a title whose last line is full gets one more line, and it has that always, not only while the bin shows. There the question covers the end of the title.

### The keyboard (#68)

The owner answers a sitting of asks without the mouse.

| Key | Open asks | Archive | Full window |
|---|---|---|---|
| Alt (⌥) and ↑ ↓ | previous and next ask; those that were put off are a list of their own | previous and next row, or ended ask | |
| 1–9 | choose that option | | the one that stands below the picture |
| 0 | "None of these", where [several can be chosen](#several-options-149) | | the original size |
| Enter | to "Send 2 answers"; there it sends | | |
| N, and Escape out of it | the note | | closes it, to the note |
| L | later | | |
| Alt (⌥) and E | ["Explain better"](#a-question-that-isnt-clear-219) | | |
| Alt (⌥) and O, with a session of the desktop app | [to the session](0031-the-way-to-the-session.md) | the same, on one ask | |
| Backspace (⌫) | "Take back", and again "Put it back" | | the same, or to that button |
| A | the archive | back to what was open, in the same project | |
| H, elsewhere than at home | [home](#the-way-home-317) | the same | |
| P, with several projects | the list of projects | the same | |
| Shift, Alt (⌥) and ↑ ↓, with several projects | previous and next project | the archive of that one | |
| ← → | pictures | pictures | pictures, or move an enlarged one |
| Space, once an answer is prepared and another ask waits | ["Next ask"](#the-end-of-a-sitting-244) | | |
| Space, S, F | flip or play, side by side, full window | the same | the same, and Space enlarges a picture |

- **Backspace is the button "Take back"** and does nothing where that is pale, so it never reaches an answer that was sent. The bar of the full window says what it did. Where a click on a picture has opened the full window, the focus is in the frame, and what comes out of a frame takes nothing back (0017): Backspace then closes the window and leads to the button, and Enter there does it. It isn't 0, which is the original size there (#123).
- **A right click closes the full window** wherever it lands, once the button is up, so that nothing below is hit. Shift with it keeps the browser's menu, to save a picture. A finger that rests on the screen doesn't close it. "Close" shows both ways, Esc and a mouse, where there is a mouse (#123).
- **Space is the button "Next ask" while that stands out** (owner, #244), so nobody skips an ask with it by accident. Before a choice it scrolls, flips and plays as ever, and Alt with ↓ still goes to any ask that isn't put off. It stays with a picture in the full window, in the frame of a template and on the button that sends, and with what it presses itself: a button, a link, a box, an option that isn't chosen. The chosen option has nothing more to say to it, so from there it leads on.
- **A Space that has led on is used up:** held down, or pressed again within half a second, it neither leads on nor scrolls or flips what has just opened.
- **The caps on the page:** N at the note, and from 1440 px Space on "Next ask", L on "Later" and ⌫ on "Take back". The sign of Space is drawn, because not every font has ␣. It is pale until the key does something, and so is its row in the legend; the row for the pictures is pale from then on. None of them goes or comes with a choice, so nothing moves. In Russian the sign has no room beside "Следующий" at 1440 px, nor has ⌫ beside the longest words: the legend has them. Where "Clear choice" leaves no room beside the label of the note, N goes first and then the end of the label, so that the row stays one and the note doesn't move (#134). "Explain better" has ⌥ or Alt and E from 1440 px while it does something, on two caps as in the legend: on one they ran together (#219).
- **By place, not by letter** (`event.code`), so they are the same in a Ukrainian or Russian layout. The legend shows what is printed there, in Chrome also on a keyboard that isn't QWERTY.
- **One Enter never sends.** It goes to the button, and the next one presses it. Space presses it only where the owner went by Tab, or where no picture has a use for Space: the legend says "flip" there. Each other key that leads on or marks something takes the focus off the button again, and a held Enter doesn't press it. "Later" and "Explain better" act at once, as their buttons do, but not on an ask that has been open for less than half a second: a second L was meant for the one before. The same holds for Space on "Next ask".
- **Silent while the owner types,** while an input method puts a letter together, in a question over the page, and with Cmd, Ctrl or Shift. Three have a modifier. One is to another ask, with exactly Alt, or to another project, with Shift too: the arrows alone scroll, and go through the options after a click on one. In a text field a Mac moves the cursor with it, so there it is silent too.
- **"Explain better" takes Alt with E, not E alone** (owner, #219): who starts to write and isn't in the note yet would send the question back with the first letter. The link to the session takes it with O for the same reason: it leads out of the browser (#307). In a text field it is the browser's own: a Mac begins an accent with it. Elsewhere Chrome on Windows and Linux would open its menu, but it isn't among the keys that Chrome keeps from a page, so the page takes it.
- **A held key does nothing more,** except that it goes on moving an enlarged picture.
- **Half a sentence answers no ask.** If the field that the owner types in goes, or a template loses the focus, every key of the page waits until none was pressed for 1 s. Only the way to another ask is open at once, because it marks nothing.
- **A number chooses only what is on the screen.** Where the options stand in a template, their numbers do too. If the template shows none, the first press opens the page's own list, and the second one chooses.
- **One press, one effect:** with the focus on an option ← → go through the pictures if there are any, and are the browser's own if not.
- **"Turn off" in the legend** ends all of it, and this browser remembers that (WCAG 2.1.4). S on a comparison that has the focus, and the arrows, S, + − and 0 in the full window were there before and stay: they act only on what has the focus. The legend stands at the end of the answer and has only the keys that do something here.
- **The legend has two columns where no word in them is cut or wrapped** (#312), whatever the window, the language and the font: then 14 keys take 8 lines. The two are side by side as long as both fit, so no width is written down. The short words stand in the second one, right behind their keys. Below 320 px of its own width "Space" has no sign before it. With the font of a Mac 260 px are then enough in all three languages.
- **No numbers and no legend on a phone.** The page can't ask whether there is a keyboard: it goes by a mouse, or by the first of these keys that is pressed on the page. Once turned off, the legend stays there, so that they can be turned on again.
- What a frame may tell of keys: [0017](0017-templates.md#keys-68).

### The end of a sitting (#244)

After a choice nothing showed the way on, and after the last answer the page stayed on the ask that was sent.

- **"Next ask" stands out once the open ask is prepared** and another one waits: frame, tint and words in the colour of the accent, and its key too. It isn't filled, or it would pass for "Send". Its words always have the room of the heavier letters, so nothing in the row moves.
- **After the last answer [the place without an open ask](#the-picture-where-no-ask-is-open-252) opens,** with the focus on it, whether it went by "Send", by itself or as "Explain better". What was sent stays in the list, opens from there and can be changed. In one project the place leads on to the next one where something waits, as before (0025).
- **The last answer has gone when nothing in the list needs the owner:** no ask waits or is prepared, none was refused or got no reply, and none has to be checked after a correction or an answer of a program.
- **If something is left, "Send" leads to it:** to the next ask with nothing prepared, then to what was refused or has to be checked.
- **What the owner has put off holds nothing up** (owner, [#244](https://github.com/innovestrum/keelboard/issues/244)): "Later" on the last ask that waits leads to the place too. A line there, "1 for later", is the way to it, and it stays in the list, in a part of its own. "Next ask", Space and Alt with ↑ ↓ don't lead there from the others, nor does choosing a role or a project; from one that the owner has opened, Alt with ↑ ↓ goes through these (owner, #244). It needs the owner again only once they have begun something in it.
- **By itself it leads only to that place,** and to no other ask. It leads nowhere in the archive, over a picture in the full window, and while the caret is in the note of an ask that didn't go. Who has gone to another ask while the answer was on its way stays there, too.
- **An ask that was only answered or put off doesn't open by itself,** not when the board is read again, on a new load, on the way back from the archive, or when the ask before it is removed or dismissed. Else the place would be gone with the next update. One that the owner has opened stays open over a reload.
- **A new ask opens by itself in that place,** however the owner got there, also after a stay in the background: of several the first in the list. With one project or role in view, one of another doesn't pull them there. The archive stays open.

### An open ask that ends by itself (#244)

An ask that was withdrawn, because the owner had gone on in the chat say, stayed open with "Dismiss" while others waited (#153). The owner asked when the page goes on from there.

- **It goes on at once,** to the ask that replaces it, or else as after sending. That holds for every end: withdrawn, replaced, taken on, answered in the chat or on another device, relayed, removed in another browser, gone from the board.
- **One line above the ask says what happened,** also in the empty place: "Guest orders: Withdrawn by the agent just now", in the words that the card has for it, and a screen reader hears it. The title is the way back: to the archive, or to the ask if it is only answered. The line stays until the owner goes to another ask.
- **An ask stays open** if something in it wasn't sent, or, as long as it can still be answered, was taken back and can be put back. So does one that a program has answered. One that was put off on another device gives way.
- **One that was over when the owner came to it stays too,** opened from the list, by a link or in the archive. A link in the chat to an ask that has ended still leads to that ask.
- **It waits while the owner is in the note, in the frame of a template or in the full window,** in the archive, or asked whether to remove an ask, and goes on with a reading of the board after that, 25 s later at most. A page that isn't in front doesn't wait for a caret that was left there, nor does one that the owner comes back to. Who writes or sends something in the ask meanwhile stays there.
- **The focus goes along only from the ask itself.** From its row it doesn't: the list keeps the keyboard, and nothing moves under it (#153).
- **For half a second no key and no press counts in the ask that has come,** in its template neither, except the way to another ask: it was meant for the one before.
- **If the reply to an answer was lost** and the board then says that it had arrived, the page goes on too, and without the line.

### The picture where no ask is open (#252)

The owner comes here after each last answer (#244) and found one small grey line. They wanted a small good moment there, and to see without reading that nothing waits.

- **One of three drawings, by chance, but never the same twice in a row:** a question mark becomes the horizon, and its dot the sun that sets; the three cards of keelboard's sign become a boat; the lines of the questions become even around a stone, the answer. The browser remembers the last one, and without its storage only the tab does.
- **It plays once, for 2.6 s, each time the open ask is done and none waits after it** (#263), because that is a reason to finish: after an answer, "Later", "Remove" or "Dismiss", when the ask is over [by itself](#an-open-ask-that-ends-by-itself-244), by an answer in the chat say, and on a new load with nothing open. What was put off doesn't count: the owner wants the same picture when only that is left.
- **While sessions wait in their chats they have the place** (#317), because something still wants the owner: "Two sessions wait in the chat", and a line for each with the project's mark, the question and [the name](0032-a-question-in-the-chat-is-answered-there.md), underlined where it leads there, as the whole line then does. The text is larger than in the list, and nothing is cut. The drawing and its words don't show, and after the last answer one small line says "You have answered every ask". What wasn't played then plays once the last of them is gone, if the owner is still there. With one project chosen the place has its sessions only, and leads on to a project where another one waits. On a phone the group of the list gives way to these lines, which then have its ×.
- **It stands still** after an update of the board, on the way back from the archive and in another project without asks. An ask that comes and ends while the owner is at another tab or in another project was never open here, so nothing plays for it. What was done with the open one meanwhile plays when they are back, from the archive too.
- **What stands there afterwards is its last frame.** Nothing runs then. A new ask, which opens by itself (#244), or the archive ends it on the way, and a tab that goes to the background on the way has the last frame when it is back. One where it hasn't begun plays it then. With `prefers-reduced-motion` that is there at once.
- **Two lines stay below it,** the first larger and in the colour of the text. They come in with the end of the picture, and a screen reader has them from the start. "You have answered everything" stands there only after an answer from this page, also if the ask ends before the page can go on from it, and while nothing waits, is put off or was sent back with "Explain better", in any project. Once the page has seen something come, it says so no more, also when that is withdrawn. Else the line says that no ask is open, or that none is in this project or from this role. Apart from the two stands the way to what was put off (#244), and it is there from the start.
- **The frames come from a script** (`src/page/calm.js`), not from CSS: Safari can't change the outline of a shape there. Each drawing is a function of the time that gives paths, so all three share the rest.
- **The amber is the owner's,** as in the sign (`--owner`). It is only for what is drawn: as a colour of words it is too pale.

### Several options (#149)

- **The options stay where they are and become boxes,** with "Choose as many as you like" above them and "None of these" as the last row. That row and the others take each other away. With nothing marked there is no answer.
- **To be told at a glance from a choice of one,** the box is there also where the options have numbers, with the number beside it. In a choice of one the number stands in place of the circle.
- **A number marks its option and takes the mark away again,** as a click on a box does. In a choice of one a second press still changes nothing.
- **What was chosen is named everywhere:** in the list, in the archive, in the bar of the full window and to a screen reader, "Answered: Home page, Checkout" or "Answered: None of these".
- **Sending by itself** begins its time anew with each box, as with anything the owner does. After the whole time away what is marked goes, one box too: the page can't know that the owner wanted another.
- **After a correction a new box doesn't vouch for an old one.** As long as one that was marked before is still marked, the card asks for "Checked, keep it" and nothing goes. In a choice of one the new choice takes the place of the old.
- **When an option of theirs goes in a correction,** "Checked, keep only the rest" keeps the boxes that are left.

### Roles, topics, addresses and refs (#69)

With several agents the page was one flat list. A role showed only while its ask waited, and nothing showed what the ask was about elsewhere.

- **The role stands in every row,** also once the ask is answered, and in the archive. With one role on the board its name makes room for what became of the ask, as before.
- **A filter by role** stands above the list: a button for each role, with the number of its asks that wait, and one for all. With one role there is none. Many of them scroll within four rows, so that the asks keep their room.
- **It hides no ask that is open or holds something the owner hasn't sent.** These stand under "From other roles". So "Send 3 answers" never counts one out of sight, and sending by itself needs no rule of its own. *(One project alone hides the others, and what is ready there isn't sent: [0025](0025-one-board-for-all-projects.md).)*
- **"Next ask", "Later" and Alt with ↑ ↓ go only through the list.** There is no new key.
- **A new ask from a hidden role opens nothing.** The number of its role goes up, and a screen reader hears whose it is.
- **Choosing a role opens its first ask that waits,** if the open one is of another role, and none that was put off. If the role has nothing to open, the place without an open ask says so, and what wasn't sent in another role stays in the list. A second press on the role shows all again.
- **The filter lasts for the tab,** over a reload too. A new tab shows all, so no ask stays out of sight for days. If the role has nothing left in the list, the filter goes when the owner comes back to the page, and not under their eyes.
- **It leaves the archive alone.** There "Select all" would otherwise mean something else than what is there. *(Several projects: each has its own archive, [0025](0025-one-board-for-all-projects.md).)*
- **Asks with the same `refs.topic`** (0008) stand next to each other within their part of the list, under its name, at the place of the first one; not under "For later" (#312) or "Answers sent" (#316). In one column a line joins them instead.
- **`#<id>` is the address of an ask.** It opens that ask, whatever the filter. One that has ended shows in the archive, which also says so if the board doesn't have it. The address follows the ask that the owner opens, also back from the archive, without an entry for "Back" each time, so a reload stays there and it can be copied. If its ask has ended meanwhile, a reload opens what waits instead. An ask with the id `archive` has no address of its own: that one is the archive's.

#### Where a ref leads

- **To an address of the ask's own, or of the board's settings.** The ref is a web address itself, or `KEELBOARD_REF_LINKS` has one for its name, with `{}` where the text of the ref goes. The board knows no tracker (0007). One that leads nowhere isn't shown. Only a topic may be read, as said above.
- **The text of a ref comes from an agent, so it can't change where the link leads.** The setting has `{}` behind its host or the board doesn't start, and the page puts the text there percent-encoded. `.` and `..` would still lead out of the path, so they make no link.
- **`http` or `https` only,** without a user name, and not to this board, some of whose links do something. The page knows the board by the address it is open at, and by the other names of this computer with the same port, not by those in `KEELBOARD_ALLOWED_HOSTS`. An agent's `record` stays `https` only.
- **The owner sees the site before the click.** The host stands beside the name, whole; only what is behind it is cut. The link opens in a new tab, which learns nothing of this one (`noopener noreferrer`). Nothing is loaded before that.

### The language (#69)

- **`KEELBOARD_LANGUAGE` is `en`, `uk` or `ru`,** one for the board, as it serves one project (0007). English is the default. Any other value stops the start and names the known ones.
- **All words of the page are in one file for each language,** `src/page/words/*.json`, with whole sentences and gaps, and a text for each plural form: Ukrainian and Russian have three. The board puts them into the page before it serves it, so the sign-in form has them too. A test holds the files to the same names, gaps and forms. A new language is one more file and an entry in `src/language.rs`.
- **What isn't translated:** the text of an ask, its data and its answer; roles; the names in `refs`; the message of an error in a template; what agents, the command line and the log say. The archive shows an agent's reason as the agent wrote it.
- **In the frame of a template** our own words are in the board's language too: the ready parts, our three templates, and `ask.labels` for a template of an agent (0017).
- **The keys stay on their places** in every language.
- **A page that stays open while the board restarts in another language keeps the old one until it is loaded again,** but for the frames that it opens after that, as it keeps its old build after an upgrade. Loading it by itself could take the owner out of a text that they write.

### What becomes of an answer (#70)

In their trial the owner answered on a board that no agent listened to, and the page didn't say so (#57). It now says what the board knows, and no more.

| The board knows | The page says |
|---|---|
| An `inbox?since=` or `inbox/peek?since=` of the ask's role waits now | "An agent is listening for your answer." |
| None does | "No agent is listening right now. The board keeps your answer until one asks for it." Once it is sent: "Tell your agent to read the board." |
| The session that asked is closed, on a board that can wake it | What the answer does to it, in place of the lines above ([0029](0029-an-answer-wakes-a-closed-session.md#on-the-page)) |
| The board started less than 30 s ago and none has called | "The board has just started and doesn't know yet whether an agent is listening." |
| A reply of `inbox` held the answer | "Sent. An agent fetched it 2 min ago and hasn't taken it on yet." |
| `settle` | "Taken on by the agent 5 min ago", and "The board doesn't hear when the work is done." |

- **A wait is the sign,** a plain `inbox` isn't: it asks once and goes. A wait that ended with nothing new counts for 10 s more, because the listener calls again. One whose client hung up or that was woken doesn't; a `peek` that was woken does, because its client calls again.
- **"Fetched" is worth its own line.** The answer itself ends the wait. Without it, the page would say right after sending that nobody listens, although the agent has the answer.
- **It is kept in memory,** without names of agents: a number of waits per role, and the versions of the answers in its last inbox. A restart forgets it, and the page says that it doesn't know.
- **What it can get wrong:** a client whose computer vanished without closing the connection counts until its wait is over, up to 25 s, and an answer given in that time shows as fetched. So does a listener whose token has just ended, but it gets no answer, and none shows as fetched. The answer itself waits in `inbox` in each case, and the page doesn't say "taken on".
- **"In work" was the name in the plan.** The page doesn't use it: seven days later it would still say so, and the board can't know.
- **The `record`** is text from an agent. It becomes a link only if all of it is one `https` address, without a user name in it and not to this board, some of whose links do something. The link shows the whole address as the browser reads it, so a letter that only looks like another one shows. It opens in a new tab.

### The archive (#70)

The owner's trial had four ended asks take up half the page. A first version folded them together under the open ones, with "Reopen" and "Delete" on each card. The owner turned that down: deleting was glued to an element made for something else. So ended asks have a view of their own.

- **`#archive` is a table:** the ask, the decision with its note, when, and where the agent wrote it down. Settled, withdrawn, replaced and removed asks are in it, the last one first. On a narrow screen each row is a block; its roles in the markup keep it a table for a screen reader. **`#archive/<id>`** is one ask with all its texts. Both are addresses, so back, reload and a link work. The open page has one entry with the number, and [the house](#the-way-home-317) leads back.
- **Answered but not settled asks stay with the open ones:** the owner can still change the answer.
- **An ask that ends while it is open on the screen gives way to the next one,** with a line that leads back ([when it stays](#an-open-ask-that-ends-by-itself-244)). One that stays says how it ended and links to the archive. Its row in the list, and those of others that end: [below](#an-ask-that-has-ended-leaves-the-list-153). The line that says what became of an answer always has room for two lines, for the same reason.
- **One with text that wasn't sent stays there** until the owner dismisses it, or reopens the ask: then the text is in its field again.
- **The open table changes only on a click** as well. New rows wait behind "Show 1 more". A row whose ask was reopened or deleted elsewhere stays, says so and can't be selected any more.
- **One, several or all are selected, then deleted or reopened.** Only one settled ask at a time can be reopened, and a line beside the buttons says why "Reopen" is off. A removed ask that no agent has seen yet can't be selected (0012), and its row says so.

**Reopening and deleting ask once more first,** in a dialog of the page, with the titles, how many, and what can't be undone. The focus starts on "Cancel", so pressing Enter twice confirms nothing, and neither does a double click. What was selected when the question came up is deleted, nothing that ended since.

**Several are deleted with one call,** as one write; past 500, with one call per 500. What another browser has reopened meanwhile stays, and the page names it. All or nothing would make the owner select everything again because of one ask. If no reply comes, the page says that it doesn't know, reads the board, and then names what is still there. An owner who has gone to the open asks meanwhile is brought back only if something stayed or failed. What they do next ends the wait: a late reply then moves nothing.

### An ask that has ended leaves the list (#153)

Until then the row of an ask that had ended stayed until the owner sent something, went to the archive or came back to the tab. With the Claude Code plugin asks often go away again: Esc in the terminal, the end of a session. With the terminal beside the browser the tab is never hidden, so the list filled with ended asks until a reload.

- **The row leaves by itself after 5 s of rest:** 5 s after the end, and after the pointer, the focus or a finger was last on the list. While the pointer or the focus is in the list, and in the 5 s after, an ended row neither leaves by itself nor goes to "Ended": it says how it ended where it stands. So it moves nothing under a click, and the keyboard loses nothing. Nothing is announced.
- **One rule for every end:** withdrawn, replaced, settled, removed in another browser, or gone from the board. After sending, "2 answers sent" stays on the button until the owner goes on, also when the asks have left.
- **These stay:** the open ask, if [the page doesn't go on from it](#an-open-ask-that-ends-by-itself-244), and one with something the owner hasn't sent.
- **The open ask has "Dismiss",** which so far only one with unsent text or off the board had. The next ask opens, or the page says that there is none. If the owner goes to another ask instead, the row leaves like the others.
- **What the owner does still takes them all at once,** the open one too: to send, to dismiss, to go to the archive, to come back to the tab.
- **A role whose last ask has left this way keeps its button** until then. On a phone the question would otherwise move up under the owner's eyes.
- **To come back to the window isn't to come back to the tab.** The owner mostly does it by a click into the page, and another ask or row would then stand under that click.

## Rejected

- **A framework or a build step for the page.** It is one list with one form per item. A build would put npm between the source and the binary.
- **A browser-test package** (Playwright, Puppeteer). Chrome's debugging port and what Node has built in are enough, and the runner image has both.

- **Server-sent events.** An open stream holds a connection even for a hidden tab, needs keep-alive messages to notice a lost client, and needs its own end at a stop. A poll gets all of this from an ordinary request.
- **Only the changes since the cursor.** Less data per change, but the page would have to apply events correctly. A board has dozens of asks, so the whole of it is small.
- **Keeping `answers.submitted`.** See above.
- **A button on each card beside the one for all** (#102). Two ways to send, and the count would then say less than what is going on.
- **All or nothing for several answers** (#102). One ask that the agent has just withdrawn would hold up nine others.
- **Leaving out the note that has the caret** when sending by itself (#102). Nobody moves the caret out before they leave, so the last answer would nearly always stay behind.
- **A bar over the whole width, with the option and the time in sight** (#102). Built first; the owner found it too large.
- **The request to explain as something that "Send" takes along** (#219). It needs a second press, and until then the owner thinks that the agent knows.
- **"Explain better" in the zone of the answer** (#219). As a text at the end of the question it was no button, and Tab came to it before the options. As a button among the actions, in the colour of the accent, it distracted. Both were built, and the owner turned them down.
- **The button that removes an ask at the edge of its card, or in a menu "…" beside "Explain better"** (#225). Both were on pictures beside the list, and the owner chose the list. The menu needs a press more and doesn't say what is in it.
- **The options always open beside the question** (#67), also where a template offers them all. Both were built; the owner chose one rule for every width: the options stand once.
- **J and K, plain ↑ ↓ or ← → for another ask** (#68). The owner turned the letters down. For "Next ask" J and N were proposed (#244), N with C for the note, and the owner took Space. ↑ ↓ scroll and go through the options, and ← → go through the pictures.
- **Sending with one Enter** (#68). A second Enter on "Next ask" would then send everything.
- **"Next ask" filled with the accent** (#244). It is the most visible, but looks like "Send". Both were on a picture, and the owner took the frame.
- **A second press of a number that takes the choice back** (#68). Whoever isn't sure that the first one counted would lose it. It changes nothing, like a second click. Only a box goes off again, also like a click (#149).
- **A floating button on a phone** (#102). It lies over what is read, and the page then had to scroll its buttons out from under it.
- **One time for both tabs and one of them sending for the other** (#102). What is prepared is kept in its tab, and the other one can't see it.
- **SQLite's own wait for a lock.** It blocks the one connection. Each queued write could add 5 s to a health check, which the container gives 2 s.
- **A menu in place of the buttons for the roles** (#69). It takes one row with any number of them, but needs two presses and shows the number of one role only. Both were built; the owner took the buttons.
- **One centred column for a text without pictures** (#118). It leaves 280 px empty on each side at 2000 px, and more in a wider window.
- **The text always beside the pictures, or always above** (#123). The first leaves an empty column beside a title, the second pushes the pictures down below a long text. Both by a width of the window or a number of letters fail at the next ask.
- **The text in the answer's column, or the list folded away while there are pictures** (#123). Shown as drafts; the owner took the strip.
- **0 to take an answer back** (#123). It is the original size in the full window.
- **The filled number alone for a marked box** (#149). It looked the same as a choice of one.
- **The language of the browser** (#69). The language is the project's, and a browser is often set to another one than its owner reads.
- **Sending only what the filter shows, or all of it with a warning** (#69). The first leaves answers behind that the owner believes sent, the second sends what they don't see.
- **Settings for the 25 s and the 64 KiB.** Nobody needs another value yet.
- **"Last seen 2 h ago" in place of listening or not** (#70). The owner wants to know whether to go to the chat, not when a program last called.
- **Moving the open ask after a pause** once it has ended, without a click. The owner may be reading, and a pause doesn't say. Its row in the list is another matter (#153). *(It goes on at once since #244, with a line that leads back.)*
- **Ended asks folded together on the open page** (#70), with buttons on each card. Turned down by the owner, see above.
- **A route of its own for "all"** without a list. It would delete what the owner hasn't seen.

## Failure and abuse cases

- A crash or kill mid-operation: an answer, several sent together, or a removal is one transaction (0001). If the board fails in the middle of several, none is saved. A page whose reply was lost reads the board again and sees whether it was saved.
- A concurrent or repeated call: the last answer wins, also between two devices. The same one again changes nothing. An answer to an ask that was corrected, replaced, settled, withdrawn or removed, or has left the board, is refused. A second removal, reopening or deletion changes nothing. Reopening and deleting name the end the owner saw, so an old page undoes no newer answer.
- A hostile or malformed input: refused before the store, as in the table. The asks go out as JSON with `nosniff`; showing them as text is the page's job.
- A hostile ref: `javascript:`, `data:`, a user name in the address, an address of this board or a text that tries to leave its place becomes no link, or one within the address of the settings (#69).
- A resource exhausted: a read costs as much as the board is big. A settled or withdrawn ask leaves after 7 days (0012), so that is a week's asks, and the removed ones that no agent has seen; a board with many more needs a limit on the ended ones sent. A body is bounded in size and time. A poll holds one connection for up to 25 s, and `KEELBOARD_MAX_CONNECTIONS` bounds how many. A client that goes away frees its connection at once.

## Compliance

`tests/api.rs` drives each refusal over a real socket, and also: a change between two polls, a stop with a poll open, a client that leaves its poll, an oversized body, a trickling body, and a database held by another process. `tests/door.rs` drives every route with every kind of key, also with the store closed: the same refusals then show that no store call comes before the check. `tests/page/check.mjs` drives the page in Chrome: a hostile ask in every text field, with a copy of the page that uses `innerHTML` to prove that the check can fail, down to a stolen sign-in; signing in and out; a service on another port; each refusal; a restart; a lost reply; a correction before, during and after an answer, and a page from before versions; several answers with some refused, one too long or no reply; sending by itself, and each reason not to: a sleep, a lost connection, another tab; the archive with a keyboard, on a phone and as a screen reader gets it. A new `/api` route goes into `api::routes`, behind the same checks. `tests/page/layout.mjs` has a check for each rule of [the three columns](#the-list-the-question-and-the-answer-67) and of [their grid](#one-grid-and-the-middle-of-a-wide-window-118), `tests/page/pictures.mjs` for each one of [the place of the pictures](#the-place-of-the-pictures-123) and for the right button, `tests/page/keys.mjs` for each one of [the keyboard](#the-keyboard-68), `tests/page/sitting.mjs` for each one of [the end of a sitting](#the-end-of-a-sitting-244) and of [an ask that ends by itself](#an-open-ask-that-ends-by-itself-244), `tests/page/explain.mjs` for each one of [a question that isn't clear](#a-question-that-isnt-clear-219), and `tests/page/roles.mjs` for each one of [roles, topics, addresses and refs](#roles-topics-addresses-and-refs-69), hostile refs included. `tests/page/lower.mjs` has a check for each rule of [the lower part of the list](#the-lower-part-of-the-list-312). `tests/page/ended.mjs` withdraws, settles and takes away asks on four pages at once: one left alone, one with the pointer on the list, one with the focus in it, and a phone. `tests/page/language.mjs` goes through the page in Ukrainian and in Russian and fails on any English word that is left on the screens it goes to: the sign-in, the list, an ask with a template, files and an answer, a device, the archive and a lost connection. For all others tests in `src/page.rs` hold that a script asks for no name that isn't there, and has no copy of a sentence from the files of words. A new sentence written into a script they don't see: that is for the review. `tests/page/templates.mjs`, `tests/page/media.mjs` and `tests/frame.rs` do the same for templates (0017).
