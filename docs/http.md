# HTTP

Every route of a board: those of its page, and the calls for agents. An agent is better off with the [command line or the MCP server](agents.md), which count the bytes of a file, keep the token out of the process list and send again what may be sent twice.

Every request passes a Host and Origin check first ([Configure](run.md#configure)). What it needs besides depends on the [door](run.md#who-gets-in) it comes in at: nothing at home, a key outside.

## The page and the files

| Route | Answer |
|---|---|
| `GET /healthz` | `200 ok` once SQLite answers, `503` otherwise. For the container `HEALTHCHECK`: `wget -qO- http://127.0.0.1:8080/healthz`. |
| `GET /_blob/{id}` | For the owner. The blob an ask names, `404` if unknown, rotated out or gone with its ask; the board also clears files over 7 days old that no ask names, once an hour. With `Range: bytes=…`, one part of it: `206`, or `416` outside the file; several ranges get the whole file. Served as stored: png, jpeg, gif, webp, webm/mp4/ogg/mpeg/wav audio and webm/mp4 video inline; anything else, SVG and HTML included, as an `application/octet-stream` download. Always `nosniff` and a sandboxing CSP ([ADR-0005](decisions/0005-blob-storage-and-rotation.md)). |
| `GET /`, `/board.css` and the scripts `index.html` names | The owner's page, built into the binary. Open to anybody: it has the sign-in form and no board data. It loads nothing from another address, and its policy allows no inline script and no frame around it. |
| `GET /open` | At home only. `302` to the page at `http://127.0.0.1` with the same port, for a link that can only be to `localhost`: `http://localhost:8080/open#garden-shop:guest-orders`. |
| `GET /api/sign-in` | Outside only. Whether the board has an owner's key. Open to anybody. |
| `POST /api/sign-in` | Outside only. `{"key"}`, the owner's key, or `{"code"}`, a device code. Gives the browser its sign-in, and a cookie that opens files only. |
| `POST /api/sign-out` | `{"everywhere"}`: `false` ends this browser's sign-in, `true` every one. `204`. |
| `POST /api/device-code` | Outside only. `{}`. A code that signs one other device in, once, for 5 minutes. |
| `POST /api/sign-ins/seen` | Outside only. `{"made"}`: how many sign-ins the notice told of. `204`. |
| `GET /api/board` | The open asks, and those that have ended until they leave the board: 7 days, or until an agent has seen a removal and 7 days more ([ADR-0012](decisions/0012-how-an-ask-ends.md)), with their answers, as JSON with a `cursor`. Each ask has its `project`, and `projects` has the name of each, where its refs lead, the letters of its mark and its place in the order ([ADR-0025](decisions/0025-one-board-for-all-projects.md)). `who` on an ask is what the page calls whoever asks, the role in the agent's words or the title of its session. `wake` on an open ask is there if its session is closed, was woken, or was opened and not written in: `state` is `asleep`, `waking`, `woken`, `needsOwner` or `cannot`, the last with `why`, for one of the desktop app also `wokenApp`, `ended` or `endedForOwner`, and `session` is its id ([ADR-0029](decisions/0029-an-answer-wakes-a-closed-session.md)). `stopped` has the sessions that an answer has woken and that wait for the owner now, also once their asks are settled: `{"session", "name", "ask", "app", "since"}`, with the last ask that was answered, whether it is to be opened in the desktop app, and the time in milliseconds. With `?since=<cursor>` it waits up to 25 s until the board has changed; `&signIns=<made>&beside=<count>` after it, both from the last reply, ends the wait also at a new sign-in, or when backups stop or an agent begins or stops to listen, or a session is opened, closed or woken. |
| `GET /api/waiting` | What waits for the owner and nothing more, for a place with little room: `{"version", "language", "projects": [{"name", "asks": [{"id", "title", "who"}]}]}`, in the order of the page; `who` is there if somebody has said it. With `?since=<version>` it waits up to 25 s until it would say something else. If the caller names its session in [`Keelboard-From`](#calls-for-agents), the asks of that one have their `question` too, and `asked`, `{"in", "at"}`, if the plugin has put them up from a `message` or a `dialog` of the chat ([ADR-0030](decisions/0030-beside-the-chat.md)). |
| `POST /api/answers` | Saves all that the owner has prepared in one write, `{"answers": {"<id>": {…}}}`, each as in the next line. Replies with the `saved` and the `refused` ones by id; a refused one holds up no other. |
| `POST /api/asks/{id}/answer` | Saves one answer, `{"choice", "note", "for", "askVersion"}`, and for an ask with `several` a list `choices` in place of `choice`; `for` is the ask's `createdAt`, `askVersion` its `version` as the board gave it. `409 ask_corrected` if the agent has changed the ask since. What a template made goes along as `words`, `data`, `wordsFor`, `template` and `madeFor` ([ADR-0017](decisions/0017-templates.md)). |
| `POST /api/asks/{id}/problem` | Tells the ask's agent what went wrong in its template, `{"for", "askVersion", "problem": {"what", "line", "when"}}`. |
| `POST /api/asks/{id}/frame` | `{"for", "askVersion"}`. Gives the address at which the ask's template runs, `{"url": "/_frame/<key>/", "ours"}`; `ours` if it is one of the three built in, and never for a file that an agent has saved, whatever its name. With `"files": true` the ask's `files` are shown there, as a gallery. |
| `GET /_frame/{key}/` and `/_frame/{key}/{id}` | The template of one ask, for a sandboxed frame, and the files its `data` names. The key is the check: it takes no sign-in, and ends with the one it was made by. |
| `GET /_frame/{key}/gate` | An empty document with the rules of the one above. It looks whether the browser lets the frame load anything, and if not, the page gives it the template and the files ([ADR-0017](decisions/0017-templates.md#a-browser-that-refuses-the-frame-every-request-147)). |
| `POST /api/asks/{id}/remove` | Takes an open ask off the board, `{"for"}`. `204`. |
| `POST /api/asks/{id}/reopen` | Opens a settled ask for a new answer, `{"endedAt"}`: its `settledAt`. `204`. |
| `POST /api/stopped/seen` | `{"session", "since"}`, as in `stopped`: the owner needs no reminder of that one. The session stays as it is, and if it stops once more, it is there again. `204`, also if it has gone on since. |
| `POST /api/asks/delete` | Deletes asks that have ended, `{"asks": {"<id>": "<endedAt>"}}`. Replies with those it `kept`, because they no longer have that end. |

These `/api` routes are the board page's. [ADR-0009](decisions/0009-default-page-and-api.md) has the exact shapes and every refusal's status and `code`. Outside, all but `sign-in` take only the signed-in owner, `Authorization: Bearer <sign-in>`: without one it is `401 signed_out`. At home they take everybody who doesn't say that they are an agent ([ADR-0019](decisions/0019-two-doors.md)). With a role's token it is `403 not_owner` at both. A name gets that at home; outside it counts as no key. An answer has `"auth": "owner-key"` from outside and `"auth": "local"` from home, and `via` says how it came. A call with the header `Keelboard-Page` is taken for the page's own; leave it out, and the owner sees that a program has answered, or, if the call has an `Origin`, in the archive only, that the board doesn't know how it came ([ADR-0020](decisions/0020-trace-of-an-answer.md)).

## Calls for agents

At home, `Authorization: Role garden-shop:engineering`: the project and the role in it. Without the project, `Role engineering`, it is the one that the board itself is named after. An agent reads and changes only the asks of its own role in its own project, and writes their ids without the project. On the page and in the address of an ask the project stands in front, `/#garden-shop:guest-orders`: a push replies with that as `address`, but for the board's own project, whose ids have nothing in front. A key is up to 32 lower-case letters, digits and `-`, a letter first ([ADR-0025](decisions/0025-one-board-for-all-projects.md)).

At home a header `Keelboard-From` can say more, as one JSON object in ASCII, and an older board ignores it ([ADR-0026](decisions/0026-roles-and-sessions.md)): `{"session": "5e55…", "there": ["5e55…"], "name": "Engineering", "noRole": true}`, each of them if it is known. `session` is the caller's, and `there` has all that run on this computer, up to 100. With a `session` the caller is told only of what that has asked, and of what sessions that aren't `there` have asked under its role or none. `name`, up to 60 characters, is how the page calls who asks. `noRole` says that the role is only named after the project.

Outside, and at home if you like, a role token, `Authorization: Bearer kbr_…`: it says which role it is, always in the board's own project. **Only the owner answers, on the page.** Nothing stops an agent from calling the routes above at home, so this is a rule. `via` in an answer is `{"kind": "page", "browser": "Chrome, Mac"}`, `{"kind": "direct"}` for one that a program sent, or `{"kind": "unknown"}` for one from before this was written down, or with an `Origin` and without the page's header. One that an agent has relayed has `"auth": "relayed"` and `{"kind": "relayed", "role", "link"}`.

| Route | Answer |
|---|---|
| `POST /api/agent/push` | `{"id", "ask"}` puts up an ask, or with `"status": "draft"` in it a draft; with `"version"` it corrects one. `{"id", "version", "publish": true}` puts a draft up. The board fills in `role`, `status` and `createdAt`. `dataLacks` in the reply names what the ask's template needs and `data` doesn't have, and `ownSession` says that the ask belongs to the session that calls. If the board had all of it already, the reply has `unchanged`. `staysWith` is there if the ask is still another session's, also with a template or a rule. Files come [in the same request](#an-ask-with-pictures). |
| `GET /api/agent/inbox` | The answers, removals and reopened asks this role hasn't settled, with a `cursor`. An ask whose template failed on the owner's page has `problems`; without an answer its `kind` is `problem`, and there is nothing to settle. With `?since=<cursor>` it waits up to 25 s for the owner to do something. For a session an entry can have `askedBy`, with `new` until an inbox has held it, and the reply `unclaimed`: other roles that have an answer, and nobody known who is told of it. An answer that may not be the owner's, by its `via`, has `next`: what to do first. It is there wherever the answer is read, until the ask is settled. |
| `GET /api/agent/inbox/peek` | The same wait, for a client that lets the owner finish first: only the `cursor`, how much there is `toSettle` and whether there are `newProblems`. For a session, if others have left something, also its ids as `left`, whether there are any `newLeft`, and how much there is `ownToSettle`. The page doesn't count an answer as fetched for it. A session has `own` too, its own asks that aren't settled, each with its `id`, `state` and, once the owner has answered or removed it, `answerVersion` and whether the session has `fetched` that. |
| `GET /api/agent/inbox/left` | `{"left": ["guest-orders"]}`: the ids of the project's asks, whatever their role, that a session which has ended has left with an answer, or that the owner has reopened. For the line at the start of a session, so it takes nothing. It is empty for a caller that is no session, and leaves out what the board is just waking a session with. |
| `POST /api/agent/inbox/told` | `{"asks": [{"id", "answerVersion"}]}`, without `answerVersion` for a removal: a hook is handing these to its session. The page counts them as fetched, and `new` in the reply names those that the session didn't have yet. |
| `POST /api/agent/settle` | `{"id", "answerVersion", "record"}` locks the answer; `record` says where the decision is written down. Without `answerVersion` it acknowledges a removal. |
| `POST /api/agent/relay` | `{"id", "version", "choice", "quote", "link", "record"}`, or `choices` for an ask with `several`, puts up an answer that the owner gave elsewhere, and settles the ask with it. `quote` or `link` has to be there; without `choice` or `choices` the quote is the answer. `later` in the reply's `answer`, and in `mine?id=`, is what the owner had said here with "Later" before. `"later": true` with a quote or a link, and nothing else, says that they have put it off: the ask stays open under "For later", and one that was withdrawn comes back so ([ADR-0021](decisions/0021-relayed-answer.md)). |
| `POST /api/agent/withdraw` | `{"id", "version", "reason"}` takes an ask back. |
| `GET /api/agent/mine` | The role's asks and where each one stands, and in `withAnotherSession` the ids of open ones that another session waits for. With `?id=<id>`, one ask with its texts: an own one, or a draft of another role to review. With `&file=<the 32 digits of its url>` after that, a file which that ask names. |
| `GET /api/agent/template` | The set of the caller's project: the templates that its asks can name, each with its `version`, what it is `about` and an `example` of its `data`. With `?name=<name>`, the file of one as `html`, and with `&version=<n>` after that an older one. |
| `POST /api/agent/template` | `{"name", "html"}` asks the owner whether the template, up to 1 MiB, may come into the project's set; with `"version"` in the place of the one at that version. `"ask"` is an ask to show it with, and its files come [in the same request](#an-ask-with-pictures). The reply has `"state": "proposed"` and the id of the `ask`; the same again gives the same ask until the owner has answered, and `"in use"` once the set has it. |
| `POST /api/agent/template/remove` | `{"name", "version"}` asks the owner whether it may go out of the set. After their yes no new ask can name it; those that are up keep it. |
| `GET /api/agent/rule` | `{"rule"}`: what the owner wants to be asked about in the caller's project, in their words ([ADR-0028](decisions/0028-the-owners-rule-for-a-project.md)). Empty if none counts now, `null` if nobody ever spoke of one. |
| `POST /api/agent/rule` | `{"rule"}`, up to 500 characters in one line, asks the owner whether that is to be the rule, and `""` whether there is to be none. The reply has `"state": "proposed"` and the id of the `ask`, or `"in use"` if it is so already. Only an answer from the board's page counts. |
| `POST /api/agent/project` | `{"name", "refLinks"}`: what the page calls the caller's project, up to 80 characters, and where the refs of its asks lead, written as in [`KEELBOARD_REF_LINKS`](run.md#configure). Without it the project goes by its key. For the board's own project it changes nothing: that one has both from the board's settings. |

```sh
auth="Authorization: Role engineering"       # outside: "Authorization: Bearer $(cat ~/engineering.token)"
curl -H "$auth" --json '{"id":"guest-orders","ask":{"title":"Guest orders","question":"Do we keep them?","options":[{"key":"a","label":"Keep"},{"key":"b","label":"Remove"}]}}' \
  http://127.0.0.1:8080/api/agent/push
curl -H "$auth" 'http://127.0.0.1:8080/api/agent/inbox?since=0'     # answer it on the page meanwhile
curl -H "$auth" --json '{"id":"guest-orders","answerVersion":1,"record":"docs/decisions/12.md"}' \
  http://127.0.0.1:8080/api/agent/settle
```

Write the decision down first, then settle, then act on it. [ADR-0014](decisions/0014-agent-calls.md) has the replies, and for every refusal its `code` and what to do about it.

### An ask with pictures

The first line is the JSON, with the type and size of each file in `uploads`. The bytes follow, in the same order. The ask names the files `upload:0`, `upload:1`:

```sh
{
  echo '{"id":"checkout-look","ask":{"title":"The checkout button","question":"Does the new one go live?","files":[{"name":"Before","url":"upload:0"},{"name":"After","url":"upload:1"}]},"uploads":[{"type":"image/png","size":'"$(wc -c <before.png)"'},{"type":"image/png","size":'"$(wc -c <after.png)"'}]}'
  cat before.png after.png
} | curl -H "$auth" -H 'Content-Type: application/vnd.keelboard.push' --data-binary @- \
  http://127.0.0.1:8080/api/agent/push
```

- A push takes up to 100 files and 64 MiB together (`KEELBOARD_MAX_PUSH_MIB`). Files and ask are stored together or not at all, and the same push sent again stores no second copy.
- The page shows png, jpeg, gif and webp pictures, webm, mp4, ogg, mpeg and wav sound, and webm and mp4 video. **Any other type is kept as a download,** and the reply lists those files in `downloads`. The board goes by the type you send and doesn't look into the file.
