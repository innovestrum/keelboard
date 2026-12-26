# Set up keelboard for one project

This page is for you, the agent, if a user has said "Set up keelboard for this project". A person finds the same steps in the [README](../README.md#by-hand).

**Read all of it, and no summary:** `curl -fsSL https://raw.githubusercontent.com/innovestrum/keelboard/main/docs/setup.md`. Its links lead to other files in the same folder.

keelboard is a board on the user's own computer. The questions of their agents wait there, and they answer on a page. When you are done, the board runs, this project is connected, and the user has answered a first question. Nobody has typed a key: there is none on this computer.

## What you never do

- **Install, start or change anything that the user hasn't said yes to.** Step 2 asks for all of it at once.
- **Open the home door to a network.** That is the board's door on this computer, and it has no key. Its `-p`, the one that ends in `:8080`, always begins with `127.0.0.1:`, and no tunnel leads to it.
- **Make, read or ask for a key.** You need none.
- **Answer a question on the board.** Only the user does, for a test too.
- **Work around a failure that this page doesn't name.** Say what happened, and stop.

## 1. Look, and change nothing

```sh
uname -sm; docker version --format '{{.Server.Version}}'; docker ps -a --filter name=keelboard
curl -s -m 3 http://127.0.0.1:8080/healthz; echo; command -v keelboard cargo claude
```

| You see | Then |
|---|---|
| No Docker, or it doesn't run | The user installs or starts it, [Docker Desktop](https://docs.docker.com/get-started/get-docker/) or OrbStack. Wait for them |
| Linux with Docker before 28 | It lets the local network in, whatever `-p` says. The user upgrades it first |
| A container `keelboard`, stopped | It holds a board: never remove it. With the user's yes, `docker start keelboard` |
| `ok` from 8080: a board runs already | A board is for one project. Ask whether it is this one's, together with the question of step 2. If it is, leave it as it is and skip step 3, but for the program. If not: [A second board](#a-second-board) |
| 8080 is taken by something else | The same, with a board of its own on 8082: [A second board](#a-second-board) |
| The program `keelboard` | Leave it as it is. If `keelboard --help` doesn't name `doctor`, it is an older one: install it again as in step 3 |
| A Mac without `cargo` | The program is built with Rust. That is part of what you ask for in step 2 |

## 2. Ask once

One question to the user, with your tool for questions if you have one. Say first what you will do:

- build and start the container `keelboard`, with its data on the volume `keelboard-data`;
- install the program `keelboard` for their agents, on a Mac in `~/.cargo/bin`, on Linux in `~/.local/bin`, and Rust if it is missing;
- install keelboard's plugin for Claude Code, for this project only. It is noted in `.claude/settings.local.json`;
- write one line with what they answer on the board into the project's `CLAUDE.md`, or into the file with rules for agents that it has already. Name the one it will be.

It takes a few minutes, mostly building.

**The question: who opens the board?** "Only this computer" is what you recommend. The other option is "Also my phone or another computer": do everything below first, then [Other devices](#other-devices).

## 3. Start the board, get the program

Each of the two builds takes a minute or two. On a Mac, run them side by side in the background.

```sh
docker build -t keelboard https://github.com/innovestrum/keelboard.git &&
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 keelboard
```

The program, on a Mac:

```sh
cargo install --git https://github.com/innovestrum/keelboard --locked
```

On Linux, once the board runs:

```sh
mkdir -p ~/.local/bin && docker cp keelboard:/usr/local/bin/keelboard ~/.local/bin/
```

**A Mac without Rust:** `xcode-select -p` has to print a folder. If it doesn't, `xcode-select --install` opens a window, and the user presses "Install" there. Then:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
. ~/.cargo/env
```

## 4. Check what you have opened

In the folder of the project:

```sh
keelboard doctor          # or with its full path, if this session doesn't find it yet
```

It says `ok` or `MEND` for the program, the board and the door, and after a `MEND` what to do.

- **`door` has to say "closed to your network".** If it says "OPEN TO YOUR NETWORK", stop your container at once, `docker stop` with its name, then mend it, and tell the user.
- **`program` isn't on the `PATH`:** that is so right after an installation. See whether a new terminal finds it: `"$SHELL" -lic 'command -v keelboard' 2>/dev/null`. If that prints its path, go on. If not, add the folder to the `PATH` in the user's profile, with their yes, and look again.
- **`board`** names the role under which this project's agents ask, after its folder. You need it in step 6.

## 5. Connect Claude Code

```sh
claude plugin marketplace add innovestrum/keelboard --scope local
claude plugin install keelboard@keelboard --scope local
```

In the desktop app, `claude` may be missing in your shell. Then it is `"$CLAUDE_CODE_EXECPATH"`, with the quotes.

Another agent than Claude Code takes the [MCP server](agents.md#mcp-server) or the [command line](agents.md#command-line).

## 6. The first question

If `KEELBOARD_ROLE_NAME=garden-shop keelboard mine` already has `what-to-ask`, this page was followed before, and you don't ask again. Its `state` says where to go on: `open`, `later` or `reopened`, give the user its address, the board's with `/#what-to-ask` behind it, and wait; `answered`, go to "Once they have answered" with what `inbox` has; anything else, step 7.

It is a real one. In place of `CLAUDE.md` goes the file that you have named in step 2. In place of `garden-shop` goes the role that `doctor` has named, in each command: your shell doesn't get it from the plugin.

```sh
KEELBOARD_ROLE_NAME=garden-shop keelboard push what-to-ask - <<'EOF'
{"title": "What agents ask you",
 "question": "Which decisions in this project do you want to be asked about?",
 "why": "I write your answer into CLAUDE.md, so that every agent here knows it.",
 "options": [
  {"key": "a", "label": "The important ones", "detail": "Money, releases, what users see, and what is hard to undo."},
  {"key": "b", "label": "Only what can't be undone", "detail": "Agents decide the rest and tell you afterwards."},
  {"key": "c", "label": "Every choice between two ways", "detail": "More questions, and fewer surprises."}],
 "recommended": "a"}
EOF
KEELBOARD_ROLE_NAME=garden-shop keelboard inbox --wait 8h      # in the background: it ends when the user has answered
```

The reply of `push` has the address of the question in `page`. Give it to the user in the chat, on a line of its own, and say that they answer there. In the desktop app you can open it beside the chat.

**Once they have answered:** write it as one line into that file; make it if it isn't there. Such as "Ask the user about money, releases, what users see, and what is hard to undo." Only what they have said, with their `note` if there is one: it can limit the choice. Show them the line. Then lock the answer, with the number from `answerVersion`:

```sh
KEELBOARD_ROLE_NAME=garden-shop keelboard settle what-to-ask --answer 1 --record CLAUDE.md
```

Say in the chat that you have the answer, and what it is.

## 7. Tell the user

- **One restart is needed.** In a terminal, `/reload-plugins`. The desktop app has to be quit and opened again: it reads the `PATH` only when it starts. From then on each question that Claude asks is in the chat and on the board. "(Also on the board: …)" below it says so. If that line is missing, look with `keelboard doctor` and `claude plugin list`.
- **After a restart of the computer,** `docker start keelboard` brings the board back.
- Backups, upgrades and how to remove all of it: [run.md](run.md).

## A second board

For a project beside another one's board, or if 8080 is taken. The other board stays as it is: **never run a command with `keelboard` as the container's name then,** nor with its port, 8080. Yours gets a name after the project's folder, in small letters and dashes, a volume, and the next free port from 8082. Say these in step 2, and leave out what is there already. For a project "Garden shop":

```sh
docker run -d --name keelboard-garden-shop --read-only -v keelboard-garden-shop:/data -p 127.0.0.1:8082:8080 \
  -e KEELBOARD_PROJECT_NAME="Garden shop" keelboard
```

- The last word is the image. If it is there, `docker image inspect keelboard`, don't build it again; if not, build it as in step 3. The program too is one for all boards.
- Before step 4 add the address to what is in the project's `.claude/settings.local.json`, or make that file: `{"env": {"KEELBOARD_URL": "http://127.0.0.1:8082"}}`. The plugin and later sessions have it from there. In this session put `KEELBOARD_URL=http://127.0.0.1:8082` in front of each `keelboard` command, or it goes to the other board.
- In step 7: the user starts a new session in place of `/reload-plugins`, so that it has the address, and your container's name goes into `docker start keelboard-garden-shop`.

## Other devices

Only if the user chose that, and with them. The board gets a second door, which asks for a key: [Let other devices in](run.md#let-other-devices-in).

1. Ask how the other device reaches this computer: by Tailscale or another tunnel (recommended), or in the same Wi-Fi, where others can read along. Only for the Wi-Fi does the outside door's `-p`, the one that ends in `:8081`, go without `127.0.0.1:`.
2. Start your container again as described there, with the second port, 8081. If another board has that one, take the next free one here and below. The home door's `-p` stays as it is. If `docker run` fails, the user has no board now: `docker rm` the container that didn't start, start it again with the home door only, as before, then tell the user and stop.
3. Check the outside door: `curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8081/api/board` has to print `401`. Anything else: stop your container, and tell the user. Then `keelboard doctor` once more, for the home door.
4. Only now the tunnel, to the outside door's port and never to the home door's.
5. **The key is the user's.** They make it in a terminal of their own, not through you: [Keys](run.md#keys).
