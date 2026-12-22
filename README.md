# keelboard

A self-contained escalation board for AI agents. One small container with a web page for the human and an append-only event log, all state on one volume. Agents will reach it through a command line and a local MCP server in the same binary (planned).

New here? [`docs/README.md`](docs/README.md) explains the idea, the concepts and what is built so far.

It is the board half of [keelson](https://github.com/innovestrum/keelson): agents do the mechanical work and bring strategic calls to a human as asks with options and a recommendation. The first client is cruiso, whose `ask-board` skill runs on a claude.ai Artifact today ([ADR-0117](https://github.com/innovestrum/cruiso/blob/main/docs/v2/ADRs/0117-ask-board.md)).

## Status

Step 2 of the plan, the container, is done; step 3 is open. The store (asks, answers and the event log in SQLite, with the refusals ADR-0117 relies on, covered by contract tests) runs behind an HTTP server with a health route, in an Alpine container; a whole board can be exported and imported, and the owner signs in with a key and answers asks on the default page. Step 3 goes on with the agents' calls (MCP and CLI); after it come a richer default page and waking agents. Until the MCP server, only a program that uses the crate can put up an ask; `cargo run --example demo` is one.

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
```

The demo keeps its board in a temporary directory and deletes it at the end; `KEELBOARD_PORT` moves it off a taken port.

Ctrl-C or SIGTERM stops the board: in-flight requests, and the store calls they started, get the drain time; then SQLite closes cleanly.

Working on keelboard, human or agent: [`AGENTS.md`](AGENTS.md) holds the rules, gates and the issue-driven loop; [`docs/roadmap.md`](docs/roadmap.md) the steps. Agent sessions in Claude Code pick up the skills and roles in `.claude/`; the engineering standards are in `AGENTS.md` §7.

## Container

Docker 25 or newer (or OrbStack) on the host; the image is Alpine with a static musl binary ([ADR-0002](docs/decisions/0002-alpine-runtime-image.md)).

```sh
docker build -t keelboard .
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 keelboard
curl http://127.0.0.1:8080/healthz        # ok; docker ps shows (healthy); the page is on http://127.0.0.1:8080
docker exec -it keelboard keelboard owner-key   # shows the key to sign in with, once: save it in a password manager
docker stop keelboard                     # SIGTERM: drains, closes SQLite, exits 0
.github/scripts/container_smoke.sh keelboard   # what CI checks; needs cargo too
```

Inside, the image sets `KEELBOARD_BIND=0.0.0.0` and `KEELBOARD_DATA_DIR=/data`; keep the bind at `0.0.0.0` (the `HEALTHCHECK` probes `127.0.0.1`) and publish on the host's `127.0.0.1` only, as above. It runs as UID 10001 with `/data` the only writable path (`SQLITE_TMPDIR=/data` too, so `--read-only` holds). A host directory instead of the named volume must be writable by that UID. `docker stop` waits 10 s before a kill: a `KEELBOARD_DRAIN_SECS` above 8 needs `docker stop -t` raised with it. One container per volume: two would be two writers on one SQLite file. To look at the data by hand, as the same UID so SQLite's `-wal` and `-shm` files stay the board's: `docker run --rm -it -v keelboard-data:/data alpine sh -c 'apk add -q sqlite su-exec && su-exec 10001 sqlite3 /data/board.db'`.

After a restart of the computer, start Docker or OrbStack, then run `docker start keelboard`.

A new container board is empty, and agents can't push asks to it until step 3. To see one with sample asks, move the demo's board into a volume of its own. Leave the demo running in one terminal:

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

The board is on http://127.0.0.1:8081, and `docker exec -it keelboard-samples keelboard owner-key` shows the key for it: an export carries none. To remove it: `docker rm -f keelboard-samples && docker volume rm keelboard-samples && rm /tmp/samples.keelboard`.

## Configure

Environment only, parsed in `src/config.rs`; a bad value stops the start with a message naming the variable.

| Variable | Default | Meaning |
|---|---|---|
| `KEELBOARD_BIND` | `127.0.0.1` | IP address to listen on. In a container, `0.0.0.0`, with the port published on the host's loopback. |
| `KEELBOARD_PORT` | `8080` | TCP port; `0` takes a free one, named in the startup line. |
| `KEELBOARD_DATA_DIR` | `./data` | Created if missing; holds `board.db`, `blobs/` and `access.db`. In a container, `/data`. |
| `KEELBOARD_ALLOWED_HOSTS` | none | Comma-separated host names or IPs the board also answers to, e.g. a Tailscale name. `localhost`, `127.0.0.1` and `::1` always work. No ports, no wildcards. |
| `KEELBOARD_DRAIN_SECS` | `8` | How long a stop waits for in-flight requests and their store calls before cutting them. |
| `KEELBOARD_HEADER_TIMEOUT_SECS` | `30` | How long a connection may take to send a request head, the first one or the next on keep-alive; past it the connection is closed. From 1. |
| `KEELBOARD_MAX_CONNECTIONS` | `256` | Connections served at once. Past it the board stops accepting: new clients wait in the listen backlog until one closes instead of being refused; past the backlog (1024, or less if the OS clamps it) the OS drops or refuses them. From 1, but give it at least 2: an open board page holds one while it waits for changes, and its answer needs another. |
| `KEELBOARD_WRITE_TIMEOUT_SECS` | `30` | How long a response may go unread (no byte taken by the client) before the connection is closed. From 1. |
| `KEELBOARD_BODY_TIMEOUT_SECS` | `30` | How long a client may take to send a whole request body before it gets `408`. From 1. |
| `KEELBOARD_BLOB_QUOTA_MIB` | `1024` | MiB all blobs may take together. A new blob first evicts blobs no open ask or draft names, starting with the one that has been without an open ask for longest; blobs of open asks and drafts are never evicted, so when they leave no room the blob is refused. From 1. |
| `KEELBOARD_PROJECT_NAME` | none | The project's name, for the board page's header. |

Every request passes a Host and Origin check first: a `Host` not in the list above gets `421`, a browser `Origin` whose host isn't in it gets `403`. Clients that send no `Origin` (CLI, `wget`, MCP) pass.

## Back up and restore

Export before every upgrade: a newer build migrates the database when it starts, and an older build then refuses it.

To upgrade a container, take the backup below, then replace the container on the same volume:

```sh
docker build -t keelboard .
docker stop keelboard && docker rm keelboard                     # the volume stays
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 keelboard
```

**A board from before sign-in starts closed.** Its asks are kept. Make a key ([Keys](#keys)) and sign in. Don't go back to a build from before sign-in: it ignores the keys, and where it still opens the database, anybody who reaches the port can read and answer.

In a container, back up while it runs:

```sh
docker exec keelboard keelboard export /data/board.keelboard     # /data: the only path it can write
docker cp keelboard:/data/board.keelboard .
docker exec keelboard rm /data/board.keelboard                   # frees the volume and the name for the next export
```

Restore into a fresh volume, then start the server on it as in [Container](#container), with `-v keelboard-restored:/data`. The old container holds the name and the port, so first `docker stop keelboard && docker rm keelboard`; its volume stays:

```sh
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

Exit codes: 0 done, 1 refused or failed, 2 a bad command line. Without arguments the binary serves the board.

## Keys

**A new board is closed until you make the owner's key.** Run the first command, save the key in a password manager, and paste it on the page. The browser then stays signed in until 30 days pass without use.

```sh
docker exec -it keelboard keelboard owner-key        # shows the owner's key once; only on a terminal
(umask 077 && docker exec keelboard keelboard role-token engineering > ~/engineering.new) &&
  mv ~/engineering.new ~/engineering.token           # a refused command leaves the old file
docker exec keelboard keelboard roles                # the roles that have a token
docker exec keelboard keelboard revoke engineering
```

- A new key or token ends the one before it at once, and a new owner's key signs every browser out. The board keeps only their hashes, so it can't show one again. Lost the key? Make a new one.
- The page shows how many browsers are signed in. If one isn't yours, make a new owner's key: "Sign out everywhere" alone doesn't stop somebody who has the key.
- A role token doesn't open the owner's page or its routes. The agents' own routes come with [#63](https://github.com/innovestrum/keelboard/issues/63).
- `http://127.0.0.1:8080` and `http://localhost:8080` are two addresses to a browser, so each needs its own sign-in.
- Run `owner-key` in your own terminal, not through an agent: whoever sees the key can answer as you.
- No `-t` for `role-token`: with it Docker ends the line with a carriage return, and the file has it too.
- The keys are in `access.db` in the data directory, not in an export. A restored board has none and starts closed.
- On a Mac, use `docker exec` and not a binary on the host, as with an import.

What a key stops and what it doesn't: [ADR-0011](docs/decisions/0011-keys-and-sign-in.md).

## HTTP

| Route | Answer |
|---|---|
| `GET /healthz` | `200 ok` once SQLite answers, `503` otherwise. For the container `HEALTHCHECK`: `wget -qO- http://127.0.0.1:8080/healthz`. |
| `GET /_blob/{id}` | For the signed-in owner. The blob an ask names, `404` if unknown, rotated out or gone with its ask; the board also clears files over 7 days old that no ask names, once an hour. Served as stored: png, jpeg, gif, webp, webm/ogg/mpeg/wav audio and webm video inline; anything else, SVG and HTML included, as an `application/octet-stream` download. Always `nosniff` and a sandboxing CSP ([ADR-0005](docs/decisions/0005-blob-storage-and-rotation.md)). |
| `GET /`, `/board.js`, `/board.css` | The owner's page, built into the binary. Open to anybody: it has the sign-in form and no board data. It loads nothing from another address, and its policy allows no inline script and no frame around it. |
| `GET /api/sign-in` | Whether the board has an owner's key. Open to anybody. |
| `POST /api/sign-in` | `{"key"}`, the owner's key. Gives the browser its sign-in, and a cookie that opens files only. |
| `POST /api/sign-out` | `{"everywhere"}`: `false` ends this browser's sign-in, `true` every one. `204`. |
| `GET /api/board` | The open asks, and for 7 days the settled and withdrawn ones ([ADR-0012](docs/decisions/0012-how-an-ask-ends.md)), with their answers, as JSON with a `cursor`. With `?since=<cursor>` it waits up to 25 s until the board has changed. |
| `POST /api/asks/{id}/answer` | Saves the owner's answer, `{"choice", "note", "for"}`; `for` is the ask's `createdAt`. |
| `POST /api/asks/{id}/remove` | Takes an open ask off the board, `{"for"}`. `204`. |

The `/api` routes are the board page's. [ADR-0009](docs/decisions/0009-default-page-and-api.md) has the exact shapes and every refusal's status and `code`. All but `sign-in` take only the signed-in owner, `Authorization: Bearer <sign-in>`: without one it is `401 signed_out`, with a role token `403 not_owner`. A program that runs as your user, or can use Docker, can still get around that ([ADR-0011](docs/decisions/0011-keys-and-sign-in.md)).

## Layout

- `schema/question.schema.json`: the ask format, keelboard's own: five required fields, a few optional ones, `refs` that come back with the answer, and a free `project` field ([ADR-0008](docs/decisions/0008-ask-format.md)).
- `src/store.rs`: the event log and its `asks` and `answers` projections, one transaction per write; `src/store/ending.rs`: how an ask ends, and the seven days after; `src/store/drafts.rs`: drafts, and asks that replace an older one ([ADR-0012](docs/decisions/0012-how-an-ask-ends.md)); `src/store/lengths.rs`: how long a text may be.
- `src/blobs.rs`: attachments as files beside the database, and which one rotation removes ([ADR-0005](docs/decisions/0005-blob-storage-and-rotation.md)).
- `src/archive.rs`: export and import, a whole board in one file ([ADR-0006](docs/decisions/0006-export-archive-format.md)); `src/data_dir.rs`: the lock that keeps an import and a server off the same data dir.
- `src/cli.rs`: the command line: `export`, `import`, the commands for keys or, with no arguments, the server.
- `src/access.rs`: the owner's key, the sign-ins and the role tokens, as hashes in their own file ([ADR-0011](docs/decisions/0011-keys-and-sign-in.md)).
- `src/page.rs`, `src/page/`: the owner's page, plain HTML, CSS and JavaScript with no build step, and the policy it is served with.
- `src/api.rs`: what the board page calls: reading, waiting for changes, answering, removing; `src/api/door.rs`: the check that lets only the signed-in owner through; `src/api/sign_in.rs`: signing in and out ([ADR-0009](docs/decisions/0009-default-page-and-api.md)).
- `src/config.rs`, `src/http.rs`, `src/server.rs`: the environment, the routes behind the Host/Origin guard, and the start/drain/close lifecycle, on the accept loop in `src/server/accept.rs` until axum 0.9 ([ADR-0004](docs/decisions/0004-axum-tokio-http-server.md)).
- `tests/contract.rs`: what a client relies on, the refusals and the ask format; `tests/server.rs`: the guard and the stop lifecycle over real sockets; `tests/api.rs`: the page's routes and each of their refusals; `tests/door.rs`: every route with every kind of key, and keys that end meanwhile; `tests/page.rs`, `tests/page/`: the page in a real Chrome; `tests/archive.rs`: the export and import round trip, hostile archives and killed imports; `tests/access.rs`: the commands for keys, beside a running server.
- `examples/demo.rs`: a board with sample asks, to try the page.
- `Dockerfile`, `.github/scripts/container_smoke.sh`: the image and its CI smoke test.
- `docs/decisions/`: why things are the way they are.
- `docs/roadmap.md`: the steps and their exit criteria.
- `.claude/`, `AGENTS.md`: the agent harness, ported from cruiso through [keelson](https://github.com/innovestrum/keelson).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in keelboard by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
