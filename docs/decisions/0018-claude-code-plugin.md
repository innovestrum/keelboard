# 0018: The Claude Code plugin and its hooks

- Status: Accepted (owner, 2026-12-25: [the plugin and its hook](https://github.com/innovestrum/keelboard/issues/146#issuecomment-8071228917), [the chat and the board at the same time](https://github.com/innovestrum/keelboard/issues/146#issuecomment-8071294483), [the other rules](https://github.com/innovestrum/keelboard/issues/146#issuecomment-8076450480))
- Issue: #146
- Changed by #149: a question that takes several options goes to the board too
- Changed by [0022](0022-set-up-with-the-plugin.md): the hooks and the MCP server do something only in a connected project, a hook more starts its board, a second skill sets a project up, and `run.sh` finds the program for all of them
- Changed by [0025](0025-one-board-for-all-projects.md) (accepted, #174): there is one board, and each project is on it without a set-up
- Changed by [0032](0032-a-question-in-the-chat-is-answered-there.md) (it was 0024 before): what Claude asks at the end of a message is answered there, and the board says that the session waits; a dialog with previews goes to the board too; if the board doesn't have a dialog, the chat says so
- Changed by [0026](0026-roles-and-sessions.md) (accepted, #183): the hooks write down which session it is, and the page shows whose a question is
- Changed by [0028](0028-the-owners-rule-for-a-project.md) (accepted, #176): the start hook hands Claude the owner's rule for the project, a hook on `SubagentStart` does so for subagents, and the second skill is `/keelboard:settings`
- Changed by #206 (accepted, owner, 2026-12-27: [the first decision](https://github.com/innovestrum/keelboard/issues/206#issuecomment-8108883856), [no lists of cases](https://github.com/innovestrum/keelboard/issues/206#issuecomment-8108939504), [simple words](https://github.com/innovestrum/keelboard/issues/206#issuecomment-8109143457), [shown the first time](https://github.com/innovestrum/keelboard/issues/206#issuecomment-8109143721)): [what agents are told on showing](#what-agents-are-told-on-showing-206)
- Changed by [0023](0023-ready-made-programs.md#which-plugin-a-user-gets) (accepted, #248): the plugin has a `version`, and from the first release on the marketplace names the plugin of the last release
- Changed by #259, accepted (owner, 2026-12-28, [#259](https://github.com/innovestrum/keelboard/issues/259)): "Later" ends the wait of a dialog, [below](#put-off-until-later-259)
- Changed by #295, accepted (owner, chat, 2026-12-30; how, the coordinator decided in [#295](https://github.com/innovestrum/keelboard/issues/295)): a dialog waits for a board that is slow or starts again, [below](#the-board-is-slow-or-starts-again-295)
- Builds on: [0014](0014-agent-calls.md), [0015](0015-command-line-for-agents.md), [0016](0016-mcp-server.md), [0019](0019-two-doors.md), [0020](0020-trace-of-an-answer.md), [0021](0021-relayed-answer.md). Changes none of their refusals, nor the ask format
- Changed by [0030](0030-beside-the-chat.md): a module stands beside the hooks and shows next to the chat what waits
- [0033](0033-a-plugin-that-downloads-nothing.md) (accepted, #323): a second plugin, made out of this one, for Claude's plugin directory
- Changed by #266, accepted (owner, voice call, 2026-12-28, [#266 decision](https://github.com/innovestrum/keelboard/issues/266#issuecomment-8148008643)): [what a picture is for](#what-a-picture-is-for-266)
- Changed by [0016](0016-mcp-server.md#the-names-346) (#346): the MCP tools have names of their own. What is said here of the tools `push` and `template` is in `create_or_update_ask` and `manage_templates`

## Context

An agent asks on the board only if a rule tells it to. A question that Claude Code asks by itself, with its tool `AskUserQuestion`, stays in the chat. The owner wants those on the board too (voice call, 2026-12-25, [#141](https://github.com/innovestrum/keelboard/issues/141)).

The first form of the hook held the question back from the chat until the board had an answer. The owner then chose both places at once: the first answer counts and takes the question away in the other. Claude Code allows it. A `PermissionRequest` hook on that tool [runs beside the dialog](https://github.com/innovestrum/keelboard/issues/146#issuecomment-8071375721), and its answer closes the dialog. The owner has tried it in [the terminal](https://github.com/innovestrum/keelboard/issues/146#issuecomment-8073523634) and in [the desktop app](https://github.com/innovestrum/keelboard/issues/146#issuecomment-8073696807), and Esc too.

## Decision

**A plugin** in `plugin/`, named by `.claude-plugin/marketplace.json` in this repository. It brings the MCP server of 0016, the hooks and one short skill. It installs no program. Its `version` is the program's, and from the first release on users get the plugin of a release, not the one on `main` ([0023](0023-ready-made-programs.md#which-plugin-a-user-gets)).

**The hooks are commands of ours,** so they need no Python and no other program:

| Event | Command | |
|---|---|---|
| `PreToolUse` | `hook say-where` | adds the line "(Also on the board: http://127.0.0.1:8080)" to the question in the chat |
| `PermissionRequest` | `hook ask-user-question --wait 8h` | puts the questions up, waits, and returns the owner's answers, or those that there are once they put one off |
| `PostToolUse` | `hook chat-went-on` | the chat was first: puts its answers on the board, which ends the asks of that call. Or a question was put off: says so |
| `Stop`, `Interrupt` | `hook chat-went-on` | ends what a question that was closed in the chat has left |

The first three run for `AskUserQuestion` only.

### The question on the board

- **One question is one ask,** with a random id that begins with `claude-`, and the session and a hash of the call's questions in `refs`. All questions of a call go up together, and nothing is settled before each has an answer or is put off. An ask that the board refuses takes the others back.
- **The answer** is the label, `Blue (note: …)`, or the owner's own words. Of a question that takes several (#149) it is all labels, joined with commas as Claude Code does it, `Red, "Blue, but calm"`: one with a comma in it stands in quotation marks. For none of them it is `None of these`. It is settled first, with the session in `record`, and then handed on: what Claude has can't change any more. One that can't be settled isn't handed on.
- **An answer that a program gave** (`via` is `direct` or `unknown`, 0020) isn't handed on until the owner confirms it on the page or answers in the chat. If another agent settles it, the question is in the chat only.
- **It takes only its own asks.** It waits with `inbox/peek`, so the page doesn't call another agent's answers fetched. An answer counts only if it is to the version of the ask that the hook put up: another agent that has corrected the ask has taken it over.
- **Not on the board, with the whole call:** a question with a `type` other than a choice or words. On a board from before #149 also one that takes several options: it refuses the field `several`.

### Put off until later (#259)

Until then Claude stood still in the middle of its work for up to 8 hours, though the owner had pressed "Later".

- **"Later" on the board ends the dialog** once each question is answered or put off. If one is still untouched, it ends once the owner has done nothing on the board for 20 s: the page leads them from one question to the next, and an answer that comes after the end costs a turn of its own.
- **Claude gets the answers that there are,** settled as always. The rest stays on the board, what was put off under "later", and the end of the turn doesn't take it back. Claude hears apart what was put off and what is just not answered yet. An answer there wakes the session as [one to an ask of its own](0032-a-question-in-the-chat-is-answered-there.md#put-off-until-later-259) does, from the next end of a turn on.
- **What Claude Code allows** (tried with 2.1.358 in a terminal, two questions, a stand-in for the hook):

| The hook returns | The chat shows | Claude reads |
|---|---|---|
| `allow` with the answers that there are | "Answered Claude's questions: Which colour? → Blue" | "Your questions have been answered: …", with that one alone |
| `allow` with none | nothing of the questions | "The user did not answer the questions." |
| `deny` with a `message` | in red "Error: …", "Denied by PermissionRequest hook" | the message, as an error |

- **So it allows, with what there is.** That is no error, and nothing in it can be taken for an answer. "Put off" in the place of an answer would read as "The user answered: …".
- **`PermissionRequest` can say no more than that,** neither to Claude nor in the chat (tried). So it leaves the words in `~/.keelboard/_sessions` for the hook on `PostToolUse`, which gives them to Claude beside the tool's result and to the owner as a line: `Still on the board (http://127.0.0.1:8080): Which colour?` That hook needs no board for it. If the chat has all answers by then, it says nothing.
- **Where a role or a token is set,** no hook waits for the answer after that. Claude hears that `inbox` will have it.
- **A "Later" by a program** (0020) ends nothing.
- **The dialog ends in another way** in those 20 s, by Esc or with the session: what was put off stays on the board all the same, and the next hook at the end of a turn waits for its answer. What was untouched goes.

### The chat is first

- **The answer goes to the board with `relay`** ([0021](0021-relayed-answer.md), [#145](https://github.com/innovestrum/keelboard/issues/145)). The archive shows the choice as with any relayed answer: the option by its label, or all of several, the note or the owner's own words as the quote, "Claude Code's chat in Garden Shop" as where they said it, and the session in `record`. The owner can reopen it.
- **Several options are read out of the chat's answer** (#149), which is a list of labels or [one text](https://code.claude.com/docs/en/agent-sdk/user-input). If that text has other words in it, or can be read in two ways because a label has a comma, it goes to the board as the owner's own words: nothing is guessed.
- **What the owner had written with "Later"** goes to Claude beside the tool's result, as text of the owner's, and not if a program wrote it (0020). It stays with the answer on the board.
- **An ask that the owner has reopened, or that another agent has corrected,** is left alone.
- **A board that can't relay it,** an older one, has the ask withdrawn with the reason "Answered in the chat: Blue (note: …)", cut at the 500 characters that a reason may have. The page knows that beginning and says it in the owner's language, as the agent's word: any agent can write such a reason. It never hides an answer on the board.
- **Some answered on the board, then all in the chat: the chat counts**. What is on the board wins in `relay`, which is refused then, and an answer there can't be withdrawn. But Claude has gone on with the chat's. So that ask is settled, with the chat's answer as its `record`. If the two differ, the page doesn't show the board's answer as the decision: no option is marked, and it says "The agent has taken your answer from the chat, it says: Red. Your answer here on the board did not count: Blue." Both are named, so an agent that writes such a record hides nothing.
- **The waiting hook hears nothing of it** from Claude Code. It sees it by [the note of the dialog](#the-board-is-slow-or-starts-again-295) within a second, or else on the board, by the session in the answer's `record`, and ends. The hook that relays comes first.

### The board is slow or starts again (#295)

The hook of the dialog gave the board half a second. A board that was busy for longer, or was being started again, lost the question for good, though the dialog waited in the chat for hours.

- **It tries for 20 seconds now,** for each look and each push, as the hooks in the background do. The dialog is on the screen meanwhile. It gives up after about 8 where nothing listens at the board's address, and after 20 where the board isn't running and has none. Only the debug log says so.
- **What holds the question back** once the chat has the answer is a note, an empty file for each dialog in `~/.keelboard/_sessions`. `say-where` makes it before the dialog is there, so an end that is faster than the next hook counts too. `chat-went-on` takes it away before it asks the board for anything, so also without one: the note of its call on `PostToolUse`, all of the session on `Stop`, `Interrupt` and `/clear`.
- **The hook looks for the note** before each push, after the last one, and once a second while it waits. If it is gone, the hook puts nothing more up and takes back what is there. It tries that until the board replies, so an end while the board was away leaves nothing either.
- **The chat's answer still gets to an ask that is up.** `chat-went-on` keeps the note locked until it is through, and the other one waits for that. An ask that the answer didn't reach, because it went up in that moment or the board was away, is withdrawn with "The question was closed in the chat."
- **After Esc the hook has little time:** Claude Code signals it, and kills it 1.4 s later (tried). If the board is away for longer, what was up goes with the owner's next message, or at the end of the next turn.
- **One dialog doesn't end another,** nor a line about a question in a text. Only two of a session with the same questions at once count as one, as they do on the board.
- **If nothing can be noted,** as on a full disk, the hook has half a second as before: a question that comes later could ask what the chat has just answered.
- **`say-where` and `chat-went-on` keep their half second,** because the turn waits for them. So the line can say `Not on the board` of a question that gets there some seconds later.
- **Tried** with Claude Code 2.1.358, a stand-in for the API and a host that gets the dialogs as the desktop app does. With a board that stood still for 4 seconds or was started again, the question was there within 0.1 s of its return. Answered or interrupted in the chat before that, or denied and the turn over, it never went up. One that was up went within 0.1 s of the return too.

### The line in the chat

The owner missed a sign of the board there. The address is in the question's own text, because that is on the screen in every client, and Claude spends no words on it. `say-where` adds it if the board replies and the question can go up, and otherwise why it isn't there. It returns `permissionDecision: "ask"`, as auto mode can refuse a changed call that has no decision; this tool asks anyway.

**Nobody else gets the line.** The board's ask, the record in the chat and Claude have the question as Claude wrote it: the hooks take the line off, and `PostToolUse` returns the result without it. Tried in a terminal, in auto mode, both ways. Untried in the desktop app.

### The rest

- **Nobody is blocked, so an ask waits for up to 8 hours**, a working day. The hook's `timeout` is 5 minutes longer, to take the asks back. The [documentation](https://code.claude.com/docs/en/hooks#timeouts) names no highest value; one of more than 10 minutes, the default, was held for 13 in a trial, not for 8 hours.
- **Whatever is in the way, the chat has the question.** The command makes no decision then and ends with 0, a wrong command line included. Only the hook in the background ends with 2, to wake Claude with an answer (0032). Claude Code reads exit code 2 as "refuse the question", and shows an error for any other. `onFailure: "continue"` is for a shell that can't run the line, such as PowerShell: there a failure would refuse the question too. Nobody has tried the plugin on Windows. The reason goes to standard error, which Claude Code keeps for its debug log.
- **A board that is off** costs a hook that the turn waits for nothing, and one that says nothing half a second: `Stop` runs at the end of each turn. The one of a dialog [tries for 20 seconds](#the-board-is-slow-or-starts-again-295), and so do [those in the background](0032-a-question-in-the-chat-is-answered-there.md#the-hooks). One that goes away while a question waits is asked again every second.
- **A note with "later"** keeps the ask open when a hook would take it back: withdrawn, the note would reach no agent. `mine` has it. What the owner has put off themselves stays without a note too (#259). An answer in the chat ends the ask all the same.
- **The session ends:** at SIGTERM, SIGINT or SIGHUP, or when the parent process is gone, the open asks are withdrawn. Esc in the terminal took an ask back within a second.
- **The role is named after the project's folder,** `Garden Shop` is `garden-shop`, if the settings have no name and no token. The plugin passes the folder on in `KEELBOARD_PROJECT_DIR`, to the hooks and to its MCP server. 0019 rejected a default role because two agents that forgot theirs would read each other's answers. Here two projects differ, and the hooks tell sessions of one project apart. Two folders of the same name share an inbox; a name in the settings parts them ([#142](https://github.com/innovestrum/keelboard/issues/142)).
- **The line in `hooks.json`** first looks whether `keelboard hook --help` knows the command. Without the program, or with an older one, whose exit code would be 2, it ends with 0. Then `exec`: with a shell in between the program wouldn't notice the end of Claude Code.
- **The icon,** `.claude-plugin/icon.png` (#246), is for Anthropic's directory alone: Claude Code doesn't read it. The directory takes a square PNG or JPEG of 512 to 2,048 px under 2 MB, no SVG, and looks in this place by itself, so `plugin.json` doesn't name it. **It may take it only once,** the first time that the plugin is saved or submitted there: a later one changes nothing. Where Claude Code will have the sign from, once it shows one, is [the MCP server](0016-mcp-server.md#the-servers-sign-246).
- **An ask that an agent pushes itself:** the reply of `push` has its address in `page`, for the command line and the MCP server, and the skill tells Claude to give it to the owner in the chat.

**The rule that only the owner answers** is in the skill. It is a rule and not a lock (0019).

### What agents are told on showing (#206)

In trials agents saw by themselves that words wouldn't do, and then drew in the chat or made an HTML page of their own. They didn't know that the board is the place for it. The rule, in the MCP server's instructions and the skill:

- **What is hard to put into words is shown on the board, in the first ask,** in the form in which the owner grasps it best.
- **The rest is said in simple words,** in the chat as before. If the owner didn't understand, the next try is simpler or shown, not longer. This is the safety net and never a reason to try words first.
- **No list of cases,** neither there nor in the tools: an agent would think of those only. The forms are named where they have to be called.
- **Not everything is shown.** The owner weighed that and turned it down, for the tokens. The rule is about what is put before them to decide, not about how an agent writes elsewhere.
- **Which form** is in the text of the tool `template`, and what makes a good one in its `guide`, so only an agent that is at it pays for that ([0017](0017-templates.md#the-set-of-a-project-and-the-owners-yes-175)).

It had to fit: the instructions stayed under 770 bytes (825 since #245), and with the skill's line a session gets 55 characters more. The sentence that the board writes down when, from where and how each answer came went out of the instructions for it; `keelboard --help` still has it.

### What a picture is for (#266)

The first pictures for the README were made with the rule above and failed: from the map nobody could say why the recommended place wins ([#262](https://github.com/innovestrum/keelboard/issues/262)). The owner: agents lacked the goal, and what they are told has to be abstract, not a hint. So `keelboard --help` says, and `push` since #340 in fewer words:

> The picture is there so that they see, without reading, how the options differ in what decides and why you recommend one. Look at it as they will, who know the project but not the details that you know: the less time it takes them, the better. What doesn't serve that goes.

- **It stands in `push`,** and shorter in the guide. Not in the instructions, which every session pays for, nor in the skill or the tool `template`: in the trials every agent had loaded `push` before it made anything or called `template`. Some never opened the skill, and none the guide.
- **No chart, colour, number of things or number of seconds.** The owner took "five seconds" back, and "somebody who knows nothing" too: they know their project.
- **Simple things stay simple,** the owner's condition. When to show something is still the rule of #206. Four simple questions, 24 asks: none had a picture or a table, with the old words or the new, for 894 and 914 tokens.
- **What it brings** ([the larger trial](https://github.com/innovestrum/keelboard/issues/266#issuecomment-8138437478), three questions that weren't used to find the words, 12 asks for each wording, its rule written down first): all options stood in one picture or table on the first screen in 10 of 12 asks, with the old words in 4 of 12 (exact test, p = 0.009, the limit was 0.025). An ask took a fifth more tokens and 5 seconds more.
- **How far that holds:** it is likely and not certain. The new words are ahead however it is counted, but only the way planned passes the limit. A second blind grading counted one table differently, 5 against 10 of 12 (p = 0.028). If a gallery never counts as one picture, it is 4 against 9 (p = 0.065); one picture or table, cut off or not, 6 against 9 (p = 0.28). And it isn't more understanding: on the real page all judges could say what is asked, what is recommended and why, 24 of 24 with either wording. The judges were agents.
- **Tried and left out:** the same with "all that the decision needs is there", which the owner had asked for, changed nothing that could be measured: 9 of 12, and a fact that decides was missed as rarely (4 of 24 looks against 3). "All options are seen at once, and the picture itself shows which one wins and why" did no better than the old words when alone, and worse than the goal when added to it, in one run for each question.
- **What words don't mend:** the board's own gallery can cut off the second of three pictures ([#268](https://github.com/innovestrum/keelboard/issues/268)).

## Rejected

- **A `PreToolUse` hook that waits for the board and then answers,** as this began: the chat shows nothing meanwhile, and Esc is the only way back.
- **Other ways to name the board in the chat:** the `systemMessage` of a hook showed only once the answer was there (tried with `claude -p`). The status line is the user's own. A rule that Claude writes the line itself costs a turn's words and is forgotten.
- **Only a rule** in `CLAUDE.md` or in the skill: Claude forgets it, and each project needs it.
- **[MCP elicitation](https://code.claude.com/docs/en/mcp):** a form in the chat, without pictures, and not on the board.
- **[MCP Apps](https://modelcontextprotocol.io/extensions/apps/overview),** a page in the chat: Claude Code isn't marked in the [client matrix](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/extensions/client-matrix.mdx), and Claude [doesn't embed](https://claude.com/docs/connectors/building/mcp-apps/embedded-sites) `127.0.0.1`.
- **A script in the plugin:** it needs Python, and a second copy of what `src/client` does.

## Codex, later

It [takes plugins with a Claude-compatible manifest](https://developers.openai.com/plugins/build/plugins), and there is an open format, [Agent Plugins](https://github.com/agentplugins/agent-plugins-spec). The MCP server and the skill can be used again as they are, but for the lines on `AskUserQuestion`. Whether its hooks can answer a question wasn't checked.

## Failure and abuse cases

- **A crash or kill mid-operation:** after SIGKILL of the waiting hook, `Stop` takes the ask back at the end of the turn. If the board is off then too, the ask stays until the next turn's end. The note of its dialog goes with the end of the dialog or the turn, and that of a session which never goes on after 30 days. A session that is gone leaves it: the owner can remove it, and an answer waits in the inbox. An ask whose push lost its reply counts as up and is taken back.
- **The hook that relays is killed,** or gets no reply: Claude has the answer, and the board may not have it. The hook of the dialog then withdraws the ask, or `Stop` at the end of the turn. One with an answer on the board stays open, with that answer in the role's inbox, and the skill says to ask the owner before acting on any of the hook's asks there. One under "Later" stays open too, and only `mine` has its note. One ask that fails doesn't keep the others of its call, but on a slow board no other is begun after 15 seconds.
- **The waiting hook is killed after "Later"** (#259): the dialog is still in the chat, and if that answers, it counts. If not, the ask stays on the board, and the hook at the end of the turn waits for its answer.
- **What it has to note can't be written** (#259), on a full disk: the dialog waits on, as before there was this.
- **A concurrent or repeated call:** random ids, and each hook ends only asks of its own session. If both places are answered in the same moment, the chat may win in Claude Code while the board says that its answer was handed on.
- **A question closed in the chat while Claude goes on working** stays on the board until the turn ends, and an answer there in that time reaches nobody, though the board says that it was handed on. Claude Code tells no hook of that tool that it was closed (tried again with 2.1.358, #295: neither `PostToolUseFailure` nor `PermissionDenied`, and no signal). On a board that is slow or starts again it can go up in the 20 seconds after that too.
- **A hostile or malformed input:** a question is text for the page, checked by the board like every ask, and names no file. What isn't the JSON of these hooks is left alone. The owner's words go back as a JSON string.
- **A resource exhausted** (disk, memory, connections): the board refuses the ask, and the chat has the question. The input is read up to 4 MiB. Each question that waits holds one process and one connection.

## Compliance

- `tests/hook.rs` drives the commands against a real board, each way out of the lists above; "Later" in a dialog is in `tests/session.rs`. `tests/plugin.rs` runs the lines of `hooks.json` without the program and with an older one, and holds their `exec`, the wait below the timeout and the size of the skill. `tests/page/check.mjs` reads the chat's answer on the page.
- The job `plugin` runs `claude plugin validate .` and `claude plugin validate ./plugin`.
