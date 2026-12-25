# keelboard

A self-contained escalation board for AI agents. One small container with a web page for the human and an append-only event log, all state on one volume. Agents reach it over HTTP, with a [command line](#command-line-for-agents) or through a [local MCP server](#mcp-server), both in the same binary.

New here? [`docs/README.md`](docs/README.md) explains the idea, the concepts and what is built so far.

It is the board half of [keelson](https://github.com/innovestrum/keelson): agents do the mechanical work and bring strategic calls to a human as asks with options and a recommendation. The first client is cruiso, whose `ask-board` skill runs on a claude.ai Artifact today ([ADR-0117](https://github.com/innovestrum/cruiso/blob/main/docs/v2/ADRs/0117-ask-board.md)).

## Status

Step 3 of the plan is done: keelboard's own asks go through keelboard. The store (asks, answers and the event log in SQLite, with the refusals ADR-0117 relies on, covered by contract tests) runs behind an HTTP server with a health route, in an Alpine container; a whole board can be exported and imported, it backs itself up every day, the owner signs in with a key and answers asks on the default page, and agents put up asks with their pictures and settle the answers with [a few calls](#calls-for-agents), over HTTP, [in a terminal](#command-line-for-agents) or [as MCP tools](#mcp-server). Next come a richer default page and waking agents. `cargo run --example demo` shows a board with sample asks.

## Develop

Rust 1.89 or newer (`rust-version` in `Cargo.toml`).

```sh
cargo test
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo deny check          # cargo install cargo-deny
cargo run --example demo                  # the page with sample asks: http://127.0.0.1:8080; prints the key to sign in with
KEELBOARD_DATA_DIR=/tmp/kb cargo run      # an empty board on the same address
KEELBOARD_DATA_DIR=/tmp/kb cargo run -- owner-key   # the key to sign in to it with
curl http://127.0.0.1:8080/healthz        # ok
```

The page's browser test needs Node 22 or newer and Chrome, so `cargo test` leaves it out; `CHROME` names another browser binary:

```sh
cargo test --test page -- --include-ignored
PAGE_CHECK=archive cargo test --test page -- --ignored   # only the checks with this in their name
```

The demo keeps its board in a temporary directory and deletes it at the end; `KEELBOARD_PORT` moves it off a taken port. `KEELBOARD_AUTO_SEND_SECS=20` shows in 20 seconds what the page otherwise does after 3 minutes.

Ctrl-C or SIGTERM stops the board: in-flight requests, and the store calls they started, get the drain time; then SQLite closes cleanly.

Working on keelboard, human or agent: [`AGENTS.md`](AGENTS.md) holds the rules, gates and the issue-driven loop; [`docs/roadmap.md`](docs/roadmap.md) the steps. Agent sessions in Claude Code pick up the skills and roles in `.claude/`; the engineering standards are in `AGENTS.md` §7.

## Container

Docker 25 or newer (or OrbStack) on the host; the image is Alpine with a static musl binary ([ADR-0002](docs/decisions/0002-alpine-runtime-image.md)).

```sh
docker build -t keelboard .
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 keelboard
curl http://127.0.0.1:8080/healthz        # ok; docker ps shows (healthy); the page is on http://127.0.0.1:8080
docker exec keelboard keelboard owner-key --copy | pbcopy   # the key to sign in with, on a Mac's clipboard; other systems: Keys
docker stop keelboard                     # SIGTERM: drains, closes SQLite, exits 0
.github/scripts/container_smoke.sh keelboard   # what CI checks; needs cargo too
```

Inside, the image sets `KEELBOARD_BIND=0.0.0.0` and `KEELBOARD_DATA_DIR=/data`; keep the bind at `0.0.0.0` (the `HEALTHCHECK` probes `127.0.0.1`) and publish on the host's `127.0.0.1` only, as above. It runs as UID 10001 with `/data` the only writable path (`SQLITE_TMPDIR=/data` too, so `--read-only` holds). A host directory instead of the named volume must be writable by that UID. `docker stop` waits 10 s before a kill: a `KEELBOARD_DRAIN_SECS` above 8 needs `docker stop -t` raised with it. One container per volume: two would be two writers on one SQLite file. To look at the data by hand, as the same UID so SQLite's `-wal` and `-shm` files stay the board's: `docker run --rm -it -v keelboard-data:/data alpine sh -c 'apk add -q sqlite su-exec && su-exec 10001 sqlite3 /data/board.db'`.

After a restart of the computer, start Docker or OrbStack, then run `docker start keelboard`.

A new container board is empty until an agent [puts up an ask](#calls-for-agents). To see one with sample asks, move the demo's board into a volume of its own. Leave the demo running in one terminal:

```sh
KEELBOARD_PORT=8099 cargo run --example demo
```

In another, once it says "One more ask is on the board":

```sh
KEELBOARD_DATA_DIR="$(ls -dt "${TMPDIR:-/tmp}"/keelboard-demo-* | head -1)" cargo run -- export /tmp/samples.keelboard &&
docker run --rm --read-only -v keelboard-samples:/data \
  -v /tmp/samples.keelboard:/board.keelboard:ro keelboard import /board.keelboard &&
docker run -d --name keelboard-samples --read-only -v keelboard-samples:/data -p 127.0.0.1:8081:8080 keelboard
```

The board is on http://127.0.0.1:8081, and `docker exec keelboard-samples keelboard owner-key --copy | pbcopy` copies the key for it: an export carries none. To remove it: `docker rm -f keelboard-samples && docker volume rm keelboard-samples && rm /tmp/samples.keelboard`.

## Configure

Environment only, parsed in `src/config.rs`; a bad value stops the start with a message naming the variable.

| Variable | Default | Meaning |
|---|---|---|
| `KEELBOARD_BIND` | `127.0.0.1` | IP address to listen on. In a container, `0.0.0.0`, with the port published on the host's loopback. |
| `KEELBOARD_PORT` | `8080` | TCP port; `0` takes a free one, named in the startup line. |
| `KEELBOARD_DATA_DIR` | `./data` | Created if missing; holds `board.db`, `blobs/`, `access.db` and `backups/`. In a container, `/data`. |
| `KEELBOARD_ALLOWED_HOSTS` | none | Comma-separated host names or IPs the board also answers to, e.g. a Tailscale name. `localhost`, `127.0.0.1` and `::1` always work. No ports, no wildcards. |
| `KEELBOARD_DRAIN_SECS` | `8` | How long a stop waits for in-flight requests and their store calls before cutting them. |
| `KEELBOARD_HEADER_TIMEOUT_SECS` | `30` | How long a connection may take to send a request head, the first one or the next on keep-alive; past it the connection is closed. From 1. |
| `KEELBOARD_MAX_CONNECTIONS` | `256` | Connections served at once. Past it the board stops accepting: new clients wait in the listen backlog until one closes instead of being refused; past the backlog (1024, or less if the OS clamps it) the OS drops or refuses them. From 1, but give it at least 2: an open board page holds one while it waits for changes, and its answer needs another. A waiting agent holds one too. |
| `KEELBOARD_WRITE_TIMEOUT_SECS` | `30` | How long a response may go unread (no byte taken by the client) before the connection is closed. From 1. |
| `KEELBOARD_BODY_TIMEOUT_SECS` | `30` | How long a client may take to send a whole request body before it gets `408`. From 1. A push with files has this long for its first line, for its turn and for the files, each. 64 MiB in 30 s are 18 Mbit/s. |
| `KEELBOARD_MAX_PUSH_MIB` | `64` | MiB the files of one push may take together, and so the largest file. The board takes in two such pushes at once, so give it about three times this in memory, and more if many clients open big files at once: each one is read whole. From 1 to 953. |
| `KEELBOARD_BLOB_QUOTA_MIB` | `1024` | MiB all blobs may take together. A new blob first evicts blobs no open ask or draft names, starting with the one that has been without an open ask for longest; blobs of open asks and drafts are never evicted, so when they leave no room the blob is refused. From 1. |
| `KEELBOARD_BACKUP_DIR` | `backups/` in the data directory | An existing directory for the board's own backups. The board doesn't create it: a missing one is a missing mount ([Back up and restore](#back-up-and-restore)). |
| `KEELBOARD_AUTO_SEND_SECS` | `180` | How long the owner has to be away before the page sends the prepared answers by itself, if they have switched that on. From 10. |
| `KEELBOARD_PROJECT_NAME` | none | The project's name, for the board page's header. |
| `KEELBOARD_LANGUAGE` | `en` | What the owner's page speaks: `en`, `uk` or `ru`. The texts of asks, and all that agents read, stay as they are. |
| `KEELBOARD_REF_LINKS` | none | Where the `refs` of an ask lead, by their name: `issue=https://tracker.example/issues/{}` turns `"refs": {"issue": "118"}` into a link on the owner's page. `http` or `https`, with one `{}` behind the host; a space between two links. A ref that is a web address itself needs none. |

Every request passes a Host and Origin check first: a `Host` not in the list above gets `421`, a browser `Origin` whose host isn't in it gets `403`. Clients that send no `Origin` (CLI, `wget`, MCP) pass.

## Back up and restore

**The board backs itself up:** once a day while something changes, and before an upgrade changes the database. Each backup stays for 7 days after the next one, and the newest always ([ADR-0013](docs/decisions/0013-backups.md)).

```sh
docker exec keelboard keelboard backups      # lists them; exit code 1 if something is wrong
```

By default they are in `backups/` on the board's own volume. That helps after a wrong deletion or a bad upgrade, but **they are lost together with the volume.** To keep them in a folder of your computer, make it once and start the board with it. If a container is there already, first `docker stop keelboard && docker rm keelboard`; its volume stays:

```sh
mkdir -p -m 700 ~/keelboard-backups          # on Linux also: sudo chown 10001 ~/keelboard-backups
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 \
  -v ~/keelboard-backups:/backups -e KEELBOARD_BACKUP_DIR=/backups keelboard
```

- Time Machine then copies them too, and only that survives a broken disk. On Linux the files belong to UID 10001, so you read them with `sudo`.
- On the board's own volume the backups take up to eleven times the space of the board. If they fill the disk, the board can't save either. A folder on another disk avoids that.
- If the folder isn't mounted, isn't writable or is full, the board works without new backups and says why in `docker logs keelboard` every hour. `keelboard backups` exits with 1 at once if the folder is missing, otherwise when a backup is two hours overdue. It also does when a file is missing or damaged on the board, and names a backup that still has it: you have a week. For an ask that has ended, a missing file is named only until the next start. The page tells the signed-in owner when backups have stopped, when the last good one was made and what to do. It stays silent while they work, and it doesn't mention a missing file.
- **A backup holds every text and picture, and isn't encrypted.** What has left the board, "Delete now" included, can stay in the backups for up to 8 more days. If no new backup can be made, or the board is stopped, the last one stays with all it has. Copies you made keep it as long as they exist.
- The board never removes a backup of another board, one from after the point it was restored to, or a file it can't read. `keelboard backups` names them; delete them yourself.

**To upgrade a container,** replace it on the same volume. An export by hand isn't needed: if the new build changes the database, it makes a backup first, and doesn't start if it can't.

```sh
docker build -t keelboard .
docker stop keelboard && docker rm keelboard                     # the volume stays
```

Then run the `docker run` from above again, with every `-v` and `-e` you use: a new container knows none of the old one's settings.

**A board from before sign-in starts closed.** Its asks are kept. Make a key ([Keys](#keys)) and sign in.

**To go back to an older build,** import a backup from before the upgrade into a fresh volume, with that build's image: it refuses a newer one. Don't go back to a build from before sign-in: it ignores the keys, and anybody who reaches the port can read and answer.

**To restore,** pick the newest file and import it into a fresh volume. The old volume stays as it is:

```sh
docker run --rm -v keelboard-data:/old:ro --entrypoint ls keelboard /old/backups      # works without a running board
docker stop keelboard && docker rm keelboard
docker run --rm --read-only -v keelboard-restored:/data -v keelboard-data:/old:ro \
  keelboard import /old/backups/board-20261222T101500Z.keelboard
```

With a folder of your own: `ls ~/keelboard-backups`, and `-v ~/keelboard-backups:/old:ro keelboard import /old/board-….keelboard`. Then start the board as before, with `-v keelboard-restored:/data`. What happened after the backup is missing. The board has no keys and starts closed: [make new ones](#keys), the owner's and one per role.

### By hand

An export is the same file, made when you say so and never removed by the board. In a container, while it runs:

```sh
docker exec keelboard keelboard export /data/board.keelboard     # on the volume, or in /backups if that is mounted
docker cp keelboard:/data/board.keelboard .
docker exec keelboard rm /data/board.keelboard                   # frees the volume and the name for the next export
docker run --rm --read-only -v keelboard-restored:/data \
  -v "$PWD/board.keelboard:/board.keelboard:ro" keelboard import /board.keelboard
```

Import with `docker run`, not with a binary on the host: on a Mac the containers run in a VM, and an import on the host can't see that a server in there uses the same directory.

Without a container:

```sh
KEELBOARD_DATA_DIR=/tmp/kb cargo run -- export board.keelboard        # the server may be running
KEELBOARD_DATA_DIR=/tmp/kb-new cargo run -- import board.keelboard    # an empty data dir
```

An export is one file with every ask, answer, event and blob, a consistent moment of a live board ([ADR-0006](docs/decisions/0006-export-archive-format.md)). It isn't encrypted: keep it as private as the board. It keeps the texts of asks that are deleted from the board later. An existing file is never overwritten, and a blob missing or damaged on the volume is named on stderr and left out, with exit code 0.

An import restores them with their ids, and agents' cursors go on from the same `seq`. It is refused on a data dir that isn't empty or that a server uses, for an archive from a newer schema, and when the blobs exceed `KEELBOARD_BLOB_QUOTA_MIB`. A failed import leaves the data dir empty. After a killed one the server refuses to start there: run the import again, or empty the directory.

Exit codes of the board's own commands: 0 done, 1 refused or failed, 2 a bad command line. Without arguments the binary serves the board.

## Keys

**A new board is closed until you make the owner's key.** Run the first command, paste the key on the page, and save it in a password manager. The browser then stays signed in until 30 days pass without use.

```sh
docker exec keelboard keelboard owner-key --copy | pbcopy    # makes the owner's key and copies it
docker exec -it keelboard keelboard owner-key        # or shows it once, only on a terminal: for one without a clipboard
(umask 077 && docker exec keelboard keelboard role-token engineering > ~/engineering.new) &&
  mv ~/engineering.new ~/engineering.token           # a refused command leaves the old file
docker exec keelboard keelboard roles                # the roles that have a token
docker exec keelboard keelboard revoke engineering
```

- A new key or token ends the one before it at once, and a new owner's key signs every browser out. The board keeps only their hashes, so it can't show one again. Lost the key? Make a new one.
- **Another device:** press "Add a device" under the list of asks (at the end of the page in a narrow window), and scan the QR code or open the link on that device. It works once, for 5 minutes. The other device has to reach the board at the address you opened it at: on `127.0.0.1` only this computer does, so there the page shows only a link, for another browser. For a board behind a proxy or a tunnel, put its name into `KEELBOARD_ALLOWED_HOSTS`.
- Every signed-in browser tells you of a new sign-in until you press "It was me" there. If it wasn't you, make a new owner's key: "Sign out everywhere" alone doesn't stop somebody who has the key. Do the same if you find yourself signed out everywhere and didn't do it: then no browser is left to tell you.
- A role token opens the [calls for agents](#calls-for-agents) and nothing of the owner's. The owner's key and sign-in don't open those calls.
- `http://127.0.0.1:8080` and `http://localhost:8080` are two addresses to a browser, so each needs its own sign-in.
- `pbcopy` is for macOS. On Linux it is `wl-copy` (Wayland, package `wl-clipboard`) or `xclip -sel clip` (X11), on Windows `clip`, in PowerShell and in the Command Prompt. The page shows the command for your system. The Windows one hasn't been tried yet.
- Run `owner-key` in your own terminal, not through an agent: whoever sees the key can answer as you.
- **Don't forget the `| pbcopy`.** Without it `docker exec` prints the key, and the board can't tell. If that happens, run the whole command again: the printed key then stops working.
- No `-t` with `--copy`: Docker then makes a terminal, and instead of a key the clipboard gets the refusal.
- Any program that runs as your user can read the clipboard. Copy something else once the key is in your password manager.
- No `-t` for `role-token`: with it Docker ends the line with a carriage return, and the file has it too.
- The keys are in `access.db` in the data directory, not in an export. A restored board has none and starts closed.
- On a Mac, run these commands with `docker exec` and not with a program on the host, as with an import. The [agents' commands](#command-line-for-agents) are the ones for the host.

What a key stops and what it doesn't: [ADR-0011](docs/decisions/0011-keys-and-sign-in.md).

## Command line for agents

The [calls](#calls-for-agents) as commands, on the computer where the agent works. The board can run in its container on the same computer. `keelboard --help` is all an agent needs to read ([ADR-0015](docs/decisions/0015-command-line-for-agents.md)).

**Install it.** On a Mac, build it from source with Rust 1.89 or newer and Apple's command line tools (`xcode-select --install`). There is no ready-made Mac program yet:

```sh
cargo install --git https://github.com/innovestrum/keelboard --locked
```

On Linux the same command works, or copy the program out of the image, for the same kind of processor: `docker cp keelboard:/usr/local/bin/keelboard ~/.local/bin/`.

**Tell it where the token is.** Make the token as in [Keys](#keys), then:

```sh
export KEELBOARD_TOKEN_FILE=~/engineering.token
```

| Variable | Default | Meaning |
|---|---|---|
| `KEELBOARD_TOKEN_FILE` | none | The file with the role's token. Refused if other users can open it: `chmod 600`. |
| `KEELBOARD_TOKEN` | none | The token itself, where a file isn't possible. Set one of the two. |
| `KEELBOARD_URL` | `http://127.0.0.1:8080` | The board. Only `localhost`, `127.0.0.1` or `[::1]`: over plain `http` to another computer anybody on the way could read the token, and `https` comes with hosting. |

**One round:**

```sh
cat > ask.json <<'EOF'
{"title": "The checkout button", "question": "Does the new one go live?",
 "options": [{"key": "a", "label": "Yes"}, {"key": "b", "label": "No, keep the old one"}],
 "template": "compare",
 "data": {"pairs": [{"before": {"path": "before.png"}, "after": {"path": "after.png"}}], "options": ["b", "a"]}}
EOF
keelboard push checkout-look ask.json        # {"id":"checkout-look","long":[],"state":"open","version":1}
keelboard inbox --wait 8h                    # ends when the owner has answered, and prints the answer
echo "The new button goes live." >> decisions.md
keelboard settle checkout-look --answer 1 --record decisions.md
```

- **`path` is a file on this computer.** Its type comes from its name; `"type": "audio/webm"` beside `path` says otherwise. In the ask's `data`, `{"path": "rows.json"}` sends a file too and becomes its address. The ask and its files go up together or not at all.
- **`template`** in the ask says how its `data` is drawn, and the owner can choose in it. `dataLacks` in the reply names what is missing. Agents [save templates of their own](#templates-that-agents-write); three are there from the start:
  - **`compare`** is for "does the change go live?", as above. The two pictures change places on the same spot at a click or a key. They also stand side by side, and open in the full window. `options` puts a button for each option below them. There can be several pairs, each with a `caption`. Without `before` it shows the one picture as new.
  - **`gallery`** is for "which one?" among pictures, clips or sounds: `{"items": [{"file": {"path": "a.png"}, "caption": "With a photo", "option": "a"}]}`. `caption` and `option` can be left out. One picture is large and the others stand in a row with it, where the window has the most room; none is drawn larger than its own pixels, so send screenshots in full size.
  - **`table`** is for a decision by numbers: `{"head": ["Who pays", "Left for us"], "rows": [["The customer", "86,400"], ["The shop", "78,000"]], "options": ["a", "b"]}`, one option's key for each row; `caption` and `note` may be there too.
- **`files`** needs no template: `"files": [{"name": "The new page", "path": "new.png"}]`. The page shows pictures, clips and sounds as a `gallery` without options, and any other file as a download.
- **What a template adds** comes back in the answer: `words` that the owner has read, and `data` for the agent; the three above only choose. If a template fails on the owner's page, `inbox` has `problems`, with the reason and the line. The owner can answer all the same.
- **A draft** is `push … --draft`. Another role reads it with `mine checkout-look --files review/`, which saves the pictures there, and `push checkout-look --publish --version 1` puts it before the owner.
- **`inbox --wait`** is for the background: whoever runs it is told when it ends. While it runs, the owner's page says that an agent is listening. It ends at once if there is something to settle already, and it waits on while the board restarts.
- **`--quiet 60s`** beside it, `inbox --wait 8h --quiet 60s`, lets the owner finish: the wait then ends once something is there and the owner has done nothing new for 60 s. Several answers in a row are one wake, and an answer that was changed meanwhile comes as it is at the end. `--wait` stays the limit. Until the end the page doesn't say that an agent has fetched the answers. Without `--quiet` the first answer ends the wait. It needs a board of the same version or newer.
- **Each command prints one line of JSON,** a refusal too, with its `code`. Notes go to standard error. The exit code says what to do next:

| Exit code | Means |
|---|---|
| 0 | Done. For `--wait`: there is something new |
| 1 | The board or this computer failed |
| 2 | The command, the ask or a file is wrong |
| 3 | Refused as things stand: read `code`, and `answer` if it is there |
| 4 | No reply, or the board is busy: the same command again, later |
| 5 | The token, the address or the board's version is wrong, or this isn't allowed: that takes a person |
| 6 | `--wait`: the time is over, nothing new |

### Templates that agents write

When no template fits a question, the agent writes the form that the question needs, and every later session uses it by its name ([ADR-0017](docs/decisions/0017-templates.md)):

```sh
keelboard template guide                             # how to write one: 5 KB of text, the only command that prints no JSON
keelboard template try seats.html --data ask.json    # {"open":"seats.try.html"}
keelboard template save seats seats.html             # {"name":"seats","version":1}
keelboard template list                              # each with what it is for and an example of its data
keelboard push hall-friday ask.json                  # "template": "seats", "data": {…} in the ask
```

- **A template is one HTML file** with its own CSS and JS, up to 1 MiB. Its `<title>` says what it is for, and `<script type="application/json" id="example">` shows its `data`. It runs in a sandboxed frame and loads nothing from the internet.
- **`guide` and `try` need no board and no token.** `try` writes one file that works in any browser. A bar in it shows what would be sent and what is refused, and plays the owner: another option, words taken away, the ask opened again or corrected. For a real correction `ask.json` is a list of two asks, before and after. It never reads a file that the template's own example names. The file runs the template's code without the board's headers, so try another agent's template only with data that may be seen.
- **Every role may replace or remove a template,** and the event log says who did. Nothing brings the old file back once no ask or answer needs it: save it again. To replace one, `save` takes `--version` with the version that is there; without it, another file under a used name is refused. The three that are built in are version 0.
- **An ask keeps the version it was pushed with,** also after the template is changed or removed. To show an open ask with a mended template, push it again with `--version`. `template read seats --version 1` gives an older one while an ask or a sent answer on the board has it. What the owner has marked and not sent doesn't keep it.
- **`template read table --out mine.html`** is a way to start from one of ours. It writes over no file that has something else in it, and only one whose name ends in `.html`.

The other commands in `--help`, such as `role-token` and `export`, are for the board itself and run where it runs: in a container, `docker exec keelboard keelboard roles`. Without a command the program serves a board.

## MCP server

The same calls as tools, for Claude Code and other MCP clients ([ADR-0016](docs/decisions/0016-mcp-server.md)). `keelboard mcp` runs on the computer where the agent works. The client starts it, not you. [Install the program](#command-line-for-agents) and [make a token](#keys) first.

**Claude Code, for you in one project.** Put the settings into the project's `.claude/settings.local.json`, which git should ignore. Then the server has them, and the agent's shell too:

```json
{"env": {"KEELBOARD_TOKEN_FILE": "/Users/me/engineering.token"}}
```

```sh
claude mcp add keelboard -- keelboard mcp
claude mcp list                              # keelboard: … ✔ Connected
```

"Connected" says that the server runs, not that the token is right: ask the agent to read the inbox. With the settings only in the server, `claude mcp add keelboard --env KEELBOARD_TOKEN_FILE=/Users/me/engineering.token -- keelboard mcp`, the tools work and the wait in the background, below, doesn't.

**For everybody in a project,** `.mcp.json` in its root. It holds no token and no path, because each person has their own in `.claude/settings.local.json`:

```json
{"mcpServers": {"keelboard": {"command": "keelboard", "args": ["mcp"]}}}
```

Another client gets the same command, `keelboard mcp`, and the variable `KEELBOARD_TOKEN_FILE`. Use the full path of the program if the client doesn't find it. Only Claude Code has been tried.

| Tool | Arguments |
|---|---|
| `push` | `id` and `ask`; `version` corrects one; `publish: true` with `version` puts a reviewed draft up |
| `inbox` | none, or `waitSeconds` up to 50, and `since` |
| `settle` | `id`, and `answerVersion` or `removed: true`; `record` |
| `withdraw` | `id`, `version`, `reason` |
| `mine` | none, or `id`, and `dir` to save its files in |
| `template` | `action`: `list` and `guide` take nothing more; `try` takes `path`, and `ask`, the file of one; `save` takes `name`, `path`, and `version` to replace; `read` takes `name`, and `path` to save it as and `version`; `remove` takes `name` and `version` |

- **Paths are absolute:** `path` of a file in an ask or of a template, `ask` and `dir`. The server may run in another directory than the agent.
- **`push` can send any file that you can read** to the board, except one with a whole key of the board's in plain text. One that was packed or split first goes through. Rules in the client that keep an agent from reading a file don't apply to it. Let the client ask you before a `push` if that matters.
- **A refusal is an error with JSON:** `code`, `message`, what it brings, such as the new `answer`, and in `next` what to do.
- **To wait for hours,** the agent runs `keelboard inbox --wait 8h` in the background. Claude Code tells it when that ends. Allow it with `Bash(keelboard inbox:*)`.
- **Without a token or a board** the server starts all the same, and each tool says what is missing. A new token in the same file counts at once; a changed variable needs a new session.

## HTTP

| Route | Answer |
|---|---|
| `GET /healthz` | `200 ok` once SQLite answers, `503` otherwise. For the container `HEALTHCHECK`: `wget -qO- http://127.0.0.1:8080/healthz`. |
| `GET /_blob/{id}` | For the signed-in owner. The blob an ask names, `404` if unknown, rotated out or gone with its ask; the board also clears files over 7 days old that no ask names, once an hour. With `Range: bytes=…`, one part of it: `206`, or `416` outside the file; several ranges get the whole file. Served as stored: png, jpeg, gif, webp, webm/mp4/ogg/mpeg/wav audio and webm/mp4 video inline; anything else, SVG and HTML included, as an `application/octet-stream` download. Always `nosniff` and a sandboxing CSP ([ADR-0005](docs/decisions/0005-blob-storage-and-rotation.md)). |
| `GET /`, `/board.css` and the scripts `index.html` names | The owner's page, built into the binary. Open to anybody: it has the sign-in form and no board data. It loads nothing from another address, and its policy allows no inline script and no frame around it. |
| `GET /api/sign-in` | Whether the board has an owner's key. Open to anybody. |
| `POST /api/sign-in` | `{"key"}`, the owner's key, or `{"code"}`, a device code. Gives the browser its sign-in, and a cookie that opens files only. |
| `POST /api/sign-out` | `{"everywhere"}`: `false` ends this browser's sign-in, `true` every one. `204`. |
| `POST /api/device-code` | `{}`. A code that signs one other device in, once, for 5 minutes. |
| `POST /api/sign-ins/seen` | `{"made"}`: how many sign-ins the notice told of. `204`. |
| `GET /api/board` | The open asks, and those that have ended until they leave the board: 7 days, or until an agent has seen a removal and 7 days more ([ADR-0012](docs/decisions/0012-how-an-ask-ends.md)), with their answers, as JSON with a `cursor`. With `?since=<cursor>` it waits up to 25 s until the board has changed; `&signIns=<made>&beside=<count>` after it, both from the last reply, ends the wait also at a new sign-in, or when backups stop or an agent begins or stops to listen. |
| `POST /api/answers` | Saves all that the owner has prepared in one write, `{"answers": {"<id>": {…}}}`, each as in the next line. Replies with the `saved` and the `refused` ones by id; a refused one holds up no other. |
| `POST /api/asks/{id}/answer` | Saves one answer, `{"choice", "note", "for", "askVersion"}`; `for` is the ask's `createdAt`, `askVersion` its `version` as the board gave it. `409 ask_corrected` if the agent has changed the ask since. What a template made goes along as `words`, `data`, `wordsFor`, `template` and `madeFor` ([ADR-0017](docs/decisions/0017-templates.md)). |
| `POST /api/asks/{id}/problem` | Tells the ask's agent what went wrong in its template, `{"for", "askVersion", "problem": {"what", "line", "when"}}`. |
| `POST /api/asks/{id}/frame` | `{"for", "askVersion"}`. Gives the address at which the ask's template runs, `{"url": "/_frame/<key>/", "ours"}`; `ours` if it is one of the three built in, and never for a file that an agent has saved, whatever its name. With `"files": true` the ask's `files` are shown there, as a gallery. |
| `GET /_frame/{key}/` and `/_frame/{key}/{id}` | The template of one ask, for a sandboxed frame, and the files its `data` names. The key is the check: it takes no sign-in, and ends with the one it was made by. |
| `POST /api/asks/{id}/remove` | Takes an open ask off the board, `{"for"}`. `204`. |
| `POST /api/asks/{id}/reopen` | Opens a settled ask for a new answer, `{"endedAt"}`: its `settledAt`. `204`. |
| `POST /api/asks/delete` | Deletes asks that have ended, `{"asks": {"<id>": "<endedAt>"}}`. Replies with those it `kept`, because they no longer have that end. |

These `/api` routes are the board page's. [ADR-0009](docs/decisions/0009-default-page-and-api.md) has the exact shapes and every refusal's status and `code`. All but `sign-in` take only the signed-in owner, `Authorization: Bearer <sign-in>`: without one it is `401 signed_out`, with a role token `403 not_owner`. A program that runs as your user, or can use Docker, can still get around that ([ADR-0011](docs/decisions/0011-keys-and-sign-in.md)).

### Calls for agents

With a role token, `Authorization: Bearer kbr_…`. The token says which role it is.

| Route | Answer |
|---|---|
| `POST /api/agent/push` | `{"id", "ask"}` puts up an ask, or with `"status": "draft"` in it a draft; with `"version"` it corrects one. `{"id", "version", "publish": true}` puts a draft up. The board fills in `role`, `status` and `createdAt`. `dataLacks` in the reply names what the ask's template needs and `data` doesn't have. Files come [in the same request](#an-ask-with-pictures). |
| `GET /api/agent/inbox` | The answers, removals and reopened asks this role hasn't settled, with a `cursor`. An ask whose template failed on the owner's page has `problems`; without an answer its `kind` is `problem`, and there is nothing to settle. With `?since=<cursor>` it waits up to 25 s for the owner to do something. |
| `GET /api/agent/inbox/peek` | The same wait, for a client that lets the owner finish first: only the `cursor`, how much there is `toSettle` and whether there are `newProblems`. The page doesn't count an answer as fetched for it. |
| `POST /api/agent/settle` | `{"id", "answerVersion", "record"}` locks the answer; `record` says where the decision is written down. Without `answerVersion` it acknowledges a removal. |
| `POST /api/agent/withdraw` | `{"id", "version", "reason"}` takes an ask back. |
| `GET /api/agent/mine` | The role's asks and where each one stands. With `?id=<id>`, one ask with its texts: an own one, or a draft of another role to review. With `&file=<the 32 digits of its url>` after that, a file which that ask names. |
| `GET /api/agent/template` | The templates that an ask can name, each with its `version`, what it is `about` and an `example` of its `data`. With `?name=<name>`, the file of one as `html`, and with `&version=<n>` after that an older one. |
| `POST /api/agent/template` | `{"name", "html"}` saves a template, up to 1 MiB; with `"version"` it replaces the one at that version. The same file again changes nothing. |
| `POST /api/agent/template/remove` | `{"name", "version"}`. No new ask can name it; those that are up keep it. |

```sh
auth="Authorization: Bearer $(cat ~/engineering.token)"       # from Keys, above
curl -H "$auth" --json '{"id":"guest-orders","ask":{"title":"Guest orders","question":"Do we keep them?","options":[{"key":"a","label":"Keep"},{"key":"b","label":"Remove"}]}}' \
  http://127.0.0.1:8080/api/agent/push
curl -H "$auth" 'http://127.0.0.1:8080/api/agent/inbox?since=0'     # answer it on the page meanwhile
curl -H "$auth" --json '{"id":"guest-orders","answerVersion":1,"record":"docs/decisions/12.md"}' \
  http://127.0.0.1:8080/api/agent/settle
```

Write the decision down first, then settle, then act on it. [ADR-0014](docs/decisions/0014-agent-calls.md) has the replies, and for every refusal its `code` and what to do about it.

#### An ask with pictures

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

## Layout

- `schema/question.schema.json`: the ask format, keelboard's own: five required fields, a few optional ones, `refs` that come back with the answer, and a free `data` field ([ADR-0008](docs/decisions/0008-ask-format.md)).
- `src/store.rs`: the event log and its `asks` and `answers` projections, one transaction per write; `src/store/ending.rs`: how an ask ends, and the seven days after; `src/store/drafts.rs`: drafts, and asks that replace an older one ([ADR-0012](docs/decisions/0012-how-an-ask-ends.md)); `src/store/lengths.rs`: how long a text may be; `src/store/agents.rs`: what a role may read, and which files its asks may name; `src/store/files.rs`: files that come with a push, stored with it or not at all; `src/store/answers.rs`: one answer, with what a template made for it; `src/store/problems.rs`: what went wrong in templates.
- `src/templates.rs`: keelboard's own templates, and what an ask's `data` lacks for one; `src/templates/`: their files; `file.rs`: what is read of a template's file; `document.rs`: what stands before its first line; `guide.txt`: how to write one. Those that agents save are in `src/store/templates.rs` ([ADR-0017](docs/decisions/0017-templates.md)).
- `src/blobs.rs`: attachments as files beside the database, and which one rotation removes; `src/http/range.rs`: the part of one that a player asks for ([ADR-0005](docs/decisions/0005-blob-storage-and-rotation.md)).
- `src/archive.rs`: export and import, a whole board in one file ([ADR-0006](docs/decisions/0006-export-archive-format.md)); `src/data_dir.rs`: the lock that keeps an import and a server off the same data dir.
- `src/backup.rs`: the backups the board makes by itself: when, which ones go, and whether they are late; `src/backup/health.rs`: what the page is told of them ([ADR-0013](docs/decisions/0013-backups.md)).
- `src/cli.rs`: the command line: `export`, `import`, `backups`, the commands for keys or, with no arguments, the server; `src/cli/agent.rs`: the agents' commands; `src/cli/template.rs`: those for templates.
- `src/client.rs`: the agents' calls from the agent's side, for the commands and the MCP server ([ADR-0015](docs/decisions/0015-command-line-for-agents.md)); `src/client/http.rs`: one request on one connection, and where TLS will go in; `src/client/files.rs`: the files of a push; `src/client/trial.rs`, `src/client/trial/`: the page that `template try` writes; `src/client/text.rs`: text on its way to a terminal; `src/config/client.rs`: the board's address and the token.
- `src/mcp.rs`: the MCP server: its loop and the calls that are running; `src/mcp/protocol.rs`: messages and versions; `src/mcp/tools.rs`, `src/mcp/tools.json`: the tools and their texts ([ADR-0016](docs/decisions/0016-mcp-server.md)).
- `src/access.rs`: the owner's key, the sign-ins and the role tokens, as hashes in their own file; `src/access/devices.rs`: the code for another device, and what the notice counts ([ADR-0011](docs/decisions/0011-keys-and-sign-in.md)).
- `src/page.rs`, `src/page/`: the owner's page, plain HTML, CSS and JavaScript with no build step, and the policy it is served with; `src/page/board.js`: the open asks, `card.js`: one of them, `sending.js`: the button for all that is prepared, `stage.js`: the frame of a template, `press.js`: whether the owner has pressed something in it, `made.js`: what a template adds to an answer, `frame.js`: what runs in the frame before the template, `parts.js`: the parts for pictures, clips and sounds that it can use, `archive.js`: those that have ended, `texts.js`: how texts of agents are shown, `qr.js`: the QR code.
- `src/api.rs`: what the board page calls: reading, waiting for changes, answering, removing; `src/api/agent.rs`: the agents' calls ([ADR-0014](docs/decisions/0014-agent-calls.md)); `src/api/template.rs`: the one for templates; `src/api/upload.rs`: how a push with files is read; `src/api/frame.rs`: the frame of a template, its key and its headers; `src/api/refusal.rs`: every refusal's status and code; `src/api/door.rs`: the check that lets only the signed-in owner, or a role's token, through; `src/api/sign_in.rs`: signing in and out ([ADR-0009](docs/decisions/0009-default-page-and-api.md)).
- `src/config.rs`, `src/http.rs`, `src/server.rs`: the environment, the routes behind the Host/Origin guard, and the start/drain/close lifecycle, on the accept loop in `src/server/accept.rs` until axum 0.9 ([ADR-0004](docs/decisions/0004-axum-tokio-http-server.md)).
- `tests/contract.rs`: what a client relies on, the refusals and the ask format; `tests/server.rs`: the guard and the stop lifecycle over real sockets; `tests/api.rs`: the page's routes and each of their refusals; `tests/agent.rs`: the same for the agents' calls; `tests/door.rs`: every route with every kind of key, and keys that end meanwhile; `tests/frame.rs`: what the key of a template's frame opens, and what ends it; `tests/page.rs`, `tests/page/`: the page in a real Chrome; `tests/try.rs`, `tests/try/`: the file of `template try`, in the same; `tests/archive.rs`: the export and import round trip, hostile archives, killed imports, and the restore of a backup a running board made by itself; `tests/access.rs`: the commands for keys, beside a running server; `tests/cli.rs`: the agents' commands against a real board, and with a proxy in between that cuts replies; `tests/mcp.rs`: the MCP server over pipes, in the same way.
- `examples/demo.rs`: a board with sample asks, to try the page.
- `Dockerfile`, `.github/scripts/container_smoke.sh`: the image and its CI smoke test.
- `docs/decisions/`: why things are the way they are.
- `docs/roadmap.md`: the steps and their exit criteria.
- `.claude/`, `AGENTS.md`: the agent harness, ported from cruiso through [keelson](https://github.com/innovestrum/keelson).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in keelboard by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
