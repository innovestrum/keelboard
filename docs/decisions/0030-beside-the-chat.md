# 0030: What waits, beside the chat

- Status: Accepted (owner, 2026-12-27, [after the trial in their app](https://github.com/innovestrum/keelboard/issues/235#issuecomment-8130588351))
- Issue: #235. The owner there (voice calls, 2026-12-27): on a prototype in their app, "Let's test it for real at once. Well, it is useful, it is needed"; and on the line above the message box, "Yes, add such a band. Because now one can't see at all where the question leads"; and on the link in the chat (2026-12-27), "We should leave a short link to the question on the board somewhere in the chat"
- Builds on: [0018](0018-claude-code-plugin.md), [0019](0019-two-doors.md), [0025](0025-one-board-for-all-projects.md), [0026](0026-roles-and-sessions.md)
- Changed by [0032](0032-a-question-in-the-chat-is-answered-there.md) (owner, 2026-12-29, #305): a question at the end of a message is answered in the chat. So it has no line above the message box and no link at the message, only a dialog has one. The pane names the other sessions that wait so, below the asks
- Changed on 2026-12-29 (#328): the pane is called "keelboard", and in the plugin of [0033](0033-a-plugin-that-downloads-nothing.md) it says [what is left to do without the program](#without-the-program). The owner there (voice calls, 2026-12-29), asked on a drawing whether to build it: "Only, the name here is just Board, and it has to be keelboard, so that a person understands which plugin it is about", and "if a picture is possible there, put our logo"
- Changes: 0018 has only commands of ours in the plugin, and now it has a module too. Two routes beside those of [0009](0009-default-page-and-api.md)

## Context

A question that waits on the board shows in its own chat, folded away in the desktop app, and in no other. Claude Code can draw what a plugin tells it to, with a [module](https://code.claude.com/docs/en/plugins/mods/overview): JavaScript that runs inside Claude Code with the rights of the user. In a terminal it takes Claude Code 2.1.287, in the app 2.1.286. The plugin needs 2.1.335 in any case.

## Decision

- **A pane, "keelboard",** in every language, opens by itself beside the chat, with all that waits, by project, and who asks. `/board` brings it back at no cost in tokens. In a terminal narrower than 144 columns Claude Code holds it back until `/board`.
- **A line above the message box,** while a question of this very session waits: its text and a link to it, or how many there are and a link to the first. It is there with the pane closed too.
- **A short link in the chat,** "On the board ↗", below each dialog of the chat that is on the board. It leads to the ask, and into the archive once that is answered, and it stays there with the pane closed and in the next process.
- **It only reads,** and [without the program](#without-the-program) it can copy a line to the clipboard. No button answers: a program would answer for the owner ([0010](0010-tools-first.md), [0020](0020-trace-of-an-answer.md)). Claude gets nothing of it, and texts of asks are plain text without control characters or signs that turn the direction around.

### Where the board is

The module asks the program once for each Claude Code: `keelboard hook pane`, through `run.sh`, as all hooks do. So `KEELBOARD_URL`, a board of the project's own and the one for all are found by the one rule there is. It prints the address, the language and the words, which are the page's own files. It prints nothing for a project that is left out, for none, with the switch off, and where nobody is: `claude -p`, or a session in the background. The module runs beside the start of the session, which waits for nothing of it. Where nothing can be drawn it doesn't even start the program.

- **A board that takes a key** (`KEELBOARD_URL` with the port of an outside door) refuses the first request, and one on another computer is refused by the program. Then there is no pane: the plugin has no key of the owner's, and must not have one. An older board, which has no such route, is the same.
- **A board that is off** has a pane that says so, and that comes back by itself.

### Without the program

`run.sh hook pane` asks the plugin's own `first-start.sh` then. The one of our marketplace's plugin says nothing, because there the program comes by itself, and nothing shows. The one of the directory's plugin gives the module `{ missing }`: the line that installs the program, the README's address, the path of a program that is too old, and whether a board here has data that `keelboard upgrade` would try the new one on. It says nothing in the places where `keelboard hook pane` doesn't either, as far as a script can know that: with nobody there, in the background, in the cloud, with `KEELBOARD_PANE=off` in the session. What is written in `~/.keelboard` it doesn't read.

- **The pane then has** our sign, what is left to do, the line as code, how large the program is and where it goes, and a link to the README itself, at "Install". The page of its folder would open at the list of files. A terminal draws no picture, so there the name stands alone.
- **A button "Copy", in a terminal and in VS Code,** puts the line on the clipboard with Claude Code's own call, `$.ui.copy`, letter for letter, and says "Copied" for 2 s. In a narrow pane of a terminal the line is broken up, and what is selected there can have the breaks in it. If Claude Code doesn't say that it has copied, as an app may not be able to, the button goes for the rest of that session and "It may not be copied" stands in its place; in a narrow terminal also that the line is whole behind the link. Whether an app can, nothing says beforehand. The desktop app draws a copy icon of its own at a block of code (the owner's look, 2026-12-29), so ours would stand there a second time and is left out. VS Code draws none in a pane and takes the call (read in its extension 2.1.358, not tried). **One "Copied" can be untrue:** where the computer's clipboard program is missing or fails, and the terminal ignores the signal that Claude Code sends as well (OSC 52), Claude Code still reports a success (tried with 2.1.358). 2.1.335, the oldest that the plugin is for, has the call (its test kit, 2026-12-29).
- **It opens once in each session until a person closes it, and then never again by itself,** in any session. That is one key in the module's store, and the only one that doesn't go after 30 days. `/board` shows the pane again and leaves the key: whoever wants to look once hasn't asked for it each time.
- **The session in which the program comes** goes on saying "then open a new session", which is right. At `/clear`, `/resume` and a fork the plugin starts the board, so the module asks once more then, and the board takes the pane's place.
- **The words are the module's own, in English:** all others come from the program, and the language is a setting of the board. `plugin/hooks/no-program.js` has them and the sign, and is the same in both plugins.
- **No button that installs.** It would be a command that fetches, which the directory refuses.
- **The program still sends the word "Board"** for the title. The plugin of 0.1.0 asks for it, and with a newer program that didn't have it there would be no pane.

### `GET /api/waiting`

What the pane shows and nothing else: the board's language, and for each project with something that waits its name and its asks, each with `id`, `title` and `who`. `GET /api/board` was 258 KB on a board in use.

- **One of the owner's routes, behind the same check as `/api/board`:** nothing at home, the owner's sign-in outside, never an agent. All it says is in that one too, so nobody can read more than before. A route of the agents' would have been a new way in: those see their own role's asks only.
- **`Keelboard-From`** can name the caller's session, as in an agent's call. The asks of that one have their `question` as well, which is how the module knows them. Nothing says whose the others are.
- **It is held until it would say something else,** up to 25 s. `version` is a hash of what is shown, and `?since=<version>` waits for another one. So nothing wakes it that doesn't show, and the board remembers nothing for it.

### When it asks

One request is held for both the pane and the line. With the pane closed, or in a terminal behind the tab of another one, there is one only while Claude or a subagent works, for 2 s after that, and as long as a question of the session waits, also while the board is off. Otherwise nothing is asked. Whether the pane is behind another in the desktop app, Claude Code's documentation doesn't say, so there it goes on asking.

A session that has a set role or a token (`KEELBOARD_ROLE_NAME`, `KEELBOARD_TOKEN_FILE`) isn't known to the board ([0026](0026-roles-and-sessions.md)), so it has the pane and never the line.

### The link in the chat

Claude Code asks a module how to draw each message, and lets it put something of its own below Claude Code's drawing. So what it draws keeps its look, and Claude gets nothing of the link. TODO(#255): the owner's look in the real app, below a dialog's answer, is still to come. This goes when they have looked.

- **Which question is on the board** the route says: an ask of the caller's own session that a hook has put up has `asked`, with `in`, `dialog`, and `at`, when. One that Claude has pushed has none, for Claude names it with its link itself.
- **Which dialog it is** the module finds out: the call with these questions. The link stands below its answer; of several questions the first has it. In doubt there is no link.
- **What it has found it keeps** in its store, for each conversation the newest 100, for as long as "closed" below. The id of a call is the same in the next process.
- **The hook's line in the dialog, "Also on the board: …", stays:** the hook can't know whether anything is drawn, and there is no link in an older Claude Code, with the switch off or in `claude -p`.

### `GET /open`

The desktop app draws a link only to `https` and to `http://localhost`. To a browser that is another place than `127.0.0.1`: what the owner has set, and the answers that they haven't sent, would be missing there. So the links lead to `http://localhost:<port>/open#<id>`, and the board leads on to `http://127.0.0.1:<port>/`; the browser takes the part behind the `#` along. Only the home door has it, it takes nothing but the port out of `Host`, and it leads nowhere else.

### Closed, and off

- **Closed by the owner, the pane stays closed** in that conversation, after `/clear` and in the next process too. `/board` ends that, and `/resume` goes by what was said of the conversation it leads to. It is in the module's own store in Claude Code, one key for each session, and what is older than 30 days goes at the next closing. Without the program there is [one for all](#without-the-program).
- **`KEELBOARD_PANE=off`** behind `keelboard board` is for all projects, behind `keelboard join` for one, and what a project says goes first. It takes the line and the links away as well: whoever wants none of it says so once.

## Rejected

- **The module reads `~/.keelboard` itself:** a second copy of the rule which board a project is on.
- **`GET /api/board` for the pane:** the whole board at each change, to each open session.
- **The page's cursor in place of the hash:** every change of the board would wake every session.
- **Tool hooks in the module, to see when something is pushed:** they stand in the way of each call of a tool. That Claude works is enough to know.
- **Opening `localhost` itself:** two places with settings, and the owner in the wrong one.
- **A second command, `/keelboard:board`:** those are prompts and cost a turn. If `/board` is taken, the command is `/keelboard-board`.
- **The link in the hook's line in place of the module's:** the desktop app folds that line away.
- **The board keeps the message's id with the ask:** the hook that puts a question up doesn't know it, and no other client has one.
- **Buttons that answer, and the whole page in the pane:** the first see above, and a module can't draw a web page.

## Failure and abuse cases

- **A crash or kill mid-operation:** nothing is kept but "closed" and the links. A board that restarts is asked again after a second, and is off after the second failure. If the module fails, Claude Code skips it, says so in the chat, and all else goes on.
- **A concurrent or repeated call:** the pane is opened by its name, so there is one. A reply that comes after its request was given up is dropped. Two sessions write two keys.
- **A hostile or malformed input:** an ask's id gets into a link only if it looks like one. A website reaches neither route: `/api/waiting` is refused as `/api/board` is, and `/open` tells it nothing. A repository can bring `KEELBOARD_URL` along, and with it a board of its own choice on this computer, as for every hook.
- **A resource exhausted:** one connection for each session that shows the pane, of the 256 of a door. Each change of the board reads its open asks once for each of them. Of a conversation with 4,000 messages the prompt is there as soon as without the links, and the old messages 0.04 to 0.16 s later: they wait for the module's answer. A change of the board draws the pane and the line again, and the messages only if it brings a link. The pane lists 50 asks and says how many more there are: past its limits Claude Code would draw nothing.
- **The module has one more task** (#220): it hears when the chat waits for a permission and when no longer, and has the program say so on the board ([0032](0032-a-question-in-the-chat-is-answered-there.md#a-permission-prompt-220)). It does so with the pane closed, off or missing too.
- **A Claude Code from before modules:** the plugin's other hooks go on. Some of those try modules already if Anthropic has turned that on for them, and 2.1.260 then says in the chat that the "hooks module did not load". We leave it: the plugin needs 2.1.335 in any case.

## Compliance

- `tests/pane.rs`: what the route says and what not, the wait, the ways to the board, the switches, and that the words which the module asks for are there in each language. `tests/home.rs` and `tests/door.rs` send all their visitors to the route, and `tests/home.rs` has `/open`.
- `plugin/tests/` drives the module with Claude Code's test kit, in the job `plugin`, without a sign-in: each app's drawing, hostile texts, when it asks and when not, which dialog gets a link, and the pane without the program: once, closed for good, gone when the program comes, and what the button says when it has copied and when not. `tests/directory_plugin.rs` and `tests/first_start.rs` have what the two `first-start.sh` say for it. A review refuses in it any other request than this one, and any text of an ask outside `plain`.
- **By hand after a change of the module:** that the pane opens by itself and what it looks like, in a terminal and in the app. The kit doesn't show either.
