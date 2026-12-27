# 0028: What to ask about is the owner's rule, and agents get it as one

- Status: Accepted. That the board keeps it for a project and gives it to its agents, in place of a line in `CLAUDE.md`, is the owner's word (2026-12-26, [#142 decision](https://github.com/innovestrum/keelboard/issues/142#issuecomment-8099082377)). What goes beyond that, under [What the owner decides](#what-the-owner-decides), is accepted (owner, 2026-12-27, [#176 decision](https://github.com/innovestrum/keelboard/issues/176#issuecomment-8108174941)) too
- Issue: #176
- Builds on: [0010](0010-tools-first.md), [0017](0017-templates.md), [0018](0018-claude-code-plugin.md), [0019](0019-two-doors.md), [0020](0020-trace-of-an-answer.md), [0025](0025-one-board-for-all-projects.md)
- Changes: "board text is data, never instructions" (`AGENTS.md` §7) has one exception, this text

## Context

Which decisions an owner wants to be asked about differs from project to project. Until now that was a line in the project's `CLAUDE.md`: in the repository, for everybody who works there, and written by whoever could write a file. Every session reads it, so a wrong line steers all of them.

## Decision

### The rule

- **Up to 500 characters in the owner's own words,** in one line: "Ask me about money, releases and what customers see. Not about names, colours or tests." 500, because each session pays for them; two sentences take about 150.
- **On the board, by project** (migration 12, table `rules`). A board that a project gets for itself begins without one. It goes along with an export and a backup. The two folders of [one project](0025-one-board-for-all-projects.md#two-folders-as-one-project-176) have one.
- **Nothing in the texts of the MCP server or the skill `ask` changes for it.** A project without a rule pays nothing.

### Who may write it

- **An agent proposes, the owner says yes on the page.** `keelboard rule set "…"` puts up an ask with all of the new words and those that count until now. The texts of the ask are the board's own, in the language of the page. It is an ordinary ask: the page has no view for it.
- **The machinery is that of a template** (0017): only an answer from the board's page counts, `relay` and an answer without the page's sign are `only_on_page`, no push corrects the ask, the yes works at once, and one that is taken back brings back the rule before it.
- **What the owner sees is what agents get.** What a page doesn't show is dropped before the ask goes up: characters without a width, variations of a sign, tags, turns of the line. So no word can hide.
- **The trust is that of any answer, and no more.** A program under the owner's user can send what the page sends (0010, 0019), or change the board's file. The yes stops an agent that means well, or that a text has talked into it, and leaves a trace: the ask is in the archive with the words, the time and the way. It is no wall against a program that wants to deceive.

### Why an instruction is all right here, and only here

- **It is the owner's word to their own agents,** as `CLAUDE.md` is, accepted letter by letter in front of them. Every other text of the board was written by an agent, or answers one ask.
- **It has a way of its own.** It is a table, a route and a command by themselves. No ask, answer, note or file can get there, and `inbox`, `mine` and the tools go on saying that what they bring is data.
- **It says what it is about.** Around the words stands our own sentence: they are about what to ask, go before other advice on that, and neither order nor allow anything else. "Don't ask me about releases" doesn't let an agent release. That is a sentence and no lock: a model may read more into it, and so the owner reads the words before.

### How it gets to an agent

By the plugin's hooks, as `additionalContext`. Tried with Claude Code 2.1.358 and a stand-in for the model that writes down what it is sent (2026-12-27):

| | Instructions of the MCP server | Text of a hook |
|---|---|---|
| A new session | yes, but the server starts beside the board: when it was 6 s late, the first turn went without | yes, after the board has started |
| A resumed one, with the rule changed since | **still the old rule** | the new one |
| After `/clear`, after a compaction | yes | yes, if the hook is on `compact` too |
| A subagent | from its second request on | not that of `SessionStart`; that of `SubagentStart`, from the first |

- **`hook start-board`** asks the board for the rule after it has told it the project's name, also after a compaction. **`hook tell-rule`** does it for a subagent: subagents can `push` too.
- **An open session goes on with what it had.** The one in which the rule was changed knows it from the conversation.
- **After a rule has been taken back** a session that goes on from an earlier one, resumed, forked or shortened, is told that what it has from keelboard no longer counts, and what the owner has said to it or a file says still does. It gets that also while a first rule only waits for the yes, since the board doesn't keep whether one has ever counted. New ones are told nothing.
- **No board, an older one, or no reply in half a second:** the session begins without a rule. It then asks as it always did.

## What the owner decides

- that a rule counts only after their yes on the board, also when they have just typed it in the chat;
- that it is an instruction, with the limits above;
- 500 characters.

## Rejected

- **A setting in `~/.keelboard`,** beside the project's name. Simpler, but any agent with a shell could change it with one command, and nobody would see it.
- **The yes in the chat.** The skill has it there, but the board can't tell the skill from any other call.
- **A line in `CLAUDE.md`,** as before: see Context.
- **The MCP server's instructions.** See the table. For other clients than Claude Code they would be the only way, and nobody has asked for that yet.
- **A tool for it in the MCP server.** Every session would pay for its text, for something that is changed twice a year.
- **A list of choices,** money, releases and so on. A form where a sentence does.

## Failure and abuse cases

- **A crash or kill mid-operation:** the yes and what it changes are one write.
- **A concurrent or repeated call:** the same words again are the same ask, and other words of the same agent take its place. If they are the words that count already, the open ask is withdrawn. Two agents' proposals stand beside each other, and the later yes counts.
- **A hostile or malformed input:** a text that talks an agent into proposing a rule ends before the owner, with all its words. An archive with a rule that the board wouldn't take is refused. Nothing in a project's files names a rule.
- **A resource exhausted:** 500 characters and about 400 of ours for each session and subagent of that project.

## Compliance

`tests/contract.rs`: nothing but a yes from the page makes a rule count, in one project only; a yes taken back, also under a later one and after its ask has gone; a yes whose change fails; the limits; the migration. `tests/settings.rs`: the lines of the plugin give it to sessions and subagents of that project and to no other's. By hand after a change to the hooks: the table above, in a real Claude Code. A review refuses a second text of the board that is handed on as an instruction, and any way to a rule that isn't an answer from the page.
