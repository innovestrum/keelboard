# 0018: The Claude Code plugin and its hook

- Status: Proposed
- Issue: #146
- Builds on: [0014](0014-agent-calls.md), [0015](0015-command-line-for-agents.md), [0016](0016-mcp-server.md). Changes none of their refusals, nor the ask format
- Built in two PRs: the hook command, then the plugin

## Context

An agent asks on the board only if a rule tells it to. A question that Claude Code asks by itself, with its tool `AskUserQuestion`, stays in the chat. The owner wants those on the board too, with the board beside the chat (voice call, 2026-12-25, [#141](https://github.com/innovestrum/keelboard/issues/141)).

Claude Code [lets a `PreToolUse` hook answer that tool](https://code.claude.com/docs/en/hooks#allow-with-updatedinput): it returns `permissionDecision: "allow"` and the tool's input with `answers` in it. A [trial](https://github.com/innovestrum/keelboard/issues/146#issuecomment-8070121230) with Claude Code 2.1.358 showed that Claude takes a label, a label with a note and words that are no option.

## Decision

**A plugin** in `plugin/`, named by `.claude-plugin/marketplace.json` in this repository. It brings the MCP server of 0016, the hook and one short skill. It installs no program and makes no token. It has no `version`, so an update brings what is on `main`; the first release changes that.

**The hook is a command of ours,** `keelboard hook ask-user-question --wait <time>`, so it needs no Python and no other program.

- **One question is one ask,** with a random id that begins with `claude-`. All questions of a call go up together, and nothing is settled before each has an answer. An ask that the board refuses takes the others back.
- **The answer** is the label, `Blue (note: …)`, or the owner's own words. It is settled first, with the session in `record`, and then handed on: what Claude has can't change any more. An answer that can't be settled isn't handed on; it stays in the role's inbox.
- **It takes only its own asks.** It waits with `inbox/peek`, so the page doesn't call another agent's answers fetched. An answer counts only if it is to the version of the ask that the hook put up. If another agent of the role has corrected the ask, that agent has taken it over: the chat asks, and the ask stays. The same if another agent has settled it and the owner reopens it.
- **Whatever is in the way, the chat asks.** The command makes no decision then and ends with 0, a wrong command line included. Claude Code reads exit code 2 as "refuse the question", and shows an error for any other. The reason goes to standard error, which Claude Code keeps for its debug log.
- **A board that is off** is given up after one second. One that goes away or falls silent later is waited for, because it may only restart, for one to two minutes.
- **The wait is 55 minutes, the hook's `timeout` 60.** Without a `timeout` Claude Code cancels at 10 minutes, too soon for an owner who is in a meeting. Longer, and somebody who only looks into the chat finds no question there. The 5 minutes between are for taking the asks back.
- **Nobody waits any more:** the time is over, the owner removes an ask, SIGTERM, SIGINT or SIGHUP comes, or the parent process is gone. The open asks are withdrawn with a reason. Tried with Claude Code 2.1.358 too: when its own `timeout` cancels the hook, and when Claude Code itself is ended, the ask is withdrawn within seconds.
- **Some answered, not all:** the chat asks all of them, as Claude Code can't ask a part. What was said on the board goes to Claude as `additionalContext`, with the note of a "later". After a signal there is nobody to tell, so an answer stays in the role's inbox.
- **Left to the chat, with the whole call:** a question that takes several options (`multiSelect`), one with a `preview`, and a `type` other than a choice or words. An ask has one `choice`. To name several, the owner would have to write them into the note, and the page would show a form that takes only one. A template can do it, and needs its own checks in the browser ([#149](https://github.com/innovestrum/keelboard/issues/149)).
- **The line in `hooks.json`** first runs `keelboard hook --help`. Without the program, or with one from before this record, whose exit code would be 2, it ends with 0 and a line for the debug log. Then `exec`: with a shell in between the program wouldn't notice the end of Claude Code.

**The rule that only the owner answers** is in the skill. It is a rule and not a lock ([#141](https://github.com/innovestrum/keelboard/issues/141), Decided).

## Rejected

- **Only a rule** in `CLAUDE.md` or in the skill: Claude forgets it, and each project needs it.
- **[MCP elicitation](https://code.claude.com/docs/en/mcp):** a form in the chat, without pictures, and not on the board.
- **[MCP Apps](https://modelcontextprotocol.io/extensions/apps/overview),** a page in the chat: Claude Code isn't marked in the [client matrix](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/extensions/client-matrix.mdx), and Claude [doesn't embed](https://claude.com/docs/connectors/building/mcp-apps/embedded-sites) `127.0.0.1`.
- **A script in the plugin,** as in the trial: it needs Python, and a second copy of what `src/client` does.
- **`permissionDecision: "defer"`,** which ends the turn until the answer is there: only with `claude -p`.
- **Answering for the owner what they didn't answer,** "no answer yet": it would put words into the owner's mouth, and Claude would ask again and again.

## Codex, later

It [takes plugins with a Claude-compatible manifest](https://developers.openai.com/plugins/build/plugins), and there is an open format, [Agent Plugins](https://github.com/agentplugins/agent-plugins-spec). The MCP server and the skill can be used again as they are, but for the lines on `AskUserQuestion`. Whether its hooks can answer a question wasn't checked. Another client's hook would be another name beside `ask-user-question`.

## Failure and abuse cases

- A crash or kill mid-operation: after SIGKILL of the hook itself, or if the board is off at the end, the ask stays open. The owner can answer it, and the answer waits in the inbox, or remove it. An ask whose push lost its reply counts as up and is taken back.
- A concurrent or repeated call: random ids, and each hook reads and settles its own. A signal waits for the call that is under way, a few seconds at the most. If the owner changes an answer before it is settled, the new one counts.
- A hostile or malformed input: a question is text for the page, checked by the board like every ask, and names no file. What isn't the JSON of this hook is left to the chat. The owner's words go back as a JSON string.
- A resource exhausted (disk, memory, connections): the board refuses the ask, and the chat asks. The input is read up to 4 MiB. Each session that waits holds one connection.

## Compliance

- `tests/hook.rs` drives the command against a real board, each way out of the list above. `tests/plugin.rs` runs the line of `hooks.json` without the program and with an older one, and holds its `exec`, the wait below the timeout and the size of the skill.
- By hand after a change in `plugin/`: `claude plugin validate .` and `claude plugin validate ./plugin`. The one warning is the missing `version`.
