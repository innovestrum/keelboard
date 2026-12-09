---
name: update-issue-status
description: Activate after any unit of work on an issue finishes — a green, reviewed PR handed back for merge (main only), or admin work with no PR (a gh api call, a repo setting).
---

**Merging** (main only, `AGENTS.md` §11):

- Merge yourself once CI is green and a `<!-- code-review <sha> -->` verdict sits at the PR head with no open finding. Ask first (`ask-board`) when the hand-back lists ack items, a decision record is `Proposed`, the diff changes a refusal, the schema or a CI gate, or the owner asked to review it.
- **You check the doc map** (`AGENTS.md` §3): map the diff's areas to the docs they should touch; a gap goes back to the implementer before merge.
- `gh pr merge <N> --squash --delete-branch` as its own step, from the primary checkout on a clean `main`. Clean up only after `state == MERGED`: a cleanup chained after a refused merge deletes the worktree and posts a false "shipped". Then `git worktree remove .claude/worktrees/<issue>-<slug>` if gh didn't.
- Watch `main`'s CI once per merge batch.

**Closing:**

1. Re-read the acceptance boxes. Tick one only with cited evidence (PR, commit, CI run, comment).
2. All ticked → close as completed with a one-line summary; `ask-board` **prune** for the issue.
3. Some ticked → leave open, comment done vs left; `needs-user` if it waits on the owner.
4. Won't do → comment the reason, close as not planned. Never abandon silently.
5. The milestone's last issue closed → check its exit criterion (`docs/roadmap.md`) and record the evidence there before the next step opens.

**Recap** in chat, not the PR body: the PR URL on its own line, one sentence on why, one bullet per moving piece anchored to a path, then follow-ups or risks if any. No headings, ~150 words.
