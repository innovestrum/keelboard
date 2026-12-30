# 0026: An agent says its role, and an answer goes to the session that asked

- Status: Accepted (owner, 2026-12-26, [#142 decision](https://github.com/innovestrum/keelboard/issues/142#issuecomment-8101381575))
- Issue: #183, part of #142. Decided by the owner there ([session and role](https://github.com/innovestrum/keelboard/issues/142#issuecomment-8101381575), 2026-12-26): one project can have several coordinators and many agents, nothing is set up, and the agent that works chooses its role itself
- Changes: in [0014](0014-agent-calls.md) and [0001](0001-rust-sqlite-event-log.md) that a role alone says whose an ask is. For a session that is known it is the session, and then the role
- Changed by [0029](0029-an-answer-wakes-a-closed-session.md): the owner's answer wakes a closed session of Claude Code, the hooks also write down what that takes, and a session's record is kept for 30 days
- Changed by #230, accepted (owner, 2026-12-27, [#19 decision](https://github.com/innovestrum/keelboard/issues/19#issuecomment-8122766499)): [what a new session hears](#what-a-new-session-hears-230), and `withAnotherSession`
- Changed by #299, accepted (owner, 2026-12-28, #299): [a session can take over what another one has asked](#a-session-that-goes-on-in-the-place-of-another-one-299)
- Changed by [0016](0016-mcp-server.md#the-names-346) (#346): the MCP tools have names of their own. The line for a new session names `read_answers` and `take_over_asks`
- Builds on: [0018](0018-claude-code-plugin.md), [0032](0032-a-question-in-the-chat-is-answered-there.md), [0025](0025-one-board-for-all-projects.md)

## Context

With one board and no set-up (0025) nobody sets `KEELBOARD_ROLE_NAME`. So all sessions of a project had one role, named after the project, and each found the answers to all the others' asks in its `inbox`. Two could act on one answer, and the owner couldn't see who asks.

Tried with Claude Code 2.1.358, a scripted model and a home folder of its own:

| | Session id in hooks and shell | In a running MCP server |
|---|---|---|
| start, `--resume`, `--continue` | the session's | the same |
| `/clear`, `/branch` | a new one, in the same process | the old one |
| `/fork` | one of its own, in a process of its own | its own |
| subagent | its session's | its session's |
| `claude -p` started inside a session | one of its own | its own, but with `CLAUDE_PID` of the outer one |
| SIGKILL | no `SessionEnd` hook | the server ends too |

So `CLAUDE_CODE_SESSION_ID` alone isn't enough: after `/clear` the MCP server and the shell of one session would be two. And nothing that Claude Code says at its end can be relied on.

## Decision

### Who is told of an answer

| The caller | Has in `inbox`, `--wait` and `mine` |
|---|---|
| a session of Claude Code with the plugin | what it has asked itself; and of sessions that are gone, what they have asked under its role, and under none |
| any other: a token, `KEELBOARD_ROLE_NAME`, another client, a program from before | all of its role, as before |

- **An ask without a role goes to any session of the project,** also to one that has a role: otherwise nobody might come for it. So does one of a client that has no session, also while that still runs: the board can't know.
- **What another one has left says so,** with `"askedBy": "an earlier session"`. It ends a wait once, however old the answer is, and has `"new": true` until an `inbox` has told the session of it. Who leaves it there isn't woken for it again, but once more after the board has restarted, which keeps this in memory only.
- **Several sessions can be told of the same one,** if the one that asked is gone. The first to `settle` wins, as before, and the others learn its `record`.
- **Who may `settle`, `withdraw`, `relay` and correct** is still the role, whoever of it is told. Only a "later" from the chat is for the session that has put the ask up ([0021](0021-relayed-answer.md#put-off-elsewhere-256)). A session may do so as well with all that it has asked, under whatever role, and with asks without one. A question of its chat that [another one has taken](#a-session-that-goes-on-in-the-place-of-another-one-299) it may not. **Whoever changes an ask has it from then on,** so one that the owner reopens goes to the session that recorded the decision. What the page calls whoever asked stays.
- **`alsoAsked`** in `mine` is about every ask that the caller isn't told of.
- **`unclaimed`** in `inbox` names other roles that have an answer and no session that is there: theirs is gone, or was never known, as with an older program and a set role. An agent may say its role in other words than the one before it, and "engineering coordinator" isn't "engineering".

- **`withAnotherSession`** in `mine` (#230) has the ids of open asks of the caller's role that another session, one that is there, still waits for. Ids only: who is told of an answer stays as above.

### What a new session hears (#230)

What others had left was in `inbox`, and a new session had to think of looking there. Now the hook at its start adds one line for Claude with the ids of what sessions that have ended have left, answered or reopened, and none if there is nothing.

- **It claims nothing for the session.** No role has been said by then, so the board can't know what is its. The line covers the project and leads to `inbox`, with the role, which decides by the table above. Who gets an answer and who is woken doesn't change ([#229](https://github.com/innovestrum/keelboard/issues/229)).
- **Ids only,** five at the most and the number of the rest. All else is somebody's text, a role's name too, and this goes into the context unasked. The hook lets nothing through that isn't an id, because a session can name any board.
- **At a start and after `/clear`.** A session that is resumed or shortened has its context. Not for `claude -p`: a script would be led away from its work, with nobody there.
- **Not what the board is just waking a session with** (0029): that session has it in a moment, and two would act on it. If it doesn't wake, or ends without settling, the next new session hears of it.
- **Nor asks of a caller without a session:** nobody can say that it has ended.

### A session that goes on in the place of another one (#299)

The owner replaces a long session by a fresh one. What the old one had asked stayed with it: while it was open the new one saw ids only, and once it was closed the owner's answer woke the old one. The only way was to put each question up again.

**The new session calls `take`,** and has all asks of its role that nobody has settled: open, put off, answered, reopened, or removed by the owner. With an id it has that one, and what was asked in the same dialog. Whoever is to have an ask takes it: there is no call that gives one away, and no id of a session to find.

- **Only whose it is changes.** The text, the version, the answer and what the page calls whoever asked stay. All that goes by the ask's session follows by itself: `inbox`, `mine`, the waits, the wake (0029) and what stands beside the chat (0030).
- **The role, word for word.** What nobody has said a role for goes by its id only, to a session that has one: it may be anybody's. Another role's is refused, as ever. If nothing of another session is there under the role, the reply names the rest of the project by id and role. In a trial both agents called their role "engineering" where the old session had said "engineering coordinator", got an empty list, and would have told the owner that nothing is open. A draft is whoever's that publishes it.
- **The reply is the same if it is sent again,** and names all that the session has now, also what it had before. Of two sessions the last one has the ask, and either can take it back.
- **A caller without a session is refused,** `no_session`. It has all of its role already, and would take the ask away from the one that is woken with the answer. The other way round nothing can be taken away from it, or from a session with a set role: it goes on having all of its role, and its hooks still answer and end the questions of its chat.
- **Where nobody says a role, all of the project's sessions have one,** as with `inbox`. Then `take` without an id has the asks of all of them, also of one that is open and at work. The board can't tell which of them is replaced; the reply names all, and the others can take theirs back.
- **A dialog leaves its chat.** A question at the end of a message can't be taken: it is answered there ([0032](0032-a-question-in-the-chat-is-answered-there.md)). Its hooks have run for days perhaps, with an older program, and know it by its id and its version. So it is the board that refuses it to the session of that chat, with `taken`, in the same write in which the hook would lock the answer or take the question off. Neither the next question there, nor the owner's next word, nor the end of that session ends it. Those of one dialog go together, because its hook hands over all of their answers or none. In the new session it is an ask as one that was pushed: the hook wakes it with the answer, it settles that, and the board doesn't take it back.
- **A wait that began before the new session was there** names only the sessions of that moment. The board adds whoever has put up, taken or changed an ask since, or it would tell the old one of the answer (#301).
- **Two hints lead there:** the line that a new session hears, and one beside `withAnotherSession`.

### The role

- **The agent says it with `role` in `push` and `inbox`,** if its own instructions give it one. One sentence in the MCP server's instructions asks for it. On the command line it is `--role`, for every command. The ask format has a field `role` already (0008), and in a new ask it works too. In a correction it says nothing: an agent sends back what `mine` gave it, and there the board had filled it in.
- **The session remembers the first one,** for calls that say none and for the questions that the hook puts up. Later ones count for their call: a subagent may have a role of its own, and it shares its session's id. After `/clear` the session has none until it says one; one that is resumed has its role again.
- **In any words:** `Product manager` and `product-manager` are the role `product-manager`. A role with other letters than a name can have, such as `Розробка`, gets one made of the whole text, `role-358fd5f7`, as a project does. The page shows the words.
- **`KEELBOARD_ROLE_NAME` or a token goes first.** Beside the name another role is refused. Beside a token only a push with one is: which role a token has, only the board knows, and the other calls simply count for that.

### Which session it is

`~/.keelboard/_sessions` has two files for each running Claude Code, named after its process:

- **`<pid>.json`,** written by the plugin's hooks at each start, `/clear`, `/branch` and message: the session's id, its title or the name of its agent, and the role. The command line finds it by `CLAUDE_PID`. The MCP server goes by its own parent process, because of the last line but one of the table above. Of a session that `/clear` or `/branch` has left, it stays as `past-<id>.json`, so that one that is resumed finds its role.
- **`<pid>.lock`,** which the MCP server keeps locked from its start to its end, as a board does with its data (0022).

**A session is there as long as such a file names it and is locked. Otherwise it is gone.** There is no heartbeat and no time limit: however Claude Code ends, the system takes the lock away, and after `/clear` the file names another session. A session that is open and silent for days still gets its answers.

Each call of a session says which ones are there, in the header `Keelboard-From`. The board keeps no list and believes what it is told, as with the role. A wait looks again with each poll, and one that another session has gone from since asks for all at once, so an agent that waits hears within 25 seconds of what was left. The cursor can't tell it: the answer may be older than all that the agent has heard of.

### On the page

In place of the bare name of the role stands, as plain text: the role in the agent's words, else the title of its session or the name of its agent (`claude --agent`), else nothing beside a project, and with a single project the name that the role had until now. There is no new filter. "An agent is listening" is about one that would be told of this very answer.

### On the board

Schema 10: an ask has `session`, `no_role` and `who`, what the page calls it. All asks from before have none of them, and are all of their role's.

An older board ignores the header. There a role works, and each role has one inbox.

## What it doesn't do

- **Any session can say any role,** and name any session as gone: one level of trust, as in 0025. It is an order and not a wall.
- **Without the plugin's hooks or its MCP server** a session isn't known, or counts as gone: then its role has all of its answers, as before.
- **It wakes no closed session.** That is step 3c. A new one finds the answer when it reads `inbox`. One that is resumed is told by a hook ([0032](0032-a-question-in-the-chat-is-answered-there.md#what-claude-puts-up-itself-210)).
- **Sessions on other computers** come with a token, and so without a session.

## Rejected

- **The role once for the session,** in a call or a command of its own. A step that an agent forgets, and more words for each one that has no role.
- **A role made out of the agent's name or the folder of its instructions.** The owner wants the agent to choose it, and many have no such name.
- **A session that says when it ends,** by `SessionEnd`. The hook doesn't run at a kill, a crash or a power cut, and its 1.5 seconds can be too few.
- **A heartbeat, or "gone" after some time without a call.** A session that waits for its owner over night is silent, and a table of times on the board would need a rule for each of them.
- **To look whether the process still runs.** It takes a program such as `ps`, which a sandboxed shell may not start, and a number can belong to another process by now.
- **To hand the answer over only if the role is said.** One that forgets to say it would lose it.
- **A call that gives an ask to another session** (#299). An agent would have to find that one's id, and could give one to a session that never looks.
- **To refuse a `settle` by another session of the role.** The owner may well tell another one to do it, and the first one wins in any case.

## Failure and abuse cases

- **A crash or kill mid-operation:** the lock goes with the process, and the next call of another session is told of the answer. One that had read it and not settled it leaves it open, as before.
- **A concurrent or repeated call:** the first `settle` wins. While its MCP server reconnects a session can look gone for a moment: another one may be told of its answer then, and at worst be the first to settle it. With its next call it has all of its own again.
- **A hostile or malformed input:** the header is refused as `malformed` if it isn't JSON of the right form, or too long. A name is up to 60 characters in one line, and text on the page. A repository can bring variables along, and none of them says which session it is but `CLAUDE_PID`, with which it could only name another session of the same user.
- **A resource exhausted:** two small files for each Claude Code and one for each session that it has left, taken away a week after the session's last start or message. A call names up to 100 sessions; any beyond that count as gone.
- **A file that can't be written or locked:** the session isn't known, and its role has one inbox.

## Compliance

`tests/session.rs`, with the plugin's own lines and a shell in the place of Claude Code: three roles with nothing set, an end by `/clear`, exit and kill, no role, a wait that another one's end wakes, two that settle at once, subagents, a resume, the clients from before, and an ask that another session takes while hooks and agents wait for it. `tests/wake.rs` and `tests/upgrade.rs` hold that the answer then wakes the new one, also after a restart and an upgrade. `tests/contract.rs` has the rules of the store and an ask from before sessions, `tests/page/projects.mjs` what the page shows. A test holds the size of the tools' texts and of the instructions. A review refuses a reading of the session from anything but `~/.keelboard/_sessions` and the hook's own input.
