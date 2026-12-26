# Run a board

For whoever runs keelboard on their computer: start it, let other devices in, set it up, back it up, upgrade it. The shortest way to a first question is in the [README](../README.md#install): your agent does it, from [a page written for it](setup.md), or you do it by hand.

- [Container](#container), or [without Docker](#without-docker)
- [Who gets in](#who-gets-in), [other devices](#let-other-devices-in) and their [keys](#keys), and [the keyboard](#answer-with-the-keyboard) on the page
- [Configure](#configure)
- [Back up and restore](#back-up-and-restore), [upgrade](#upgrade), [remove](#remove)
- [More than one board](#more-than-one-board), [sample asks](#a-board-with-sample-asks)

## Container

Docker 28 or newer (or OrbStack); the image is Alpine with a static musl binary ([ADR-0002](decisions/0002-alpine-runtime-image.md)). There is no published image, so Docker builds it from the source, on this computer:

```sh
docker build -t keelboard https://github.com/innovestrum/keelboard.git     # in a clone: docker build -t keelboard .
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 keelboard
curl http://127.0.0.1:8080/healthz        # ok; docker ps shows (healthy); the page is on http://127.0.0.1:8080
docker stop keelboard                     # SIGTERM: drains, closes SQLite, exits 0
docker start keelboard                    # again; also after a restart of the computer, once Docker runs
```

Inside, the image sets `KEELBOARD_HOME_BIND=0.0.0.0`, `KEELBOARD_BIND=0.0.0.0` and `KEELBOARD_DATA_DIR=/data`; keep both at `0.0.0.0` and publish on the host's `127.0.0.1` only, as above ([why](#who-gets-in)). It runs as UID 10001 with `/data` the only writable path (`SQLITE_TMPDIR=/data` too, so `--read-only` holds). A host directory instead of the named volume must be writable by that UID. `docker stop` waits 10 s before a kill: a `KEELBOARD_DRAIN_SECS` above 8 needs `docker stop -t` raised with it. One container per volume: two would be two writers on one SQLite file. To look at the data by hand, as the same UID so SQLite's `-wal` and `-shm` files stay the board's: `docker run --rm -it -v keelboard-data:/data alpine sh -c 'apk add -q sqlite su-exec && su-exec 10001 sqlite3 /data/board.db'`.

## Without Docker

The same program runs by itself. [Install it](agents.md#install-it) with `cargo`; the agent's side then needs no second one.

```sh
export KEELBOARD_DATA_DIR=~/keelboard-data   # in every terminal with a command below
keelboard                                    # serves the board on http://127.0.0.1:8080 until Ctrl-C
```

Nothing starts it again after a restart. Everywhere in these documents, leave out `docker exec keelboard`. Without the variable the data goes to `./data`, seen from the current directory, and a command in another directory would look at another board.

## Who gets in

The board has two doors ([ADR-0019](decisions/0019-two-doors.md)):

- **The home door,** <http://127.0.0.1:8080>, is for this computer and asks for no key. You answer there, and an agent [says its role](agents.md#say-which-role-it-is).
- **The outside door** is there only if you switch it on, on a port of its own, and it always asks for a key: [let other devices in](#let-other-devices-in).

**Keep the home door on this computer.** Publish its port on `127.0.0.1`, as above, and never point a tunnel or a proxy at it. The board refuses there every name but `localhost`, `127.0.0.1` and `::1`, and what came through a proxy that says so. That stops browsers on other devices and most tunnels. **It doesn't stop a program on another device once the port is open to the network,** nor what comes through a proxy that rewrites `Host` and adds no header of its own, as nginx does by default. To see whether it is open:

```sh
keelboard doctor      # for a board on another port: KEELBOARD_URL=http://127.0.0.1:8082 keelboard doctor
```

It tries the door at this computer's own address in the network, as a program elsewhere would. "OPEN TO YOUR NETWORK" means that anybody there can read the board and answer for you. Stop and remove that board's container, `docker stop keelboard && docker rm keelboard` with its own name; the volume stays. Then start it again as before, with the `-p` that `doctor` prints. The command is the [agents' program](agents.md#install-it), on the computer and not in the container. It doesn't see a tunnel, a proxy, or a port that you published on one address only ([ADR-0022](decisions/0022-set-up-by-the-agent.md)).

- **On Linux, use Docker 28 or newer.** With an older one, computers in the same network segment reach a port that is published on `127.0.0.1` ([Docker's docs](https://docs.docker.com/engine/network/port-publishing/)).
- **Not supported: somebody else at this computer.** Another person, another user account, or a program, in another container too, can answer for you at the home door.

### Who gave an answer

The archive says of each answer when it came, from where and how: "today, 09:12 · on the board's computer · the page in Chrome, Mac". One that a program sent by a direct call is marked, in the archive and while the ask is still open; then "This is my answer" and "Send" confirm it, or you give another one. Answers from before this was written down say "where from and how isn't known". The board keeps no address, and of the browser only that short name ([ADR-0020](decisions/0020-trace-of-an-answer.md)).

An answer that you gave elsewhere can be put here by the agent that asked. The archive then says "relayed by the agent engineering", with your words, the place where you said it, or both. If you never said so, reopen the ask ([ADR-0021](decisions/0021-relayed-answer.md)).

**It shows slips, and stops nobody.**

- An agent that uses your browser, or your screen and mouse, looks like you.
- A program can pretend to be the page. One that sends only an `Origin`, as a browser does, isn't marked either: the archive then says that how the answer came isn't known, and an ask that is still open says nothing.
- "On the board's computer" means the home door. Whoever gets in there from elsewhere looks the same.
- Removing, reopening and deleting an ask leave no such line.

### Let other devices in

For a phone or another computer, open the outside door on a port of its own, and allow the name or the address under which they reach it. A new container knows none of the old one's settings, so take along every `-v` and `-e` you use:

```sh
docker stop keelboard && docker rm keelboard           # the volume stays
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 \
  -p 127.0.0.1:8081:8081 -e KEELBOARD_OUTSIDE_PORT=8081 -e KEELBOARD_ALLOWED_HOSTS=mac.tailnet.ts.net keelboard
```

Then point the tunnel or the proxy at `http://127.0.0.1:8081`, such as `tailscale serve --bg 8081`. Without a tunnel, `-p 8081:8081` publishes it to your network, and `KEELBOARD_ALLOWED_HOSTS` is this computer's address there. That is plain `http`: whoever listens in that network can read along, the key included.

Without Docker: `KEELBOARD_OUTSIDE_PORT=8081`, and for your network also `KEELBOARD_BIND=0.0.0.0`. The home door stays on `127.0.0.1`.

Open the board at the outside address, make the owner's key and sign in with it. "Add a device" there shows a QR code for the phone.

## Keys

They are for the outside door. **It is closed until you make the owner's key.** Run the first command, paste the key on the page, and save it in a password manager. The browser then stays signed in until 30 days pass without use.

```sh
docker exec keelboard keelboard owner-key --copy | pbcopy    # makes the owner's key and copies it
docker exec -it keelboard keelboard owner-key        # or shows it once, only on a terminal: for one without a clipboard
(umask 077 && docker exec keelboard keelboard role-token engineering > ~/engineering.new) &&
  mv ~/engineering.new ~/engineering.token           # for an agent there; a refused command leaves the old file
docker exec keelboard keelboard roles                # the roles that have a token
docker exec keelboard keelboard revoke engineering   # ends the token. At home the name still works
```

- A new key or token ends the one before it at once, and a new owner's key signs every browser out. The board keeps only their hashes, so it can't show one again. Lost the key? Make a new one.
- **Another device:** press "Add a device" under the list of asks (at the end of the page in a narrow window), and scan the QR code or open the link on that device. It works once, for 5 minutes. The other device has to reach the board at the address you opened it at. At the home door the page only says how: home gives out nothing that opens the outside door.
- Every signed-in browser, and the page at home, tells you of a new sign-in until you press "It was me" there. If it wasn't you, make a new owner's key: "Sign out everywhere" alone doesn't stop somebody who has the key. Do the same if you find yourself signed out everywhere and didn't do it: then no browser is left to tell you.
- A role token opens the [calls for agents](http.md#calls-for-agents) and nothing of the owner's. The owner's key and sign-in don't open those calls.
- `pbcopy` is for macOS. On Linux it is `wl-copy` (Wayland, package `wl-clipboard`) or `xclip -sel clip` (X11), on Windows `clip`, in PowerShell and in the Command Prompt. The page shows the command for your system. The Windows one hasn't been tried yet.
- Run `owner-key` in your own terminal, not through an agent: whoever sees the key can answer as you.
- **Don't forget the `| pbcopy`.** Without it `docker exec` prints the key, and the board can't tell. If that happens, run the whole command again: the printed key then stops working.
- No `-t` with `--copy`: Docker then makes a terminal, and instead of a key the clipboard gets the refusal.
- Any program that runs as your user can read the clipboard. Copy something else once the key is in your password manager.
- No `-t` for `role-token`: with it Docker ends the line with a carriage return, and the file has it too.
- The keys are in `access.db` in the data directory, not in an export. The outside door of a restored board starts closed.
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

Environment only; a bad value stops the start with a message naming the variable. In a container, each one is a `-e NAME=value` in the `docker run`. The variables on the agent's side are in [agents.md](agents.md#say-which-role-it-is).

| Variable | Default | Meaning |
|---|---|---|
| `KEELBOARD_PORT` | `8080` | The home door's TCP port; `0` takes a free one, named in the startup line. |
| `KEELBOARD_OUTSIDE_PORT` | none | The [outside door's](#let-other-devices-in) port. Without it that door isn't there. |
| `KEELBOARD_BIND` | `127.0.0.1` | IP address on which the outside door listens. In a container, `0.0.0.0`. |
| `KEELBOARD_HOME_BIND` | `127.0.0.1` | The same for the home door. For the image only, which sets it to `0.0.0.0`: **anywhere else another address opens a door without a key.** |
| `KEELBOARD_DATA_DIR` | `./data` | Created if missing; holds `board.db`, `blobs/`, `access.db` and `backups/`. In a container, `/data`. |
| `KEELBOARD_ALLOWED_HOSTS` | none | Comma-separated host names or IPs the outside door also answers to, e.g. a Tailscale name. `localhost`, `127.0.0.1` and `::1` always work. No ports, no wildcards. Without an outside door the board doesn't start with it. |
| `KEELBOARD_DRAIN_SECS` | `8` | How long a stop waits for in-flight requests and their store calls before cutting them. |
| `KEELBOARD_HEADER_TIMEOUT_SECS` | `30` | How long a connection may take to send a request head, the first one or the next on keep-alive; past it the connection is closed. From 1. |
| `KEELBOARD_MAX_CONNECTIONS` | `256` | Connections served at once, at each door. Past it the board stops accepting: new clients wait in the listen backlog until one closes instead of being refused; past the backlog (1024, or less if the OS clamps it) the OS drops or refuses them. From 1, but give it at least 2: an open board page holds one while it waits for changes, and its answer needs another. A waiting agent holds one too. |
| `KEELBOARD_WRITE_TIMEOUT_SECS` | `30` | How long a response may go unread (no byte taken by the client) before the connection is closed. From 1. |
| `KEELBOARD_BODY_TIMEOUT_SECS` | `30` | How long a client may take to send a whole request body before it gets `408`. From 1. A push with files has this long for its first line, for its turn and for the files, each. 64 MiB in 30 s are 18 Mbit/s. |
| `KEELBOARD_MAX_PUSH_MIB` | `64` | MiB the files of one push may take together, and so the largest file. The board takes in two such pushes at once, so give it about three times this in memory, and more if many clients open big files at once: each one is read whole. From 1 to 953. |
| `KEELBOARD_BLOB_QUOTA_MIB` | `1024` | MiB all blobs may take together. A new blob first evicts blobs no open ask or draft names, starting with the one that has been without an open ask for longest; blobs of open asks and drafts are never evicted, so when they leave no room the blob is refused. From 1. |
| `KEELBOARD_BACKUP_DIR` | `backups/` in the data directory | An existing directory for the board's own backups. The board doesn't create it: a missing one is a missing mount ([Back up and restore](#back-up-and-restore)). |
| `KEELBOARD_AUTO_SEND_SECS` | `180` | How long the owner has to be away before the page sends the prepared answers by itself, if they have switched that on. From 10. |
| `KEELBOARD_PROJECT_NAME` | none | The project's name, for the board page's header. |
| `KEELBOARD_LANGUAGE` | `en` | What the owner's page speaks: `en`, `uk` or `ru`. The texts of asks, and all that agents read, stay as they are. |
| `KEELBOARD_REF_LINKS` | none | Where the `refs` of an ask lead, by their name: `issue=https://tracker.example/issues/{}` turns `"refs": {"issue": "118"}` into a link on the owner's page. `http` or `https`, with one `{}` behind the host; a space between two links. A ref that is a web address itself needs none. |

Every request passes a Host and Origin check first: a `Host` that the door doesn't answer to gets `421`, a browser `Origin` whose host is another one gets `403`. Clients that send no `Origin` (CLI, `wget`, MCP) pass.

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
- If the folder isn't mounted, isn't writable or is full, the board works without new backups and says why in `docker logs keelboard` every hour. `keelboard backups` exits with 1 at once if the folder is missing, otherwise when a backup is two hours overdue. It also does when a file is missing or damaged on the board, and names a backup that still has it: you have a week. For an ask that has ended, a missing file is named only until the next start. The page tells the owner when backups have stopped, when the last good one was made and what to do. It stays silent while they work, and it doesn't mention a missing file.
- **A backup holds every text and picture, and isn't encrypted.** What has left the board, "Delete now" included, can stay in the backups for up to 8 more days. If no new backup can be made, or the board is stopped, the last one stays with all it has. Copies you made keep it as long as they exist.
- The board never removes a backup of another board, one from after the point it was restored to, or a file it can't read. `keelboard backups` names them; delete them yourself.

### Upgrade

Replace the container on the same volume. An export by hand isn't needed: if the new build changes the database, it makes a backup first, and doesn't start if it can't.

```sh
docker build -t keelboard https://github.com/innovestrum/keelboard.git
docker stop keelboard && docker rm keelboard                     # the volume stays
```

Then run your `docker run` again, with every `-v` and `-e` you use: a new container knows none of the old one's settings. The agents' program is installed apart from the board: [install it again](agents.md#install-it) as well, so that both know the same calls.

**A board from before the [two doors](#who-gets-in)** keeps its asks, the owner's key, the sign-ins and the tokens, and port 8080 no longer asks for a key.

- **Look at your `-p` first.** With `-p 127.0.0.1:8080:8080` there is nothing to do. With `-p 8080:8080` that port is open to your network, now without a key: put `127.0.0.1:` before it.
- **With `KEELBOARD_ALLOWED_HOSTS`** the board doesn't start until it has a door for those names: [let other devices in](#let-other-devices-in), and move the tunnel to the new port.
- `KEELBOARD_BIND` without Docker is about the outside door now. The home door stays on `127.0.0.1`.

**A board from before [the line about each answer](#who-gave-an-answer)** keeps all it has, and nothing in it is changed. Its old answers say that where from and how isn't known. Reload a tab that was open during the upgrade: until then the board can't tell how its answers come either.

**To go back to an older build,** import a backup from before the upgrade into a fresh volume, with that build's image: it refuses a newer one. A build from before the two doors asks for the key on port 8080 again. Don't go back to one from before sign-in: it ignores the keys, and anybody who reaches the port can read and answer.

### Restore

Pick the newest file and import it into a fresh volume. The old volume stays as it is:

```sh
docker run --rm -v keelboard-data:/old:ro --entrypoint ls keelboard /old/backups      # works without a running board
docker stop keelboard && docker rm keelboard
docker run --rm --read-only -v keelboard-restored:/data -v keelboard-data:/old:ro \
  keelboard import /old/backups/board-20261222T101500Z.keelboard
```

With a folder of your own: `ls ~/keelboard-backups`, and `-v ~/keelboard-backups:/old:ro keelboard import /old/board-….keelboard`. Then start the board as before, with `-v keelboard-restored:/data`. What happened after the backup is missing. The board has no keys, so for an outside door [make new ones](#keys), the owner's and one per role.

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

An agent needs that address in each project. Put `KEELBOARD_URL` and `KEELBOARD_ROLE_NAME` into the project's `.claude/settings.local.json` ([MCP server](agents.md#mcp-server)) and not into your shell's profile. For an outside door each board has keys of its own.

## Remove

**This deletes the board on that volume:** every ask and answer, the keys, and the backups that are there. To keep the asks and answers, [export](#by-hand) the board first. An export has no keys and none of the older backups.

```sh
docker rm -f keelboard && docker volume rm keelboard-data && docker rmi keelboard
cargo uninstall keelboard            # the agents' program, unless you copied the file
claude mcp remove keelboard          # in each project that had it
claude plugin uninstall keelboard@keelboard      # if you installed the plugin, with the --scope it has
claude plugin marketplace remove keelboard
rm -f ~/engineering.token            # if you made one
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

The board is on http://127.0.0.1:8081. To remove it: `docker rm -f keelboard-samples && docker volume rm keelboard-samples && rm /tmp/samples.keelboard`.
