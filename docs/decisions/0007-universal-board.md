# 0007: A universal board with project pages

- Status: Accepted (owner, 2026-12-21, [#39 decision](https://github.com/innovestrum/keelboard/issues/39#issuecomment-7898863790))
- Issue: #39
- Changed by [0017](0017-templates.md) (accepted for what is built, #44): templates that agents write come before project pages and hold code too, in the same kind of frame; the confirm step of point 1 is the answer block of the page. Point 3 stands: asks and answers are data
- Changed by [0025](0025-one-board-for-all-projects.md) (proposed, #174): point 6. One board is for all projects of a computer, and an ask's id has its project in front
- Supersedes: the "cruiso ask schema unchanged" line of [0001](0001-rust-sqlite-event-log.md). The rest of 0001 stands.

## Context

The owner's direction: keelboard serves any project and knows nothing about cruiso, its first client. Each project describes how its own board looks, with ready parts and any HTML or JS. Today the ask format is cruiso's: a required issue number, two fixed role names, fields for driving maps, and unknown fields refused. `AGENTS.md` §7 kept HTML out of board text and said nothing about pages.

## Decision

1. **Only the owner answers.** A project page runs in a sandboxed frame with no owner key. It can prepare an answer; keelboard shows the ask and the chosen option in its own area, and the owner confirms there. The cost is one extra click. *(Open risk on a local board: [0010](0010-tools-first.md).)*
2. **The ask format is keelboard's own:** a small core plus one free project field, which the board stores and doesn't interpret. Role names are the project's own. A client adapts to this format.
3. **Ask and answer text stays plain data.** Only project pages may contain HTML and JS, inside the frame from point 1.
4. **Step 2 ships the default template only.** Project pages, the UI kit and the page tools are roadmap step 3b. *(Moved by [0010](0010-tools-first.md): the default page gets the rich parts first, project pages come later.)*
5. **The project keeps decisions, the board doesn't.** Dropping an ask deletes its question and answer, as today; the event log keeps only that it happened. *(Narrowed by [0010](0010-tools-first.md): settled asks stay readable for 7 days.)*
6. **One project per board at first.** *(Changed by [0025](0025-one-board-for-all-projects.md).)*

The refusals in `tests/contract.rs` don't change. The exact format, and what it changes in those tests, is [0008](0008-ask-format.md).

## Rejected

- **Page JS that answers directly.** No extra click, but a mistake or a bad script could decide for the owner unnoticed.
- **Trust per project.** An agent can change a trusted page later, so every change would need a new approval.
- **Pages from the UI kit only, or no HTML at all.** Safe, but gives up the free HTML and JS the owner asked for.
- **cruiso's format unchanged, or with an optional free field.** Less work, but every other project would invent issue numbers and use cruiso's role names.
- **HTML in asks.** Every ask could then run code in front of the owner.
- **Pages and kit inside step 2, or the kit before the template.** Both delay the first working board.
- **An archive of decisions on the board.** Two places that can disagree, plus a page and deletion rules to maintain.
- **Several projects on one board.** Every ask, role, page and key would have to name its project, and `q<issue>-<n>` ids from two repositories can clash.

## Still to design

Each is settled in the issue that builds it:

- In #42: the exact core fields, whether pictures and sounds are among them, the shape of ids, and the migration of existing asks. Settled in [0008](0008-ask-format.md).
- In #19: what cruiso's adapter translates: its issue and pull request numbers, maps and map marks move to project fields, and it cleans up a finished issue's asks itself if the core no longer knows issues.
- In #44, settled by [0017](0017-templates.md): it may not. Whether a project page may contact other websites. The sandbox alone doesn't stop a page from sending out what it shows.
- In #44, settled by 0017: how the frame and keelboard's own area exchange a prepared answer.

## Failure and abuse cases

- A crash or kill mid-operation: a prepared answer isn't stored; only a confirmed one is, in one transaction (0001).
- A concurrent or repeated call: an ask that changed while the owner was confirming is caught by the existing `createdAt` and status refusals.
- A hostile or malformed input: page JS holds no owner key and can't press the confirm button. It can still show misleading text, so the confirm step shows the stored ask, never the page's version of it.
- A resource exhausted: limits on the size of a page, its data and the project field come with the issues that add them.

## Compliance

The issue that adds project pages ships a test in which a page's script tries to answer an ask and fails. A review refuses a frame that shares keelboard's origin, an owner key passed into it, and ask text rendered as HTML.
