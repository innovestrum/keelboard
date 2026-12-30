# 0015: The command line for agents

- Status: Accepted (owner, 2026-12-22, [#17 decision](https://github.com/innovestrum/keelboard/issues/17#issuecomment-7947868701))
- Issue: #17
- Changed by #95, accepted (owner, 2026-12-23, [#95 decision](https://github.com/innovestrum/keelboard/issues/95#issuecomment-7976150702)): [`--quiet`](#--quiet-time-95), a wait for the end of a sitting
- Changed by #46, accepted (owner, 2026-12-23, [#46 decision](https://github.com/innovestrum/keelboard/issues/46#issuecomment-8010766831)): [`template`](#template-46)
- Changed by [0021](0021-relayed-answer.md) (#145): `relay`, with `--choice`, `--quote`, `--link` and `--record`
- Changed by [0021](0021-relayed-answer.md#put-off-elsewhere-256) (#256): `--later` in `relay`
- Changed by [0026](0026-roles-and-sessions.md) (accepted, #183): `--role`
- Changed by #351 (owner, 2026-12-30, [#351](https://github.com/innovestrum/keelboard/issues/351)): the commands have [the names of the tools](#the-names-351). What this record says elsewhere of `push`, `inbox` and the others holds for them under the new names
- Builds on: [0014](0014-agent-calls.md), [0011](0011-keys-and-sign-in.md), [0008](0008-ask-format.md). Settles the macOS build that [0002](0002-alpine-runtime-image.md) left open

## Context

Agents had the five calls as HTTP routes only. With `curl`, an agent has to count bytes for a picture, keep the token out of the process list by itself, and know what may be sent twice. #17 puts the calls on the command line, and #15 will offer the same ones as MCP tools.

## Decision

### Two layers

`src/client` makes the calls: address, token, files, sending again, refusals. `src/cli/agent.rs` reads arguments, prints and picks the exit code. #15 uses `src/client` as it is. The client goes through the HTTP routes and never opens a store, so the token decides whose call it is.

### Commands

`push`, `inbox`, `settle`, `withdraw`, `mine`: the names of the calls, until [#351](#the-names-351). The board's own commands keep theirs. `keelboard --help` has the agents' part first and is all an agent needs to read.

- **The id is an argument and the file holds only the ask,** so one file does for the draft, a correction and the final push. `-` reads standard input.
- **`path` in place of `url`** names a file to send. The client puts `upload:<n>` there and works out the type from the file name; `type` beside `path` overrules that. In the reply, `downloads` has the paths. In `data`, `{"path": "rows.json"}` stands wherever the address is to be, and the board stores that as a text ([0017](0017-templates.md)). An object with any other field but `type` is the project's own.
- **`settle` needs `--answer <n>` or `--removed`.** In the HTTP call a missing `answerVersion` acknowledges a removal. On a command line that would be a typo away.
- **`mine <id> --files <dir>`** saves the ask's files, so that a reviewer can look at a draft's pictures. The reply says in `saved` which file is where. The names are the ids of the files with an ending from our own list.
- **Options are refused if unknown, given twice or left over.** The refusal repeats no argument, since one may be a token pasted by mistake.

### `template` (#46)

`template guide | list | try | save | read | remove` ([0017](0017-templates.md#commands)).

- **`guide` and `try` need no token and no board.** `guide` is the only command of an agent that prints no JSON.
- **`save` and `remove` ask the owner** and change nothing by themselves (#175). `--data <ask.json>` is the ask that `save` shows the template with, the same file as for `try`. They name the version that is there in `--version`, as a correction does.
- **`read` without `--out`** prints the file inside the JSON; with it, the reply says where the file is.
- **`--out` ends in `.html`,** and a file that is there with something else in it stays (`bad_file`).
- **`try` refuses with the board's own codes** what `save` would refuse of the file and `push` of the ask, but for the ask's `files` and the name of its template, which only a board knows.

### The names (#351)

A command has the name of its tool, with `-` in place of `_`: [the table](0016-mcp-server.md#the-names-346), so `keelboard read-answers` for what was `keelboard inbox`. The options, `rule`, the board's own commands and the calls over HTTP keep theirs.

- **One word for one thing** is the reason: whoever reads the tools, the help, a reply and the documents meets the same name. It isn't fewer mistakes. With the whole help before it, Haiku named the right command for 24 tasks in 161 of 168 with the old names and in 164 with the new ones, Sonnet in 48 of 48 with both.
- **No old name beside a new one,** as for the tools. An old one is refused as any unknown command is: the help on standard error, which has the new ones, and exit code 2. Hardly anybody has scripts with them yet, so it is done before 0.3.0.
- **A rule in a client that allows a command by its name,** such as `Bash(keelboard inbox:*)`, has to be made once more.
- **A file that `template try` wrote** is still known as one of ours, so `manage-templates try` writes it anew.

### Output

One line of JSON on standard output: the board's reply, or `{"code", "message", …}` with all that a refusal brings. The message also goes to standard error, with notes for people. No message has a key in it, not even one that was pasted where a path or an id belongs. Only a name that is no command at all prints the help to standard error instead of JSON.

**Texts from asks and answers are data, and a terminal must not obey them.** Control characters, U+0080 to U+009F among them, and those that change the direction of the text are printed as `\u….`. In JSON that is the same data.

### Exit codes

| | Means | The agent | `code` |
|---|---|---|---|
| 0 | done, or something new | goes on | |
| 1 | the board or this computer failed | tells the owner | `internal`, `disk_full`, `not_saved`, or the reply couldn't be written out |
| 2 | the command, the ask or a file is wrong | mends it | HTTP 400, 413, 415, 422; `usage`, `bad_ask`, `bad_file` |
| 3 | refused as things stand | reads `code` | 404, 409, 410, 507; `wrong_role` |
| 4 | no reply, or the board is busy | the same command later | `unreachable`, `no_reply`, 408, 503 |
| 5 | needs a person | asks for one | 401, 403; `bad_token`, `bad_setting`, `not_a_board`, `unknown_call` |
| 6 | `--wait`: the time is over | waits again, or not | |

An agent does something else for each class, and within one it needs `code`, often with the `answer` or `version` beside it. A number per `code` would say the same thing twice, and a code of a newer board would have none. By its HTTP status that one still falls into a class.

### `inbox --wait <time>`

This is what a harness runs in the background to be told of an answer (#23, #72).

- **It ends with 0** when the owner has done something to an ask of this role, and prints the inbox. "Later" counts too: the inbox then may be empty, and `mine` has it.
- **It ends with 0 at once** if there is something to settle already. So an answer that came between `push` and the wait isn't missed. A reopened ask doesn't count, or every wait would end at once until the owner answers again, and neither does a template's `problem` that an inbox has shown before (0014).
- **With `--since <cursor>`** only the cursor counts: it ends when the board's is another one. That is for an agent that leaves something in its inbox on purpose.
- **It ends with 6** when the time is over, and prints the inbox as well.
- **The first reading has to reach the board,** so a wrong address shows within 10 s and not after 8 hours. After that it waits while the board is away or restarts. If the board is still away at the end, that is 4. A token that ends is 5.
- **There is no default time.** A wait without an end would outlive the session that started it.

### `--quiet <time>` (#95)

`inbox --wait` ends at the first answer. An owner who answers five asks in one sitting starts the agent in the middle of it, wakes it five times, and may still be changing the first answer. `inbox --wait 8h --quiet 60s` goes on until something is there **and** nothing new has come for 60 s, then prints the inbox as it is by then.

- **New is whatever the owner does to an ask of this role:** an answer, a changed one, "Later", a removal, a reopening. Each starts the quiet time again. A deletion doesn't, as with every wait.
- **What is there at the start** has its quiet time from the start: the owner may have written it a second ago. With `--since`, that is only what came after the cursor.
- **`--wait` stays the limit.** If it runs out during the quiet time, that is 0 with the inbox: something is there. 6 still means that nothing is.
- **A board that is away isn't quiet,** because nobody can answer on it. Once it is back, the quiet time starts again. If it is still away at the limit, that is 4, and the answers are still in the inbox.
- **The answers stay on the board until the end.** Meanwhile the command only asks [`peek`](0014-agent-calls.md#peek-95) whether something has come, so the owner's page says that an agent is listening and calls no answer fetched. A command that is killed in the quiet time has taken nothing. An answer that comes in the moment between the end of the quiet time and the last reading is in that reading, without a quiet time of its own.
- **There is no default.** Without `--quiet` a wait ends at the first answer, as before. An agent whose work stands still for one answer wants it at once, and only the agent knows which it is.
- **An older board** refuses it at the first call, as `unknown_call`: 5.
- **The MCP server doesn't have it.** Its wait ends after 50 s with the agent's turn open (0016). That is for an owner who is at the board now, and a quiet time would use up most of it.

### What is sent again

If the board isn't reached, the reply doesn't come through whole, or it is `busy`, `stopping`, `502`, `503` without a code or `504`: the same bytes again after 0.5, 1, 2 and 4 s, as long as that is within 10 s of the first failure. Then exit code 4. No other refusal is sent again.

That is safe because the board takes every call twice (0014). `settle` and `relay` are the ones where the second try is refused for what the first one did: `already_settled`, and the client adds `"resent": true`. It doesn't turn that into a success, because another session of the role may have been first. The agent compares `record` with its own link, as 0014 says. Without a `--record` it can't tell, and doesn't act.

If one of the tries may have reached the board, the failure is `no_reply` and says so, even if the last one didn't connect.

### Address and token

- `KEELBOARD_URL`, by default `http://127.0.0.1:8080`. **Plain `http` only to `localhost`, `127.0.0.1` or `[::1]`,** the names the board itself always answers to, and `localhost` has to resolve to this computer. Anybody on the way to another computer could read the token.
- `KEELBOARD_TOKEN_FILE`. A file that its group or others may read or write is refused, as `ssh` does. `KEELBOARD_TOKEN` is for places without files; both together are refused. There is no option for the token: the process list would show it.
- A file of an ask with a whole key of the board's in it isn't sent either ([0016](0016-mcp-server.md#files)).
- What isn't a role token isn't sent. A key of the owner's, a sign-in or a device code among them (0011), gets a message of its own.
- **No redirect is followed.** The token goes to the configured address only. `http_proxy` and the like aren't read.

### The HTTP client

A blocking socket of the standard library and `httparse`, which hyper brings into the binary anyway. One request per connection. Measured in the release profile on macOS arm64, each in a copy of `main` with one `POST`:

| | Binary | Against `main` | New crates in it |
|---|---|---|---|
| `main` | 3,725,712 B | | |
| **`std` + `httparse`** | 3,726,032 B | +0.3 KB | 0 |
| `hyper` with its `client` feature | 3,776,096 B | +50 KB | 2 |
| `ureq` 3 without TLS | 3,859,520 B | +134 KB | 5 |

It knows just what the board does: a reply with a `Content-Length`. Anything else is `not_a_board`, because a reply that was cut off would otherwise look whole. While it sends a push it looks for an early reply, so a refusal is heard before the last file has gone.

**HTTPS comes with hosting.** The place for it is `client::http::Dial`, which hands out a connection, and until then an `https` address is refused with that reason. `rustls` with `ring` on the same socket makes the binary 649 KB larger and brings 8 crates. One, `webpki-roots`, has a licence (CDLA-Permissive-2.0) that `deny.toml` doesn't allow today. A proxy in front may also need chunked replies.

### On a Mac

Built from source: `cargo install --git https://github.com/innovestrum/keelboard --locked`. It needs Rust and Apple's command line tools, and takes a minute or two. The static binary in the image is for Linux.

Published binaries would save an adopter that. They need a CI job on a macOS runner, a signature or a note on Gatekeeper, and a decision about releases. The owner decides about them once somebody besides us installs keelboard. Decided since, but for the release itself: [0023](0023-ready-made-programs.md).

## Rejected

- **An exit code per refusal.** See above.
- **`already_settled` as a success after a lost reply.** Two sessions that write to the same record would both act.
- **Following the board's 25 s wait with a timer of the agent's.** Each round would cost it a call and its words.
- **The quiet time with `inbox` alone,** without a change to the board (#95). Any reply that holds an answer makes the page say "An agent fetched it". It would say so while no agent has it, and go on saying so if the command is killed.
- **The quiet time on the board,** as a parameter of `inbox`. A call waits 25 s at most, so the board would have to remember a wait between calls and after a restart.
- **The quiet time from the time in the answer** (`at`) for what is there at the start. It would save an agent up to that time once, and compare the clocks of two computers.
- **The token as an option or from standard input.** The first is public on the computer, the second is where the ask comes from.
- **Only a warning for a token file others can read.** An agent doesn't act on warnings.
- **An async client on tokio.** A command makes one call and ends. The MCP server can run a blocking call on a thread.
- **Sending files while reading them.** Memory would stay flat, but a second try could send other bytes than the first.
- **Finding the type in the file's first bytes.** The page goes by the declared type and never runs what it gets (0005), and the name is right nearly always.

## Failure and abuse cases

- A crash or kill mid-operation: the board has done all of a call or nothing. Files are saved beside their name first, so one that is there is whole.
- A concurrent or repeated call: see [What is sent again](#what-is-sent-again). A file that is written while it is read is refused: half a screenshot would go up as a whole one.
- A hostile or malformed input: a text from the board gets into no file name and reaches a terminal escaped. An id is checked before it goes into a query. Another program that has taken the board's port gets the token, as it would from `curl`; a program that can do that under the owner's user can read the token file too (0010).
- A resource exhausted: a push is in memory whole, at most the 953 MiB that any board takes. A reply is read up to 1 GiB, and its headers up to 64 KiB. A wait holds one connection.

## Compliance

`tests/cli.rs` runs the binary against a real board over a real socket, with a proxy in between that cuts replies, renames calls or answers by itself: a whole round, each exit code, a restart during a wait and during a quiet time, a whole sitting that is one wake, a cut reply for `push` and for `settle`, a token in each wrong state, escapes in every text, and a reader that is gone. The table of classes has a unit test with every code of 0014: **a new code of the board joins it.** A review refuses a token in a message, an argument or a `Debug`, and a text from the board that is printed without `client::text`.
