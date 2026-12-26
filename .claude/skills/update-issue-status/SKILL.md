---
name: update-issue-status
description: Activate after any unit of work on an issue finishes — a green, reviewed PR handed back for merge (main only), or admin work with no PR (a gh api call, a repo setting).
---

**Merging** (main only, `AGENTS.md` §11):

- Merge yourself once CI is green and a `<!-- code-review <sha> -->` verdict sits at the PR head with no open finding.
- **One yes** (`AGENTS.md` §2): what the owner has agreed to as an idea or a prototype isn't asked again. **Ask before the merge** (`ask-board`) only for:
  - a call of theirs (`AGENTS.md` §2) that they have never been asked, in the diff or among the hand-back's ack items; a CI gate removed or relaxed is one too;
  - a `high` review finding that stays unfixed;
  - a result that differs from what they agreed to, in something they would notice, and a changed look that they have seen nothing of;
  - data that an export wouldn't bring back;
  - what they asked to see first.

  In chat only (`AGENTS.md` §10): a permanent deletion, spending, a release, a public statement. The README's own words to its readers are one, the other documents aren't.
- **A record still `Proposed`** whose decision has that yes → one commit in the PR, `Accepted (owner, <date>, <link to the yes>)`, then CI again and the verdict carried over: `<!-- code-review <new sha> -->`, `clean, carried over from <sha>`, with what changed since. Better in the dispatch: have the implementer write it.
- **Their own board,** after a merge that they notice, without asking again. By hand until [#190](https://github.com/innovestrum/keelboard/issues/190), which says what can go wrong:
  1. Build the program from `main`. Export the board into `~/keelboard-backups`, and open that with the new program in a `HOME` and on a port of its own.
  2. No session of Claude Code opens meanwhile: its hook would start the board. `keelboard stop`, and go on only once it has stopped. Export again: this is the one to compare with. Then move `~/.keelboard/_board/data` aside and copy it back. The one moved aside is the way back, and has the keys.
  3. Keep the old program beside the new one, swap, `keelboard start`. The board's process has to be younger than the swap: two builds of `main` say the same version.
  4. Compare a new export with that of step 2. What has ended or was answered since is no difference.
  5. Something is wrong → `keelboard stop` first, then look whether anybody wrote to it since the start. Nobody → move the new `data` aside too, put back the old program and the old data. Somebody did, or in doubt → ask in chat: never put older data over newer.

  Then tell them what is new, and what lies aside. It is deleted on their word in chat only.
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
