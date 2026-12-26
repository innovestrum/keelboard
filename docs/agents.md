# Connect an agent

An agent puts up asks and reads the answers with the `keelboard` program, on the computer where it works. There are two ways, and both use the same seven calls: a [command line](#command-line), for any agent with a terminal, and an [MCP server](#mcp-server), which shows the calls to Claude Code and other clients as tools. For Claude Code a [plugin](#claude-code-plugin) brings the MCP server, and Claude's own questions are on the board too. A program of your own can use [HTTP](http.md#calls-for-agents).

## Install it

On a Mac, build it from source with [Rust](https://rustup.rs) 1.89 or newer and Apple's command line tools (`xcode-select --install`). There is no ready-made Mac program yet:

```sh
cargo install --git https://github.com/innovestrum/keelboard --locked
```

The same command again brings a newer one. On Linux it works too, or copy the program out of the container, for the same kind of processor: `docker cp keelboard:/usr/local/bin/keelboard ~/.local/bin/`. Nobody has tried it on Windows yet.

**To see whether all is set up,** run `keelboard doctor` in the folder of the project. It looks whether this session finds the program, whether the board answers and under which role this project's agents ask, and whether the board is closed to the network. It looks at the board in `KEELBOARD_URL`, or on port 8080. A terminal doesn't have what stands in the project's `.claude/settings.local.json`: put the address of another board, or another role's name, in front of the command there. After a `MEND` it says what to do; the exit code is 1 then. Unlike the other commands it prints plain lines ([ADR-0022](decisions/0022-set-up-by-the-agent.md)). The whole set-up, from nothing to a first answer, is [a page that an agent follows](setup.md).

## Say which role it is

```sh
export KEELBOARD_ROLE_NAME=engineering
```

That is all for a board on this computer. Any name will do: up to 32 lower-case letters, digits and `-`, a letter first, not `owner`. **A mistyped name is another role:** its asks come up under that name, and it finds none of the others'. Set it once for a project, so that it is the same in every call.

A board's [outside door](run.md#let-other-devices-in) takes no name, only a token. Make one as in [Keys](run.md#keys), and set `KEELBOARD_TOKEN_FILE=~/engineering.token` in place of the name. It works at home too, so agents that have one need no change.

| Variable | Default | Meaning |
|---|---|---|
| `KEELBOARD_ROLE_NAME` | none | The role, at the home door. Refused beside a token: one of the two would be ignored. |
| `KEELBOARD_TOKEN_FILE` | none | The file with the role's token. Refused if other users can open it: `chmod 600`. |
| `KEELBOARD_TOKEN` | none | The token itself, where a file isn't possible. Set one of the three. |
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
keelboard push checkout-look ask.json        # {"id":"checkout-look",…,"page":"http://127.0.0.1:8080/#checkout-look"}
keelboard inbox --wait 8h                    # ends when the owner has answered, and prints the answer
echo "The new button goes live." >> decisions.md
keelboard settle checkout-look --answer 1 --record decisions.md
```

- **`page` in the reply is the address of the ask.** The agent gives it to the owner in the chat. A draft has none.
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
- **`"several": true` lets the owner choose any number of the options,** also none of them. The answer then has `choices` in place of `choice`, and `labels` beside it: `{"kind": "choices", "choices": ["a", "c"], "labels": ["Home page", "Checkout"]}`, both empty for "None of these". A table or pictures beside it only show: the options are chosen in the page's own list ([ADR-0008](decisions/0008-ask-format.md#several-options-149)).
- **Only the owner answers, and the board writes down how each answer came:** `at`, `auth` for the door, and `via`. `{"kind": "page"}` is the board's page. With `{"kind": "direct"}` a program has answered: have the owner confirm it before you act on it. With `{"kind": "unknown"}` nobody knows: it is from before this was written down, or a browser or a program sent it that names an `Origin` but not the page. An answer that came after the upgrade and says `unknown` is worth asking about. What it can't show: [who gave an answer](run.md#who-gave-an-answer).
- **An answer that the owner gave elsewhere,** in the chat for example, goes on the board with `keelboard relay checkout-look --version 1 --choice a --quote "Yes, put it live" --record decisions.md`. The ask is settled then, and its archive entry says that your role relayed it. `--quote` is the owner's own words and `--link` the place where they said it: at least one has to be there. For an ask with `several` it is `--choices a,c`, and `--choices ""` for none of them. Without either the quote is the answer. `later` in the reply is what they had written on the board with "Later": read it before you act. **Only what they really said, never what you conclude.** An answer on the board wins, and once the owner has reopened the ask only they can answer it ([ADR-0021](decisions/0021-relayed-answer.md)).
- **Each command prints one line of JSON,** a refusal too, with its `code`. Notes go to standard error. The exit code says what to do next:

| Exit code | Means |
|---|---|
| 0 | Done. For `--wait`: there is something new |
| 1 | The board or this computer failed |
| 2 | The command, the ask or a file is wrong |
| 3 | Refused as things stand: read `code`, and `answer` if it is there |
| 4 | No reply, or the board is busy: the same command again, later |
| 5 | The role, its token, the address or the board's version is wrong, or this isn't allowed: that takes a person |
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

With it, a question that Claude asks by itself is in the chat and on the board at the same time, without a rule in the project ([ADR-0018](decisions/0018-claude-code-plugin.md)). The first answer counts, and the question goes away in the other place. The plugin brings the [MCP server](#mcp-server), hooks around Claude's tool `AskUserQuestion` and a short skill. It installs no program: first [install it](#install-it), new enough that `keelboard hook --help` prints how it is used. Then, in the folder of the project:

```sh
claude plugin marketplace add innovestrum/keelboard --scope local
claude plugin install keelboard@keelboard --scope local     # this project, only for you; both without --scope: all your projects
```

**A board on http://127.0.0.1:8080 needs no settings.** The role is then named after the project's folder: `Garden Shop` is `garden-shop`. A name or a token in the project's [settings file](#mcp-server) goes before it. Set a name there if two projects have folders of the same name, or if the agent runs `keelboard` in its shell too, which doesn't get the folder's name.

A session that is open already needs `/reload-plugins`. An MCP server that you added with `claude mcp add keelboard -- keelboard mcp` may stay: Claude Code starts the same command once, yours, with your settings.

| | What happens |
|---|---|
| Claude asks one to four questions, with one option to choose or several | They are in the chat, with the board's address below, and on the board together. Once all are answered in one of the two, Claude goes on. It gets the option or all of them, with your note if there is one, or your own words |
| You answer in the chat | The board has the answer too, [relayed](decisions/0021-relayed-answer.md): the archive shows your choice, your words and "Claude Code's chat in …" as where you said it, and you can reopen it. If some had an answer on the board already, the chat counts, and the board says so with both answers |
| You close the question in the chat, press Esc or end the session | The asks are taken back, at the latest at the end of Claude's turn. An answer that was there already stays in the agent's inbox, and an ask that you put off with a note stays open, for `mine` |
| Nobody answers for 8 hours, or you remove an ask on the board | The board gives the question up, but for an ask that you put off with a note, and the chat still has it |
| A question with a preview; on a board that wasn't upgraded also one where you may choose several options | It is in the chat only, together with the others of the same call |
| No board or no program | The questions are in the chat only, as without the plugin |

- **Beside the chat:** in the desktop app, ask Claude to open http://127.0.0.1:8080 in its browser. An agent that clicks in that window looks like you to the board; the skill forbids it, and nothing stops it.
- **If a question doesn't come to the board,** `claude --debug-file hook.log` writes down why: look for "in the chat only". "no keelboard program here" can also mean that the desktop app was open when you installed the program: it reads the `PATH` from your shell's profile only when it starts. Quit it and open it again. `keelboard doctor`, run by Claude, tells whether the program is on the `PATH`.
- **Off for one project:** `claude plugin disable keelboard@keelboard --scope local` in its folder; `enable` turns it on again. **Remove it:** `claude plugin uninstall keelboard@keelboard`, with the `--scope` it was installed with, and `claude plugin marketplace remove keelboard`. Your board stays as it is.
- **Update:** `claude plugin marketplace update keelboard`, then `claude plugin update keelboard@keelboard` with the same `--scope`, and a new session. This doesn't update the program: [install it](#install-it) again.
- **Tried with** Claude Code 2.1.355 and 2.1.358. Taking the asks back at Esc needs 2.1.335 or newer.

### The hooks' commands

`keelboard hook say-where`, `hook ask-user-question --wait 8h` and `hook chat-went-on` are for the plugin's [hooks](https://code.claude.com/docs/en/hooks), and [`hooks.json`](../plugin/hooks/hooks.json) shows which is for what event. Unlike the other commands they always end with exit code 0, and say on standard error what was in the way. They read one variable more than the others, `KEELBOARD_PROJECT_DIR`: the folder that the role is named after if neither a name nor a token is set.

## MCP server

The same calls as tools, for Claude Code and other MCP clients ([ADR-0016](decisions/0016-mcp-server.md)). `keelboard mcp` runs on the computer where the agent works. The client starts it, not you. [Install the program](#install-it) first.

**Claude Code, for you in one project.** Put the settings into the project's `.claude/settings.local.json`, which git should ignore. Then the server has them, and the agent's shell too:

```json
{"env": {"KEELBOARD_ROLE_NAME": "engineering"}}
```

```sh
claude mcp add keelboard -- keelboard mcp
claude mcp list                              # keelboard: … ✔ Connected
```

If `KEELBOARD_ROLE_NAME` is exported in the terminal in which you start `claude`, the first step isn't needed: the server and the agent's shell both get it from there. A client that you start in another way, such as a desktop app or an editor, doesn't see that variable.

"Connected" says that the server runs, not that it reaches the board: ask the agent to read the inbox. With the settings only in the server, `claude mcp add keelboard --env KEELBOARD_ROLE_NAME=engineering -- keelboard mcp`, the tools work and the wait in the background, below, doesn't.

**For everybody in a project,** `.mcp.json` in its root. The role isn't in it: each person sets the name, or a token, in `.claude/settings.local.json`, and one beside the other is refused:

```json
{"mcpServers": {"keelboard": {"command": "keelboard", "args": ["mcp"]}}}
```

Another client gets the same command, `keelboard mcp`, and the variable `KEELBOARD_ROLE_NAME`. Use the full path of the program if the client doesn't find it. Only Claude Code has been tried.

| Tool | Arguments |
|---|---|
| `push` | `id` and `ask`; `version` corrects one; `publish: true` with `version` puts a reviewed draft up |
| `inbox` | none, or `waitSeconds` up to 50, and `since` |
| `settle` | `id`, and `answerVersion` or `removed: true`; `record` |
| `relay` | `id`, `version`, and `quote`, `link` or both; `choice` or `choices`, `record` |
| `withdraw` | `id`, `version`, `reason` |
| `mine` | none, or `id`, and `dir` to save its files in |
| `template` | `action`: `list` and `guide` take nothing more; `try` takes `path`, and `ask`, the file of one; `save` takes `name`, `path`, and `version` to replace; `read` takes `name`, and `path` to save it as and `version`; `remove` takes `name` and `version` |

- **Paths are absolute:** `path` of a file in an ask or of a template, `ask` and `dir`. The server may run in another directory than the agent.
- **`push` can send any file that you can read** to the board, except one with a whole key of the board's in plain text. One that was packed or split first goes through. Rules in the client that keep an agent from reading a file don't apply to it. Let the client ask you before a `push` if that matters.
- **A refusal is an error with JSON:** `code`, `message`, what it brings, such as the new `answer`, and in `next` what to do.
- **To wait for hours,** the agent runs `keelboard inbox --wait 8h` in the background. Claude Code tells it when that ends. Allow it with `Bash(keelboard inbox:*)`.
- **Without a role or a board** the server starts all the same, and each tool says what is missing. A new token in the same file counts at once; a changed variable needs a new session.
