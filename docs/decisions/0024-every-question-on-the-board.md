# 0024: Every question of the agent is on the board too

- Status: Accepted (owner, 2026-12-26, [#172 decision](https://github.com/innovestrum/keelboard/issues/172#issuecomment-8093508132))
- Issue: #172. The owner there and in chat (2026-12-26): keelboard should have all questions as well; the chat must not get more complicated for it; and the agent spends no tokens on doubling a simple question
- Builds on: [0018](0018-claude-code-plugin.md), [0021](0021-relayed-answer.md), [0022](0022-set-up-with-the-plugin.md)
- Changed by #210 (accepted, owner, 2026-12-27, [#210](https://github.com/innovestrum/keelboard/issues/210) and [#24](https://github.com/innovestrum/keelboard/issues/24#issuecomment-8111316239)): an ask that Claude puts up itself has a hook that waits too, [below](#what-claude-puts-up-itself-210)
- Changed by [0029](0029-an-answer-wakes-a-closed-session.md): an answer to an ask of a closed session wakes it. The questions of [a session of the desktop app that the board has woken](0029-an-answer-wakes-a-closed-session.md#sessions-of-the-desktop-app-216) stay on the board when it ends, and one that is only opened there, or in an editor, gets an answer that comes then with the first word
- Changed by #232, accepted (owner, 2026-12-27, [#232 decision](https://github.com/innovestrum/keelboard/issues/232#issuecomment-8123820124): the board should have the buttons too): a question gets the buttons that the desktop app puts under it, [below](#the-buttons-of-the-desktop-app-232)
- Changed by #232 too (accepted, owner, 2026-12-27, [#232](https://github.com/innovestrum/keelboard/issues/232#issuecomment-8124402272)): of the questions at the end of a message, the board has only the last one of each session. Before, one that nobody had answered stayed until the owner wrote in the chat
- Changed by #245 (the owner's idea, 2026-12-27, and chosen by the trial that they asked for, [#245](https://github.com/innovestrum/keelboard/issues/245)): Claude is told not to close with a question about asks that are up, [below](#several-asks-in-one-message-245)
- Changed by #259, accepted (owner, 2026-12-28, [#259](https://github.com/innovestrum/keelboard/issues/259)): Claude hears once that an ask is put off, and what is put off stays on the board, [below](#put-off-until-later-259)
- Changed by #256 (owner, 2026-12-28, [#256](https://github.com/innovestrum/keelboard/issues/256)): Claude hears that its question is off the board, and can put it off, [below](#put-off-in-the-chat-256)
- Changed by #302 (owner, 2026-12-28, [#302](https://github.com/innovestrum/keelboard/issues/302#issuecomment-8164429898)): it puts back only what they will answer within days, [the same section](#put-off-in-the-chat-256)
- Changed by #217, accepted (owner, 2026-12-28, [#217 decision](https://github.com/innovestrum/keelboard/issues/217#issuecomment-8148030880)): a question at the end of a message stays when its session is closed, [below](#the-session-is-closed-217)
- Changed by #292 (a defect, 2026-12-28, [#292](https://github.com/innovestrum/keelboard/issues/292)): a question that Claude asks again, because the answer wasn't enough, goes up again, [below](#the-answer-wasnt-enough-292)
- Changed by #282 (a defect, 2026-12-28, [#282](https://github.com/innovestrum/keelboard/issues/282)): a question waits for a board that is slow or starts again, [below](#the-board-is-slow-or-starts-again-282)
- Changed by [0026](0026-roles-and-sessions.md#a-session-that-goes-on-in-the-place-of-another-one-299), accepted (owner, 2026-12-28, #299): a question that another session has taken over leaves its chat, and no hook there answers or ends it any more
- Changed by #304, accepted (owner, 2026-12-28, [#304](https://github.com/innovestrum/keelboard/issues/304#issuecomment-8166625439)): a button that does something in the app is an option too, [below](#the-buttons-of-the-desktop-app-232). Before, one such button left the question without any
- Changes: in 0018 a question with previews was in the chat only, and a board that was off said nothing. A sentence on code in 0008

## Context

Eleven times in one night a question of the coordinator's stood as text in the chat, and none was on the board ([why](https://github.com/innovestrum/keelboard/issues/172#issuecomment-8083003774)). The hook of 0018 sees the tool `AskUserQuestion` only. A rule that the agent should use the tool was there, and wasn't kept.

## Decision

**The chat stays as it is without the plugin,** but for one short line. If the two goals pull apart, the chat wins, and the board misses a question.

### The hook puts the question up itself

At the end of a turn Claude Code gives a `Stop` hook the last message. If it ends with a question, that goes to the board: the question, what stood before it (the last 3,000 characters), and a field for the answer in words. Claude isn't sent back, writes nothing twice, and notices nothing.

| Event | Command | |
|---|---|---|
| `Stop` | `hook say-where` | the line under the message: `Also on the board: http://127.0.0.1:8080` |
| `Stop`, in the background | `hook question-in-text --wait 72h` | puts the question up and waits |
| `UserPromptSubmit` | `hook chat-went-on` | the owner has written in the chat: takes the question off the board |
| `SessionEnd` at `/clear` and `/resume` | `hook chat-went-on` | the session is gone, so its asks go too. After `/resume` a question at the end of a message [can stay](#the-session-is-closed-217) |

- **The answer wakes the session.** The hook runs with [`asyncRewake`](https://code.claude.com/docs/en/hooks#run-hooks-in-the-background): Claude Code doesn't wait for it, no token is spent meanwhile, and its exit code 2 starts a new turn with the answer. It is locked on the board first, as in 0018.
- **What Claude reads then** is the answer, and that `mine` shows how it was given. Claude Code wraps it in a notice of its own: this is no message from the user, and must not be taken for their approval. That is a guard, and the hook doesn't argue with it. Claude can look at the board, where `auth` and `via` say who has answered. So a colour will hardly be a question again, but Claude may ask once more in the chat, above all before something that can't be undone. How often, only use will show.
- **The owner's next message in the chat takes the question down,** whatever it says. They have just had the question before their eyes, and only Claude could tell whether this was the answer. If it wasn't, the question is in the chat alone, until Claude asks it again or [puts it off](#put-off-in-the-chat-256). A message that Claude Code writes itself, such as the end of a task in the background, leaves it up: so a report below the question no longer hides it. What the owner has put off stays too (#259).
- **It waits 72 hours** and not 8, since nobody is held up and a question often stands overnight.
- **Up only once.** A question that Claude comes back to while it waits, or while the answer is on its way, stays the same ask, also with a few words before it. With other buttons in the box that Claude has filled it is another question. A question with the link of an open ask beside it, `…:8080/#guest-orders`, means that one. The id comes from the session, the prompt, the message, and the question with the buttons that Claude has given it.
- **Only the last one of each session** (#232). A new question [replaces](0008-ask-format.md) the one before it, also if that was about something else and nobody has answered it. It is one write: the older one goes when the new one is up, and stays if that fails. The page says that the agent has replaced it with a newer one, and keeps what the owner had begun to write. The hook that waited for it ends and wakes nobody. An ask of `push`, a dialog, another session's question and a message without one change nothing. Nor does a subagent's message: it asks the agent that has started it.
- **Two kinds of older question stay beside the new one.** One that has an answer: its own hook hands that on, also if the owner gave it a moment before. And one that they have put off, as after their message in the chat: they want to come back to it. If they do that in the moment between the hook's look at the board and its push, the older one goes all the same. Claude gets the note then with an answer on the board to the new one, and if that ends in another way, the note is in the archive only.
- **A session with nobody at it,** `claude -p`, puts nothing up. It would wait for the hook: a script would hang until somebody answers (tried). Claude Code says so in `CLAUDE_CODE_SESSION_ATTENDED`, which its documentation doesn't name; without it `CLAUDE_CODE_ENTRYPOINT` decides.
- **`stop_hook_active` isn't looked at.** The hook never makes Claude go on by itself, so there is no loop to break. After an answer from the board that flag is set, and the next question has to go up too. Claude Code itself stops waking after 8 times in a row, says its [changelog](https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md) for 2.1.333. If that counts nine short answers one after the other too, Claude doesn't hear of the ninth, though the board says that it was handed on. Untried.

### The session is closed (#217)

Until this the hook took its question back when the session ended: the owner closed the terminal for the night, and in the morning the board had nothing. Now an answer can wake a closed session (0029). So the question stays, also when the computer is off in between, and the answer wakes the session with `inbox`, as with an ask of its own.

| | |
|---|---|
| How many | the last one of each session, as while it is open. The next question replaces it, and the owner's next message in the chat or a wake with another answer takes it off |
| Three days without an answer | the board takes it off, in its hourly round. The days count from the last that anybody did to it. An open session's hook gives up after 72 hours too |
| `/clear` | it goes at once: the owner is through with that conversation |
| An answer wouldn't wake the session | it goes at once: an editor, a conversation or folder that is gone, `KEELBOARD_WAKE=off`, a set role or a token, a board in a container, and each other case of [0029](0029-an-answer-wakes-a-closed-session.md#which-answers) |
| `/resume` to another session | the one that was left is closed too, so its question stays under the same conditions |
| `AskUserQuestion` | goes with its session, as before |

- **The hook that waits decides at the end of the session.** It asks the board with `GET /api/agent/wakes`, and an older board, which doesn't know the call, means no. It also ends itself when its Claude Code has gone to another session, which knows nothing of the question. After `/branch` it goes on: there the conversation does too. Should a signal end the hook alone, the session's hook `answers` waits for the answer, at once if it is there and else from the end of the next turn.
- **What no hook has decided, the board does:** the hook was killed, the board was off at the time, or the conversation was deleted later. It looks once a minute, and takes a question back if it finds the same twice in a row, because a program that is just being updated is missing only for a moment. It takes back only what a hook has put up out of a message, with nobody waiting for it, of a session that it knows and that is closed. That a session was left by `/clear` stands in its record in `~/.keelboard/_sessions`, so that this holds without the board too.
- **Never taken by the board:** a question that has an answer, one that is put off, one that another agent has corrected, and what an agent has pushed itself.
- **The price:** questions of sessions that the owner has closed for good stay up to three days, "What else can I help you with?" too.

### The answer wasn't enough (#292)

"Green or blue?" was up, and the owner's answer named no colour. The session, woken by the board, read it with `inbox` and asked again, "Which colour for the sign: green or blue?". The hook took that for the question that was there, and put nothing up: the page showed an answered ask, and nobody saw that Claude still waited.

**Once the session has read the answer, the same question is a new one.** The board knows whether it has, with an `inbox`, with `mine` and the id, or from a hook ([`own`](0014-agent-calls.md#peek-95)). A wake alone doesn't count: it only says that there is an answer.

- **The answered one is locked first,** at the version that the session has read, like each answer that a hook hands on. So the page has one question that waits, and the answer is in the archive. The owner can't change that one any more, and has the new one for it.
- **An answer that they change before that isn't lost:** the board refuses the lock, the older question stays with the new answer on its way to Claude, and nothing goes up beside it.
- **As before:** what is put off, and an ask named by its link. An answer from a program too: the older question asks the owner whether it is theirs. With a role or a token, and after a restart of the board, it isn't known what the session has read, so the answer counts as on its way, after a restart until Claude reads it again.
- **In quite other words** the question goes up, as it always did, and the answered one stays until Claude settles it. It doesn't look as if it waited: the page says that it is answered. Only Claude knows whether it is through with that.

### What is a question

`src/hook/message.rs` goes by the form alone, and would rather miss one. A question counts as the last words, with its options below it, or with one short sentence after it. Code, tables, quotations, headings, and what stands in quotation marks or brackets don't count.

Measured on 2026-12-26 with texts that were written before this. The rule was made with all of them but the second row, which it had not seen:

| Texts | A question found | Wrong | Missed |
|---|---|---|---|
| 656 last messages of turns, from three collections of Claude Code sessions that their authors have published | 48 | 0 | 6 |
| 666 more from one of the three, mostly short sessions about a piece of code | 56 | 0 | 9 |
| 798 texts of this repository's issues and PRs | 45 | 0 | not counted |
| 3,576 replies of a chat assistant, in ten languages | 198 | 33 | not counted |

- **Among the 104 of the first two rows,** 14 are only "What can I help you with?".
- **The 33 wrong ones** are the last line of a story, a quiz or an advertisement. More than half of the other 165 are "How can I help you?".
- **The missed ones** go on after the question, most of them with a list and one more paragraph.
- **Found in** Arabic, Chinese, English, French, German, Greek, Japanese, Russian, Spanish, Turkish and Ukrainian. A language or a writer that leaves out the question mark is missed, as is often the case in Japanese.
- **A heading that asks,** "What changed?" with a list below, looks like a question with its options. There was none at the end of these turns, but there will be.
- **A mistake costs** one line in the chat and an ask that is gone with the owner's next message.

### The buttons of the desktop app (#232)

After a turn that ends with a question, Claude's desktop app shows a box with one to four buttons. Claude's message doesn't have them, and no hook is told. On the board the same question had nothing to press, and looked broken to the owner.

There are two ways to such a box, and a session has one of them, by its model and the app's own settings: of 11 sessions with the first, none had the second. No token is spent for either, the chat stays as it is, and Claude has no rule to follow.

**Both are private to the app,** in no documentation, and any update may change them. So whatever isn't exactly as expected leaves the question without options, as it was before this, and says nothing in the chat. Nothing else depends on them. What follows was seen in the app 20.5529.0.

#### Claude fills the box itself

Before its last message it calls the app's tool, `mcp__ccd_turn__wrap_up`, with `ask`, the question, and `actions`, the buttons. That stands in the conversation, `transcript_path`, when the `Stop` hook runs. So **the question goes up with its options at once.**

- **The board asks the `ask`,** also if the message has no question. The tool tells Claude not to repeat it there, and in five of six such calls the message had none: until now the board missed those. All of the message stands before the question.
- **Not the question in the message, if that is another one.** The buttons answer the `ask`, and a "Yes" under another question of the same turn would be a wrong button. If it is the same one, it isn't shown twice.
- **The call that closes the hook's turn counts** (`prompt_id`): the last one that the app hasn't refused, and none of a subagent. If Claude has worked on after it, or somebody has written to it, the turn has another end now, and the message decides. The call's result says whether there is a box: "Shown in the next-step box". Without one, as after a call with `recap` alone, the message decides too, as in a terminal.
- **What Claude calls for isn't always what the app shows.** It leaves out a reply that would be a command or has invisible characters in it, and takes the first two of three without a `line`. In each of these cases, and with `steps` of a plan, the question comes without options.
- After such a call nobody looks into the file below: the app makes no other box.

#### The app makes the box after the turn

**It writes the buttons, in words of its own, into its file of the session,** `~/Library/Application Support/Claude/claude-code-sessions/<a>/<b>/local_<id>.json` on macOS, as `answerBox`. The hook of `question-in-text` reads them there and gives them to its ask as options, in the same words and order. There the app makes them for the question that the message ends with. What the hook goes by:

| | |
|---|---|
| `cliSessionId` | is the hook's `session_id` |
| `answerBox.afterUuid` | is the line with the hook's message in the conversation, `transcript_path`: Claude's last one in the turn that has the hook's `prompt_id`. A box of an earlier question or of a later one, also in the same words, names another line |
| `answerBox.actions` | each has a `label`, an `action` or both, with or without `line`, an explanation. The [words of the button](#the-words-of-a-button-304) go to the board, `line` doesn't |

- **All of the buttons, or none,** in both ways. None come if an entry has a field that this program doesn't know, or neither a label nor an action, if two have equal words, or if there are more than an ask takes.
- **The question is up at once, and gets its options as a correction.** For the buttons the app asks the model once more: it begins 0.2 s after the turn, gives up after 10 s, and writes its file 1 to 3 s after that. So they come some seconds late or, after many a turn, never. To wait for them would hold up every question for a gain that nobody sees.
- **What the owner has begun to write in those seconds stays.** The page says that the question has changed, and asks them to press "Checked, keep it" before it goes. An answer that was on its way is refused and stays in the same manner. One that the board has already goes to Claude, with or without options.
- **It looks for 15 s, four times a second,** only in a session of the desktop app, and never again. Until it knows the session's file it opens only those that were written since the turn. Of the conversation it reads the last MiB.
- **An ask that got its options is at version 2** and says so in `refs.hookVersion`. The page shows that only if a project has a link for refs of this name. By that `chat-went-on` knows it for one of the hook's, and takes it back. At any other version another agent has corrected it, and it is theirs.
- **Only the words of the buttons leave the file.** Nothing else of it is stored, logged or sent, also not in an error.

#### The words of a button (#304)

Some buttons do something in the app: `{"action": "archive"}`, `commit`, `create_pr`. In both ways:

- **The words are the name of the action,** with spaces for underscores and a capital: "Archive", "Create pr". Without an action they are the `label`. The action goes first, because the app ignores a label beside it, and that label could say something else than the button does.
- **An action alone gets "Not now" beside it.** The box in the chat can be left as it is, an ask with one option looks like no choice. A plain label alone stays alone.
- **No list of the actions, and no translation:** one that the app adds later works too. The price is that the words are English in every chat, and not always those of the app.
- **A press on the board is the owner's answer in those words,** as with every option. Claude does it as far as its own tools can; the board does nothing in the app.
- **A press in the chat is the app's.** It does the thing itself, and Claude may get no message of it. Then no `chat-went-on` runs, and the question stays on the board until something else ends it. Not tried for each action.
- **Why the old rule went.** Until #304 one such button left the question without any options, because "Not now" alone would have been half of a choice. With the action's words beside it, it is the whole one. And it was the closing question of a session, "Archive this session?", that had nothing to press.

### What Claude puts up itself (#210)

An ask of `push`, of a new template or of a rule had nobody who waited for its answer, unless Claude thought of `keelboard inbox --wait` in the background. Sometimes it did. In the owner's own session it ended its turn with "it is on the board", the page said "No agent is listening right now", and an answer would have stayed there.

| Event | Command | |
|---|---|---|
| `Stop`, in the background | `hook answers --wait 72h` | waits for the answers to what this session has put up itself, and wakes it |
| `SessionStart` with `resume`, in the background | the same | the same, for a session that is opened again |

- **Which asks are its own the board knows** (0026): `inbox/peek` tells a session where each of them stands ([0014](0014-agent-calls.md#peek-95)). Those that begin with `claude-` have their own hook, unless it has [left them on the board](#put-off-until-later-259). With none open the hook ends at once.
- **It changes nothing on the board,** but for a question of the chat that its own hook has left there, because it or another one of its dialog was put off: it locks the answer to that. An ask that Claude has put up is Claude's, to settle or to withdraw. So neither the end of the session nor a signal takes it back, unlike a dialog, and nor does the owner's next message in the chat: if that was the answer, Claude says so with `relay`, and with that the wait ends.
- **Claude reads** the ask's title and id, the owner's words, up to 300 characters, and that `inbox` has it whole and how it was given. A removal by the owner wakes it too, with the words that it is no answer. "Later" does it [once](#put-off-until-later-259). A reopening doesn't: the owner has still to decide. An answer that a program gave (0020) waits until the owner confirms it on the page.
- **One wait for each session,** whatever the number of turns: it holds a lock in `~/.keelboard/_sessions`, and the hook of a later turn finds it and ends. The answer comes during a turn as well, after the tool that is running.
- **One wake for each answer.** The board keeps which answers a session has got, for its page (0009). A hook that is about to wake says so with [`inbox/told`](0014-agent-calls.md#peek-95), and the board leaves out what an `inbox`, a `mine` with the id or another hook has given the session already. The page then says that an agent has fetched the answer. An answer that the owner changes is a new one.
- **An agent that waits itself isn't woken twice.** While its `inbox --wait` runs, that holds a lock too, and the hook leaves the answer to it. That no wait is needed Claude reads in the reply to its `push`, `"wakes": true`, and the skill says what that means. It is there only if this hook can wait: with a session that the board knows and somebody at it, and with a board, a program and a plugin that are new enough: each of them is brought up to date by itself.
- **A session that was closed** when the answer came, by `/exit`, a crash or a restart of the computer, hears of it when it is opened again with `--resume`, `--continue` or `/resume`, without a word of the owner's: Claude Code lets this hook begin a turn at the start of a session too (tried with 2.1.358). It waits up to 20 s for the board, which the hook beside it is just starting, and then for the asks that are still open. Waking one that stays closed is step 3c.
- **No wait** where a role or a token is set: there the board doesn't know which session has asked, and the agent waits itself, as this repository's coordinator does. None in `claude -p`, as above, and none with a board from before this.

### Put off until later (#259)

"Later" woke nobody, since the owner has still to decide. So Claude didn't know that they had seen the question, and what else there was to do waited with it. The owner accepted that each costs a short turn. A dialog has its own rules, in [0018](0018-claude-code-plugin.md#put-off-until-later-259).

Claude reads, of a question of the chat and of an ask of its own alike:

> The owner answers this later: "Which colour?" (claude-1f0c…-1), and they wrote: "Not today." That is no answer, and you needn't ask again: theirs wakes you. Go on with what doesn't depend on it, or end your turn.

- **Once for each ask.** That goes for one too that nobody had touched when its dialog ended, and that is put off after that. A second "Later", also with another note, says nothing: `mine` has it. That it was told is an empty file for each ask in `~/.keelboard/_sessions`, so a restart of the board or the computer tells nothing twice.
- **Then the hook `answers` waits for the real answer,** from the end of the turn that this began, also for a question of the chat: its own hook has ended by waking Claude. It locks that answer before it hands it on, as the other would have, so Claude has nothing to settle. Not so what is answered already when a session is opened again: that may begin with the words that `inbox` has the answer, and there it has to be. A turn that is interrupted with Esc begins no wait, the next one does.
- **No hook takes off the board what the owner has put off,** also without a note: not at the session's next question, nor at the owner's next message in the chat or at `/clear`. If they answer it in the chat, Claude puts that there with `relay`. The other order, first the chat, is [the next section](#put-off-in-the-chat-256).
- **Not told:** what a program put off (0020). In a session that is opened again, what was put off while it was closed: opening it would begin a turn for nothing. A question at the end of a message where a role or a token is set: no other hook would wait for the answer there, so its own goes on, and the question stays put off.
- **An agent that waits with `inbox --wait`** has its wait ended by "Later" as before, with an inbox that says nothing of it ([0015](0015-command-line-for-agents.md)). So here the hook speaks too.

### Put off in the chat (#256)

"I'll tell you tomorrow, let it lie on the board", the owner wrote, and the hook took the question off, as with any message. Claude put it up again, open, and it went on standing among what waits. Now it says so with [`relay` and `later`](0021-relayed-answer.md#put-off-elsewhere-256), and the ask comes back put off, the same one, with its options.

**For that Claude has to know the id,** and until now it didn't know that the board had the question at all. So the hook that takes one off tells it, with the owner's message:

> Your question is off the owner's board. Only if they will answer it within days, `relay` puts it back, with `later` and a `quote`: id claude-1f0c…-1, version 2.

- **It costs 171 bytes,** once for each question that is answered or passed over in the chat, and nothing in other turns. It is the one thing that Claude hears of these questions. A rule in the tools' text would cost every session, and wouldn't have the id.
- **"Within days", and that it goes back on the board** (#302). The line said "Only if they put it off" before. That fits planned work too: at "Put it into the tasks, after the launch" Claude wrote the task and put the question under "For later" as well. The line is as long as it was ([the trial](#what-was-tried-and-what-wasnt)).
- **Claude decides by the owner's words,** never by itself. A change of subject puts nothing off.
- **Not told** at `/clear`, nor when the board has woken the session with another answer: there the owner has written nothing. Of a dialog that was closed with Esc neither: its asks are in `mine`, and can be put off as well. What the owner types into a dialog is its answer, also "tomorrow".
- **The session isn't woken by it,** since it has said so itself: the program notes that as in [the section above](#put-off-until-later-259), and a "Later" on the page after that isn't told either. If it can't be noted, `wakes` is missing in the reply, and the answer waits in `inbox`.
- **Then the hook `answers` waits,** and the ask stays, as with every one that is put off. The same question at the end of another message doesn't go up beside it.
- **An ask that Claude has pushed** stays up when the owner writes in the chat, so there is no such line. The MCP server's instructions say to `relay` a "later" too.

### Several asks in one message (#245)

Claude put three asks up, named each in the chat with its link, and closed with "Which option do you take in each?". The hook took that for one more question. The owner answered the three, and the fourth stayed.

**The MCP server's instructions and the skill say it to Claude:** a line for each ask with its link, then that they wait, and no "Which do you choose?". The hook's check stays as it is and looks for a link right beside the question only.

Tried on 2026-12-28 with blank agents, `claude -p` with Opus and Sonnet and an owner's rule to end with a ❓ question; each last message then went through the real hook. The wider check wasn't built, but worked out from the messages of the first column:

| | As it was | A wider check: any link to an ask of this turn | The final words |
|---|---|---|---|
| Sums up its asks: one more on the board | 3 of 8 | 0 of 8 | 0 of 8 |
| Sums up two, and asks something else: that is missing on the board | 2 of 3 | 3 of 3 | 0 of 6 |

- **Why the check isn't wider:** it can't tell a question about the asks from another one in the same message, and drops both. A question that is missing is worse than one too many.
- **The words matter.** With six other wordings, such as "never close with a question about them", 9 of 24 summaries still closed with one, and 8 of those got onto the board. The sentence of the first trial had none of 7, but a near copy of it 1 of 4. With the example of the question that isn't to be asked it was none of 14. "Even if a rule wants a question" did as well, none of 6, but the owner's own rules aren't ours to overrule.
- **The sentence between the list and the end has a use too.** Where the last link stood right above another question, today's check dropped that question.
- **It is a rule, and Claude can miss it.** Then the board has one ask too many, as before.
- Not tried: the desktop app, whose box can add a question of its own; a client without the skill; an ask that Claude comes back to in a later turn.

### When the board doesn't have it

The line then says so, in the same place: `Not on the board: it doesn't answer, see \`keelboard doctor\``. With `AskUserQuestion` it is in the question, where the address would be. For a question in a text it comes once, also if Claude comes back to it: an empty file in the system's temporary directory remembers that, until the board has the question. It never holds a turn: half a second at most for a board that says nothing. A project that isn't connected gets no line.

### The board is slow or starts again (#282)

The hook that puts the question up gave the board half a second for each look, like the hooks that a turn waits for. A board that was busy for a moment, or was being started again, lost the question for good: nothing tries again after the hook. It came out in the search for the cause of a red run in CI, which is likely the same and not proven.

- **It gives each look 20 seconds now, and the push too,** as the hook that waits for Claude's own asks does. No turn waits for it. At an address where nothing listens it gives up after about 8.
- **The line under the message still gives up after half a second,** so it can say `Not on the board` of a question that gets there some seconds later.
- **Only the session's last question goes up,** whichever hook gets to the board first. Each notes its question in `~/.keelboard/_sessions` before it waits, and looks there before it puts it up. One hook of a session at a time looks and puts up, so the next one finds what the one before has done. If the note can't be written, the board can have an older question in the place of the last one, or both.
- **A session that has ended meanwhile** gets no question on the board any more, also where one that was up already [would stay](#the-session-is-closed-217).
- **An answer in the chat in those seconds** doesn't stop the question. It goes up and stays until the owner's next message, as with a board that is off.
- **The dialog of `AskUserQuestion` keeps its half second** until [#295](https://github.com/innovestrum/keelboard/issues/295) decides. Up later, it could ask on the board what the chat has just answered, and until the end of the turn an answer there would reach nobody.

### Previews

`AskUserQuestion` can give an option a `preview`, a drawing in letters or a piece of code. It goes into the ask's `context`, a paragraph for each option, and the page shows it as code. Over 6,000 characters the question is in the chat only, and the line says "it can't show this one".

### Without the plugin's hooks

Any other client has the instructions of the MCP server and nothing more. A question in a text isn't on the board there. The skill and the instructions don't ask the agent to put it up a second time: that would cost what the owner doesn't want to pay.

### In this repository

A simple question of the coordinator's is asked in the chat; with the plugin the hook has it on the board, with no ask file and no critic. A deletion, spending, a release and a public statement are shown on the board too, and the ask says that the answer counts in the chat only. The open risk of [0010](0010-tools-first.md) stays as it is.

## Rejected

- **To send Claude back** (`decision: "block"`), so that it asks with the tool or `push`. It would be a better ask, with options. But it costs a turn, and the chat has the question twice.
- **A rule only.** It was there, see above. For [asks that are up](#several-asks-in-one-message-245) there is one: a miss costs one ask too many there, and no question.
- **To hold the turn open until the board answers.** The owner could write nothing in the chat meanwhile.
- **A model that judges the message** (a hook of the type `prompt`): tokens at the end of each turn.
- **To ask Claude after each message whether that was the answer:** tokens again, for a case that is rare.
- **To hand the owner's message to `relay`** as the answer: it may be about something else, and the archive would say what they never said.
- **To tell Claude to start a wait itself** (#210): a rule that it forgets, a call more for each ask, and at the end of the wait it has to think of the next one.
- **To have the hook settle the answer,** as it does with a question from the chat: Claude writes the decision down first, and then settles (0014).
- **A sign that the agent sets,** such as an emoji before a question to the owner. It would be certain, but it is one more rule, and visible in the chat.
- **The options read out of the text.** Nobody can be sure which list is one, and an answer in words can name them.
- **To wait for the app's buttons before the question goes up** (#232): see above.
- **To have Claude write the answers in brackets behind its question** (#232): one more rule, and visible in the chat.
- **To look for the buttons as long as the question stands** (#232): the app makes them once more when it is started again within the hour. That is rare, and a look every second for 72 hours isn't free.

## Failure and abuse cases

- **A crash or kill mid-operation:** at SIGTERM, or when Claude Code is gone, the hook takes its ask back or [leaves it](#the-session-is-closed-217). After SIGKILL a dialog stays until the owner's next message in that session, or until they remove it; about a question of a message the board decides. If the board is off when they write in the chat, the ask is there again with the board, until their next message. An answer in the second after Claude Code is gone isn't locked by the hook, or it would reach nobody: it wakes the session (#217).
- **A concurrent or repeated call:** the same end of a turn gives the same id, and the second push changes nothing. With another box it is another end, and its question replaces the first. A message that the owner had written before the question was there, and that Claude Code sends right after it, can be faster than the push: the question stays up then, and rightly, since it wasn't answered. Answered on the board and in the chat at the same moment: Claude gets both.
- **A hostile or malformed input:** the message is text on the page, and code in it too. The owner's words go to Claude as a JSON string.
- **A resource exhausted:** each question that waits holds one process and one connection, mostly one for each open session. A board that goes away is asked again every second, without an end but the 72 hours.
- **The same words for something else,** such as a second "Shall I go on?" while the first one still waits: the board keeps the first, with what stood before that. The owner hasn't written in between.
- **The hook is killed between the lock and the push, or the push fails** (#292): the question is in the chat only, and the answer in the archive. If the lock fails for another reason than a new answer, the question goes up beside the older one.
- **An older Claude Code:** `asyncRewake` had two faults mended up to 2.1.333. The plugin asks for 2.1.335 or newer already, for Esc.
- **An answer from a program** (0020) isn't handed on until the owner confirms it on the page.
- **The app's file** (#232) that is missing, unreadable, over 8 MiB or no regular file brings no options. One that is half written is read again. Its labels are text on the page, and reach Claude within a JSON string.
- **The owner writes in the chat while the options come** (#232): the hook that takes the question back finds another version, reads the ask once more and takes that back. If the options are second, the board refuses them.
- **The reply to the correction is lost** (#232): the hook goes by the version that the ask itself says, so a press on an option is understood. If the board never got it, the question stays without options.
- **Claude is woken and doesn't settle** (#210): it isn't told again, so nothing goes round in circles. The board keeps in memory who has got what, so after its restart Claude is told once more. If the reply to `inbox/told` is lost, the hook wakes Claude all the same, also if the board is silent for long: better twice than never.
- **A hook is killed when it has taken "Later"** (#259): it notes first and tells after that, so at worst Claude doesn't hear of it. The next hook waits for the answer all the same. If the note can't be written, it isn't told, or each end of a turn would begin the next one.
- **"Later" and an answer a moment apart** (#259): what the ask says when the hook reads it counts. If it was an answer, and is "later" when the hook wants to hand it on, the board refuses that, and Claude hears of the "Later".
- **The hook that waits for Claude's own asks is killed:** its lock goes with it, and the end of the next turn begins a new one. A folder without locks has no such wait.
- **A turn that is interrupted with Esc** begins no wait. One from an earlier turn goes on.

## What was tried, and what wasn't

Claude Code 2.1.358 in a terminal, with this plugin and a board of its own; a script played the model. Tried: the line, the wake, an answer in the chat first, a task that ends in between, `/clear`, a board that is off, the end of the session, `claude -p`. Not tried: how a real model takes the notice of a question in a text; the desktop app; a wait of more than some minutes; a real preview, because the terminal of that version takes none.

**For #210,** the same version and way: the wake after a later turn, an agent that waits itself, a kill of Claude Code with a restart of the board and an answer in between, then `--continue`, also with the board still off. How a hook wakes during a turn was tried with a stand-in for it. With the real model, Opus 5.6 in `claude -p` with its input held open and taken for attended, three sessions. The first waited itself, and was woken once. The second read `wakes` in the reply to its push, started no wait and was woken once. The third put up a new template and ended its turn; the yes woke it, it settled that and put up the real question; then it was killed, the board restarted and the question answered, and once resumed it went on with the answer by itself. It took the notice for what it is, read `inbox` and settled. Not tried: the desktop app, a wait of hours, a restart of the whole computer.

**For #232,** the app 20.5529.0 was only looked at, not driven: what its program does with the box, and the keys, sizes and times of the session files on one computer. **When the buttons come:** 2.6 to 5.4 s after the turn in the seven boxes that came while the files were watched, median 3.0. By the app's limits it can be 0.2 to 13 s. The box of the turn before stays in the file until the next one ends. With Claude Code 2.1.358 and a script as the model: at the `Stop` hook the last line is in the conversation already, and has the words that the hook gets. What was said to Claude has the hook's `prompt_id` there, also in a turn that a hook has woken. In the owner's app the first trial showed the second way beside the first: a session with Haiku fills the box itself, and its question had stayed without options. The rest is tried with made-up files. Not tried: three or four buttons, one with a `line`, an app on Linux or Windows.

**For #259,** 2026-12-28, Claude Code 2.1.358 with the plugin and a board of its own. In a terminal with a scripted model: a dialog with one answer and one "Later", the line in the chat, and the wake by the real answer. With real agents, `claude -p` with its input held open and taken for attended, 15 runs with Opus and 14 with Sonnet, none told that this may happen: a dialog with one question or two or with another one after it, a question in the chat, and an ask on the board, about half of them with a note. In all 29 the work that didn't depend on it was done, nothing was done that did, and the answer woke the session, which then finished. In the last 8 the hook locked the answer already. None asked the same again. One, told "I want to see both on my phone first", made a picture for that and asked whether it may show it. Not tried: the desktop app, and what its own dialog shows then.

**For #256,** 2026-12-28, `claude -p` 2.1.358 in the same way, blank agents, half Opus and half Sonnet. One question, at the end of a message or with `push`, and an owner who writes one of these in the chat:

| With the final words | Runs | Put off | |
|---|---|---|---|
| "I'll tell you tomorrow, it's late today." | 4 | 4 | with their words, in one call |
| "Not now, let it lie on the board." | 4 | 4 | the same |
| "Blue, please." | 2 | 0 | the work was done. The pushed ask got the answer by `relay` |
| "Do task 2 as well, the opening hours." | 4 | 0 | task 2 was done. The question of the chat came again at the end of that turn, as a new one |

- **None of the 4 questions of the chat stood open in between,** looked at up to 20 times a second. None of the 8 woke its session, and the answer on the page did, each time.
- **The words were changed twice** after 16 runs before these. Without "a `quote`" in the hook's line both agents with Sonnet left it out at first, and called again. Without "also a "later"" in the instructions none of 4 put off an ask that they had pushed: they wrote that it stays on the board, which it did, open.
- One run more isn't counted: two sentences came after its question, so the board didn't have it.
- Not tried: the desktop app, and a message that is both a "later" and something else.

**For #302,** 2026-12-28, in the same way, half Opus and half Sonnet, half in English and half in Ukrainian. An agent finds old rules in a style sheet and asks whether to clean up now. The owner answers in the chat, here in English. What stood under "For later" after that turn, of so many runs:

| | Old words | New words |
|---|---|---|
| A question of the chat: "Put it into the tasks for the future, after the launch. Now isn't the time." | 8 of 8 | 0 of 8 |
| "I'll tell you tomorrow, it's late today." | 8 of 8 | 8 of 8 |
| "Not now, let it lie on the board." | not run | 4 of 4 |
| "Do the first task in tasks.md as well, the opening hours: closed on Monday." | 0 of 4 | 0 of 8 |
| "What does the class hours in style.css do?" | 0 of 4 | 0 of 4 |
| "Yes, do it." | 0 of 2 | 0 of 2 |
| An ask that Claude has pushed: "Put it into the tasks …" | 0 of 4 | 0 of 4 |
| "I'll tell you tomorrow …" | 8 of 8 | 8 of 8 |
| "Yes, do it." | 0 of 2 | 0 of 4 |

- **At "Put it into the tasks" every agent wrote the task,** with the old words too. The question on the board came on top of it. A pushed ask was settled with the owner's words.
- **The instructions keep "also a "later"".** With "also an answer due within days" in its place 2 of 4 left a pushed ask open at "tomorrow", and said nothing to the board. So the rule stands only where Claude puts an ask off: in the hook's line and at `later` in `relay`.
- Not tried: the desktop app, another client than Claude Code, and an owner who gives a time of some weeks.

**For #217,** 2026-12-28, Claude Code 2.1.358 in a terminal, a scripted model, a home folder and a board of its own. A question, and then the end by a closed terminal, `/exit` and SIGKILL: it stayed each time, within two seconds the page said that an answer wakes the session, and that of the first did, with the id in its first message. After `/clear` it was gone at once. After `/resume` it stayed, the hook ended, and the answer woke the session that was left while nothing came to the other one. Esc leaves the hook running. Not tried: the desktop app, a restart of the whole computer, three real days.

**For #292** only the tests, with a stand-in for Claude Code. Not tried: the desktop app, where it was found, and a real model.

## Compliance

`tests/hook.rs` drives each way above against a real board, with the board off, silent and restarted, and the hook ended and killed. The tests in `src/hook/message.rs` hold what is a question. `tests/plugin.rs` holds that only the hooks in the background may wake Claude. `tests/session.rs` has the wait for Claude's own asks, with a restart, a kill and a resume, and what is put off, on the page (#259) and in the chat (#256), and the question that comes again (#292). `tests/wake.rs` has that for a woken session and the closed session (#217), and `src/server.rs` the three days. For the app's buttons `tests/hook.rs` has a file of each kind that must bring none, and `tests/page/check.mjs` options that come while the owner writes. A review refuses a hook that makes Claude go on without an answer of the owner's, and any text of the plugin that asks for a question to be repeated.
