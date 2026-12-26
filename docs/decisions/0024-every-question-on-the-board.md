# 0024: Every question of the agent is on the board too

- Status: Accepted (owner, 2026-12-26, [#172 decision](https://github.com/innovestrum/keelboard/issues/172#issuecomment-8093508132))
- Issue: #172. The owner there and in chat (2026-12-26): keelboard should have all questions as well; the chat must not get more complicated for it; and the agent spends no tokens on doubling a simple question
- Builds on: [0018](0018-claude-code-plugin.md), [0021](0021-relayed-answer.md), [0022](0022-set-up-with-the-plugin.md)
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
| `SessionEnd` at `/clear` and `/resume` | `hook chat-went-on` | the session is gone, so its asks go too |

- **The answer wakes the session.** The hook runs with [`asyncRewake`](https://code.claude.com/docs/en/hooks#run-hooks-in-the-background): Claude Code doesn't wait for it, no token is spent meanwhile, and its exit code 2 starts a new turn with the answer. It is locked on the board first, as in 0018.
- **What Claude reads then** is the answer, and that `mine` shows how it was given. Claude Code wraps it in a notice of its own: this is no message from the user, and must not be taken for their approval. That is a guard, and the hook doesn't argue with it. Claude can look at the board, where `auth` and `via` say who has answered. So a colour will hardly be a question again, but Claude may ask once more in the chat, above all before something that can't be undone. How often, only use will show.
- **The owner's next message in the chat takes the question down,** whatever it says. They have just had the question before their eyes, and only Claude could tell whether this was the answer. If it wasn't, the question is in the chat alone, until Claude asks it again. A message that Claude Code writes itself, such as the end of a task in the background, leaves it up: so a report below the question no longer hides it.
- **It waits 72 hours** and not 8, since nobody is held up and a question often stands overnight.
- **Up only once.** A question that Claude comes back to while it waits stays the same ask, also with a few words before it. A question with the link of an open ask beside it, `…:8080/#guest-orders`, means that one. The id comes from the session, the prompt and the message.
- **A session with nobody at it,** `claude -p`, puts nothing up. It would wait for the hook: a script would hang until somebody answers (tried). Claude Code says so in `CLAUDE_CODE_SESSION_ATTENDED`, which its documentation doesn't name; without it `CLAUDE_CODE_ENTRYPOINT` decides.
- **`stop_hook_active` isn't looked at.** The hook never makes Claude go on by itself, so there is no loop to break. After an answer from the board that flag is set, and the next question has to go up too. Claude Code itself stops waking after 8 times in a row, says its [changelog](https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md) for 2.1.333. If that counts nine short answers one after the other too, Claude doesn't hear of the ninth, though the board says that it was handed on. Untried.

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

### When the board doesn't have it

The line then says so, in the same place: `Not on the board: it doesn't answer, see \`keelboard doctor\``. With `AskUserQuestion` it is in the question, where the address would be. For a question in a text it comes once, also if Claude comes back to it: an empty file in the system's temporary directory remembers that, until the board has the question. It never holds a turn: half a second at most for a board that says nothing. A project that isn't connected gets no line.

### Previews

`AskUserQuestion` can give an option a `preview`, a drawing in letters or a piece of code. It goes into the ask's `context`, a paragraph for each option, and the page shows it as code. Over 6,000 characters the question is in the chat only, and the line says "it can't show this one".

### Without the plugin's hooks

Any other client has the instructions of the MCP server and nothing more. A question in a text isn't on the board there. The skill and the instructions don't ask the agent to put it up a second time: that would cost what the owner doesn't want to pay.

### In this repository

A simple question of the coordinator's is asked in the chat; with the plugin the hook has it on the board, with no ask file and no critic. A deletion, spending, a release and a public statement are shown on the board too, and the ask says that the answer counts in the chat only. The open risk of [0010](0010-tools-first.md) stays as it is.

## Rejected

- **To send Claude back** (`decision: "block"`), so that it asks with the tool or `push`. It would be a better ask, with options. But it costs a turn, and the chat has the question twice.
- **A rule only.** It was there, see above.
- **To hold the turn open until the board answers.** The owner could write nothing in the chat meanwhile.
- **A model that judges the message** (a hook of the type `prompt`): tokens at the end of each turn.
- **To ask Claude after each message whether that was the answer:** tokens again, for a case that is rare.
- **To hand the owner's message to `relay`** as the answer: it may be about something else, and the archive would say what they never said.
- **A sign that the agent sets,** such as an emoji before a question to the owner. It would be certain, but it is one more rule, and visible in the chat.
- **The options read out of the text.** Nobody can be sure which list is one, and an answer in words can name them.

## Failure and abuse cases

- **A crash or kill mid-operation:** at SIGTERM, or when Claude Code is gone, the hook takes its ask back. After SIGKILL the ask stays until the owner's next message in that session, or until they remove it. If the board is off when they write in the chat, the ask is there again with the board, until their next message.
- **A concurrent or repeated call:** the same message gives the same id, and the second push changes nothing. A message that the owner had written before the question was there, and that Claude Code sends right after it, can be faster than the push: the question stays up then, and rightly, since it wasn't answered. Answered on the board and in the chat at the same moment: Claude gets both.
- **A hostile or malformed input:** the message is text on the page, and code in it too. The owner's words go to Claude as a JSON string.
- **A resource exhausted:** each question that waits holds one process and one connection, mostly one for each open session. A board that goes away is asked again every second, without an end but the 72 hours.
- **The same words for something else,** such as a second "Shall I go on?" while the first one still waits: the board keeps the first, with what stood before that. The owner hasn't written in between.
- **An older Claude Code:** `asyncRewake` had two faults mended up to 2.1.333. The plugin asks for 2.1.335 or newer already, for Esc.
- **An answer from a program** (0020) isn't handed on until the owner confirms it on the page.

## What was tried, and what wasn't

Claude Code 2.1.358 in a terminal, with this plugin and a board of its own; a script played the model. Tried: the line, the wake, an answer in the chat first, a task that ends in between, `/clear`, a board that is off, the end of the session, `claude -p`. Not tried: how a real model takes the notice; the desktop app; a wait of more than some minutes; a real preview, because the terminal of that version takes none.

## Compliance

`tests/hook.rs` drives each way above against a real board, with the board off, silent and restarted, and the hook ended and killed. The tests in `src/hook/message.rs` hold what is a question. `tests/plugin.rs` holds that only the hook in the background may wake Claude. A review refuses a hook that makes Claude go on without an answer of the owner's, and any text of the plugin that asks for a question to be repeated.
