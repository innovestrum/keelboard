---
name: update-issue-status
description: Activate after any unit of work on an issue finishes — a green, reviewed PR handed back for merge (main only), or admin work with no PR (a gh api call, a repo setting).
---

**Merging** (main only, `AGENTS.md` §11):

- Merge yourself once CI is green and a `<!-- code-review <sha> -->` verdict sits at the PR head with no open finding.
- **One yes** (`AGENTS.md` §2): what the owner has agreed to as an idea or a prototype isn't asked again. Mark its record `Accepted (owner, <date>, <link to that yes>)`, merge, and tell them what they have now. **Ask before the merge** (`ask-board`) only for:
  - a call of theirs (`AGENTS.md` §2) that they have never been asked, in the diff or among the hand-back's ack items;
  - a result that differs from what they agreed to, in something they would notice;
  - what can't be undone: data that an export wouldn't bring back, a deletion;
  - a public text that they haven't seen, a release, spending: in chat only (`AGENTS.md` §10);
  - what they asked to see first.
- **Their own board,** after a merge that they notice: an export into `~/keelboard-backups`, the new version tried on a copy, then the swap, and `mine` compared before and after. If anything differs, go back and tell them.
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
