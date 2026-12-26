# 0003: The harness, ported from cruiso through keelson

- Status: Proposed. Merging its PR with the owner's ack makes it Accepted.
- Issue: #2

## Context

The owner asked for keelboard to be worked like cruiso: the same approach and standards. keelson's `adopt-keelson` holds the portable shape of cruiso's harness; cruiso is the reference instance. keelboard is a single Rust crate, a small public service, so most of cruiso's mobile, design, localisation and device machinery has nothing to act on. The interview `adopt-keelson` runs was answered from cruiso's own choices, adjusted for size; the PR lists them for the owner to ratify.

## Decision

**Ported, adapted:** `AGENTS.md` (loop, doc map, records, branch and PR rules, gates, delegation, finish-where-found, GitHub tracker notes); skills `frame-the-change`, `plan-the-work`, `implement-a-change`, `open-a-pr`, `update-issue-status`, `carve-out-followup`, `respond-to-uncertainty`, `check-prior-art`, `ask-board`, `tune-the-harness`; agents `issue-implementer`, `code-reviewer`, `ask-critic`, `scout`.

**Not ported, and why:** the product coordinator, its roles, presets and role hooks, since one owner and one main session cover it; visual, design, parity, landing and localisation gates and their critics (no UI when this was written; see **The page's gate**); `verify-runner` and the host slot (the crate's gates take seconds, and CI runs on GitHub-hosted runners); `gh-guard`, role hooks and the workflows; `set-issue-status` (no Projects board: labels and milestones carry status and queue).

**Standards:** written into `AGENTS.md` §7 from `InnoVestrum/agent-skills` as of 2026-12-08, not loaded from a plugin (the owner's call, 2026-12-08: keeping them apart from the repo was a mistake). Every session, local or cloud, reads the same text from the repo. `.claude/settings.json` turns the `innovestrum-standards` plugin off here, so a user-level install doesn't load a second, possibly different copy. A later change to the standards reaches keelboard as a PR to §7.

**Runners:** GitHub-hosted only. cruiso's self-hosted runners stay cruiso's. Third-party actions are pinned to tags, not SHAs: every workflow has read-only `contents` and no secrets, so a moved tag can't push or leak anything. Pin by SHA the day a workflow gets a write permission or a secret (step 2's image publish).

**Asking the owner** (#4): `ask-board` uses keelboard's own board. The first port was made for cruiso's page on a claude.ai Artifact, which was never set up. More than its **Store** section changed, because an ask ends differently here ([0012](0012-how-an-ask-ends.md)):

- **The command line, not the MCP tools.** `inbox --wait` runs in the background for hours and wakes the session; the tool waits 50 s at most.
- **Record, settle, act.** The record is a comment on the issue, and `settle` links to it. It names the next step, because after `settle` the board reminds nobody.
- **`ask-critic` reads the file, not a draft.** Main and the critic share a computer and a role, so a draft would only add a push, corrections and a publish.
- **An answer on the board counts as the owner's word,** except for a permanent deletion, spending, a release or a public statement: those stay in chat until #71 (0010's open risk).
- **Without a board the ask goes to chat.**

**One coordinator** (owner, chat, 2026-12-15: "one coordinator for this project from the start, no variants: mostly the engineering role with some product mixed in"; #28): cruiso's `run-the-stage` and `close-a-stage` are ported as one skill, `coordinate`, cut to milestones and labels, with the product calls this size needs (Value, owner decisions, roadmap scope) folded in. The first port left the loop out because main could cover it; with no skill to run, nothing made a session *be* that main.

**The page's gate** (#9): with the default page there is a UI, and one gate for it, the CI job `page`. It drives the page in a real Chrome and checks behaviour, the names a screen reader gets, phone width and hostile text. cruiso's visual, design and parity gates stay out: they compare against design sources keelboard doesn't have. How the page looks is the owner's call, on a prototype or on screenshots, once and before the merge (owner, chat, 2026-12-26; [#188](https://github.com/innovestrum/keelboard/issues/188)). Revisit with the UI kit (#45).

**`KEELBOARD_ROLE`** (owner, chat, 2026-12-20; #32): cruiso's `CRUISO_ROLE` is ported as one variable with one value, `coordinator`, read by a `SessionStart` hook that tells the session to run `coordinate`. It is not cruiso's role presets: there is no second role and no preset file, only a way to start the one coordinator without typing "ты координатор". It lives in the Claude environment, never in the service's `KEELBOARD_*` config.

**Compaction windows** (owner, chat, 2026-12-21; #59): cruiso's values, 500000 by default and 600000 for Opus, which runs the coordinator and `issue-implementer`. A `modelSettings` entry matches one model ID, so a new Opus silently gets the default until it is added.

## Rejected

- **Loading the standards from the `innovestrum-standards` plugin.** Cloud sessions don't get user-level plugins, and a repo whose rules live elsewhere can drift without a PR.
- **Copying cruiso's files and renaming.** Most would describe gates and roles with nothing to act on, and every session would pay for them in context.
- **Sharing cruiso's board.** Its two roles and wake button belong to cruiso's coordinators; a keelboard session publishing it would take their wakes.
- **Two coordinators, as in cruiso** (#28). An engineering and a product session split a ~20-issue roadmap's work into handoffs; the owner asked for one.
- **Both the command line and the MCP tools in `ask-board`** (#4). Two ways to do one thing, and only one of them can wait.

## Compliance

`tune-the-harness` judges the `Check after:` line on #2. A skill or agent added later names which cruiso or keelson piece it ports, in this record.
