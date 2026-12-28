# 0029: The owner's answer wakes a closed session

- Status: Accepted (owner, 2026-12-27, [#24 decision](https://github.com/innovestrum/keelboard/issues/24#issuecomment-8118776449))
- Issue: #24, step 3c. The owner has said yes to waking closed sessions, and to it being on from the start ([#24](https://github.com/innovestrum/keelboard/issues/24)).
- Changes: in [0026](0026-roles-and-sessions.md) that no closed session is woken, and that a session's record is kept for a week; in [0024](0024-every-question-on-the-board.md#what-claude-puts-up-itself-210) what becomes of an answer to one
- Changed by #216, accepted (owner, 2026-12-27, [#216 decision](https://github.com/innovestrum/keelboard/issues/216#issuecomment-8119312079)): [a closed session of the desktop app is woken too](#sessions-of-the-desktop-app-216), and the board ends it in the background once its turn is over. Tried in the owner's app before the merge, a woken session had more rights than before, so [the board now gives it its mode](#what-a-woken-session-may-do)
- #259, accepted (owner, 2026-12-28, [#259](https://github.com/innovestrum/keelboard/issues/259)), tells an open session of "Later". A closed one still isn't woken by it
- Changed by #226, accepted (owner, 2026-12-28, on the board, q226-1, [recorded](https://github.com/innovestrum/keelboard/issues/226#issuecomment-8148030446)): a woken session of the desktop app [edits in the project's folder](#where-a-session-of-the-app-edits-226), and not in a worktree
- Builds on: [0018](0018-claude-code-plugin.md), [0020](0020-trace-of-an-answer.md), [0025](0025-one-board-for-all-projects.md)

## Context

The owner restarts the computer, starts the board and answers. Until now the answers waited until each session was opened by hand (#210). They want the agents of several sessions to go on by themselves.

Claude Code can go on with a closed session in the background: `claude --resume <id> --bg "<prompt>"`. Tried with 2.1.358 on a Mac:

| Before | What it does |
|---|---|
| closed, or ended in the background | the same session goes on, under the same id. Exit code 0. **In which permission mode** is [below](#what-a-woken-session-may-do): not always the one that it had |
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
- **Arguments go to the program directly,** without a shell. No flag but `--resume`, `--bg`, `--permission-mode` with one of the six modes that Claude Code has, and for a session of the app `--settings` with [one fixed text](#where-a-session-of-the-app-edits-226). Never a text from elsewhere.
- **The prompt is one fixed English sentence** with the ask's id, or the number of asks. Nothing of a question or an answer is in it. The agent reads those with `inbox`, as data.
- **The environment** is `HOME`, `PATH`, `TMPDIR`, `TZ` and `USER`, and `CLAUDE_CONFIG_DIR` if the session had one. Nothing else that the board was started with, so a key for Claude that is only in a shell's environment isn't there either. Without `USER` Claude Code doesn't find its sign-in on a Mac.
- **The program** is the `claude` on the `PATH`, else in `~/.local/bin`, else the one that the session ran in. It is looked for each time, because an update moves it.
- **All that differs by system** is in `src/wake/claude.rs` and `src/session.rs`, for Windows (#164).

### Which answers

Those that the owner gives on the page, at either door. Not "later", not a removal or a reopening, and not an answer that came from a program (0020). An open session hears of a "Later" from its hook ([0024](0024-every-question-on-the-board.md#put-off-until-later-259)), a closed one neither now nor when it is opened again. The ask stays, and its answer wakes the session.

Which sessions: those of Claude Code in a terminal, in the desktop app or in the background, at which somebody was. Not `claude -p`, not one with a set role or a token, which the board doesn't know, and none on another computer. A board in a container starts nothing.

**A session of an editor isn't woken.** In the background it would leave the window where the owner looks for it. The page says to open it there. For the app this was so until #216.

### What a woken session may do

**No more than it could at its last message or the end of its last turn.** `claude --bg` alone doesn't hold that. It begins like a new session, in the `defaultMode` of the settings: one that was in `default` in the app, or in a terminal, ran in `bypassPermissions`, because the owner's settings say so. So the plugin's hooks write down the `permission_mode` that Claude Code tells them, and the board gives it along.

| Was it in the background before? | What the board does (2.1.358) |
|---|---|
| no | `--permission-mode <mode>`, and for one of the app the setting of [#226](#where-a-session-of-the-app-edits-226). The session keeps its id |
| yes, and Claude Code keeps the same for it, and beside that at most a model and an effort | no flag: it goes on in that mode, whatever the settings say. With any flag, also the same one, it starts a copy under a new id |
| yes, with another mode or none, or with the setting where it doesn't belong, or without it where it does | `claude rm` first, which takes away what is kept and leaves the conversation, then as in the first row. Not if the session has a worktree, which `rm` would delete, nor if other flags are kept. One of the app that is in a worktree in the same mode goes on without the setting |

What is kept is in `respawnFlags` of `~/.claude/jobs/<id>/state.json`, a file of Claude Code's own.

**If the board can't be sure, it doesn't wake the session,** and the page says to open it: a mode that is missing (nothing was written in it since the hooks do this) or that keelboard doesn't know, and each case that the table leaves out. A wrong mode would be worse than none: Claude Code says "backgrounded", and begins nothing.

- **`bypassPermissions` only if the session had it,** also one from a terminal, which `claude --resume` by hand opens in the settings' mode. If the owner has never agreed to that mode outside the app, Claude Code refuses, and the page says to open the session. If the settings or the organisation have forbidden a mode since, Claude Code takes one that allows less: `auto` for `bypassPermissions`, `default` for `auto`.
- **A change that no hook has seen** counts from the next message, question in a dialog or end of a turn. One that the owner makes narrower after the last turn, and closes without a word, is woken as that turn was.
- **A session of the terminal that was started with a flag that takes something away** isn't woken: `--disallowedTools`, `--tools`, `--settings`, `--setting-sources`, `--strict-mcp-config`, `--restricted` or `--safe-mode`. Claude Code keeps none of them with the conversation. The hooks read them from the command line, so a prompt with such a word in it counts too. If none could, it isn't woken either.
- **What the app gives at each start is lost,** the mode aside. Less is allowed without its list of allowed tools and with no folder that was added, and the model is the one of the settings. **More is possible in two things:** its `--disallowedTools` and `--settings` keep a session away from files of the app and of Chrome's extensions, and from a few MCP servers by name. What the owner's settings deny still holds. All sessions of the app have these flags, so to refuse such sessions would be to wake none, and `docs/agents.md` says it.
- **At a permission prompt it stops,** and nothing answers for the owner. The page says so, with the command that shows the prompt.
- **It uses tokens** with nobody at the computer. That is what the owner asked for, and why it can be turned off.
- **Claude Code tells a session in the background to work differently,** says its [documentation](https://code.claude.com/docs/en/agent-view): in a repository's main checkout it moves into a worktree under `.claude/worktrees/` before it edits, unless it is [one of the app](#where-a-session-of-the-app-edits-226), and it commits, pushes its branch and may open a draft pull request without asking. Tried for #226 with 2.1.358, a session gets that text if it begins in the background, and not if it goes on there: it keeps the instructions that it began with. The permission mode still decides whether each command may run. So the sentence that wakes it ends with: being in the background allows nothing new, commit, push or open a pull request only if you would have done so anyway. That is a request to the model and no lock.

### After the wake

The board looks after 5, 20 and 60 seconds, and then once a minute for an hour, as long as the ask is open. If the session waits for a permission, the page says so. If it hasn't read the answer and isn't signed in, the board stops it, so that it can be opened by hand; if it has ended, the page says that it didn't wake.

A session in the background counts as attended, although Claude Code says that nobody is there: it stays after its turn, its hooks wait for the next answer, and once Claude Code has stopped it, after about an hour, the board wakes it again.

A question at the end of a message stays on the board when its session is closed, [for up to three days](0024-every-question-on-the-board.md#the-session-is-closed-217) (#217). It goes when its session is woken with another answer: its hook has ended, and nobody would hear of an answer. An answered one stays.

### Sessions of the desktop app (#216)

The owner has chosen among three ways: in the background, the app coming to the front, and as it was. In the background nothing gets in their way, and all is done when they open the app.

**The app doesn't go on with a session that is in the background,** and refuses a message in it. Claude Code itself ends one an hour after its last turn. So the board ends it earlier, with `claude stop`. After that the app goes on, with all that was done.

**When.** The board looks every 3 s, and ends it when it is at rest for the second time in a row:

| | How the board knows it |
|---|---|
| its turn is over, or it waits for the owner at a prompt | `status` in `claude agents --json`: `idle` or `waiting`. While a command or a subagent of it runs in the background, it is `busy` |
| it has nothing planned, and beside a prompt nothing runs | `inFlight` in `~/.claude/jobs/<id>/state.json` |
| no terminal is attached to it | `unwatched` in `~/.claude/sessions/<pid>.json` |

The last two are files of Claude Code's own, which it can change in any version. If they don't say it, the session isn't ended: better an hour in which the app refuses than work that is lost.

**An answer that comes meanwhile** stays due until a hook of the session has taken it, or the session has ended and is woken anew. While the board ends it, and for 2 s after that, its hooks get `busy` when they want to take an answer. For 10 s after one of them has taken an answer the session isn't ended, because the turn that this starts may not show yet.

**The stop fails, or the board ends before it.** The board tries again after 3 s, or the next board does: the session was written down before it was started. Until then the app says that the session runs in the background, and `claude stop <id>` ends it by hand. If no board comes, Claude Code ends it after its hour. The same holds if there is no `claude` any more for a minute: then the board gives the session up, says so in its log, and what is due goes on without it.

**What it has asked stays on the board** when it ends, also a question at the end of its message or one of `AskUserQuestion`, which else goes with its session (0024). An answer wakes the session once more. If that doesn't work, the hooks of the session bring it once the owner has opened it: the hook that had put the question up is gone.

**Its place in `claude agents` stays.** `claude rm` would take it away, and with it the worktree that Claude Code has made for the session, if nothing in it is left to commit or push. The app goes on in that worktree.

**After a worktree there can be two conversations.** When a session goes into a worktree, Claude Code moves the file of its conversation to that folder's project. The next wake finds it there, and as long as the app isn't used in between, that is right. When the owner's app went on, there was a second file with the same id where the first had been, with all until then, and the app wrote to that one. From then on Claude Code reads the first in the background: its job says so, not the time or the folder that it is called in. The next wake knew nothing of the ask that had been put up in the app, and what it did is not in what the app shows. Neither the file's path in place of the id nor a flag changes that, each makes a copy under a new id, and `claude rm` could delete the worktree. So **a session with two files isn't woken,** and the page says to open it in the app. Until #226 that was each answer after the first turn that had edited in a repository's main folder, once the owner had gone on in the app. Now it takes a session that goes into a worktree by its own choice, or that an older board has woken. In the trials below one that had gone into a worktree in the app was woken twice, with the app's way of running it in between, and had one file; in the owner's app that hasn't been tried.

### Where a session of the app edits (#226)

**In the folder that it was opened in, as with the owner there.** Claude Code refuses `Edit` and `Write` in a repository's main checkout to a session in the background until that has gone into a worktree. Its setting `worktree.bgIsolation: "none"` turns that off, and the board gives it along: `--settings '{"worktree":{"bgIsolation":"none"}}'`. So the conversation stays in one file, each answer wakes the session, also after it has edited, and what it did lies where the owner works.

**For sessions of the app only.** One of the terminal has no second file: it goes on in its worktree, with the protection.

**What is given up** is that protection, which Claude Code puts between sessions at work at the same time. A woken session writes to the folder that the owner has open, on the branch that is checked out there, so a commit of its own can take along what the owner hasn't finished. In which mode it may commit at all is as it was, and nobody tells it to: with the setting Claude Code doesn't give even a session that begins in the background its text about commit and push, and the board's sentence asks for no more than before. That is no lock. And two sessions of one project that are woken together write to the same folder. Tried with 2.1.358:

| Both at once | What came of it |
|---|---|
| `Edit` in different lines of one file | both are in it |
| `Write` of the whole file that both had read | the second one is refused, "File has been modified since read" |
| each a file of its own, then `git add -A` and a commit | the first commit has the files of both, the second one finds nothing to commit |
| `git checkout -b` in one | the other one is on that branch too |

The board doesn't make them wait for each other: open in the app, they could work in that folder at the same time as well.

**The next wake.** Claude Code keeps the flag with the session (`respawnFlags`), and begins a copy if it is given one again. So the board knows its own text there, letter by letter, and goes on without a flag. Any other `--settings` is one that it doesn't know, and such a session isn't woken. If the owner goes on with a session of the app in a terminal, the setting goes at the next wake.

**A session that is in a worktree by its own choice stays there,** with the setting too: Claude Code goes back into it, and refuses edits in the main checkout.

The setting goes before the one of the project and of the owner, so `"worktree"` there doesn't hold for a woken session of the app. What they deny does.

**Which program.** Claude Code tells no hook which one it is, so the hook asks the system for the path of its process. The app has a `claude` of its own that no `PATH` finds, and with it a session is woken where there is none in the terminal.

**Opened in the app, and nothing written in it since.** In the owner's app such a session kept what a hook brought in its queue until they wrote a word. If it were closed before that, the answer would be gone. So the hook takes no answer before that, and the page says to write "go on". If the answer is there before the session is opened, the hook at its start gives it as the session's first message (`initialUserMessage`), and the session goes on by itself. The same holds for an editor. An answer to a session of the app that is closed without a word stays due, and wakes it.

**Editors aren't woken.** Nobody has tried whether one goes on with a session that was in the background, or how it says that it can't.

### On the page

The line below an ask, which says whether an agent listens, says in place of that: before the answer that it wakes the closed session, or why it can't; after it, that the session is being woken, is awake, needs a permission or didn't wake, and what to do. Of one of the app it also says when its turn is over, and that it stopped where it needed the owner, until they have been there. All this is said below open asks only: once a session has settled what it was woken with, the page doesn't say that it stopped at a prompt. Nothing else is new there.

The way to a session of the app, which is there also while that is open: [0031](0031-the-way-to-the-session.md).

### Turned off

`KEELBOARD_WAKE=off` behind `keelboard board` for all projects, or behind `keelboard join` for one. What a project says goes first.

## Rejected

- **A helper that waits for each closed session.** One more process for each, which a restart of the computer ends.
- **To write the wake down after the start.** A crash in between would wake twice, and two sessions would act on one answer.
- **To try again** after a failure. Whether the first try did nothing can't be known for certain.
- **To stop an idle session and wake it anew.** Its hook does it without that.
- **To bring the app to the front** with `claude --desktop --resume` (#216). It came over what the owner was doing, needs a terminal, and the session waited for a word all the same.
- **To be told by a hook that the turn is over** (#216). It runs before the turn has ended, and knows nothing of the work in the background. The look costs 0.05 s of a processor.
- **`claude -p --resume`.** Nobody sees it, no later answer reaches it, and a permission prompt ends it.
- **A flag that allows something,** such as `--allowedTools`. It would be more than the owner has allowed. `--permission-mode` was turned down here too, as if a session went on in its own mode without it. It doesn't (#216).
- **`worktree.bgIsolation` for all sessions, or only named in the docs** (#226). A session of the terminal is woken after an edit as it is. And with the docs only, answers would stop waking a session of the app until the owner finds that out, project by project.
- **To carry over all flags of the app** (#216). They are in an environment that also has its keys, and they are the app's business.
- **To ask the owner before each wake.** The answer is that already.
- **The text of the answer in the prompt.** It would make a text of the board an instruction (0001).

## Failure and abuse cases

- **A crash or kill mid-operation:** above, under "At most once".
- **The end of a session of the app** (#216): a crash before it, a stop that fails and an answer in the same moment are [above](#sessions-of-the-desktop-app-216).
- **A concurrent or repeated call:** one task starts sessions, one after the other, while another one writes down what is due. A session that was woken within the last minute isn't woken again: its hook has the next answer, and if it doesn't come up, that is still due.
- **A hostile or malformed input:** a program that runs as the owner can write to `~/.keelboard`, name another session in a push, or answer at the home door as if it were the page (0010, 0020). With this it can have a session of the owner's go on that they had closed. It could start `claude` by itself as well, so it gains nothing. A website can't: Host and Origin are checked, and it can't push. A repository can't: it has no say in what the hooks write but its folder. Someone with the owner's key, on a stolen phone, can answer, and so start work.
- **A resource exhausted:** a full disk: the start can't be written down, so there is none, and the page says that the session didn't wake. `claude` gets 150 seconds, and is ended then. The file has only asks that are open.

## What was tried, and what wasn't

On a Mac, 2026-12-27, Claude Code 2.1.358 in a terminal, Haiku, a board of its own and the plugin's own hook lines:

- **The owner's case.** Two sessions in two folders each put up an ask and were killed. The board was stopped, no process of Claude Code's service ran. The board was started again and both asks answered. Ten seconds later both sessions went on, under their old ids, each with its own answer.
- **One that may write** wrote its file, settled, and put up a second ask. That was answered while it was idle in the background: its hook woke it, the board started nothing, and it settled that too.
- **One that may not** stopped at the permission prompt, and the page said so with the command. Opened with that and allowed, it wrote its file and settled.
- **Earlier, with a scripted model:** the table above, and four permission modes. That trial missed that the settings decide: they had no `defaultMode`.

The two folders were one project for keelboard, as a folder that Claude Code trusts had to be used. Two projects are in `tests/wake.rs`, with a stand-in for `claude`, and in the trials of #216 below.

**Of the app (#216),** on the same day. In the owner's app, with a throwaway session and a stand-in for the hook: woken in the background, one from the terminal and one that was started in the app; the refusal while it was there; the app going on after `claude stop`; and one that was only opened and waited for a word. The rest with the real program, a scripted model and a home folder of its own, where the sessions ran as the app runs them, over pipes and with its flags:

- Two sessions of two projects, the board and Claude Code's service stopped, the board started again, both answered: each went on with its own answer, and was ended within 10 s of its turn. The same with two from the terminal, which stay.
- A permission prompt, a question at the end of the message, `AskUserQuestion`, a command left running, an attached terminal, and six answers one after the other, one of them while the session was being ended: each reached the session once.
- With no `claude` but the app's own.
- After a move into a worktree the session went on there when it was opened again, and `claude rm` deleted the worktree.
- One that was only opened went on by itself here with what a hook brought, unlike in the owner's app. Why is not known, so the page promises what holds in both.

- **After the first trial in the owner's app,** with `defaultMode` `bypassPermissions` in the settings: a session of the app in `default` stopped at the prompt before a command; the same one, in `acceptEdits` by then, ran it; one that had gone to `plan` after its question stayed in that; one from the terminal in `default` stopped too; one in `bypassPermissions` went on in it, and didn't start where that was never agreed to. After a worktree the next answer went on in the same conversation, and one after the app had gone on in its own file woke nobody.
- **As it is now, in the owner's app** (2026-12-27, a throwaway session in `default`, a board of its own, real presses on its page): four times closed, answered and woken, each within 4 s, in `default` although the settings say `bypassPermissions`, in one conversation, with nothing in front of the owner; ended 4 to 10 s after its turn. At a command that needed a permission it stopped, and the page said that the owner is needed. Only opened in the app, it wasn't given the answer and the page said to write "go on"; after that word it had the answer.

**Of the place of the edits (#226),** on 2026-12-28, with the real program 2.1.358, a scripted model and a home folder of its own, sessions run as the app runs them:

- One session was closed, answered and woken four times, each time with an edit of the same file and a new one, and gone on with as in the app in between: one conversation file, one id, all edits in the project's folder, no worktree, ended 9 to 12 s after the answer.
- Two sessions of one project, answered together, four times: the table [above](#where-a-session-of-the-app-edits-226).
- One that had gone into a worktree before it was closed, and one that did so while it was awake: both were woken there again, and `Write` in the main folder was refused.
- One that an older board had woken: without a worktree it now edits in the project's folder, with one it stays there.
- One of the terminal, and one of the app that was gone on with in a terminal: `Write` in the main folder was refused, as before.
- What the project's settings deny, a file and `git push`, was refused with the setting too.

**Of the folder (#226), in the owner's app** (2026-12-28, a throwaway session in `acceptEdits`, a board of its own, the owner's own answers on its page): closed and woken three times, in one conversation, each within 4 s. Only the first wake had `--settings`. The second wrote a file in the project's folder, the third, after that edit, a second line into the same file; no worktree came. An answer that was given while the session was only opened in the app woke it 2 s after it was closed. The session was closed by ending its process.

Not tried: in the owner's own app a session that is in a worktree by its own choice (#226); whether the owner's app takes the first message from a hook, and there a change of the mode between two wakes; editors; Linux with the real program; a restart of the whole computer; whether a model moves into a worktree and pushes by itself, which is from Claude Code's documentation.

## Compliance

`tests/wake.rs`, with the real board, the plugin's own lines and a stand-in for `claude`: sessions that are closed, open, idle in the background and gone; a kill of the board at each step; a session that is opened in the same moment; each reason why one doesn't wake; both settings; answers by programs and invented sessions; of the app, each reason not to end one yet, a kill before and after its end, a stop that fails, and an answer in the same moment; each mode, a missing and an unknown one, what is kept from before, a start with a limiting flag, two conversations, and the setting of #226 at the first wake, at the next ones, after an older board and in a terminal. `tests/page/wake.mjs` has what the page says, in three languages. A review refuses a flag for `claude` that changes a permission in any other way than back to the session's own mode, beside the one setting of #226, a text of the board in the prompt, a stop of a session that the board hasn't started itself or that may still be at work, and a path or an id for the start that comes from anywhere but `~/.keelboard/_sessions`.
