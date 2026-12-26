---
name: frame-the-change
description: Activate the moment the owner asks for any change — "fix X", "add Y", "tweak Z", or similar in intent. Forms a tracked GitHub issue with a plan before any code.
---

The owner asked for a change. Drive it from a tracked issue, not a dirty working tree.

1. **Restate scope in 1–2 lines** before any tool call. If the request and a doc (`AGENTS.md` §1) disagree, `respond-to-uncertainty` first.
2. **Find the thing.** An open issue on the same thing (component or behaviour) takes the change as a box; a new issue is for a new thing (`AGENTS.md` §13). Its milestone is the roadmap step it belongs to (`docs/roadmap.md`); the harness and CI belong to the open step.
3. **Trade-off check.** `git log --oneline -20 -- <paths>` and read the body of any PR that touched what you're about to change. A refusal, threshold or dependency set deliberately last week goes under Context, with the tension named.
4. **Create the issue.** Title in the PR format (`AGENTS.md` §5). Body:
   - **Context** — what it touches, known constraints, the PRs it interacts with, the trade-off if any.
   - **Value** — who gains outside the harness and why (`AGENTS.md` §13.5).
   - **Out of scope** — what it does not touch.
   - **Acceptance** — `- [ ]` boxes, each a checkable behaviour (a test that fails today, a command's output), not a list of files.
   - **Check after** (harness changes only) — `Check after: <date> — <metric>: <baseline> → <target>`, a counter `tune-the-harness` can read without opening a session.

   Milestone and a `priority:*` label in the same call (Tracker notes).
5. **Plan** — `plan-the-work` posts the plan on the issue.
6. **Wait for the owner's ack before coding.** A "go" or "just do it" in the request's own turn counts. It is the only yes, so ask for all of it: what they will see (a prototype they can click, not a description), the calls of `AGENTS.md` §2 in it, the rules they accept, what it costs them, what can't be undone.
7. **Dispatch `issue-implementer`** once acked; it starts at `implement-a-change` and hands back a green, reviewed PR. Its `DONE` → `update-issue-status`; its `ESCALATE` → `ask-board`, then resume it with the answer.

Skip only for: existing-issue work (dispatch straight away); exploration the owner framed as throwaway; a one-character fix approved in the same turn.
