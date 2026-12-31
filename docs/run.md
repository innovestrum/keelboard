# Run a board

For whoever runs keelboard on their computer: start it, let other devices in, set it up, back it up, upgrade it. The shortest way to a first question is the plugin for Claude Code, as the [README](../README.md#install) has it; `/keelboard:settings` there does most of what is here, in a conversation. This is the same by hand, and all that comes after it.

- [By hand](#by-hand), or in a [container](#container), and [from one to the other](#from-docker-to-this-computer)
- [Who gets in](#who-gets-in), [other devices](#let-other-devices-in) and their [keys](#keys), and on the page [the keyboard](#answer-with-the-keyboard) and [the way to a session](#open-the-session-that-asks)
- [Configure](#configure)
- [Back up and restore](#back-up-and-restore), [upgrade](#upgrade), [remove](#remove)
- [A board for one project alone](#more-than-one-board), [sample asks](#a-board-with-sample-asks)

## By hand

[Install the program](agents.md#install-it). Then, in the folder of a project:

```sh
keelboard start           # starts the board, puts the project on it and prints the address
keelboard doctor          # is all set up, and is the board closed to the network?
```

If `keelboard` isn't found, use its whole path, `~/.local/bin/keelboard`. For Claude Code [install the plugin](agents.md#claude-code-plugin) as well: it starts the board when Claude Code opens in any project, if it doesn't run, and puts Claude's questions there. The board stays when Claude Code is closed. After a restart of the computer it is back with the next session, the first call from [another client](agents.md#mcp-server), or `keelboard start`, and not before.

**There is one board for all your projects** ([ADR-0025](decisions/0025-one-board-for-all-projects.md)). On the page each project has a mark of two letters. A press on it shows that project alone, and only its answers are sent then. The name at the top opens the list of all projects. Each project has its own archive.

| Anywhere | |
|---|---|
| `keelboard board KEELBOARD_LANGUAGE=uk` | changes a [setting](#configure) of the board and starts it again with it; `KEELBOARD_LANGUAGE=` takes it out. If the board doesn't start with it, all is as it was |
| `keelboard stop`, `keelboard start` | the board. `start` also puts the project of this folder on it, but for one that you have left out |
| `keelboard upgrade` | called as a newer program: puts that in the place of the old one and [starts the board with it](#upgrade) |

| In a project's folder | |
|---|---|
| `keelboard disconnect` | leaves the project out: no board, no line in the chat. Its asks are kept |
| `keelboard join` | brings it back, or puts it there before an agent has. It takes the project's own settings, `KEELBOARD_PROJECT_NAME`, `KEELBOARD_REF_LINKS`, `KEELBOARD_ROLE_NAME`, `KEELBOARD_PANE` and `KEELBOARD_WAKE` |
| `keelboard join --with ../shop-api` | makes this folder [one project](#two-folders-as-one-project) with that one; `--apart` undoes it |
| `keelboard rule` | what you want to be [asked about](agents.md#what-you-are-asked-about) here; `rule set "…"` and `rule clear` ask you on the board to change it |
| `keelboard connect` | gives it [a board of its own](#more-than-one-board) |

- **All of it is in `~/.keelboard/`:** in `_board/` the settings of the board, `board.json`, its `board.log`, and `data/` with the asks and the [backups](#back-up-and-restore); beside it a folder for each project, with what it is called, and `_sessions/`, which says which sessions of Claude Code are open, and what it takes to go on with one that is closed. Nothing is in a project itself, so nobody else in a team gets it with the code.
- **A project** is the git repository that a folder is in, or else the folder. Subfolders and Claude Code's worktrees belong to it; a worktree elsewhere is a project of its own. Your home folder, `/` and temporary folders are none; an MCP client [without the plugin](agents.md#mcp-server) has the project "Other apps" there.
- **If you move or rename a project's folder,** it is a new project, unless you change its path in its `project.json` first.
- **A command finds the project by the folder** you are in. A `KEELBOARD_*` variable of your terminal goes before a setting.
- **Without a project,** `KEELBOARD_DATA_DIR=~/keelboard-data keelboard` serves a board in this terminal, until Ctrl-C. Without the variable its data goes to `./data`.

### Two folders as one project

`keelboard join --with <folder>`, in the folder that is to go along. From then on its sessions ask in the name of the other one, with its rule and its templates, and each of the two reads the answers to both. Leaving one out leaves out both.

- **What the folder had asked before** stays on the board under its old name, and you still see it there. But no agent reads new answers to it: answer what is open first. `keelboard list-asks` in the folder lists it.
- **`keelboard join --apart`** makes the folder a project of its own again, with all that it had. What it asked meanwhile stays with the other one.
- **If it had [a board of its own](#more-than-one-board),** it isn't used any more: no agent reads answers there, to open questions either. One that was started from here is stopped, one in Docker goes on running. All that is on it is kept, and after `--apart` `keelboard connect` brings it back.

## Container

The second way, for a server for example, or if you have a board there already. The commands in this document are for a board that was started [by hand](#by-hand) or by the plugin; for a container write `docker exec keelboard` in front of them, except where it says otherwise.

Docker 28 or newer (or OrbStack); the image is Alpine with a static musl binary ([ADR-0002](decisions/0002-alpine-runtime-image.md)). There is no published image, so Docker builds it from the source, on this computer:

```sh
docker build -t keelboard https://github.com/innovestrum/keelboard.git     # in a clone: docker build -t keelboard .
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 keelboard
curl http://127.0.0.1:8080/healthz        # ok; docker ps shows (healthy); the page is on http://127.0.0.1:8080
docker stop keelboard                     # SIGTERM: drains, closes SQLite, exits 0
docker start keelboard                    # again; also after a restart of the computer, once Docker runs
```

Then say that it is the board for all your projects: `keelboard board KEELBOARD_URL=http://127.0.0.1:8080`. **Without that the plugin starts one beside it.** It doesn't start or stop the one in Docker.

Inside, the image sets `KEELBOARD_HOME_BIND=0.0.0.0`, `KEELBOARD_BIND=0.0.0.0` and `KEELBOARD_DATA_DIR=/data`; keep both at `0.0.0.0` and publish on the host's `127.0.0.1` only, as above ([why](#who-gets-in)). It runs as UID 10001 with `/data` the only writable path (`SQLITE_TMPDIR=/data` too, so `--read-only` holds). A host directory instead of the named volume must be writable by that UID. `docker stop` waits 10 s before a kill: a `KEELBOARD_DRAIN_SECS` above 8 needs `docker stop -t` raised with it. One board per volume: a second one on the same data doesn't start, if the volume's filesystem can lock files. To look at the data by hand, as the same UID so SQLite's `-wal` and `-shm` files stay the board's: `docker run --rm -it -v keelboard-data:/data alpine sh -c 'apk add -q sqlite su-exec && su-exec 10001 sqlite3 /data/board.db'`.

### From Docker to this computer

With all asks and answers. The container and its volume stay as they were, until you [remove](#remove) them. Keys and sign-ins don't come along: for other devices [make new ones](#keys). Or leave the board where it is, and name it, as above.

```sh
docker exec keelboard keelboard export /data/board.keelboard
docker cp keelboard:/data/board.keelboard . && docker exec keelboard rm /data/board.keelboard
docker stop keelboard                                # so that the port is free, and nothing new goes there
keelboard board --import board.keelboard KEELBOARD_PORT=8080 KEELBOARD_PROJECT_NAME=garden-shop
rm board.keelboard                                   # it isn't encrypted, and holds every ask
```

The settings that the container had as `-e` go behind it too, such as `KEELBOARD_LANGUAGE=uk`. `KEELBOARD_PROJECT_NAME` is the name of the folder whose asks these are: they are then under that project, and its agents find them. If they had another role than that name, `keelboard join KEELBOARD_ROLE_NAME=<role>` in the folder says so. If you have a board for all projects already, an import doesn't add to it: use `keelboard connect --import` in the project's folder, and the project has a board of its own.

## Who gets in

The board has two doors ([ADR-0019](decisions/0019-two-doors.md)):

- **The home door,** <http://127.0.0.1:8080>, is for this computer and asks for no key. You answer there, and an agent [says its role](agents.md#say-which-role-it-is).
- **The outside door** is there only if you switch it on, on a port of its own, and it always asks for a key: [let other devices in](#let-other-devices-in).

**Keep the home door on this computer.** Never point a tunnel or a proxy at it, and in Docker publish its port on `127.0.0.1`, as above. The board refuses there every name but `localhost`, `127.0.0.1` and `::1`, and what came through a proxy that says so. That stops browsers on other devices and most tunnels. **It doesn't stop a program on another device once the port is open to the network,** nor what comes through a proxy that rewrites `Host` and adds no header of its own, as nginx does by default. To see whether it is open:

```sh
keelboard doctor      # in a project's folder; for another board KEELBOARD_URL=http://127.0.0.1:8082 keelboard doctor
```

It tries the door at this computer's own address in the network, as a program elsewhere would, and looks whether the outside door, if there is one, asks for a key. "OPEN TO YOUR NETWORK" means that anybody there can read the board and answer for you. A board that the plugin or a command started never listens there. For one in Docker stop and remove its container, `docker stop keelboard && docker rm keelboard` with its own name; the volume stays. Then start it again as before, with the `-p` that `doctor` prints. Run it on the computer and not in the container. It doesn't see a tunnel, a proxy, or a port that you published on one address only.

- **On Linux, use Docker 28 or newer.** With an older one, computers in the same network segment reach a port that is published on `127.0.0.1` ([Docker's docs](https://docs.docker.com/engine/network/port-publishing/)).
- **Not supported: somebody else at this computer.** Another person, another user account, or a program, in another container too, can answer for you at the home door.

### Who gave an answer

The archive says of each answer when it came, from where and how: "today, 09:12 · on the board's computer · the page in Chrome, Mac". One that a program sent by a direct call is marked, in the archive and while the ask is still open; then "This is my answer" and "Send" confirm it, or you give another one. Answers from before this was written down say "where from and how isn't known". The board keeps no address, and of the browser only that short name ([ADR-0020](decisions/0020-trace-of-an-answer.md)).

An answer that you gave elsewhere can be put here by the agent that asked. The archive then says "relayed by the agent engineering", with your words, the place where you said it, or both. If you never said so, reopen the ask ([ADR-0021](decisions/0021-relayed-answer.md)). The same goes for "tomorrow" in the chat: the ask is then under "For later", and says which agent has put it there, with your words.

**It shows slips, and stops nobody.**

- An agent that uses your browser, or your screen and mouse, looks like you.
- A program can pretend to be the page. One that sends only an `Origin`, as a browser does, isn't marked either: the archive then says that how the answer came isn't known, and an ask that is still open says nothing.
- "On the board's computer" means the home door. Whoever gets in there from elsewhere looks the same.
- Removing, reopening and deleting an ask leave no such line.

### Let other devices in

For a phone or another computer, open the outside door on a port of its own, and allow the name or the address under which they reach it:

```sh
keelboard board KEELBOARD_OUTSIDE_PORT=8081 KEELBOARD_ALLOWED_HOSTS=mac.tailnet.ts.net
```

In Docker it takes a new container, which knows none of the old one's settings. Take along every `-v` and `-e` you use:

```sh
docker stop keelboard && docker rm keelboard           # the volume stays
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 \
  -p 127.0.0.1:8081:8081 -e KEELBOARD_OUTSIDE_PORT=8081 -e KEELBOARD_ALLOWED_HOSTS=mac.tailnet.ts.net keelboard
```

Then point the tunnel or the proxy at `http://127.0.0.1:8081`, such as `tailscale serve --bg 8081`. Without a tunnel, `KEELBOARD_BIND=0.0.0.0` opens it to your network, in Docker `-p 8081:8081`, and `KEELBOARD_ALLOWED_HOSTS` is this computer's address there. That is plain `http`: whoever listens in that network can read along, the key included.

The home door stays on `127.0.0.1` in any case. `keelboard doctor` says whether the outside door asks for a key.

Open the board at the outside address, make the owner's key and sign in with it. "Add a device" there shows a QR code for the phone.

## Keys

They are for the outside door. **It is closed until you make the owner's key.** Run the first command, paste the key on the page, and save it in a password manager. The browser then stays signed in until 30 days pass without use.

```sh
keelboard owner-key --copy | pbcopy      # makes the owner's key and copies it
keelboard owner-key                      # or shows it once, only on a terminal: for one without a clipboard
(umask 077 && keelboard role-token engineering > ~/engineering.new) &&
  mv ~/engineering.new ~/engineering.token      # for an agent there; a refused command leaves the old file
keelboard roles                          # the roles that have a token
keelboard revoke engineering             # ends the token. At home the name still works
```

A role token is for the agents of one project only, the one that `KEELBOARD_PROJECT_NAME` names. In Docker with `docker exec keelboard` in front of `keelboard`, and `docker exec -it` for the second one.

- A new key or token ends the one before it at once, and a new owner's key signs every browser out. The board keeps only their hashes, so it can't show one again. Lost the key? Make a new one.
- **Another device:** press "Add a device" under the list of asks (at the end of the page in a narrow window), and scan the QR code or open the link on that device. It works once, for 5 minutes. The other device has to reach the board at the address you opened it at. At the home door the page only says how: home gives out nothing that opens the outside door.
- Every signed-in browser, and the page at home, tells you of a new sign-in until you press "It was me" there. If it wasn't you, make a new owner's key: "Sign out everywhere" alone doesn't stop somebody who has the key. Do the same if you find yourself signed out everywhere and didn't do it: then no browser is left to tell you.
- A role token opens the [calls for agents](http.md#calls-for-agents) and nothing of the owner's. The owner's key and sign-in don't open those calls.
- `pbcopy` is for macOS. On Linux it is `wl-copy` (Wayland, package `wl-clipboard`) or `xclip -sel clip` (X11), on Windows `clip`, in PowerShell and in the Command Prompt. The page shows the command for your system. The Windows one hasn't been tried yet.
- Run `owner-key` in your own terminal, not through an agent: whoever sees the key can answer as you.
- **In Docker don't forget the `| pbcopy`.** Without it `docker exec` prints the key, and the board can't tell. If that happens, run the whole command again: the printed key then stops working.
- No `-t` with `--copy`: Docker then makes a terminal, and instead of a key the clipboard gets the refusal.
- Any program that runs as your user can read the clipboard. Copy something else once the key is in your password manager.
- No `-t` for `role-token`: with it Docker ends the line with a carriage return, and the file has it too.
- The keys are in `access.db` in the data directory, not in an export. The outside door of a restored board starts closed.
- For a board in Docker on a Mac, run these commands with `docker exec` and not with a program on the host, as with an import. The [agents' commands](agents.md#command-line) are the ones for the host.

What a key stops and what it doesn't: [ADR-0011](decisions/0011-keys-and-sign-in.md).

## Answer with the keyboard

Every option shows its number, and `1`–`9` chooses it. Then Space goes to the next ask that has no answer yet. Alt (⌥ on a Mac) with ↑ or ↓ goes to another ask, but not from those that wait to those you have put off, and with Shift too to another project. `P` opens the list of all projects. Enter goes to the button that sends all prepared answers, and a second Enter sends them. After the last one the page says that no ask is open, or names the sessions that wait for you in their chats; what you sent stays at the bottom of the list, folded under "Answers sent", and can be changed there. A new ask then opens by itself, and an open one that the agent takes back gives way to the next, with a line that says so.

- **The house before the name at the top, or `H`,** leads from the archive, and from an ask that you have sent or put off, back to the ask that you had open last and that still waits.
- **The page lists the other keys** at the end of the answer, only those that do something there.
- While you type, they do nothing. Escape leaves the note.
- **"Turn off"** in that list ends them, and this browser remembers it.
- A phone shows no numbers and no list, until a key is pressed there.

What each key does, also in the archive and in the full window: [ADR-0009](decisions/0009-default-page-and-api.md#the-keyboard-68).

## Open the session that asks

On the computer of the board an ask of a session in the Claude desktop app has a way there: press the name of the session, which has a small ↗ behind it, or Alt (⌥) with `O`. The app comes to the front with that session. An ask in the archive has it too. Under "Waits in the chat" a press anywhere on the row of a session leads there, except on the × that takes it off the board. Rest the mouse on a row to read all of its text. Chrome asks "Open Claude?" first. What you have begun to write stays on the page.

- **There is none** for a session in a terminal or an editor, for one on another computer, and on a board in Docker.
- **A session that was open before you upgraded** gets it with your next message there, or once its turn ends.
- The link goes by an id that is private to the app. If an update of the app changes that, the link is gone or leads nowhere, and all else goes on ([ADR-0031](decisions/0031-the-way-to-the-session.md)).

## Configure

Each is a variable with a value. They go behind `keelboard board`, or `keelboard connect` for a board that one project has for itself; both refuse a bad one and name it. In a container each is a `-e NAME=value` in the `docker run`, and a bad one stops the start. The variables on the agent's side are in [agents.md](agents.md#say-which-role-it-is).

| Variable | Default | Meaning |
|---|---|---|
| `KEELBOARD_PORT` | `8080` | The home door's TCP port; `0` takes a free one, named in the startup line. `board` chooses 8080, or the next free one of 8082, 8084 and so on, and keeps it. |
| `KEELBOARD_OUTSIDE_PORT` | none | The [outside door's](#let-other-devices-in) port. Without it that door isn't there. |
| `KEELBOARD_BIND` | `127.0.0.1` | IP address on which the outside door listens. In a container, `0.0.0.0`. |
| `KEELBOARD_HOME_BIND` | `127.0.0.1` | The same for the home door. For the image only, which sets it to `0.0.0.0`: **anywhere else another address opens a door without a key.** `board` and `connect` refuse it. |
| `KEELBOARD_DATA_DIR` | `./data` | Created if missing; holds `board.db`, `blobs/`, `access.db`, `backups/`, `wakes.json` and `board.pid`. In a container, `/data`; `board` and `connect` set it. |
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
| `KEELBOARD_PROJECT_NAME` | none | Behind `join`: what the page calls this project; without it the name of its folder. For a board: the project whose asks have nothing in front of their id, those from before there were several on a board among them. It is the project with the folder of that name. **Don't change it later:** these asks would go to the other name. A project that has asks on the board already can't become it. |
| `KEELBOARD_LANGUAGE` | `en` | What the owner's page speaks: `en`, `uk` or `ru`. The texts of asks, and all that agents read, stay as they are. |
| `KEELBOARD_WAKE` | `on` | Whether your answer [wakes the closed session](agents.md#your-answer-wakes-a-closed-session) that has asked. It then works, and uses tokens, with nobody at the computer. `off` behind `board` is for all projects, behind `join` for one, and what a project says goes first. A board in a container wakes none. |
| `KEELBOARD_PANE` | `on` | Whether Claude Code shows [beside the chat](agents.md#what-waits-beside-the-chat) what waits, above the message box what the session itself has asked, and at a dialog in the chat the link to it. `off` behind `board` is for all projects, behind `join` for one, and what a project says goes first. It counts from the next start of Claude Code on. |
| `KEELBOARD_REF_LINKS` | none | Where the `refs` of an ask lead, by their name: `issue=https://tracker.example/issues/{}` turns `"refs": {"issue": "118"}` into a link on the owner's page. `http` or `https`, with one `{}` behind the host; a space between two links. A ref that is a web address itself needs none. Behind `join` for one project; those of a board are for the project it is named after. |

Every request passes a Host and Origin check first: a `Host` that the door doesn't answer to gets `421`, a browser `Origin` whose host is another one gets `403`. Clients that send no `Origin` (CLI, `wget`, MCP) pass.

## Back up and restore

**The board backs itself up:** once a day while something changes, and before an upgrade changes the database. Each backup stays for 7 days after the next one, and the newest always ([ADR-0013](decisions/0013-backups.md)).

```sh
keelboard backups      # lists them; exit code 1 if something is wrong
```

By default they are in `backups/` in the board's own data. That helps after a wrong deletion or a bad upgrade, but **they are lost together with the data.** To keep them elsewhere, make a folder once and name it: `keelboard board KEELBOARD_BACKUP_DIR="$HOME/keelboard-backups"`. In Docker the board starts with it; if a container is there already, first `docker stop keelboard && docker rm keelboard`; its volume stays:

```sh
mkdir -p -m 700 ~/keelboard-backups          # on Linux also: sudo chown 10001 ~/keelboard-backups
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 \
  -v ~/keelboard-backups:/backups -e KEELBOARD_BACKUP_DIR=/backups keelboard
```

- Time Machine then copies them too, and only that survives a broken disk. On Linux the files belong to UID 10001, so you read them with `sudo`.
- On the board's own volume the backups take up to eleven times the space of the board. If they fill the disk, the board can't save either. A folder on another disk avoids that.
- If the folder isn't mounted, isn't writable or is full, the board works without new backups and says why in its log every hour: `board.log`, or `docker logs keelboard`. `keelboard backups` exits with 1 at once if the folder is missing, otherwise when a backup is two hours overdue. It also does when a file is missing or damaged on the board, and names a backup that still has it: you have a week. For an ask that has ended, a missing file is named only until the next start. The page tells the owner when backups have stopped, when the last good one was made and what to do. It stays silent while they work, and it doesn't mention a missing file.
- **A backup holds every text and picture, and isn't encrypted.** What has left the board, "Delete now" included, can stay in the backups for up to 8 more days. If no new backup can be made, or the board is stopped, the last one stays with all it has. Copies you made keep it as long as they exist.
- The board never removes a backup of another board, one from after the point it was restored to, or a file it can't read. `keelboard backups` names them; delete them yourself.

### Upgrade

[Update the plugin](agents.md#claude-code-plugin) first: each one brings the program of its own version and no other. Then, in a new session, type `/keelboard:settings` and ask for a newer one, or [get the program](agents.md#install-it) into a folder of its own and let it take over. In a clone of the repository, after `git pull`:

```sh
new=$(mktemp -d)
sh plugin/get.sh "$new"            # or build it: cargo build --release, and then target/release/keelboard upgrade
"$new/keelboard" upgrade && rm -r "$new"
```

`keelboard upgrade` starts the new program on a copy of the board's data first, while your board goes on. Only if it opens them does it take the place of the program in `~/.local/bin`, and the board starts again with it, on the data where they are ([ADR-0027](decisions/0027-upgrade-of-a-board-in-use.md)).

- **If anything goes wrong,** the old program runs on, or again, with every answer that was given until then, and the command says so. If neither of the two can start, such as when another program has taken the port, the board is off with all its data, and the command says what to mend. If the board only ends too slowly, no program is changed, and `keelboard start` brings it back. If it was interrupted, `keelboard start` or the next session goes on from there, and the same command can be run again.
- **To go back later:** `keelboard upgrade ~/.local/bin/keelboard.before`. That is the program from before, and it stays until the next upgrade. It keeps every answer.
- **It can't go back once the new one has changed the database,** and says so at once. If the asks were changed, the board made a backup just before, and it lies there for a week; for the file with the keys there is none. What came after the backup is not in it: [restore](#restore) it only if you can do without that.
- **A project with [a board of its own](#more-than-one-board)** goes on with the old program until you run `keelboard stop && keelboard start` in its folder.

In Docker, replace the container on the same volume:

```sh
docker build -t keelboard https://github.com/innovestrum/keelboard.git
docker stop keelboard && docker rm keelboard                     # the volume stays
```

Then run your `docker run` again, with every `-v` and `-e` you use: a new container knows none of the old one's settings. The program on your computer is installed apart from it: bring that up to date as well, so that both know the same calls.

**A board from before there was [one for all projects](#by-hand)** keeps all it has, and every link to it works.

- **In Docker:** start the new container with `-e KEELBOARD_PROJECT_NAME=<the name of the project's folder>`, so that the old asks are under that project. Then run `keelboard board KEELBOARD_URL=http://127.0.0.1:8080` **before you open Claude Code again,** or the plugin starts a second board. An agent with a token needs no change. One that says only its role is in the project of its folder, once that is on the board. If the project's agents asked as another role than its name, such as `engineering`, and you want the plugin's questions there too: `keelboard join KEELBOARD_ROLE_NAME=engineering` in its folder.
- **A project that you had connected** keeps the board it has for itself. `keelboard join` in its folder puts it on the one for all. What is on the old board stays there, so answer its open asks first.
- **All other projects** are on the board as soon as you open Claude Code in them. To [leave one out](#by-hand): `keelboard disconnect`.
- **Bring the program and the board up to date together.** A new program puts nothing on an old board, and says so.

**A container from before the [two doors](#who-gets-in)** keeps its asks, the owner's key, the sign-ins and the tokens, and port 8080 no longer asks for a key.

- **Look at your `-p` first.** With `-p 127.0.0.1:8080:8080` there is nothing to do. With `-p 8080:8080` that port is open to your network, now without a key: put `127.0.0.1:` before it.
- **With `KEELBOARD_ALLOWED_HOSTS`** the board doesn't start until it has a door for those names: [let other devices in](#let-other-devices-in), and move the tunnel to the new port.
- `KEELBOARD_BIND` without Docker is about the outside door now. The home door stays on `127.0.0.1`.

**A board from before [the line about each answer](#who-gave-an-answer)** keeps all it has, and nothing in it is changed. Its old answers say that where from and how isn't known. Reload a tab that was open during the upgrade: until then the board can't tell how its answers come either.

**To go back to an older build,** import a backup from before the upgrade into a fresh volume, with that build's image: it refuses a newer one. A build from before the two doors asks for the key on port 8080 again. Don't go back to one from before sign-in: it ignores the keys, and anybody who reaches the port can read and answer.

### Restore

`keelboard backups` names the files. A new board is filled from one before it starts, and the old one is kept beside it:

```sh
keelboard stop
mv ~/.keelboard/_board ~/keelboard-before
keelboard board --import ~/keelboard-before/data/backups/board-20261222T101500Z.keelboard
```

Settings that `~/keelboard-before/board.json` has go behind it again, `KEELBOARD_PROJECT_NAME` above all. For a board that one project has for itself it is `~/.keelboard/<project>` and `keelboard connect --import`. In Docker, pick the newest file and import it into a fresh volume. The old volume stays as it is:

```sh
docker run --rm -v keelboard-data:/old:ro --entrypoint ls keelboard /old/backups      # works without a running board
docker stop keelboard && docker rm keelboard
docker run --rm --read-only -v keelboard-restored:/data -v keelboard-data:/old:ro \
  keelboard import /old/backups/board-20261222T101500Z.keelboard
```

With a folder of your own: `ls ~/keelboard-backups`, and `-v ~/keelboard-backups:/old:ro keelboard import /old/board-….keelboard`. Then start the board as before, with `-v keelboard-restored:/data`. What happened after the backup is missing. The board has no keys, so for an outside door [make new ones](#keys), the owner's and one per role.

### An export

The same file, made when you say so and never removed by the board: `keelboard export board.keelboard`, while the board runs or not. It has the asks of all projects. `keelboard board --import board.keelboard` makes a new board with what it holds, if there is none yet; `keelboard connect --import board.keelboard` one for the project of this folder alone. In a container, while it runs:

```sh
docker exec keelboard keelboard export /data/board.keelboard     # on the volume, or in /backups if that is mounted
docker cp keelboard:/data/board.keelboard .
docker exec keelboard rm /data/board.keelboard                   # frees the volume and the name for the next export
docker run --rm --read-only -v keelboard-restored:/data \
  -v "$PWD/board.keelboard:/board.keelboard:ro" keelboard import /board.keelboard
```

Import with `docker run`, not with a binary on the host: on a Mac the containers run in a VM, and an import on the host can't see that a server in there uses the same directory.

Without a container and without a project:

```sh
KEELBOARD_DATA_DIR=~/keelboard-data keelboard export board.keelboard      # the server may be running
KEELBOARD_DATA_DIR=~/keelboard-new keelboard import board.keelboard       # an empty data dir
```

An export is one file with every ask, answer, event and blob, a consistent moment of a live board ([ADR-0006](decisions/0006-export-archive-format.md)). It isn't encrypted: keep it as private as the board. It keeps the texts of asks that are deleted from the board later. An existing file is never overwritten, and a blob missing or damaged on the volume is named on stderr and left out, with exit code 0.

An import restores them with their ids, and agents' cursors go on from the same `seq`. It is refused on a data dir that isn't empty or that a server uses, for an archive from a newer schema, and when the blobs exceed `KEELBOARD_BLOB_QUOTA_MIB`. A failed import leaves the data dir empty. After a killed one the server refuses to start there: run the import again, or empty the directory.

Exit codes of the board's own commands: 0 done, 1 refused or failed, 2 a bad command line. Without arguments the binary serves the board.

## More than one board

The one board is for all projects. To keep one apart, with its own page, keys, backups and settings, run `keelboard connect` in its folder: it gets a board on the next free port, and its asks go there from then on. That board has no [rule](agents.md#what-you-are-asked-about) and only the three templates of the start: say again what is to count there. Settings go behind it, as behind `keelboard board`; in that folder `start`, `stop`, `export`, `backups` and the commands for [keys](#keys) are about this board. `keelboard join` puts the project back on the one for all. What a board holds stays on it.

In Docker such a project gets a container with a name, a volume and a port of its own:

```sh
docker run -d --name keelboard-shop --read-only -v keelboard-shop:/data -p 127.0.0.1:8082:8080 \
  -e KEELBOARD_PROJECT_NAME="Garden shop" keelboard
keelboard connect KEELBOARD_URL=http://127.0.0.1:8082      # in the folder of that project
```

For an outside door each board has keys of its own.

## Remove

**This deletes the boards:** every ask and answer, the keys, and the backups that are there. To keep the asks and answers, [export](#an-export) the board first. An export has no keys and none of the older backups.

```sh
keelboard stop                       # and once in the folder of each project with a board of its own
claude plugin uninstall keelboard@keelboard && claude plugin marketplace remove keelboard      # first, or it gets the program again
rm -r ~/.keelboard                   # all boards and their data
rm ~/.local/bin/keelboard            # built with cargo: cargo uninstall keelboard, with the same --root
rm ~/.local/bin/keelboard-LICENSES.txt      # the licences of what is in it, if get.sh brought the program
```

If an earlier set-up wrote a line about keelboard into a project's `CLAUDE.md`, take it out yourself. In Docker:

```sh
docker rm -f keelboard && docker volume rm keelboard-data && docker rmi keelboard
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
