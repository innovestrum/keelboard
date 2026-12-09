---
name: open-a-pr
description: Activate after implementation is complete and you're ready to open a pull request. Ends at CI green + review settled — never merges.
---

Conventions: `AGENTS.md` §5. Additions:

- **Before every push:** `cargo fmt --check && cargo clippy --all-targets -- -D warnings`, and `cargo test` while it stays under a minute. Every fix known in a round (CI red, review findings) goes in one push.
- **Body:** `Closes #N` (or `Refs #N`) in the body, not only the title — `pr-check` reads the body. List every doc and decision record touched, and a new dependency's size cost. Self-review the diff for debug prints, unlinked `TODO`s and dead code first.
- **Over the size cap and cohesive →** add `large-change` after creation, then re-run `pr-check`; a label set at creation fires no `labeled` event.
- **Watch CI to terminal** after open and every push: `gh pr checks <N> --watch --interval 20 >/dev/null 2>&1; gh pr checks <N>`. Checks register ~10 s after a push; on "no checks reported", run it once more. Red → `gh run view <id> --log-failed | tail -40`. Never report done on pending or red.
- **Code review** — in the message that starts the first CI watch after a push, dispatch `code-reviewer` (foreground, beside the background watch) with the PR number, the issue number and the worktree path, nothing else: its fresh context is the gate. Skip only when every changed file is `*.md` or `Cargo.lock`, and still post a verdict.
  - Post the verdict as one PR comment starting `<!-- code-review <head-sha> -->`, then `clean`, `skipped: <why>`, or one line per finding ending `fixed in <sha>` or `acked: <reason>`. A `high` you don't fix is an ack item in your hand-back.
  - **Delta:** a later push that changes code needs a verdict at the new head: re-dispatch on `<reviewed-sha>..HEAD`, pasting the acked lines. A push touching only comments, tests or docs carries the verdict forward: `carried from <sha>: <why>`.
  - **Guards** (a regex or word list that rejects input, like `pr_check.py`) state their threat model in a header comment: what they must catch and what they let through. Without one, each review finds a new evasion.
- **Stop at CI green + review settled** and hand back the PR URL. Merge and close are `update-issue-status`.
