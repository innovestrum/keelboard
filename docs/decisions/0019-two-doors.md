# 0019: Two doors: no key on this computer, a key from outside

- Status: Accepted for the doors (owner, 2026-12-25, [#141 decision](https://github.com/innovestrum/keelboard/issues/141#issuecomment-8071789128))
- Issue: #141. What the owner decided is there: [no key at home](https://github.com/innovestrum/keelboard/issues/141), no setting or limit of its own for somebody else at the computer, `Host` and `Origin` checked at both doors, a rule and a trace in place of a lock
- Builds on: [0009](0009-default-page-and-api.md), [0011](0011-keys-and-sign-in.md), [0014](0014-agent-calls.md), [0016](0016-mcp-server.md). What it changes in them: [below](#what-this-moves)
- Built in three PRs: the doors (this text), then the audit of each answer ([0020](0020-trace-of-an-answer.md)), then the set-up of one project ([0022](0022-set-up-with-the-plugin.md)). A board that `keelboard connect` starts can't open its home door to a network at all: it refuses that setting

## Context

Two of the seven steps to a first question are about a key and a token, on a computer where the owner's own programs get around both ([0010](0010-tools-first.md), open risk). The owner wants none there, and a key from anywhere else.

**The board can't tell by the address who comes.** Behind Docker on a Mac, this computer and a phone in the same Wi-Fi arrive from one address, Docker's own (tried on 2026-12-25). A tunnel or a proxy on the same computer looks like that too. So a door is known by the port a connection came in at, and never by the caller's address.

## Decision

| | Home door | Outside door |
|---|---|---|
| Open | always | only with `KEELBOARD_OUTSIDE_PORT` |
| Port | `KEELBOARD_PORT`, 8080 | `KEELBOARD_OUTSIDE_PORT` |
| Listens on | `127.0.0.1`; `KEELBOARD_HOME_BIND` changes it, and only our image sets that | `KEELBOARD_BIND`, `127.0.0.1` if not set |
| The owner | needs nothing | the owner's key, "Add a device", all as in 0011 |
| An agent | says its role; a role's token works too | a role's token |
| `Host` | `localhost`, `127.0.0.1`, `::1`, whatever else is allowed | those and `KEELBOARD_ALLOWED_HOSTS` |
| `Origin`, `Sec-Fetch-Site`, JSON only | checked | checked |
| An answer says | `"auth": "local"` | `"auth": "owner-key"` |

- **One board, two routers.** Each door has its own `Host` list, its own check in `api::Door` and its own frames. They share the store, what wakes a page, and the two pushes with files that may be in memory. `KEELBOARD_MAX_CONNECTIONS` counts for each door, so strangers outside can't use up the owner's.
- **Two addresses to listen on, not one.** Without Docker, whoever wants the outside door in their network sets `KEELBOARD_BIND=0.0.0.0`. With one address for both, that would open the home door too.
- **Home gives nothing to the outside.** It has no routes to sign in, for a device code or for the owner's key. So a program that gets in at home can answer there, but gets no sign-in that works from elsewhere.

### What the home door refuses

| | |
|---|---|
| Another `Host`: a website that points its name here (DNS rebinding), a tunnel, a phone that opens this computer's address | `421`. The text says what this door is for and how to close it if it is open to a network |
| A header that a proxy adds: `Forwarded`, `Via`, `X-Forwarded-For`, `X-Forwarded-Host`, `X-Real-IP` | `421`, the same text. A tunnel that rewrites `Host` gets stopped by this |
| A foreign or a `null` `Origin` | `403`, plain text |
| `Sec-Fetch-Site` other than `same-origin` or `none` | `403 foreign` |
| A write that isn't JSON | `415 not_json` |
| An agent on the owner's routes: a role's name or token, or any `Authorization` that is no sign-in, such as `Role` with an unset variable behind it | `403 not_owner` |
| No role on an agent's call, or a name that is none | `401 no_role` |
| A token that is no longer valid | `401 no_token`. It isn't taken for "no token" |

The outside door refuses what the board refused until now, and a role's name is no token there.

### Who comes to the home door, and what stops them

- **A website in the owner's browser** that calls `http://127.0.0.1:8080`: its `fetch` and WebSocket send its `Origin`; its pictures, scripts, frames, links and forms send `Sec-Fetch-Site: cross-site`. Neither gets a reply.
- **The same in a browser that sends no `Sec-Fetch-Site`** (Safari before 16.4). A write needs JSON, for which the browser asks first, and the board never agrees. A `GET` without `Origin`, from a picture or a `no-cors` fetch, does get an answer. The website can't read it: there is no CORS header, `nosniff` keeps JSON from running as a script, and from now on `Cross-Origin-Resource-Policy: same-origin` has the browser drop it. Nothing changes by a `GET` of the page's; the agents' calls need a header that no website can send without being asked.
- **A page around the board** (clickjacking) matters more now that no sign-in is missing in it. `frame-ancestors 'none'` stops it, as before.
- **Another port of this computer,** `http://localhost:3000`: `Sec-Fetch-Site: same-site`, refused. In an old browser its `Origin` passes, since ports aren't compared, and then JSON and the missing CORS header hold.
- **A template in its sandboxed frame.** No sign-in stops it any more. It has no origin, so it sends `Origin: null` or `cross-site`, and its policy lets it connect to its own address only. It can't answer, read the board or open `/_blob/`.
- **A tunnel or a proxy on this computer that points at the home door:** `tailscale serve`, `cloudflared`, ngrok. The name from outside isn't in the list. If it rewrites `Host`, its own headers stop it. **One that rewrites `Host` and adds none of them gets in, and with it everybody it lets in.** nginx does that unless it is told otherwise. The docs name the outside door for all of them.
- **The port published to the network by mistake,** `-p 8080:8080`: a browser elsewhere is stopped by `Host`. **A program there that writes `Host: localhost` is not.** The board can't see it: in a container it always listens to everything. So the image exposes no port, which `docker run -P` would open to all, and the docs have a command that tells. The set-up guide will run it (third PR).
- **Docker on Linux before 28.0** lets computers in the same network segment reach a port that is published on `127.0.0.1` ([Docker's docs](https://docs.docker.com/engine/network/port-publishing/)). So the home door needs 28 there, where 25 was enough.
- **Another user account of the same computer** reaches `127.0.0.1` too, and so does a program in another container, by Docker's own network. Both can read and answer. What still holds is the outside door, with keys they don't have, and the data directory, which only the board's user can read.

**Not supported for now: somebody else at the computer.** Whoever controls it, a person or a program, can answer for the owner. They could type into the owner's chat with the agent as well, so the board has no limit against it (owner). The same goes for a computer that several people use.

### An agent says its role

- **`KEELBOARD_ROLE_NAME=engineering`,** for the command line and the MCP server. Not an argument of each call: one setting for a project can't differ between two calls. `KEELBOARD_ROLE` was taken, by this repository's own harness.
- **Over HTTP, `Authorization: Role engineering`,** in the place of `Bearer kbr_…`. One header, so nobody can send a name and a token that disagree.
- **A token file that is there goes on working,** at both doors. A name and a token together are refused by the program (`bad_token`), because one of them would be ignored unseen.
- **Any well-formed name is accepted,** also one that nobody used before: up to 32 lower-case letters, digits and `-`, a letter first, not `owner`. There is no list to keep.
- **A typing mistake makes a new role.** Its asks come up under that name, where the owner sees it, and the answers come back to it, because it is the same setting. If it is mended later, the asks under the old name stay there: `mine` and `inbox` no longer have them until the old name is set again.
- **Names keep honest agents apart, as tokens did** under one user (0011). An agent can name another role. `keelboard revoke` ends a token, not a name.

**Only the owner answers.** Since nothing stops an agent at home, `keelboard --help` and the MCP server say it in one line. That each answer leaves a trace is [0020](0020-trace-of-an-answer.md).

### `auth`

`"auth"` in an answer, in its event and in that of a removal is `local` for the home door. It says that nobody was asked for a key, not that it was the owner. A client that knows only `owner-key` finds a value it doesn't know. One that follows our rule, "without `owner-key`, confirm in chat", asks once more, which is safe. In this repository `local` counts as the owner's word for what the board is used for; a deletion, spending, a release and a public statement stay in the chat (`AGENTS.md` §10).

### The page

At home there is no form, nothing flashes up before the board, and there is no "Sign out". Which door it is stands in the page when it is served, as the language does.

**While the outside door is open too,** the foot of the page at home says how many browsers are signed in there, and has "Sign out everywhere" and "Add a device". The last one only says how: open the board at its outside address, sign in there, add the device from there. Home gives no code, and the board doesn't know the address (0011). A new sign-in outside is told at home as well; which ones the owner has seen there is kept in the browser.

### An old board after the upgrade

- **It keeps its asks, the owner's key, the sign-ins and the tokens.** No schema changes. A build from before opens the same files.
- **On `-p 127.0.0.1:8080:8080` or without Docker it opens without a key,** at the same address. Agents go on with their token files. Nothing has to be done.
- **With `KEELBOARD_ALLOWED_HOSTS` and no outside door it doesn't start,** and says what to set. Such a board was open to other devices on port 8080. If it started, those names would no longer work, and a tunnel that rewrites `Host` would lead strangers to a door without a key. One step for its owner: `KEELBOARD_OUTSIDE_PORT=8081`, and the tunnel or `-p` moved there. The commands beside the server still run.
- **`KEELBOARD_BIND` without Docker** no longer moves port 8080: that one now stays on `127.0.0.1`.
- **`-p 8080:8080` without `KEELBOARD_ALLOWED_HOSTS`** can't be noticed. No browser elsewhere could use such a board, but its key kept programs out, and now nothing does. The upgrade notes say it first.

### What this moves

| Record | |
|---|---|
| 0009 | "Only the signed-in owner" is the rule of the outside door. `signIns` is `null` at home while the outside door is closed. `Cross-Origin-Resource-Policy` on `/api` and `/_blob` |
| 0011 | Holds for the outside door, whole. Its points 3 and "a board without an owner's key starts closed" too |
| 0014 | At home the role is the one the caller says. A new refusal, `no_role`. "The owner's sign-in can't make these calls" is about the outside door |
| 0016 | The server takes `KEELBOARD_ROLE_NAME`, and its introduction says who answers |

**Tests.** `tests/contract.rs` stays as it is: the store's rules don't ask who came in. `tests/door.rs` and `tests/access.rs` go on for the outside door; those that start the binary now open that door. The home door has `tests/home.rs`.

## Rejected

- **No key for `127.0.0.1` by the caller's address.** It would let in the whole Wi-Fi as soon as the port is open to it.
- **One port and a setting "no key".** The first tunnel would then lead to an open board.
- **The home door as a Unix socket.** A browser can't open it.
- **The home door only where `KEELBOARD_BIND` is `127.0.0.1`.** In a container it never is.
- **Port 8080 as the outside door while `KEELBOARD_ALLOWED_HOSTS` is set and the new variable isn't.** No step at the upgrade, but one port would mean two things, and the same `docker run` line would open or close a board by a variable about names.
- **Starting such a board with a warning.** It would be in a log that nobody reads.
- **A default role** for an agent that says none. Two agents that forgot it would read each other's answers.
- **Refusing a role that nobody made.** A step more, and the step is the token's without its use.
- **A device code made at home.** Convenient for a phone. But any program on this computer could then make itself a sign-in that works from elsewhere for as long as it is used.
- **Comparing the port of `Origin` with that of `Host`.** It would close the gap for `localhost:3000` in old browsers, where nothing can be read or written anyway.

## Failure and abuse cases

- A crash or kill mid-operation: the doors keep nothing. If one port can't be opened, the start fails before the other takes a request.
- A concurrent or repeated call: both doors use one store, so an answer at home and one from outside meet as from two browsers. A stop drains both within the same time.
- A hostile or malformed input: the tables above. A refused name isn't repeated in the reply; it can be a token pasted by mistake.
- A resource exhausted: connections count for each door. A file descriptor limit is shared, as before.

## Compliance

`tests/home.rs` sends what each visitor above sends, to every route of the owner's and of the agents', and finds nothing written; it starts the binary with both doors, without the outside one, with `KEELBOARD_ALLOWED_HOSTS` alone, and on a board from before. `tests/page/check.mjs` has the page at home, with and without the outside door, a website that tries in Chrome, and `templates.mjs` a hostile template there. `container_smoke.sh` does it in Docker, with both ports. A review refuses a check that asks for the caller's address, and a route at home that gives out a key.
