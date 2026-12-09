---
name: carve-out-followup
description: Activate mid-task when a finding needs a new decision or new development, or sits outside the thing the current issue names — the gap rots if not tracked.
---

A finding lands once: on its thing's open issue, or in the PR that holds the context (`AGENTS.md` §13).

1. **Find the thing first.** Search open issues on the same cause. Found → a box there. No new issue.
2. **Reason test.** None found → a follow-up needs a new decision, new development, or a thing this work doesn't touch. None of the three → fix it in this PR. A strategic call (a dependency or store swap, abandoning a documented path) → escalate first: filing pre-locks a branch the owner didn't choose.
3. **Place it:** the roadmap step it belongs to as milestone, a `priority:*` label (`next` in the open step, `now` only for a regression or a blocker of work in flight, `later` otherwise). Can't place it → no milestone + `needs-triage`.
4. **Body:** scope, a **Value** line, 3–5 acceptance boxes, the unresolved decisions (not pre-decided), and `Refs #N` to the issue open when it surfaced. A harness follow-up ends with its `Check after:` line.

A deferral that fits one line → `TODO(#N): <removal trigger>` in place, not an issue.

**Do, don't offer:** filing, milestone, labels and `blocked_by` are mechanical. List the issue under `follow-ups` in your hand-back.
