# Run a board

For whoever runs keelboard on their computer: start it, make the keys, set it up, back it up, upgrade it. The shortest way to a first question is in the [README](../README.md#install).

- [Container](#container), or [without Docker](#without-docker)
- [Keys](#keys) to sign in, and [the keyboard](#answer-with-the-keyboard) on the page
- [Configure](#configure)
- [Back up and restore](#back-up-and-restore), [upgrade](#upgrade), [remove](#remove)
- [More than one board](#more-than-one-board), [sample asks](#a-board-with-sample-asks)

## Container

Docker 25 or newer (or OrbStack); the image is Alpine with a static musl binary ([ADR-0002](decisions/0002-alpine-runtime-image.md)). There is no published image, so Docker builds it from the source, on this computer:

```sh
docker build -t keelboard https://github.com/innovestrum/keelboard.git     # in a clone: docker build -t keelboard .
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 keelboard
curl http://127.0.0.1:8080/healthz        # ok; docker ps shows (healthy); the page is on http://127.0.0.1:8080
docker stop keelboard                     # SIGTERM: drains, closes SQLite, exits 0
docker start keelboard                    # again; also after a restart of the computer, once Docker runs
```

Inside, the image sets `KEELBOARD_BIND=0.0.0.0` and `KEELBOARD_DATA_DIR=/data`; keep the bind at `0.0.0.0` (the `HEALTHCHECK` probes `127.0.0.1`) and publish on the host's `127.0.0.1` only, as above. It runs as UID 10001 with `/data` the only writable path (`SQLITE_TMPDIR=/data` too, so `--read-only` holds). A host directory instead of the named volume must be writable by that UID. `docker stop` waits 10 s before a kill: a `KEELBOARD_DRAIN_SECS` above 8 needs `docker stop -t` raised with it. One container per volume: two would be two writers on one SQLite file. To look at the data by hand, as the same UID so SQLite's `-wal` and `-shm` files stay the board's: `docker run --rm -it -v keelboard-data:/data alpine sh -c 'apk add -q sqlite su-exec && su-exec 10001 sqlite3 /data/board.db'`.

## Without Docker

The same program runs by itself. [Install it](agents.md#install-it) with `cargo`; the agent's side then needs no second one.

```sh
export KEELBOARD_DATA_DIR=~/keelboard-data   # in every terminal with a command below
keelboard                                    # serves the board on http://127.0.0.1:8080 until Ctrl-C
keelboard owner-key --copy | pbcopy          # in another terminal: the key to sign in with
```

Nothing starts it again after a restart. Everywhere in these documents, leave out `docker exec keelboard`. Without the variable the data goes to `./data`, seen from the current directory, and a command in another directory would look at another board.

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
- A role token opens the [calls for agents](http.md#calls-for-agents) and nothing of the owner's. The owner's key and sign-in don't open those calls.
- `http://127.0.0.1:8080` and `http://localhost:8080` are two addresses to a browser, so each needs its own sign-in.
- `pbcopy` is for macOS. On Linux it is `wl-copy` (Wayland, package `wl-clipboard`) or `xclip -sel clip` (X11), on Windows `clip`, in PowerShell and in the Command Prompt. The page shows the command for your system. The Windows one hasn't been tried yet.
- Run `owner-key` in your own terminal, not through an agent: whoever sees the key can answer as you.
- **Don't forget the `| pbcopy`.** Without it `docker exec` prints the key, and the board can't tell. If that happens, run the whole command again: the printed key then stops working.
- No `-t` with `--copy`: Docker then makes a terminal, and instead of a key the clipboard gets the refusal.
- Any program that runs as your user can read the clipboard. Copy something else once the key is in your password manager.
- No `-t` for `role-token`: with it Docker ends the line with a carriage return, and the file has it too.
- The keys are in `access.db` in the data directory, not in an export. A restored board has none and starts closed.
- On a Mac, run these commands with `docker exec` and not with a program on the host, as with an import. The [agents' commands](agents.md#command-line) are the ones for the host.

What a key stops and what it doesn't: [ADR-0011](decisions/0011-keys-and-sign-in.md).

## Answer with the keyboard

Every option shows its number, and `1`–`9` chooses it. Alt (⌥ on a Mac) with ↑ or ↓ goes to another ask. Enter goes to the button that sends all prepared answers, and a second Enter sends them.

- **The page lists the other keys** at the end of the answer, only those that do something there.
- While you type, they do nothing. Escape leaves the note.
- **"Turn off"** in that list ends them, and this browser remembers it.
- A phone shows no numbers and no list, until a key is pressed there.

What each key does, also in the archive and in the full window: [ADR-0009](decisions/0009-default-page-and-api.md#the-keyboard-68).

## Configure

Environment only; a bad value stops the start with a message naming the variable. In a container, each one is a `-e NAME=value` in the `docker run`. The variables on the agent's side are in [agents.md](agents.md#tell-it-where-the-token-is).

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

**The board backs itself up:** once a day while something changes, and before an upgrade changes the database. Each backup stays for 7 days after the next one, and the newest always ([ADR-0013](decisions/0013-backups.md)).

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

### Upgrade

Replace the container on the same volume. An export by hand isn't needed: if the new build changes the database, it makes a backup first, and doesn't start if it can't.

```sh
docker build -t keelboard https://github.com/innovestrum/keelboard.git
docker stop keelboard && docker rm keelboard                     # the volume stays
```

Then run your `docker run` again, with every `-v` and `-e` you use: a new container knows none of the old one's settings. The agents' program is installed apart from the board: [install it again](agents.md#install-it) as well, so that both know the same calls.

**A board from before sign-in starts closed.** Its asks are kept. Make a key ([Keys](#keys)) and sign in.

**To go back to an older build,** import a backup from before the upgrade into a fresh volume, with that build's image: it refuses a newer one. Don't go back to a build from before sign-in: it ignores the keys, and anybody who reaches the port can read and answer.

### Restore

Pick the newest file and import it into a fresh volume. The old volume stays as it is:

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
KEELBOARD_DATA_DIR=~/keelboard-data keelboard export board.keelboard      # the server may be running
KEELBOARD_DATA_DIR=~/keelboard-new keelboard import board.keelboard       # an empty data dir
```

An export is one file with every ask, answer, event and blob, a consistent moment of a live board ([ADR-0006](decisions/0006-export-archive-format.md)). It isn't encrypted: keep it as private as the board. It keeps the texts of asks that are deleted from the board later. An existing file is never overwritten, and a blob missing or damaged on the volume is named on stderr and left out, with exit code 0.

An import restores them with their ids, and agents' cursors go on from the same `seq`. It is refused on a data dir that isn't empty or that a server uses, for an archive from a newer schema, and when the blobs exceed `KEELBOARD_BLOB_QUOTA_MIB`. A failed import leaves the data dir empty. After a killed one the server refuses to start there: run the import again, or empty the directory.

Exit codes of the board's own commands: 0 done, 1 refused or failed, 2 a bad command line. Without arguments the binary serves the board.

## More than one board

One board serves one project ([ADR-0007](decisions/0007-universal-board.md)). A second project gets a container with a name, a volume and a port of its own, and its agents get that address in `KEELBOARD_URL`:

```sh
docker run -d --name keelboard-shop --read-only -v keelboard-shop:/data -p 127.0.0.1:8082:8080 \
  -e KEELBOARD_PROJECT_NAME="Garden shop" keelboard
```

Each has keys of its own: `docker exec keelboard-shop keelboard owner-key --copy | pbcopy`. An agent then needs another token and another address in each project. Give the token a file of its own, such as `~/shop.token`, or it replaces the first board's, and put both into the project's `.claude/settings.local.json` ([MCP server](agents.md#mcp-server)) and not into your shell's profile.

## Remove

**This deletes the board on that volume:** every ask and answer, the keys, and the backups that are there. To keep the asks and answers, [export](#by-hand) the board first. An export has no keys and none of the older backups.

```sh
docker rm -f keelboard && docker volume rm keelboard-data && docker rmi keelboard
cargo uninstall keelboard            # the agents' program, unless you copied the file
claude mcp remove keelboard          # in each project that had it
claude plugin uninstall keelboard@keelboard      # if you installed the plugin, with the --scope it has
claude plugin marketplace remove keelboard
rm ~/engineering.token
```

It leaves what you have put elsewhere, and that isn't encrypted: backups in a folder of your own, such as `~/keelboard-backups`, files you exported, and other volumes. After a [restore](#restore) the board is on `keelboard-restored`, and `keelboard-data` is the old one. `docker volume ls` lists them.

## A board with sample asks

A new board is empty until an agent [puts up an ask](agents.md). To see one with sample asks and no container, run the [demo](develop.md). To have them in a container, move the demo's board into a volume of its own. In a clone of the repository, with Rust, leave the demo running in one terminal:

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
