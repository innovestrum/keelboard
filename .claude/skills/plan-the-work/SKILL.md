---
name: plan-the-work
description: Activate immediately after picking an issue, before writing any code.
---

1. **Read the issue and what it references** — the decision records, `docs/roadmap.md` for its step, the tests that pin the behaviour. A doc set too large to read whole → one foreground `scout` returning (a) binding constraints as verbatim quotes with `path:line`, contradictions flagged, and (b) the files to touch with their callers and tests. Re-open only the citations the plan turns on.
2. **Post a 3–7 bullet plan as an issue comment** before any code: each bullet an area plus what changes. A plan touching storage, a network endpoint, auth or a lifecycle answers the template's four failure and abuse cases (`docs/decisions/0000-template.md`) one line each; an answer that shapes the design goes into a decision record too, since `code-reviewer` never reads the plan.
3. **Non-trivial call → decision record**, `Status: Proposed`, linked from the plan. Create the worktree first and write it there, or it strands on `main`.
4. **Over ~600 added lines → split** into linked issues before coding (`AGENTS.md` §5).
5. **Hand off.** A bullet carrying a strategic call (`AGENTS.md` §2) → escalate, quoting it. Otherwise chain into `implement-a-change` this turn; don't wait for a "go". Unsure which → strategic.
