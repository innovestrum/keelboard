---
name: implement-a-change
description: Activate after the plan comment is posted. Proceed at once when the plan is mechanical; escalate only if plan-the-work flagged a strategic call.
---

- **Work in the issue's worktree:** `git worktree add .claude/worktrees/<issue>-<slug> -b feature/<issue>-<slug> origin/main` (fetch first). Every write for the issue lands there.
- **Code → doc → tests, same PR.** The doc map is `AGENTS.md` §3.
- **Failure-path test.** A write, lifecycle or auth change ships a test that drives the failure (an interleaved or repeated call, a stale version, hostile input, a fault) and fails on the defect. Contract-level behaviour goes in `tests/contract.rs`, one test per rule; a test that only pins today's output doesn't count.
- **A refusal or schema change is strategic** (`AGENTS.md` §2): cruiso's `ask-board` depends on both. Escalate unless the issue already records the owner's call.
- Touch only the thing the issue names; fix findings on it here (`AGENTS.md` §13). A drive-by elsewhere → `carve-out-followup`.
- Tempted to hardcode? Stop: `KEELBOARD_*` config, or escalate if the right value is unclear.
- New dependency → `check-prior-art` first; note its binary-size cost for the PR body.
- **Red CI the log doesn't explain** (a timeout, an ordering-dependent test) → reproduce locally before the next push, never a blind re-push.
- Done → chain into `open-a-pr` without pausing.
