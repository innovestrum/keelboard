# Connect an agent

An agent puts up asks and reads the answers with the `keelboard` program, on the computer where it works. There are two ways, and both use the same six calls: a [command line](#command-line), for any agent with a terminal, and an [MCP server](#mcp-server), which shows the calls to Claude Code and other clients as tools. For Claude Code a [plugin](#claude-code-plugin) brings the MCP server, and Claude's own questions come to the board too. A program of your own can use [HTTP](http.md#calls-for-agents).

## Install it

On a Mac, build it from source with [Rust](https://rustup.rs) 1.89 or newer and Apple's command line tools (`xcode-select --install`). There is no ready-made Mac program yet:

```sh
cargo install --git https://github.com/innovestrum/keelboard --locked
```

The same command again brings a newer one. On Linux it works too, or copy the program out of the container, for the same kind of processor: `docker cp keelboard:/usr/local/bin/keelboard ~/.local/bin/`. Nobody has tried it on Windows yet.

## Tell it where the token is

Make the token as in [Keys](run.md#keys), then:

```sh
export KEELBOARD_TOKEN_FILE=~/engineering.token
```

| Variable | Default | Meaning |
|---|---|---|
| `KEELBOARD_TOKEN_FILE` | none | The file with the role's token. Refused if other users can open it: `chmod 600`. |
| `KEELBOARD_TOKEN` | none | The token itself, where a file isn't possible. Set one of the two. |
| `KEELBOARD_URL` | `http://127.0.0.1:8080` | The board. Only `localhost`, `127.0.0.1` or `[::1]`: over plain `http` to another computer anybody on the way could read the token, and `https` comes with hosting. |

## Command line

`keelboard --help` is all an agent needs to read ([ADR-0015](decisions/0015-command-line-for-agents.md)). One round:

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
- **What a template adds** comes back in the answer: `words` that the owner has read, and `data` for the agent; the three above only choose. If a template fails on the owner's page, `inbox` has `problems`, with the reason and the line. The owner can answer all the same. The three put a line in the place of what was not sent, such as an empty list or a name that is no file of the ask, and show the rest; `problems` then names the place: `pairs[0].after has nothing to show`. A `kb-media` in a template of your own does the same for a name that is no file of the ask.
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

When no template fits a question, the agent writes the form that the question needs, and every later session uses it by its name ([ADR-0017](decisions/0017-templates.md)):

```sh
keelboard template guide                             # how to write one: 5 KB of text, the only command that prints no JSON
keelboard template try seats.html --data ask.json    # {"open":"seats.try.html"}
keelboard template save seats seats.html             # {"name":"seats","version":1}
keelboard template list                              # each with what it is for and an example of its data
keelboard push hall-friday ask.json                  # "template": "seats", "data": {…} in the ask
```

- **An example** is [free-delivery.html](examples/free-delivery.html), the form with the slider in the README. `keelboard template try` opens it with the data it brings.
- **A template is one HTML file** with its own CSS and JS, up to 1 MiB. Its `<title>` says what it is for, and `<script type="application/json" id="example">` shows its `data`. It runs in a sandboxed frame and loads nothing from the internet.
- **`guide` and `try` need no board and no token.** `try` writes one file that works in any browser. A bar in it shows what would be sent and what is refused, and plays the owner: another option, words taken away, the ask opened again or corrected. For a real correction `ask.json` is a list of two asks, before and after. It never reads a file that the template's own example names. The file runs the template's code without the board's headers, so try another agent's template only with data that may be seen.
- **Every role may replace or remove a template,** and the event log says who did. Nothing brings the old file back once no ask or answer needs it: save it again. To replace one, `save` takes `--version` with the version that is there; without it, another file under a used name is refused. The three that are built in are version 0.
- **An ask keeps the version it was pushed with,** also after the template is changed or removed. To show an open ask with a mended template, push it again with `--version`. `template read seats --version 1` gives an older one while an ask or a sent answer on the board has it. What the owner has marked and not sent doesn't keep it.
- **`template read table --out mine.html`** is a way to start from one of ours. It writes over no file that has something else in it, and only one whose name ends in `.html`.

The other commands in `--help`, such as `role-token` and `export`, are for the board itself and run where it runs: in a container, `docker exec keelboard keelboard roles`. Without a command the program serves a board.

## Claude Code plugin

With it, the questions that Claude asks by itself wait on the board, without a rule in the project ([ADR-0018](decisions/0018-claude-code-plugin.md)). It brings the [MCP server](#mcp-server), a hook on Claude's tool `AskUserQuestion` and a short skill. It installs no program and makes no token: first [install the program](#install-it), new enough that `keelboard hook --help` prints how it is used, and [tell it where the token is](#tell-it-where-the-token-is), for the desktop app in the project's [settings file](#mcp-server). Then, in the folder of the project:

```sh
claude plugin marketplace add innovestrum/keelboard
claude plugin install keelboard@keelboard --scope local     # this project, only for you; without --scope: all your projects
```

A session that is open already needs `/reload-plugins`. An MCP server that you added with `claude mcp add keelboard -- keelboard mcp` may stay: Claude Code starts the same command once.

| What Claude asks | What happens |
|---|---|
| One to four questions, one option each | They go on the board together. When all are answered, Claude goes on. It gets the option, the option and your note, or your own words |
| You don't answer within 55 minutes, or remove an ask | The questions come up in the chat, and the asks leave the board. Claude also gets what you had answered by then |
| You press Esc in the chat, or close the session | The asks are taken back. An answer that was there already stays in the agent's inbox |
| A question where you may choose several options, or one with a preview | It comes up in the chat, together with the others of the same call ([#149](https://github.com/innovestrum/keelboard/issues/149)) |
| No board, no token, no program | The questions come up in the chat, as without the plugin. A board that is off costs a second |

- **While it waits, the chat shows only a line,** "Asking on the keelboard board". To answer in the chat instead, press Esc and write.
- **Beside the chat:** in the desktop app, ask Claude to open http://127.0.0.1:8080 in its browser. Sign in there yourself. An agent that clicks in that window looks like you to the board; the skill forbids it, and nothing stops it. Pictures of an ask don't load in that window yet ([#147](https://github.com/innovestrum/keelboard/issues/147)).
- **If a question doesn't come to the board,** `claude --debug-file hook.log` writes down why: look for "the chat asks". "no keelboard program here" can also mean that the desktop app doesn't find it: it may not know the `PATH` of your terminal.
- **Off for one project:** `claude plugin disable keelboard@keelboard --scope local` in its folder; `enable` turns it on again. **Remove it:** `claude plugin uninstall keelboard@keelboard`, with the `--scope` it was installed with, and `claude plugin marketplace remove keelboard`. Your board stays as it is.
- **Update:** `claude plugin marketplace update keelboard`, then `claude plugin update keelboard@keelboard` with the same `--scope`, and a new session. This doesn't update the program: [install it](#install-it) again.

### The hook's command

`keelboard hook ask-user-question --wait 55m` is for a [hook](https://code.claude.com/docs/en/hooks) of Claude Code on its tool `AskUserQuestion` ([ADR-0018](decisions/0018-claude-code-plugin.md)). It puts Claude's questions on the board and gives Claude the owner's answers. If there is no board, or not every question has an answer in time, it makes no decision, and the chat asks as usual. Claude then also gets what the owner had said on the board by that time. Unlike the other commands it always ends with exit code 0, and says on standard error why the chat asks.

## MCP server

The same calls as tools, for Claude Code and other MCP clients ([ADR-0016](decisions/0016-mcp-server.md)). `keelboard mcp` runs on the computer where the agent works. The client starts it, not you. [Install the program](#install-it) and [make a token](run.md#keys) first.

**Claude Code, for you in one project.** Put the settings into the project's `.claude/settings.local.json`, which git should ignore. Then the server has them, and the agent's shell too:

```json
{"env": {"KEELBOARD_TOKEN_FILE": "/Users/me/engineering.token"}}
```

```sh
claude mcp add keelboard -- keelboard mcp
claude mcp list                              # keelboard: … ✔ Connected
```

If `KEELBOARD_TOKEN_FILE` is exported in the terminal in which you start `claude`, the first step isn't needed: the server and the agent's shell both get it from there. A client that you start in another way, such as a desktop app or an editor, doesn't see that variable.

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
