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

**Asking the owner:** until keelboard serves its own asks (#4), `ask-board` uses cruiso's board page on a separate claude.ai Artifact. The skill names operations, keeps every store call in one **Store** section and maps each operation to the `Store` method with the same refusal, so #4 swaps that section alone. Asks are written in keelboard's own format ([0008](0008-ask-format.md)); until #4 the **Store** section translates the field names for cruiso's page, both ways.

**One coordinator** (owner, chat, 2026-12-15: "one coordinator for this project from the start, no variants: mostly the engineering role with some product mixed in"; #28): cruiso's `run-the-stage` and `close-a-stage` are ported as one skill, `coordinate`, cut to milestones and labels, with the product calls this size needs (Value, owner decisions, roadmap scope) folded in. The first port left the loop out because main could cover it; with no skill to run, nothing made a session *be* that main.

**The page's gate** (#9): with the default page there is a UI, and one gate for it, the CI job `page`. It drives the page in a real Chrome and checks behaviour, the names a screen reader gets, phone width and hostile text. cruiso's visual, design and parity gates stay out: they compare against design sources keelboard doesn't have. How the page looks is the owner's call, on screenshots, before the merge. Revisit with the UI kit (#45).

**`KEELBOARD_ROLE`** (owner, chat, 2026-12-20; #32): cruiso's `CRUISO_ROLE` is ported as one variable with one value, `coordinator`, read by a `SessionStart` hook that tells the session to run `coordinate`. It is not cruiso's role presets: there is no second role and no preset file, only a way to start the one coordinator without typing "ты координатор". It lives in the Claude environment, never in the service's `KEELBOARD_*` config.

**Compaction windows** (owner, chat, 2026-12-21; #59): cruiso's values, 500000 by default and 600000 for Opus, which runs the coordinator and `issue-implementer`. A `modelSettings` entry matches one model ID, so a new Opus silently gets the default until it is added.

## Rejected

- **Loading the standards from the `innovestrum-standards` plugin.** Cloud sessions don't get user-level plugins, and a repo whose rules live elsewhere can drift without a PR.
- **Copying cruiso's files and renaming.** Most would describe gates and roles with nothing to act on, and every session would pay for them in context.
- **Sharing cruiso's board.** Its two roles and wake button belong to cruiso's coordinators; a keelboard session publishing it would take their wakes.
- **Two coordinators, as in cruiso** (#28). An engineering and a product session split a ~20-issue roadmap's work into handoffs; the owner asked for one.
- **Copying cruiso's `board.html` here.** It is ~76 KB for a bridge that #4 retires; the skill reads it from cruiso instead.

## Compliance

`tune-the-harness` judges the `Check after:` line on #2. A skill or agent added later names which cruiso or keelson piece it ports, in this record.
