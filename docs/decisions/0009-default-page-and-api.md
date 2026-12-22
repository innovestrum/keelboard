# 0009: The default page and what it calls

- Status: Accepted (owner, 2026-12-21, [#9 decision](https://github.com/innovestrum/keelboard/issues/9#issuecomment-7921535172))
- Issue: #9
- Changed by #16: the sign-in ([0011](0011-keys-and-sign-in.md))
- Changed by #83: two routes, `signIns` and a poll that wakes on a sign-in ([0011](0011-keys-and-sign-in.md#adding-a-device-and-the-notice-83))
- Changed by #78, accepted (owner, 2026-12-22, [#78 decision](https://github.com/innovestrum/keelboard/issues/78#issuecomment-7952723026)): `backups`, a poll that wakes when they stop or work again, and the notice about it ([0013](0013-backups.md#on-the-owners-page-78))
- The agents' calls beside these routes, and their refusals: [0014](0014-agent-calls.md)
- Builds on: [0004](0004-axum-tokio-http-server.md), [0007](0007-universal-board.md), [0008](0008-ask-format.md)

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
| `GET /api/board` | The open, settled and withdrawn asks, and the answers given to them |
| `GET /api/board?since=<cursor>` | The same, as soon as the cursor is another one; after 25 s in any case. `&signIns=<made>` after it: also as soon as there was another sign-in. A change of `backups` wakes it too |
| `POST /api/asks/{id}/answer` | Body `{choice, note, for}`. The saved answer |
| `POST /api/asks/{id}/remove` | Body `{for}`. `204`, also when the ask was removed before |

`GET /api/board` answers:

```json
{
  "name": "Guest shop",
  "now": "2026-12-21T09:41:00.000Z",
  "cursor": 42,
  "asks": [
    {
      "id": "guest-orders",
      "title": "Guest orders at checkout",
      "question": "Do we keep orders without an account?",
      "status": "open",
      "createdAt": "2026-12-21T09:00:00Z",
      "role": "engineering",
      "options": [{ "key": "a", "label": "Keep and repair them" }],
      "files": [{ "name": "The error a guest sees", "url": "/_blob/0123456789abcdef0123456789abcdef", "kind": "picture" }],
      "hasProject": true
    }
  ],
  "answers": {
    "guest-orders": { "choice": "a", "note": "", "at": "2026-12-21T09:40:10.123Z", "for": "2026-12-21T09:00:00Z", "auth": "owner-key", "hasProject": false }
  },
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
- An ask has the fields of ADR-0008, with three changes. `id` is added. Each file gets a `kind`: `picture`, `sound`, `video`, `download` or `missing`. `project` is left out, and `hasProject` says whether there was any, so the page can tell the owner that something isn't shown.
- **`for` is the `createdAt` of the ask the owner saw**, in an answer and in a removal. On a restored board an id can hold another ask, so without it a click on an old card could remove a question the owner never saw.
- **An answer takes no other field.** `project` is refused too, until the confirm step (#44) can show the owner what it contains.
- **`signIns`**: `count` browsers are signed in now, the last of them since `latest`. `made` counts every sign-in there ever was, `lastMade` is the time of the last one, and `unseen` of them this browser's owner hasn't been told of. `code` is the last device code, if there was one: until when it works, and whether it was used.
- **`backups`**: `state` is `unknown` after a start until a round has settled it, as a rule the first one, then `working` or `stopped`. `lastGood` is `{at}`, `"none"` or `"unknown"`. The rest comes only with `stopped`: `why` is `missing`, `notWritable`, `full`, `stuck` (one has run for over 2 hours) or `failed` (the log has the cause); `newestDamaged` says that the newest one can't be restored; `ownDisk` that they go to the board's own disk, not to a folder the owner chose.
- **`KEELBOARD_PROJECT_NAME`** is the board's name on the page. One board serves one project (0007), so the name is a setting, not data in asks.

### Long-poll

- A poll compares its cursor with the last one the board announced. It doesn't wait for the next announcement, so a change that came between two polls isn't missed. Every store call announces the page's cursor it leaves behind, so later writers (the agent tools, uploads) wake the page with no extra code.
- A sign-in, a device code and a seen notice don't move the cursor, so they wake the page by a signal of their own. A sign-in made between two polls has no poll to wake: the next one is answered at once, because its `signIns` is behind.
- A change of `backups` wakes the page the same way. One made between two polls shows with the next reply, at most 25 s later: a round comes once an hour, so the page doesn't send what it knows.
- The wait is fixed at 25 s, well under the 60 s after which nginx, for one, cuts a silent request.
- A stop answers the waiting polls at once. Otherwise every stop with an open page would use up the whole drain.
- Each waiting poll holds one connection. With `KEELBOARD_MAX_CONNECTIONS=1` a page could delay its own answer by 25 s, so the README asks for at least 2.

### One answer is one event

Each saved answer is an `ask.answered` event with the ask's id and role, in the same transaction as the answer. "Later" is one too. That event is what agents wake on (#15, #23, #24).

**This departs from the concept**, in which the owner sends all answers together, as one `answers.submitted` event. That event would only repeat what the log already says, and an answer has always reached its agent without it. `Store::submit` is gone. Logs that contain the event still open and import. The price: a client that wants one wake for five answers has to group them itself. *(Moved by [0010](0010-tools-first.md): the board is to send one wake per role; each answer stays its own event.)*

### Who may call

- **Only the signed-in owner** ([0011](0011-keys-and-sign-in.md#the-check-second-pr)). `/api` takes the sign-in in `Authorization: Bearer`, `/_blob/{id}` takes that or the files cookie. The check comes after the body has been read and before any store call. A poll checks again after its wait. Only `/api/sign-in` and the page's own files are open.
- **Requests from other pages are refused.** The Origin check of 0004 ignores ports, so a page on another local port would pass it. `/api` and `/_blob` therefore refuse a request whose `Sec-Fetch-Site` is anything but `same-origin` or `none`. A write must also be `application/json`: a page of another origin can't send that without a preflight, and the server approves none. This second check still holds where the browser sends no `Sec-Fetch-Site`, for example over plain HTTP to a Tailscale name.

### Limits

- 64 KiB per body, the same as for a stored answer. A larger body is read on and thrown away up to 1 MiB, because closing on a client that is still sending resets the connection, and the client never hears why. For the same reason the body is read before any refusal is sent.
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
| 410 | `removed` | The owner has removed the ask |
| 413 | `too_big` | The body, or the answer as stored, is over 64 KiB |
| 415 | `not_json` | The body isn't `application/json` |
| 422 | `empty` | Neither a choice nor a note |
| 422 | `invalid` | The ask has no such option |
| 500 | `internal` | Anything else; the log has the cause |
| 503 | `busy` | Another process held the database for over 5 s. Not saved, try again |
| 503 | `stopping` | The board is stopping. Not saved, try again |
| 507 | `disk_full` | The disk is full. Not saved |

The Host and Origin refusals of 0004 come first and stay plain text.

### The page

Its files are in `src/page/`, built into the binary: `index.html` at `/`, one stylesheet, and the scripts that page loads, one per part. Plain HTML, CSS and JavaScript, no framework and no build step.

- **Ask text is only ever text.** The script puts it in through `textContent`. File addresses come from asks too, so only `/_blob/<id>` becomes a `src` or `href`. Behind that stands a Content-Security-Policy: scripts, styles, media and requests from the board itself only, no inline script, no HTML from a string (`require-trusted-types-for`), no frame around the page. It is the second barrier: a browser that doesn't know a rule ignores it.
- **The page holds the sign-in, so this policy is what protects it.** A script that did run could read it, but not send it out by a request, a picture, a style, a frame or a form. It could still open another address with it, which no such policy prevents.
- **The form is an ordinary one for a password manager:** a password field with `current-password`, and a user name, "owner". The script sends the key, so `form-action 'none'` doesn't get in the way. The field has no `name` and the form is a `POST`, so the key can't get into an address if the script ever fails.
- **A sign-in that ends takes the board off the page,** in every tab of the browser. Another browser notices at its next request, at most 25 s later while it is visible.
- **A card is one question:** an id and its `createdAt`. Another question under the same id, as on a restored board, is a new, empty card.
- **The owner's text isn't lost silently.** Text not yet sent is kept in `sessionStorage`, so it survives a reload of the tab and the end of a sign-in, "Sign out" included. It goes with the tab. When its ask is settled, withdrawn, replaced or gone, the text stays on the page with the reason until the owner dismisses it.
- **After each write the page reads the whole board again,** because a poll already on its way may carry the state from before the write.
- **A hidden tab doesn't poll,** so it holds no connection and shows a new ask only when the owner comes back to it. A failed poll is tried again after 1, 2, 5, 10, then every 30 s.
- **The notice that backups have stopped** stands below the one about a new sign-in, so it never pushes that away. It has no button: it goes when a backup has worked. It doesn't move the text the owner is writing, and nothing of it is fixed to the screen.
- "Later" sends the note with it, if there is one.
- **A settled or withdrawn ask is shown as closed,** without a "Remove ask" button. "In work", "Reopen" and "Delete now" come with #70.
- **"Why now" and "Waits for your answer"** stand under the question, if the ask says so.
- **A replaced ask** says that the agent has replaced it with a newer one.
- **An answered card names the option by its text,** "Answered: Keep and repair them", because the options don't show their letters. Once the ask no longer has that option, it shows the letter.
- It needs a browser from 2024 or newer (`AbortSignal.any`).

## Rejected

- **A framework or a build step for the page.** It is one list with one form per item. A build would put npm between the source and the binary.
- **A browser-test package** (Playwright, Puppeteer). Chrome's debugging port and what Node has built in are enough, and the runner image has both.

- **Server-sent events.** An open stream holds a connection even for a hidden tab, needs keep-alive messages to notice a lost client, and needs its own end at a stop. A poll gets all of this from an ordinary request.
- **Only the changes since the cursor.** Less data per change, but the page would have to apply events correctly. A board has dozens of asks, so the whole of it is small.
- **Keeping `answers.submitted`.** See above.
- **SQLite's own wait for a lock.** It blocks the one connection. Each queued write could add 5 s to a health check, which the container gives 2 s.
- **Settings for the 25 s and the 64 KiB.** Nobody needs another value yet.

## Failure and abuse cases

- A crash or kill mid-operation: an answer or a removal is one transaction (0001). A page whose reply was lost reads the board again and sees whether it was saved.
- A concurrent or repeated call: the last answer wins, also between two devices. An answer to an ask that was replaced, settled, withdrawn or removed, or has left the board, is refused. A second removal changes nothing.
- A hostile or malformed input: refused before the store, as in the table. The asks go out as JSON with `nosniff`; showing them as text is the page's job.
- A resource exhausted: a read costs as much as the board is big. A settled or withdrawn ask leaves after 7 days (0012), so that is a week's asks; a board with many more needs a limit on the ended ones sent. A body is bounded in size and time. A poll holds one connection for up to 25 s, and `KEELBOARD_MAX_CONNECTIONS` bounds how many. A client that goes away frees its connection at once.

## Compliance

`tests/api.rs` drives each refusal over a real socket, and also: a change between two polls, a stop with a poll open, a client that leaves its poll, an oversized body, a trickling body, and a database held by another process. `tests/door.rs` drives every route with every kind of key, also with the store closed: the same refusals then show that no store call comes before the check. `tests/page/check.mjs` drives the page in Chrome: a hostile ask in every text field, with a copy of the page that uses `innerHTML` to prove that the check can fail, down to a stolen sign-in; signing in and out; a service on another port; each refusal; a restart; a lost reply. A new `/api` route goes into `api::routes`, behind the same checks. Code that sends `project` to the page, or takes it with an answer, changes this record.
