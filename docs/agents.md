# Connect an agent

An agent puts up asks and reads the answers with the `keelboard` program, on the computer where it works. There are two ways, and both use the same calls: a [command line](#command-line), for any agent with a terminal, and an [MCP server](#mcp-server), which shows the calls to Claude Code and other clients as tools. For Claude Code a [plugin](#claude-code-plugin) brings the MCP server, and Claude's own questions are on the board too. A program of your own can use [HTTP](http.md#calls-for-agents).

## Install it

For Claude Code the [plugin](#claude-code-plugin) does this [by itself](#the-first-start), or `/keelboard:settings`. By hand, in a clone of the repository:

```sh
sh plugin/get.sh            # or: sh plugin/get.sh <folder>
```

It fetches the ready-made program of the last release for a Mac or Linux, refuses it if its checksum isn't the one in [`plugin/program.txt`](../plugin/program.txt), and puts it into `~/.local/bin` ([ADR-0023](decisions/0023-ready-made-programs.md)). Beside it go the licence texts of all that is in it, as `keelboard-LICENSES.txt`. If your terminal doesn't look there, it prints the line to add. `KEELBOARD_DOWNLOAD_URL` names a mirror: a folder with the files of that same release, over HTTPS. The plugin itself never uses it. Where there is no ready-made one, it says how to build the program, which takes [Rust](https://rustup.rs) 1.89 or newer and a C compiler (on a Mac `xcode-select --install`):

```sh
cargo install --git https://github.com/innovestrum/keelboard --locked --root ~/.local
```

For a newer one on a board in use see [upgrade](run.md#upgrade). `keelboard --version` says which you have; two that end in `-dev` can't be told apart. On Linux you can also copy it out of the container, for the same kind of processor: `docker cp keelboard:/usr/local/bin/keelboard ~/.local/bin/`. Nobody has tried it on Windows yet.

**In a project nothing has to be set up** with the [plugin](#claude-code-plugin). Nor for another client with the [MCP server](#mcp-server): its first call starts the board and puts the project on it. For an agent that has only the command line run `keelboard join` once in the project's folder ([more](run.md#by-hand)).

**To see whether all is set up,** run `keelboard doctor` there. It says what the project is called and which folders are in it, what the owner wants to be [asked about](#what-you-are-asked-about), its templates and the language of the page. It looks whether the plugin finds the program, whether the project is on a board, whether that answers, in which version, and under which role the agents ask, and whether both doors of the board are as closed as they should be. After a `MEND` it says what to do; the exit code is 1 then. `join`, `board`, `connect`, `disconnect`, `start`, `stop` and `doctor` print plain lines, unlike the other commands ([ADR-0022](decisions/0022-set-up-with-the-plugin.md)).

## Say which role it is

**In a project on the board there is nothing to say:** every command finds the project by the folder that it is called in, and the role is named after it, `Garden Shop` is `garden-shop`. **For several roles in one project, such as engineering and product, each agent says its own,** if its instructions give it one: `role` in the tools `create_or_update_ask` and `read_answers`, `--role engineering` on the command line, or `"role"` in the ask. The page shows it beside the ask, in the agent's words. Nothing has to be set ([ADR-0026](decisions/0026-roles-and-sessions.md)).

**With the plugin an answer goes to the session of Claude Code that asked.** If that one has ended, or was cleared with `/clear`, the next one that says the same role finds the answer in its inbox, marked `"askedBy": "an earlier session"`; one that was asked without a role goes to the next session of the project. Several can be told of it then, and the first to settle wins. A subagent counts as its session, and can say a role of its own. `unclaimed` beside the answers names roles whose answers nobody has come for: an agent may have said its role in other words before. Other clients have all answers of their role, as with a set name, below.

**A new session hears by itself of what others have left:** at its start and after `/clear` one line names the asks of the project, by their ids, that a session which has ended has left with your answer, or that you have reopened. Without any there is no line. It says where the session reads those of its own role, and it changes neither who gets an answer nor who is woken. `claude -p` gets none, nor does a session with a set role or a token. **What is with another session** that is there, the list of its asks names in `withAnotherSession`: the ids of open asks of the same role, not what you have said to them.

**To replace a session by a new one,** tell the new one to take over the old one's questions. It calls the tool `take_over_asks`, or `keelboard take-over-asks`, and has all asks of its role that aren't settled, also those you have put off or answered. From then on your answers go to it and wake it, and the old session hears nothing of them, open or closed. The reply names what the new one has: `{"yours": [{"id": "guest-orders", "question": "Can guests order?", "state": "open"}], "wakes": true}`. With an id it is that one ask only, or all questions of its dialog. Where no session says a role, all of them have the same one: if several are at work in the project, name the ids. If there is nothing of another session under its role, `others` names what is there under another one or under none: the old session may have said its role in other words, or not yet. It is for sessions of Claude Code with the plugin: any other client, and a session with a set role, has all answers of its role in any case, is told `no_session`, and also goes on having what another one has taken ([ADR-0026](decisions/0026-roles-and-sessions.md#a-session-that-goes-on-in-the-place-of-another-one-299)).

**An agent sees and changes only the asks of its own project.** It writes their ids short, `guest-orders`; only in the address on the page does the project stand before it, `/#garden-shop:guest-orders`. An agent outside of any project says its name, for the board that `KEELBOARD_URL` names; its asks are then those of the project that this board itself is named after. Through the plugin that takes a token:

```sh
export KEELBOARD_ROLE_NAME=engineering
```

Any name will do: up to 32 lower-case letters, digits and `-`, a letter first, not `owner`. **A mistyped name is another role:** its asks come up under that name, and it finds none of the others'. Set it once, so that it is the same in every call. In a project it takes the place of what the agent says itself, and every session with it has all answers of that role.

A board's [outside door](run.md#let-other-devices-in) takes no name, only a token. Make one as in [Keys](run.md#keys), and set `KEELBOARD_TOKEN_FILE=~/engineering.token` in place of the name. It works at home too, so agents that have one need no change. Its asks are those of the project that the board itself is named after, in whatever folder it is used.

| Variable | Default | Meaning |
|---|---|---|
| `KEELBOARD_ROLE_NAME` | what the agent says, else the project's name | The role, at the home door. Another `role` beside it is refused. The variable is refused beside a token: one of the two would be ignored. Another `role` that the agent says beside a token is refused only where an ask is put up, and the other calls are those of the token's role. |
| `KEELBOARD_TOKEN_FILE` | none | The file with the role's token. Refused if other users can open it: `chmod 600`. |
| `KEELBOARD_TOKEN` | none | The token itself, where a file isn't possible. Set one of the three. |
| `KEELBOARD_URL` | the board that the project is on, else `http://127.0.0.1:8080` | The board. Only `localhost`, `127.0.0.1` or `[::1]`: over plain `http` to another computer anybody on the way could read the token, and `https` comes with hosting. |

## Command line

`keelboard --help` is all an agent needs to read ([ADR-0015](decisions/0015-command-line-for-agents.md)). One round:

```sh
cat > ask.json <<'EOF'
{"title": "The checkout button", "question": "Does the new one go live?",
 "options": [{"key": "a", "label": "Yes"}, {"key": "b", "label": "No, keep the old one"}],
 "template": "compare",
 "data": {"pairs": [{"before": {"path": "before.png"}, "after": {"path": "after.png"}}], "options": ["b", "a"]}}
EOF
keelboard create-or-update-ask checkout-look ask.json    # {"id":"checkout-look",…,"page":"http://127.0.0.1:8080/#checkout-look"}
keelboard read-answers --wait 8h                         # ends when the owner has answered, and prints the answer
echo "The new button goes live." >> decisions.md
keelboard settle-answer checkout-look --answer 1 --record decisions.md
```

- **`page` in the reply is the address of the ask.** The agent gives it to the owner in the chat. A draft has none.
- **The same ask once more changes nothing,** and says so: `"unchanged": true`. An ask that another session has put up stays with that one. Then the reply has `staysWith` and no `wakes`, also with the same template or rule once more. `"another session"` is there, and the answer goes to it. `"an earlier session"` has ended: the answer [wakes it](#your-answer-wakes-a-closed-session), and is in your own inbox only while that session stays closed.
- **`path` is a file on this computer.** Its type comes from its name; `"type": "audio/webm"` beside `path` says otherwise. In the ask's `data`, `{"path": "rows.json"}` sends a file too and becomes its address. The ask and its files go up together or not at all.
- **`template`** in the ask says how its `data` is drawn, and the owner can choose in it. `dataLacks` in the reply names what is missing. A project has [a set of them](#the-templates-of-a-project); three are there from the start:
  - **`compare`** is for "does the change go live?", as above. The two pictures change places on the same spot at a click or a key. They also stand side by side, and open in the full window. `options` puts a button for each option below them. There can be several pairs, each with a `caption`. Without `before` it shows the one picture as new.
  - **`gallery`** is for "which one?" among pictures, clips or sounds: `{"items": [{"file": {"path": "a.png"}, "caption": "With a photo", "option": "a"}]}`. `caption` and `option` can be left out. With two to six pictures, each for an option, all are in sight and the recommended one is large; without a recommendation all are equal. Otherwise one is large and the others stand in a row with it. None is drawn larger than its own pixels, so send screenshots in full size.
  - **`table`** is for a decision by numbers: `{"head": ["Who pays", "Left for us"], "rows": [["The customer", "86,400"], ["The shop", "78,000"]], "options": ["a", "b"]}`, one option's key for each row; `caption` and `note` may be there too.
- **`files`** needs no template: `"files": [{"name": "The new page", "path": "new.png"}]`. The page shows pictures, clips and sounds as a `gallery` without options, and any other file as a download.
- **What a template adds** comes back in the answer: `words` that the owner has read, and `data` for the agent; the three above only choose. If a template fails on the owner's page, `read-answers` has `problems`, with the reason and the line. The owner can answer all the same. The three put a line in the place of what was not sent, such as an empty list or a name that is no file of the ask, and show the rest; `problems` then names the place: `pairs[0].after has nothing to show`. A `kb-media` in a template of your own does the same for a name that is no file of the ask.
- **A draft** is `create-or-update-ask … --draft`. Another role reads it with `list-asks checkout-look --files review/`, which saves the pictures there, and `create-or-update-ask checkout-look --publish --version 1` puts it before the owner.
- **`read-answers --wait`** is for the background: whoever runs it is told when it ends. While it runs, the owner's page says that an agent is listening. It ends at once if there is something to settle already, and it waits on while the board restarts.
- **`--quiet 60s`** beside it, `read-answers --wait 8h --quiet 60s`, lets the owner finish: the wait then ends once something is there and the owner has done nothing new for 60 s. Several answers in a row are one wake, and an answer that was changed meanwhile comes as it is at the end. `--wait` stays the limit. Until the end the page doesn't say that an agent has fetched the answers. Without `--quiet` the first answer ends the wait. It needs a board of the same version or newer.
- **`"several": true` lets the owner choose any number of the options,** also none of them. The answer then has `choices` in place of `choice`, and `labels` beside it: `{"kind": "choices", "choices": ["a", "c"], "labels": ["Home page", "Checkout"]}`, both empty for "None of these". A table or pictures beside it only show: the options are chosen in the page's own list ([ADR-0008](decisions/0008-ask-format.md#several-options-149)).
- **Only the owner answers, and the board writes down how each answer came:** `at`, `auth` for the door, and `via`. `{"kind": "page"}` is the board's page. With `{"kind": "direct"}` a program has answered. With `{"kind": "unknown"}` nobody knows: it is from before this was written down, or a browser or a program sent it that names an `Origin` but not the page. As long as such an answer can be settled, `next` beside it says to ask the owner first. What it can't show: [who gave an answer](run.md#who-gave-an-answer).
- **An answer that the owner gave elsewhere,** in the chat for example, goes on the board with `keelboard relay-owner-words checkout-look --version 1 --choice a --quote "Yes, put it live" --record decisions.md`. The ask is settled then, and its archive entry says that your role relayed it. `--quote` is the owner's own words and `--link` the place where they said it: at least one has to be there. For an ask with `several` it is `--choices a,c`, and `--choices ""` for none of them. Without either the quote is the answer. `later` in the reply is what they had written on the board with "Later": read it before you act. **Only what they really said, never what you conclude.** An answer on the board wins, and once the owner has reopened the ask only they can answer it ([ADR-0021](decisions/0021-relayed-answer.md)).
- **If they will answer it within days,** "I'll tell you tomorrow": `keelboard relay-owner-words checkout-look --version 1 --later --quote "I'll tell you tomorrow"`. The ask goes under "For later" and stays unanswered, and their answer comes as always. A `--record` beside it is left out: nothing is decided yet. It works too for an ask that you, or a hook of the plugin, have taken back, with the version that it has since. Only when they say so. "Put it into the tasks, after the launch" is no "later": they have decided, and the work belongs in the project's own records ([ADR-0021](decisions/0021-relayed-answer.md#put-off-elsewhere-256)).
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

### The templates of a project

Each project has a set of templates, `compare`, `gallery` and `table` from the start, and its asks can name no others: `unknown_template` says which there are. An ask that none of them fits goes up without `template` and `data`. **A changed or a new one comes into the set only by the owner's yes on the board** ([ADR-0017](decisions/0017-templates.md#the-set-of-a-project-and-the-owners-yes-175)). An agent takes one that can show what is to be decided; if one nearly can, it proposes a change of it; and only if none can, it proposes a new one, for all questions of the kind, without being asked. What a picture is for, agents are told in the tool `create_or_update_ask`, in `--help` and in the guide: the owner sees from it, without reading, how the options differ in what decides and why one is recommended ([why](decisions/0018-claude-code-plugin.md#what-a-picture-is-for-266)).

```sh
keelboard manage-templates list                              # the set, each with what it is for and an example of its data
keelboard manage-templates guide                             # how to write one: 5 KB of text, the only command that prints no JSON
keelboard manage-templates try seats.html --data ask.json    # {"open":"seats.try.html"}
keelboard manage-templates save seats seats.html --data ask.json
                                                             # {"name":"seats","version":1,"state":"proposed","ask":"template-seats-1","page":…}
keelboard read-answers --wait 8h                             # "choice": "a" is the owner's yes
keelboard create-or-update-ask hall-friday ask.json          # "template": "seats", "data": {…} in the ask
```

- **`save` puts up an ask,** in the board's own words and the language of the page. The owner sees the template in it with the ask of `--data`, or with the example in its file. If that example names files, `--data` has to be there, with real ones. What they press in the example is no answer. `remove` asks in the same way.
- **The yes counts from the moment of the answer,** and only from the board's page: `relay-owner-words` is refused (`only_on_page`). Settle the ask like any other. Until then, and after a reopening, the owner can change their mind, and the set follows.
- **Each project has its own set,** and one project's yes changes no other's. Templates that were saved before there were sets are in the set of every project that the board knew at the upgrade.
- **A template is one HTML file** with its own CSS and JS, up to 1 MiB. Its `<title>` says what it is for, and `<script type="application/json" id="example">` shows its `data`. It runs in a sandboxed frame and loads nothing from the internet.
- **`guide` and `try` need no board and no token.** `try` writes one file that works in any browser. A bar in it shows what would be sent and what is refused, and plays the owner: another option, words taken away, the ask opened again or corrected. For a real correction `ask.json` is a list of two asks, before and after. It never reads a file that the template's own example names. The file runs the template's code without the board's headers, so try another agent's template only with data that may be seen.
- **Under a name of the set, `save` takes `--version`** with the version that is there; without it, another file is refused. The three that are built in are version 0. Once a yes has replaced a template and its ask has left the board, nothing brings the old file back but to save it again.
- **An ask keeps the version it was put up with,** also after the template is changed or removed. To show an open ask with a mended template, send it again with `--version`. `manage-templates read seats --version 1` gives an older one while an ask or a sent answer on the board has it. What the owner has marked and not sent doesn't keep it.
- **`manage-templates read table --out mine.html`** is a way to start from one of ours. It writes over no file that has something else in it, and only one whose name ends in `.html`.

#### Examples to try

The five questions in the README are in [`docs/examples/`](examples/), each a template and, in the `.json` of the same name, the ask it is shown with. In a clone of the repository this writes a file that opens in any browser, without a board:

```sh
keelboard manage-templates try docs/examples/garden-gate.html --data docs/examples/garden-gate.json
```

| Example | What it shows |
|---|---|
| [`second-shop`](examples/second-shop.html) | Places on a map, each with a circle that grows with the number that decides, such as how many people pass |
| [`garden-gate`](examples/garden-gate.html) | How a gate opens, and whom it hits: play it, and stand elsewhere |
| [`new-floor`](examples/new-floor.html) | A month in a calendar with the weeks to choose from: red where a special day falls in one, green where none does |
| [`school-front`](examples/school-front.html) | A house in several colours side by side, and all of them get dark together |
| [`free-delivery`](examples/free-delivery.html) | An amount to choose on a chart of what each one brings: press a bar. It sends the amount, and needs no options |

A project of yours can start from one of them: change it, and `save` it there.

The other commands in `--help`, such as `role-token` and `export`, are for the board itself and run where it runs: in a container, `docker exec keelboard keelboard roles`. Without a command the program serves a board.

## Claude Code plugin

With it, Claude puts what you only have to decide on the board, and asks in the chat what you have to do something for. The board then says that this session waits, and leads you there ([ADR-0032](decisions/0032-a-question-in-the-chat-is-answered-there.md)). The dialogs that Claude opens with its own tool are in the chat and on the board at the same time ([ADR-0018](decisions/0018-claude-code-plugin.md)): the first answer counts, and the question goes away in the other place. No project needs a rule for any of this. The plugin brings the command `/keelboard:settings`, a hook that starts the board, hooks for Claude's questions, [a pane beside the chat](#what-waits-beside-the-chat), the [MCP server](#mcp-server) and a short skill for asking.

```sh
claude plugin marketplace add innovestrum/keelboard
claude plugin install keelboard@keelboard
```

**One board is for all your projects,** and each project is on it from the moment you open Claude Code there ([ADR-0025](decisions/0025-one-board-for-all-projects.md)). Every ask shows whose it is: the project, and the agent's role, or the title that you gave the session with `/rename` or `--name`. The first time the chat says once where the board is. Nothing is written into a project.

- **What a project is:** the git repository that you have opened, or the folder if there is none. Subfolders and Claude Code's worktrees belong to it; a worktree elsewhere is a project of its own. Your home folder, `/` and temporary folders are none, and there the plugin does nothing.
- **To leave a project out:** `keelboard disconnect` in its folder. It gets no board, no line in the chat, and sends nothing. `keelboard join` brings it back with all its asks.
- **A board of its own** for a project: `keelboard connect` in its folder ([more](run.md#more-than-one-board)).
- **Two folders that are one project:** `keelboard join --with <folder>` ([more](run.md#two-folders-as-one-project)).
- **Another name for it, or links for its refs:** `keelboard join KEELBOARD_PROJECT_NAME="Garden shop" KEELBOARD_REF_LINKS=…`.

**`/keelboard:settings` does all of this in a conversation.** You type it, and it shows how the board is set for this project and asks what you would like to change. Claude can't start it by itself, and nobody needs it to begin.

**If you bring a project in while Claude Code is open there,** its questions go to the board at once, and the MCP tools come with the next session, or after `/mcp` and "Reconnect". An MCP server that you added with `claude mcp add keelboard` is a second one now, with the same tools: `claude mcp remove keelboard`.

| | What happens |
|---|---|
| Claude asks one to four questions, with one option to choose or several | They are in the chat, with the board's address below, and on the board together. Once all are answered in one of the two, Claude goes on. It gets the option or all of them, with your note if there is one, or your own words. "Later" ends the dialog too, at once or, if you haven't touched another of its questions, 20 seconds after what you did last: [more](#later). If the board is busy or just starting, the line below says that it doesn't answer, and the questions are there once it does, within about 20 seconds |
| Claude's message ends with a question, such as "👉 Have you signed in?" | You answer it there. The board has a line under "Waits in the chat", with the question and the name of the session. If you have to do something somewhere else first, Claude puts 👉 before the question, and the line has a cursor that clicks in front; else it has an eye. If it is one of the Claude app, a press on the line [opens it](run.md#open-the-session-that-asks). It is no ask: it isn't counted, and takes no answer. Your next message in that session takes the line off, whatever it says, and so do `/clear` and the session's next question. A question without 👉 also goes once the session has worked three times without you, after a task in the background say. To close the box in the desktop app doesn't take it off In the desktop app a question that stands only in the box below the message counts too |
| Claude Code asks for your permission, and you haven't answered within six seconds | You allow or deny it in the chat, never on the board. The board has a line with a fingerprint under "Waits in the chat": "Allow: run a command". It says the kind of tool, not the command, the file or the address; in a terminal only "Needs your permission", because Claude Code doesn't name the tool there. The line goes as soon as you have answered, or the session ends. A plan to approve has one too |
| Claude puts an ask on the board itself, such as one with a map, or asks whether agents can use a new template | At the end of its turn a hook waits for your answer, for up to 72 hours, and the page says that an agent is listening. Your answer wakes Claude, and so do removing the ask and the first ["Later"](#later) |
| You close Claude Code, or the computer restarts, while an ask that Claude has put up is open | It stays on the board, and [your answer wakes the session](#your-answer-wakes-a-closed-session). If you open it yourself, with `claude --continue` or `--resume`, Claude goes on with what you have answered meanwhile, and waits for the rest. A line under "Waits in the chat" stays too, for three days at most, and the × beside it takes it off at once |
| You answer one of Claude's dialogs in the chat | The board has the answer too, [relayed](decisions/0021-relayed-answer.md): the archive shows your choice, your words and "Claude Code's chat in …" as where you said it, and you can reopen it. If some had an answer on the board already, the chat counts, and the board says so with both answers |
| You close the dialog, press Esc in it or end the session | Its asks are taken back, at the latest at the end of Claude's turn. An answer that was there already stays in the agent's inbox, and what you put off stays under "For later" |
| Nobody answers a dialog for 8 hours, or you remove an ask on the board | The board gives the question up, but for what you put off, and the chat still has it |
| The board can't show a question, such as one with a very long preview. A board that wasn't upgraded can't show one where you may choose several options | It is in the chat only, together with the others of the same call. For a preview or a text that is too long the chat says so |
| The board is off | The questions are in the chat only. Below a dialog a line says so |
| A project that is left out | As without the plugin |
| No program yet | As without the plugin, until it [is there](#the-first-start) |
| Nobody is at the session, as with `claude -p` | A question at the end of a message leaves no line on the board. A project that the board doesn't know yet stays unknown, unless the session names its board with `KEELBOARD_URL` and comes with no token |
| Claude Code opens in a project | The board starts, if it doesn't run. If it can't, one line says why. Claude hears [which answers others have left](#say-which-role-it-is) |

- <a id="later"></a>**"Later" tells Claude to go on without your answer,** with your note if you write one, once for each question. Claude does what doesn't depend on it, or ends its turn. The question stays on the board under "For later", and your answer there wakes Claude, or [the closed session](#your-answer-wakes-a-closed-session). Of a dialog the chat then says `Still on the board: …`. Each first "Later" costs a short turn. You can also say in the chat that you will answer an ask within days: Claude then puts it there for you, the page says that it did and quotes you, and that costs no other turn. A question that waits in the chat can't be put off: just leave it. Where `KEELBOARD_ROLE_NAME` or a token is set, only a dialog tells Claude.
- **What counts as a question** at the end of a message: that it ends with a question mark, with its options below or one short sentence after it, in any language that has such a mark. One further up, or in quotation marks, isn't found. "What can I help you with?" is.
- **Beside the chat:** in the desktop app, ask Claude to open http://127.0.0.1:8080 in its browser. An agent that clicks in that window looks like you to the board; the skill forbids it, and nothing stops it.
- **If a question doesn't come to the board,** `keelboard doctor` in the project's folder mostly says why. `claude --debug-file hook.log` writes down what the hooks say: look for "in the chat only", or "no program here", which means that neither the `keelboard` on the `PATH` nor the one in `~/.local/bin` is new enough, or that there is none.
- **Off for one project:** `keelboard disconnect` in its folder. **Remove it:** `claude plugin uninstall keelboard@keelboard` and `claude plugin marketplace remove keelboard`. Your boards stay as they are: [remove](run.md#remove).
- **Update:** `claude plugin marketplace update keelboard`, then `claude plugin update keelboard@keelboard`, and a new session. This doesn't update the program, but names the newer one: then [upgrade](run.md#upgrade).
- **Tried with** Claude Code 2.1.355 and 2.1.358. It needs 2.1.335 or newer: an older one doesn't take the asks back at Esc, and may handle the hook in the background wrongly.

### What waits, beside the chat

In every session a pane "keelboard" opens by itself beside the chat: what waits for you in all projects, and who asks. A press on a question opens it on the board ([ADR-0030](decisions/0030-beside-the-chat.md)). While a question of this very session waits, a line above the message box says which one and leads to it. Both follow the board by themselves, also while Claude does nothing. Below them the pane names the other sessions that wait in their chats. A dialog that is on the board has a short link to it, "On the board ↗". It stays there, and after your answer it leads into the archive. None of it takes tokens: Claude doesn't get to see it.

- **Closed, the pane stays closed** in that conversation. `/board` opens it again, also while Claude works. If a command or a skill of yours has that name already, it is `/keelboard-board`.
- **To turn all of it off:** `keelboard board KEELBOARD_PANE=off` for all projects, `keelboard join KEELBOARD_PANE=off` in the folder of one, from the next start of Claude Code on.
- **You can't answer there,** only on the board or in the chat.
- **In a terminal narrower than 144 columns** the pane waits until you type `/board`, and comes up above the message box.
- **None of it is there** with `claude -p`, in a session in the background, in a project that is left out, with a board that takes a key, and if the program or the board is older than the plugin. The line and the links are missing where a role or a token is set: the board doesn't know then which session asks.
- **"hooks module did not load" in the chat:** this Claude Code is too old. The rest of the plugin goes on; update it.
- **No line about a permission on the board?** The same module tells the board of it, so what is said here on updates and `disableAllHooks` holds for it too. It needs neither the pane nor `KEELBOARD_PANE`.
- **Nothing shows, and it should?** Begin a new session after an update of the plugin or the program, and look at the line `pane` of `keelboard doctor`. `disableAllHooks` in Claude Code's settings turns it off, together with the other hooks.

### Your answer wakes a closed session

You restart the computer, start the board and answer. Each session of Claude Code that has asked goes on by itself, in the background, with its own answers ([ADR-0029](decisions/0029-an-answer-wakes-a-closed-session.md)). The page says before you answer whether that will happen, and afterwards how it went.

- **So an answer can start work, and use tokens, with nobody at the computer.** To turn it off: `keelboard board KEELBOARD_WAKE=off` for all projects, `keelboard join KEELBOARD_WAKE=off` in the folder of one.
- **To see it:** `claude agents` in a terminal lists the sessions in the background, and `claude attach <id>` opens one.
- **A session of the Claude desktop app** goes on in the background too, and no window comes up. Until its turn is over the app refuses a message in it. A few seconds after that, or once it needs your permission, the board ends it in the background, and you go on with it in the app, where all that it did is in the conversation. What it has put on the board stays there, and your answer wakes it again. If the app still says that the session runs in the background, it has work of its own or a terminal is attached to it: wait, or end it with `claude stop <id>`.
- **If you only open a session in the app or an editor** and answer then, write a word in it, such as "go on". Until something is written, it does nothing with the answer, and the page tells you. A session of the app that you close without a word is woken.
- **It goes on in the permission mode that it had last,** whatever `defaultMode` your settings have, and one that you had in `bypassPermissions` goes on in that. Where it needs your permission it stops and waits, and the page tells you. If the board can't be sure of the mode, it doesn't wake the session: open it and write a word in it. That is so for each session from before this update, once.
- **Flags and variables of the first start** don't come along, such as a model, `--add-dir` or an `ANTHROPIC_API_KEY` of your shell. A session that you started with a flag that takes something away from it, such as `--disallowedTools`, `--tools` or `--settings`, isn't woken. The app gives its sessions such flags too, which in the background are gone: they protect files of the app and of Chrome's extensions, and turn off a few MCP servers. What must always hold belongs into Claude Code's settings.
- **Files:** a session of the app edits right in the project's folder, as it did with you there. **If several work there at once, nothing keeps them apart:** a commit can take along what another one has just written, or what you haven't finished yourself, and it is on the branch that you have checked out; when one changes the branch, it changes for all. Only a whole file that has changed since a session read it isn't written over by Claude Code's own tool. Where that matters, have the session go into a worktree before you close it: it stays there. `worktree.bgIsolation` in your settings doesn't hold for a woken session of the app, because the board gives its own. One of the terminal is moved by Claude Code into a worktree of its own, under `.claude/worktrees/`, before it edits in a repository's main folder ([its documentation](https://code.claude.com/docs/en/agent-view)).
- **Git:** Claude Code tells a session that begins in the background to commit in its worktree, push and open a draft pull request without asking first. A woken one isn't told so (tried with 2.1.358), and the board's message asks it not to do more of that than it would have done with you there. That is a request; to be certain, deny `git commit` and `git push` in Claude Code's settings.
- **Two versions of a conversation:** if a session of the app went into a worktree, by its own choice or with an older keelboard, and you have gone on with it in the app, there can be two files of its conversation. Then your next answers don't wake it, and the page says so.
- **At most once for each answer.** If the board is ended in the middle of it, the page says that the session didn't wake. The answer waits, and the session has it as soon as you open it.
- **Not woken:** a session of an editor, which you open there; one with a set role or a token; `claude -p`; any while the board runs in a container or on another computer; one whose folder or conversation is gone. Claude Code deletes conversations after 30 days. Neither "Later" nor taking an ask off the board wakes, nor an answer that a program gave.
- **If it doesn't wake,** the page says why and what to do. More is in the board's log, `~/.keelboard/_board/board.log`.

### What you are asked about

Say it once for a project, in your own words: "Ask me about money, releases and what customers see. Not about names, colours or tests." `/keelboard:settings` takes it, or `keelboard rule set "…"` in the project's folder ([ADR-0028](decisions/0028-the-owners-rule-for-a-project.md)).

- **It counts after your yes on the board.** The command only puts a question there, with the new words and those until now. No agent can say that yes for you by a call, and none can change the words without asking again.
- **Each new session of the project gets it, and no other project's:** at its start, when it is resumed, after `/clear` and when Claude Code has shortened the conversation, and each subagent. Sessions that are open go on with what they had. It is up to 500 characters, because each of them pays for it; without a rule nothing is paid.
- **It is about what to ask, and allows nothing.** "Don't ask me about releases" doesn't let an agent release.
- **`keelboard rule`** prints it, and `keelboard rule clear` asks you whether it may go. Taking back your yes on the board brings back the one before.
- **With the plugin only.** Another client can read it with `keelboard rule`, and a line in its own instructions has to tell it to.
- **[keelson](https://github.com/innovestrum/keelson) goes further:** a small set of rules that tells agents when to ask. keelboard is where they ask, and each works without the other.

### The first start

The plugin holds no program. If there is none when you open Claude Code, it gets the ready-made one with [`get.sh`](#install-it), from `github.com/innovestrum/keelboard` over HTTPS. It takes one version only, the plugin's own, and refuses any file that hasn't the checksum in the plugin ([what that is worth](decisions/0023-ready-made-programs.md#what-a-checksum-is-worth)). Where there is no ready-made one, `/keelboard:settings` builds the program instead.

- **You can work meanwhile.** It goes on in the background, also if you close Claude Code. Then the board starts, and at your next message a line says where it is. Claude's questions are there from then on; the MCP tools come with the next session. In a session that names its board itself, with `KEELBOARD_URL` or a token, no board is started.
- **If it doesn't work,** one line says why, and only once. It tries again when you open Claude Code an hour later or more. All that was said is in `~/.claude/plugins/data/keelboard-keelboard/log`.
- **An older program that you have** stays as it is, and one line names it. `/keelboard:settings` brings a newer one.
- **`claude -p`, CI and cloud sessions** download nothing.

### The plugin that downloads nothing

`directory-plugin/` is the same plugin for Claude's own plugin directory, where it isn't yet ([ADR-0033](decisions/0033-a-plugin-that-downloads-nothing.md)). It gets no program. If there is none, or one that is too old, it says so once in the chat, with the line that installs it, and in each session in the pane beside the chat, until you close that: then it doesn't come again by itself, and `/board` shows it. Everything stays in the chat until the program is there. [Its README](../directory-plugin/README.md) has that line, and all that the plugin does. In a clone: `claude --plugin-dir ./directory-plugin`.

**With both** Claude Code runs only one of them, and nothing happens twice: one from a marketplace goes before one that was added on claude.ai. Of two from marketplaces it is the one that is loaded first.

### The hooks' commands

`keelboard hook start-board`, `hook tell-rule`, `hook say-where`, `hook ask-user-question --wait 8h`, `hook question-in-text`, `hook answers --wait 72h` and `hook chat-went-on` are for the plugin's [hooks](https://code.claude.com/docs/en/hooks), and [`hooks.json`](../plugin/hooks/hooks.json) shows which is for what event. Unlike the other commands they end with exit code 0, and say on standard error what was in the way. Only `answers` ends with 2, once the owner has answered or put the ask off: that wakes Claude. `question-in-text` takes a `--wait` and does nothing with it, because the plugin still gives one for older programs. `answers` needs to know the session, so it does nothing where `KEELBOARD_ROLE_NAME` or a token is set: there the agent waits itself, as [below](#mcp-server). An agent sees which it is in the reply to its ask: with `"wakes": true` it needs no wait. [`run.sh`](../plugin/run.sh) finds the program for them, and if there is none, only the start of a session [does something](#the-first-start). It hands on in `KEELBOARD_PLUGIN_WAITS` that this plugin has the hook `answers`, and the project's folder in `KEELBOARD_PROJECT_DIR`. With that set, only `~/.keelboard` says which project it is, and no variable that a repository brings along can name another one.

## MCP server

The same calls as tools, for Claude Code and other MCP clients ([ADR-0016](decisions/0016-mcp-server.md)). `keelboard mcp` runs on the computer where the agent works. The client starts it, not you. [Install the program](#install-it) first. For Claude Code the [plugin](#claude-code-plugin) brings it; this is for other clients, and for Claude Code without the plugin.

**Another client,** such as Codex or Cursor, needs this command and nothing else. Its file for MCP servers often looks like this:

```json
{"mcpServers": {"keelboard": {"command": "keelboard", "args": ["mcp"]}}}
```

In Codex, the one that has been tried, it is `codex mcp add keelboard -- keelboard mcp`. If the client doesn't find the program, use its full path.

- **The first call of a tool does the rest:** it starts the board if none runs, and puts the project on it whose folder the client works in. Until then nothing is started or written, also when the client lists the tools.
- **In a folder that is no project,** such as `/`, your home folder or a temporary one, where a desktop app may start it, the asks are under one project, "Other apps". Its folder is `~/.keelboard/Other apps`: call a [command for a project](run.md#by-hand) there.
- **A project that you have left out** stays out, also with a name set: the agent is told so.
- **`KEELBOARD_URL` or a token** [leads elsewhere](#say-which-role-it-is) as always, and so does `KEELBOARD_ROLE_NAME` in a folder that isn't on the board yet. Then you start the board yourself.

**Claude Code without the plugin, for a board that you started by hand.** Put the settings into the project's `.claude/settings.local.json`, which git should ignore. Then the server has them, and the agent's shell too:

```json
{"env": {"KEELBOARD_ROLE_NAME": "engineering"}}
```

```sh
claude mcp add keelboard -- keelboard mcp
claude mcp list                              # keelboard: … ✔ Connected
```

If `KEELBOARD_ROLE_NAME` is exported in the terminal in which you start `claude`, the first step isn't needed: the server and the agent's shell both get it from there. A client that you start in another way, such as a desktop app or an editor, doesn't see that variable.

"Connected" says that the server runs, not that it reaches the board: ask the agent to read the inbox. With the settings only in the server, `claude mcp add keelboard --env KEELBOARD_ROLE_NAME=engineering -- keelboard mcp`, the tools work and the wait in the background, below, doesn't.

**For everybody in a project,** `.mcp.json` in its root, with the same text as above. The role isn't in it: each person who needs one sets the name, or a token, in `.claude/settings.local.json`, and one beside the other is refused.

| Tool | Arguments |
|---|---|
| `create_or_update_ask` | `id`, and `ask` or, for one that is in a file, `askPath`; `version` corrects one; `publish: true` with `version` puts a reviewed draft up; `role` |
| `read_answers` | none, or `waitSeconds` up to 50, and `since`; `role` |
| `settle_answer` | `id`, and `answerVersion` or `removed: true`; `record` |
| `relay_owner_words` | `id`, `version`, and `quote`, `link` or both; `choice` or `choices`, `record`; or `later` |
| `withdraw_ask` | `id`, `version`, `reason` |
| `list_asks` | none, or `id`, and `dir` to save its files in |
| `take_over_asks` | none, or `id`; `role` |
| `manage_templates` | `action`: `list` and `guide` take nothing more; `try` takes `path`, and `ask`, the file of one; `save` takes `name`, `path`, `ask` to show it with, and `version` for a name in use; `read` takes `name`, and `path` to save it as and `version`; `remove` takes `name` and `version` |

- **The commands have the same names,** with `-` in place of `_`: `keelboard read-answers`.
- **Up to 0.2 the names were others,** for tools and commands, in the order of the table: `push`, `inbox`, `settle`, `relay`, `withdraw`, `mine`, `take`, `template` ([why that changed](decisions/0016-mcp-server.md#the-names-346)). They are refused now. If you had allowed one for good, forbidden it or wanted to be asked about it, do so once more under the new name: a rule for the old one does nothing.
- **`role`** is needed in no other tool: a session remembers the first one that it has said. All of them take it.
- **`read_answers` ends with `next`** where answers can be settled: write only the decision down, `settle_answer`, and change nothing else before that. It isn't there while one of them has a `next` of its own, which says to ask the owner first.
- **Paths are absolute:** `path` of a file in an ask or of a template, `ask`, `askPath` and `dir`. So are those inside the ask that `askPath` names. The file may have 4 MiB, and none of the board's keys. The server may run in another directory than the agent.
- **`create_or_update_ask` can send any file that you can read** to the board, except one with a whole key of the board's in plain text. One that was packed or split first goes through. Rules in the client that keep an agent from reading a file don't apply to it. Let the client ask you before each call of it if that matters. With `askPath` it shows you only the name of the ask's file, not which files that names, and the file can still change until it is read: look into it first.
- **A refusal is an error with JSON:** `code`, `message`, what it brings, such as the new `answer`, and in `next` what to do. With `not_running`, a board that keelboard starts itself and that is off, that is `keelboard start`. Where the call has tried to start it already, it says why that failed, or that the board needs a moment. One that you started by hand, or that `KEELBOARD_URL` names, is `unreachable`: start it where it runs.
- **To wait for hours** without the plugin, or with a role that is set, the agent runs `keelboard read-answers --wait 8h` in the background. Claude Code tells it when that ends. Allow it with `Bash(keelboard read-answers:*)`.
- **Whatever is wrong with the settings,** the server starts all the same, and each tool says it. A new token in the same file counts at once; a changed variable needs a new session.
