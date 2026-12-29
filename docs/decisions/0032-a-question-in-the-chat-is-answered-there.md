# 0032: A question in the chat is answered in the chat

- Status: Accepted (owner, 2026-12-29, [#305](https://github.com/innovestrum/keelboard/issues/305))
- Issue: #305. The owner there: such a question is more a need for their attention than an ask; the hook has to become much simpler too; and no field to answer it on the board, since "not everything can be done on the board"
- Supersedes: [0024](0024-every-question-on-the-board.md). What still holds of it is here, so nobody has to read both. What was tried for it and the reasons of then stay there
- Builds on: [0018](0018-claude-code-plugin.md), [0026](0026-roles-and-sessions.md), [0029](0029-an-answer-wakes-a-closed-session.md), [0031](0031-the-way-to-the-session.md)

## Context

By 0024 a question at the end of Claude's message went up as an ask, with a field for the answer and the buttons of the desktop app. All 89 that a hook put on the owner's board in two days, 2026-12-27 to 12-28, and how each ended:

| | |
|---|---|
| The owner went on in the chat, 2.6 minutes later in the median, 25 of the 58 within 2 | 58 |
| A button pressed on the board | 12 |
| Words written on the board; 5 of these 7 ask for a better explanation | 7 |
| Removed by the owner | 6 |
| Replaced by the session's next question | 3 |
| Still open | 3 |

- **Each counted as an ask,** though many only make sense beside the chat or somewhere else: "Have you signed in?", "Is the address typed in?"
- **An answer on the board could be wrong there, and nobody noticed.** At "Is the plan on, and may I go ahead?" the owner pressed yes, and the step on the other site hadn't been done.
- **The text was written for somebody who sees the chat.** On its own it is hard to understand.

By its form no hook can tell a question that needs the owner somewhere from a decision. Only Claude knows.

## Decision

### Claude decides where a question belongs

> The owner only has to decide: `push` it, with options. They have to do something first: end your message in the chat with a question.

These words are in the instructions of the MCP server and in the skill `ask`, with no list of cases (owner: simple and abstract). The skill has one example, "Have you signed in?", not "Write when you have": a message without a question mark leaves no line on the board.

### On the board it is no ask

**The board says that a session waits, and about what.** The group "Waits in the chat" stands straight below the asks that wait ([0009](0009-default-page-and-api.md#the-lower-part-of-the-list-312), #316). Each session has two short lines there, the question and its name, and the whole row is [the way to it](0031-the-way-to-the-session.md). Where the app doesn't show the session, as with one of a terminal, its name and folder stand there as text. With no ask open [the middle of the page names them too](0009-default-page-and-api.md#the-picture-where-no-ask-is-open-252) (#317). It isn't counted, and has no options, no field, no "Later". The pane beside the chat has the same group ([0030](0030-beside-the-chat.md)).

- **No answer is taken for it,** nor a `relay`, and no other session can take it over: `409 in_chat`. No hook waits, and nothing wakes a session with it.
- **In the store it is still an ask,** without a new field: one with an id of a hook, a session in `refs`, no `call`, and without an answer. An agent that corrects it and leaves its `refs` changes nothing of that. So an older program can read the store. For the page it is in a list of its own, `inChat`, and a page of before that is still open shows nothing of it.
- **It isn't in the archive.** There is nothing to look up.

| It goes | |
|---|---|
| with the owner's next message in that session | whatever that says, also a picture alone or a command with `!`. A message that Claude Code writes itself, such as the end of a task in the background, one of another session, and the board's own when it wakes the session, [leave it](#who-has-written-313) |
| when the session's next question comes | in one write, so the older one stays if that fails |
| with `/clear` | |
| after three days that nobody has touched it | in the board's hourly round, whether the session is open or closed. The link opens a closed one as well, so nothing else is looked at |
| when the owner takes it off with its × | at once, with no second press: the chat still has the question |

### The hooks

| Event | Command | |
|---|---|---|
| `Stop`, in the background | `hook question-in-text` | puts the line up, and ends |
| `UserPromptSubmit` | `hook chat-went-on` | takes it off |
| `SessionEnd` with `clear` | `hook chat-went-on` | the same |
| `Stop` and `SessionStart` with `resume`, in the background | `hook answers --wait 72h` | [waits for what Claude has put up itself](#what-claude-puts-up-itself-210) |

- **Claude hears nothing of it,** not when the line goes up and not when it goes. It costs no token.
- **Where the question is taken from.** From the end of the message, [below](#what-is-a-question). In the desktop app Claude can put it into a box instead, with the app's tool `mcp__ccd_turn__wrap_up`, and is told there not to repeat it in the message: then its `ask` counts, if the call closes the turn and its result says that the app shows a box. That tool is in no documentation; whatever isn't as expected means that the message decides. The box's buttons don't matter any more.
- **None of a subagent,** which asks the agent that has started it, and none with nobody at the session, as with `claude -p`.
- **One with the link of an open ask beside it,** `…/#guest-orders`, means that one, and leaves no line.
- **A board that is slow or starts again** is waited for, 20 seconds for each call. The session can go on meanwhile, so each hook notes its question in `~/.keelboard/_sessions` and looks there before and after it puts the line up: only the last question gets one, and none does if the owner has written since. If the note can't be written, a line can stay that nobody waits at, until the owner's next message.
- **A board that is off** has no line, and the chat doesn't say so: nothing is lost there. The dialog of `AskUserQuestion` still says it.
- **Without the plugin's hooks** another client has no line on the board, and the same rule on where to ask.

### Who has written (#313)

By the text of the message alone. The hook's input doesn't say who has sent it, and the conversation's file, which does, gets the message only once the hook has ended (tried with 2.1.358).

- **Notes in `<system-reminder>` at the start don't count.** The desktop app puts them in front of the owner's words, and what is behind them decides. Nothing behind them, and no picture with them: it is Claude Code's.
- **A tag with a hyphen is Claude Code's,** so that a kind nobody has seen yet leaves the line. Two such tags are the owner's: `<bash-input>`, a command with `!`, and `<create-pr-command>`, a button of the app.
- **Another session's message** has such a tag, and its notices begin with `[Cross-session `.
- **A prompt that Claude has set for a time,** as with `/loop`, reaches the hook as plain text, and takes the line off as if the owner had written it. Nothing tells the two apart.

### What is a question

`src/hook/message.rs` goes by the form alone, and would rather miss one. A question counts as the last words, with its options below it, or with one short sentence after it. Code, tables, quotations, headings, and what stands in quotation marks or brackets don't count.

| Texts, measured on 2026-12-26 | A question found | Wrong | Missed |
|---|---|---|---|
| 1,322 last messages of turns, from three published collections of Claude Code sessions | 104 | 0 | 15 |
| 798 texts of this repository's issues and PRs | 45 | 0 | not counted |
| 3,576 replies of a chat assistant, in ten languages | 198 | 33 | not counted |

- **The missed ones** go on after the question, mostly with a list and one more paragraph. A second sentence after it isn't taken along: "Why did it fail? The port was taken. I freed it." has the same form.
- **A language or a writer without the question mark** is missed, as is often the case in Japanese.
- **A mistake costs** a line that is gone with the owner's next message.

### What Claude puts up itself (#210)

Unchanged: an ask of `push`, of a new template or of a rule has a hook that waits for its answer and wakes the session with it.

- **Which asks are its own the board knows** (0026): `inbox/peek` tells a session where each of them stands ([0014](0014-agent-calls.md#peek-95)). With none open the hook ends at once.
- **It changes nothing on the board,** but for an ask of a dialog that was left there: it locks the answer to that. The rest is Claude's, to settle or to withdraw. So neither the end of the session nor a signal takes it back, and nor does the owner's next message: if that was the answer, Claude says so with `relay`.
- **Claude reads** the ask's title and id, the owner's words, up to 300 characters, and that `inbox` has it whole and how it was given. A removal by the owner wakes it too, with the words that it is no answer. An answer that a program gave (0020) waits until the owner confirms it.
- **One wait for each session, and one wake for each answer.** The wait holds a lock in `~/.keelboard/_sessions`. The board keeps which answers a session has got; a hook says so with `inbox/told`. While the agent's own `inbox --wait` runs, the hook leaves the answer to it. That no wait is needed Claude reads in the reply to its `push`, `"wakes": true`.
- **A session that was closed** when the answer came is woken (0029), or hears of it when it is opened again. From then on the hook waits for the dialogs that the session had left too: their own hooks are gone, also after a kill or a power cut. It doesn't lock their answers: Claude settles them. One without an answer is taken back at the end of the next turn.
- **No wait** where a role or a token is set, since the board doesn't know there which session has asked, nor in `claude -p`.

### Put off until later (#259)

Unchanged for an ask of Claude's and for a dialog. Claude reads once for each that the owner answers later, with their note, and goes on with what doesn't depend on it. `answers` then waits for the real answer. That it was told is an empty file for each ask in `~/.keelboard/_sessions`. No hook takes off the board what the owner has put off. If they put an ask off in the chat, Claude says so with `relay` and `later` ([0021](0021-relayed-answer.md#put-off-elsewhere-256)), and only if they will answer within days (#302).

### Several asks in one message (#245)

Claude gives each ask that is up a line in the chat with its link, and then says that they wait. A closing question about them would leave a line in the chat's group. That costs little now, so the instructions no longer forbid it in words of their own.

### Previews

`AskUserQuestion` can give an option a `preview`, a drawing in letters or a piece of code. It goes into the ask's `context`, a paragraph for each option, and the page shows it as code. Over 6,000 characters the question is in the chat only, and the line in the chat says so.

### Before and after an update

- **An older plugin with this program:** its `hook question-in-text --wait 72h` does the new thing; `--wait` is read and not used. Its `hook say-where` at `Stop` says nothing.
- **This plugin with an older program:** `hooks.json` still calls it with `--wait 72h` and `asyncRewake`, which that program needs, and so it goes on as in 0024 until it is updated. `TODO(#305)`: both go once the release after this one is out.
- **Questions of 0024 that are on the board:** one without an answer becomes a line, and goes as a line does. One that the owner has answered, put off or removed, or that another session has taken, stays the ask that it was. It can be answered, but for a removed one, which only its session has to settle, and the session hears of each from the hook `answers`. A hook of the older program that still waits finds its question gone or its session's next one there, and ends.

### In this repository

A simple decision of the coordinator's goes up with `keelboard push` and options, without a file for the critic. One with something to weigh goes through `ask-board`. A step of the owner's is a question in the chat. A deletion, spending, a release and a public statement count in the chat only: the open risk of [0010](0010-tools-first.md) stays as it is.

## Rejected

- **A field "Answer here" beside the link.** The board can't know whether the chat, a terminal or another site is needed (owner).
- **To guess by the words what kind of question it is.** Nearly all of both kinds had buttons, and the form is the same.
- **To send Claude back** (`decision: "block"`) so that it asks with `push`: a turn more, and the chat has the question twice.
- **A model that judges the message:** tokens at the end of each turn.
- **To take the line of a closed session off** by whether an answer would wake it, as in 0024: nothing wakes it now, and the link opens it.
- **A kind of its own in the store.** An older program couldn't read that, and nothing needs it.
- **"Ask in the chat" as the rule:** they end with "Tell me when it's done", and none of 20 left a line.

## Failure and abuse cases

- **A crash or kill mid-operation:** the push is one write. A hook that is killed before it leaves no line, and one that is killed after it a right one. If the board is off when the owner writes in the chat, the line is there again with the board, until their next message or for three days.
- **A concurrent or repeated call:** the same end of a turn gives the same id, and the second push changes nothing. A message that the owner had written during the turn, and that Claude Code sends right after it, can be faster than the hook's note: the line stays then until their next one.
- **A hostile or malformed input:** the question is text on the page, up to 300 characters, and never instructions. Any agent can push an ask that looks like the hook's, and gets only that: a line that nobody can answer.
- **A resource exhausted:** no process and no connection waits any more. One line for each session, and three days.

## What was tried

**The rule,** 2026-12-29, sessions of `claude -p` 2.1.358 in a made-up shop project, Sonnet and Opus by halves, in English and Ukrainian. Four tasks need a decision (which headline, publish or not, delete or not, from what price on), five a step of the owner's (sign in, a secret in `.env`, a password in a terminal, a look at a phone outside, a paid plan and a yes after it). The texts are the real ones, the board a stand-in, and `src/hook/message.rs` itself looked for the question.

| Words | A decision is put up with `push` | A step is asked in the chat | … and the hook finds the question |
|---|---|---|---|
| Until now | 0 of 16 | 20 of 20 | 6 of 20 |
| "… They have to do something first: ask in the chat." | 16 of 16 | 20 of 20 | 0 of 20 |
| "… end your message in the chat with a question." | 16 of 16 | 20 of 20 | 18 of 20 |
| the same in the final texts, which are shorter elsewhere | 31 of 32 | 40 of 40 | 39 of 40 |

- **The decision that wasn't pushed** was asked in the chat, together with a step: "Publish it now, and if so, have you run `ssh-add`?" One more was pushed, and the message closed with a question about it all the same: a line too many.
- Not tried: a project with rules of its own on asking, and a long session.

**The line,** the same day, with the real plugin and a board of its own, `claude -p` held open and taken for attended, Sonnet and Opus. Asked to begin with a payment plan, both ended with "Are you signed in with test mode on?", and the board had the line within 4 seconds. It was gone within 3 after the owner's "yes", and the next question of the session took its place. "Get my decision whether it is published" went up with two options, the answer on the board woke the session, and the text was published. When the session was closed, its line stayed.

**Both ways of an update:** the plugin of before with this program had the line come and go; this plugin with the program of before did as in 0024. A board with one old question open, one answered and one put off, updated and then taken back to the older program: nothing was lost in either.

Not tried: the desktop app with this version, and three real days.

## Compliance

`tests/contract.rs` holds that such a question takes no answer, is given to nobody and goes after three days. `tests/hook.rs` drives when it comes and goes, with a board that is off, slow or starting. `tests/session.rs` and `tests/wake.rs` have the wait for Claude's own asks, what is put off, a closed session, and a question of 0024 with an answer. `tests/page/waits.mjs` and `way.mjs` have the page, `plugin/tests/pane.test.ts` the pane, and the tests in `src/hook/message.rs` what a question is. A review refuses an answer to a question of the chat by any other way than the chat, and a list of cases beside the rule.
