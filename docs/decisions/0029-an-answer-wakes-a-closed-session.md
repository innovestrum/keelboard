# 0029: The owner's answer wakes a closed session

- Status: Accepted (owner, 2026-12-27, [#24 decision](https://github.com/innovestrum/keelboard/issues/24#issuecomment-8118776449))
- Issue: #24, step 3c. The owner has said yes to waking closed sessions, and to it being on from the start ([#24](https://github.com/innovestrum/keelboard/issues/24)).
- Changes: in [0026](0026-roles-and-sessions.md) that no closed session is woken, and that a session's record is kept for a week; in [0024](0024-every-question-on-the-board.md#what-claude-puts-up-itself-210) what becomes of an answer to one
- Builds on: [0018](0018-claude-code-plugin.md), [0020](0020-trace-of-an-answer.md), [0025](0025-one-board-for-all-projects.md)

## Context

The owner restarts the computer, starts the board and answers. Until now the answers waited until each session was opened by hand (#210). They want the agents of several sessions to go on by themselves.

Claude Code can go on with a closed session in the background: `claude --resume <id> --bg "<prompt>"`. Tried with 2.1.358 on a Mac:

| Before | What it does |
|---|---|
| closed, or ended in the background | the same session goes on, under the same id, with the settings it had. Exit code 0 |
| open in a terminal, or idle in the background | **it starts a copy** under a new id, says so, exit code 0 |
| the conversation is gone | exit code 0 and "backgrounded", and the session fails a moment later |
| the folder isn't trusted, or sessions in the background are turned off | exit code 1 and the reason |
| not signed in | exit code 0, and the session stands still |

## Decision

**The board starts `claude` itself,** two seconds after an answer, so that several are one wake. There is no helper that has to run beside it: Claude Code hands the session to a service of its own and ends, and neither the end of the board nor of a terminal reaches it.

### At most once

`wakes.json` in the board's data directory has the number of the last answer that was looked at, and what became of each wake. An answer to a closed session is written down there as due, at once. Right **before** `claude` is started for a session, that is written down too, and flushed to the disk. If it can't be, nothing is started.

| The board ends | |
|---|---|
| after the answer, before the start is written down | the next board wakes the session. Nothing is lost |
| after that, before or while `claude` starts | the next board looks, before it opens its doors, whether Claude Code has the session in the background. If not, the page says that it didn't wake, and it isn't tried again |
| after that | nothing: the session no longer needs the board |

So the worst case is a session that the owner has to open, and never two that act on one answer. The answer itself is never lost: a session that is opened gets it from its hook, unless it was woken with it. That it is open is no sign of a wake: the owner may have opened it. An answer that an agent took by itself, from its hook or with `inbox`, is written down as well, so that it isn't due again after a restart.

A failed wake isn't repeated, and a changed answer is a new one. One that the owner puts off or takes back before the start wakes nobody. Without the file, after an upgrade or an import, the board begins with the next answer.

### Is it open?

1. The lock of [0026](0026-roles-and-sessions.md#which-session-it-is): an open session has a hook of its own, and the board leaves the answer to it.
2. `claude agents --json`, for one that only Claude Code knows of.
3. If the owner opens it in the same second, `claude` says that it has made a copy. The board removes that copy with `claude rm`, and the session's own hook has the answer. The copy lives for about a second and may have begun to read.

### What is started, and with what

- **The session's id, folder, conversation and program come only from `~/.keelboard/_sessions`,** which the plugin's hooks write. A call can name a session, and nothing more about it: an unknown one is never started. The id has to look like one of Claude Code's.
- **Arguments go to the program directly,** without a shell. No flag but `--resume` and `--bg`.
- **The prompt is one fixed English sentence** with the ask's id, or the number of asks. Nothing of a question or an answer is in it. The agent reads those with `inbox`, as data.
- **The environment** is `HOME`, `PATH`, `TMPDIR`, `TZ` and `USER`, and `CLAUDE_CONFIG_DIR` if the session had one. Nothing else that the board was started with, so a key for Claude that is only in a shell's environment isn't there either. Without `USER` Claude Code doesn't find its sign-in on a Mac.
- **The program** is the `claude` on the `PATH`, else in `~/.local/bin`, else the one that the session ran in. It is looked for each time, because an update moves it.
- **All that differs by system** is in `src/wake/claude.rs` and `src/session.rs`, for Windows (#164).

### Which answers

Those that the owner gives on the page, at either door. Not "later", not a removal or a reopening, and not an answer that came from a program (0020).

Which sessions: those of Claude Code in a terminal or in the background, at which somebody was. Not `claude -p`, not one with a set role or a token, which the board doesn't know, and none on another computer. A board in a container starts nothing.

**A session of the desktop app or of an editor isn't woken.** In the background it would leave the window where the owner looks for it. The page says to open it there.

### What a woken session may do

**No more than the same session opened by hand with `claude --resume`.** Tried in four modes, each opened by hand and woken: the mode was the same (plan, accept edits, auto, and manual for one that had been started with `--dangerously-skip-permissions`).

- **At a permission prompt it stops,** and nothing answers for the owner. The page says so, with the command that shows the prompt.
- **It uses tokens** with nobody at the computer. That is what the owner asked for, and why it can be turned off.
- **Claude Code tells a session in the background to work differently,** says its [documentation](https://code.claude.com/docs/en/agent-view): in a repository's main checkout it moves into a worktree under `.claude/worktrees/` before it edits, and it commits, pushes its branch and may open a draft pull request without asking. The permission mode still decides whether each command may run. So the sentence that wakes it ends with: being in the background allows nothing new, commit, push or open a pull request only if you would have done so anyway. That is a request to the model and no lock.
- **Flags of the first start** that aren't saved, such as `--disallowedTools`, don't come along, as with `claude --resume` without them. What must hold belongs into the settings.

### After the wake

The board looks after 5, 20 and 60 seconds, and then once a minute for an hour, as long as the ask is open. If the session waits for a permission, the page says so. If it hasn't read the answer and isn't signed in, the board stops it, so that it can be opened by hand; if it has ended, the page says that it didn't wake.

A session in the background counts as attended, although Claude Code says that nobody is there: it stays after its turn, its hooks wait for the next answer, and once Claude Code has stopped it, after about an hour, the board wakes it again.

A question at the end of a message that a crash has left on the board goes when its session is woken with another answer: its hook has ended, and nobody would hear of an answer. An answered one stays.

### On the page

The line below an ask, which says whether an agent listens, says in place of that: before the answer that it wakes the closed session, or why it can't; after it, that the session is being woken, is awake, needs a permission or didn't wake, and what to do. Nothing else is new there.

### Turned off

`KEELBOARD_WAKE=off` behind `keelboard board` for all projects, or behind `keelboard join` for one. What a project says goes first.

## Rejected

- **A helper that waits for each closed session.** One more process for each, which a restart of the computer ends.
- **To write the wake down after the start.** A crash in between would wake twice, and two sessions would act on one answer.
- **To try again** after a failure. Whether the first try did nothing can't be known for certain.
- **To stop an idle session and wake it anew.** Its hook does it without that.
- **`claude -p --resume`.** Nobody sees it, no later answer reaches it, and a permission prompt ends it.
- **A flag for the permissions,** `--permission-mode` or `--allowedTools`. It would allow more than the owner has, and with flags Claude Code starts a copy.
- **To ask the owner before each wake.** The answer is that already.
- **The text of the answer in the prompt.** It would make a text of the board an instruction (0001).

## Failure and abuse cases

- **A crash or kill mid-operation:** above, under "At most once".
- **A concurrent or repeated call:** one task starts sessions, one after the other, while another one writes down what is due. A session that was woken within the last minute isn't woken again: its hook has the next answer, and if it doesn't come up, that is still due.
- **A hostile or malformed input:** a program that runs as the owner can write to `~/.keelboard`, name another session in a push, or answer at the home door as if it were the page (0010, 0020). With this it can have a session of the owner's go on that they had closed. It could start `claude` by itself as well, so it gains nothing. A website can't: Host and Origin are checked, and it can't push. A repository can't: it has no say in what the hooks write but its folder. Someone with the owner's key, on a stolen phone, can answer, and so start work.
- **A resource exhausted:** a full disk: the start can't be written down, so there is none, and the page says that the session didn't wake. `claude` gets 150 seconds, and is ended then. The file has only asks that are open.

## What was tried, and what wasn't

On a Mac, 2026-12-27, Claude Code 2.1.358 in a terminal, Haiku, a board of its own and the plugin's own hook lines:

- **The owner's case.** Two sessions in two folders each put up an ask and were killed. The board was stopped, no process of Claude Code's service ran. The board was started again and both asks answered. Ten seconds later both sessions went on, under their old ids, each with its own answer.
- **One that may write** wrote its file, settled, and put up a second ask. That was answered while it was idle in the background: its hook woke it, the board started nothing, and it settled that too.
- **One that may not** stopped at the permission prompt, and the page said so with the command. Opened with that and allowed, it wrote its file and settled.
- **Earlier, with a scripted model:** the table above, and the four permission modes.

The two folders were one project for keelboard, as a folder that Claude Code trusts had to be used. Two projects are in `tests/wake.rs`, with a stand-in for `claude`.

Not tried: the desktop app and editors, whose sessions aren't woken; Linux with the real program; a restart of the whole computer; the move into a worktree and the push, which can't be shown in the place where the trials had to run and are from Claude Code's documentation.

## Compliance

`tests/wake.rs`, with the real board, the plugin's own lines and a stand-in for `claude`: sessions that are closed, open, idle in the background and gone; a kill of the board at each step; a session that is opened in the same moment; each reason why one doesn't wake; both settings; answers by programs and invented sessions. `tests/page/wake.mjs` has what the page says, in three languages. A review refuses a flag for `claude` that changes a permission, a text of the board in the prompt, and a path or an id for the start that comes from anywhere but `~/.keelboard/_sessions`.
