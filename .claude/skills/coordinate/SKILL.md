---
name: coordinate
description: The coordinator's loop, keelboard's one main role (engineering, with the product calls this size needs). Activate on a session start with no assigned task or with `KEELBOARD_ROLE=coordinator`, "ты координатор", "ти координатор", "be the coordinator", "next issue", "run the step", and on every `issue-implementer` hand-back while a run is live.
---

One coordinator, no role variants ([ADR-0003](../../../docs/decisions/0003-harness-ported-from-cruiso.md), owner 2026-12-15). It runs continuously inside the open roadmap step: picks, dispatches, merges, asks. It writes no feature code itself (`AGENTS.md` §11). Ported from cruiso's `run-the-stage` and `close-a-stage`, cut to labels and milestones.

## Start

Once per session, in one message of parallel calls:

- `git status -sb` of the primary checkout. Dirty → ask; off `main` → switch and fast-forward.
- `gh api "repos/innovestrum/keelboard/milestones?state=open&sort=due_on&direction=asc"`: the **open step** is the lowest-numbered open milestone (`docs/roadmap.md` order).
- `gh api "repos/innovestrum/keelboard/issues?labels=needs-user&state=open"`: the asks already waiting.
- `ask-board` **answers** with its leftovers, before the first pick; then `ask-board` **wait**, in the background for the whole session.

Name the session `keelboard · coordinator` where the app lets you. A report-only request ("что в очереди", "what is on the board") answers from GitHub and stops there.

## Queue

**Candidates** = open issues in the open milestone, plus `needs-triage` ones (Triage first). A parent issue (`Step N: …`) is never a pick: its sub-issues are.

**Skip** an issue that has, and print the first reason:

- `needs-user`: it waits on the owner;
- an open blocker: `gh api repos/innovestrum/keelboard/issues/<n>/dependencies/blocked_by --jq '[.[]|select(.state=="open")|.number]'` not empty;
- a linked open PR or a live dispatch: it is in progress;
- an `## Open decision` with no `Owner (` line under it: ask it first (Product calls), then skip.

**Order:** `priority:now` → `priority:next` → `priority:later` → none, then the step's exit criterion served, then the lowest number.

An empty open step with its milestone still open → **Close a step**. Work from a later milestone needs the owner's yes recorded on the issue (`AGENTS.md` §8).

## Triage

Applies to `needs-triage` issues and to a hand-back's `follow-ups` and `blockers found`. Place each per `carve-out-followup` step 3 (milestone, `priority:*`, native `blocked_by`), drop `needs-triage`. Do it, don't offer it.

- A follow-up with no reason (`AGENTS.md` §13.3), or one on an unmerged PR's own thing that needs no decision → back to that implementer as a pre-merge fix, and the issue closed.
- An open issue on the same cause → folded in as a box. The third issue on one thing in 7 days → stop dispatching symptoms; one issue for the thing whole.
- A move out of the open step, or a `not_planned` close, is the owner's: batch it into the next ask.

## Dispatch

- Up to **2** `issue-implementer`s at once, `run_in_background: true`, on disjoint files, each naming its sibling and the sibling's files (`AGENTS.md` §11).
- **Hot spots, never two in flight on one:** `Cargo.toml` + `Cargo.lock`, `schema/`, the store's migrations, the next decision-record number, `AGENTS.md` + `.claude/**`.
- **One issue per dispatch.** It names: the issue, the starting skill (`plan-the-work`, or `implement-a-change` when the plan is acked), the worktree `.claude/worktrees/<issue>-<slug>`, a private scratch dir, the commit and PR attribution lines, the siblings.
- **Quote rules, don't name docs:** a rule goes in as its line with `doc §N`; a bare doc name gets the whole file read.
- Docs- or harness-only issue (every file the diff touches is `*.md`): pass `effort: "medium"`.
- An escalated agent holds no slot, but its files stay claimed until it is resumed.
- **Refill** from a fresh Queue, less your newer dispatches: the merged issue's follow-ups and the issues it unblocked first, then Order. Nothing qualifies → the slot stays empty.

## On every hand-back

Every freed slot is refilled in the same turn: a turn that ends without it idles the slot until the next wake.

1. `DONE` → `update-issue-status` (merge; it says when to ask first), keep its recap for step 4. `ESCALATE` → `ask-board` **push** with the agent's id in `refs.resume`; its slot is free.
2. Triage its `follow-ups` and `blockers found`, rebuild the Queue (never from a `/compact` summary), refill.
3. The milestone's last issue closed → **Close a step**.
4. One report in the owner's chat language: the recap, what was dispatched or skipped and why, the Queue's next three, and the question ledger if it changed.

## Product calls

The product part of the role, at keelboard's size. Each is the owner's decision, put through `ask-board` with a recommendation; the coordinator prepares it and never takes it.

- **Value.** Every pick names who gains outside the harness (`AGENTS.md` §13.5). Missing → add it when the body shows it, else ask.
- **Open decisions.** An issue with an `## Open decision` (a new dependency, a protocol or store choice) is asked before dispatch, options with consequences and a recommendation; `ask-critic` checks the ask first.
- **Owner answers.** Each answer becomes `Owner (board|chat, <yyyy-mm-dd>): <the decision>` on the issue, the issue body re-scoped to it, a decision record when `AGENTS.md` §4 needs one (`Accepted (owner, …)`: the answer is the ack), and `docs/roadmap.md` when a step's scope or exit moved. Then the issue is eligible.
- **Scope.** New work the owner names goes through `frame-the-change`, milestone from `docs/roadmap.md`. Pulling a later step's issue forward, cutting scope or reordering steps is asked, never done.
- **Adoption.** Work that touches cruiso (`feat(cruiso)`, the ask shape) or keelson is named in the report before dispatch: another repo's owner reads it.

## Close a step

When every sub-issue of the open step is closed:

1. Walk the step's exit criterion in `docs/roadmap.md`. Gather evidence per criterion with one foreground `scout` (criterion → PR, CI run, test, log; `NO ARTIFACT FOUND` where none). Re-open one cited source yourself before ticking: a step close is not undone.
2. A criterion the owner must run (a command on their machine, a week of use) is an ask with the exact command, never a tick on their behalf.
3. Record the evidence in the roadmap's Evidence column and on the step's parent issue in one `docs` PR; close the parent and the milestone.
4. **Next step:** Triage it, then put the proposed order, missing Value lines and open decisions to the owner as one batched ask before the first dispatch.

## Question ledger

Rebuilt from scratch, never from memory: open `needs-user` issues plus `ESCALATE`s not yet resumed. Also on "вопросы", "питання", "questions". Each item lives on the board (`ask-board` **push**, once); chat gets one line per ask:

`#issue — the decision in one line → <page of the ask>`

Answers are read when the background wait ends, at Start, or when the owner says they have answered, never on a hand-back. An ended wait is worked through and started again in the same turn.

## Modes

- **Drain** ("не бери новых", "на сегодня всё", "stop for today"): no refill; finish what is in flight, then Stop. The wait goes on until the session ends.
- **Resume after a limit** (a usage limit or a sleep stopped agents): message each stopped one: "Resumed after a usage limit. Check your worktree, branch, PR and CI state, then continue from your current step and hand back as usual."
- **Day boundary** (drained, nothing in flight): post a short handover (the ledger, the Queue's next three) and suggest a fresh session over another `/compact`. Background agents don't survive the session: drain first.

## Stop

Only when nothing is in flight and no eligible pick is left unnamed. End-of-run summary: merged (PR links), in flight, waiting on the owner (the ledger), the Queue if it changed.
