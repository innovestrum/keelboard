# Roadmap

The steps started from the concept doc's plan. Each is a GitHub milestone, worked in order (`AGENTS.md` §8). A step closes when its exit criterion holds, with the evidence linked here.

| # | Step | Exit criterion | Evidence |
|---|---|---|---|
| 1 | Store and contract | Every ADR-0117 refusal has a passing contract test; the harness is in place (#2) | Closed 2026-12-16 (#6): each ADR-0001 carried-over rule has its test in `tests/contract.rs` (PR #1), green in [CI](https://github.com/innovestrum/keelboard/actions/runs/49687112315); harness PRs #5, #29; `cargo deny` with no advisory ignore (PR #30) |
| 2 | Container | `docker run` with one volume serves the board page (the default template) on `127.0.0.1`; export → import on a fresh volume restores every ask, answer and the event cursor; the image is Alpine per ADR-0002 | Closed 2026-12-22 (#7): on the owner's Mac, the README's `docker run` serves the page on `127.0.0.1` ([run](https://github.com/innovestrum/keelboard/issues/13#issuecomment-7924102709)) and the owner answered asks there ([trial](https://github.com/innovestrum/keelboard/issues/13#issuecomment-7929781853)); export → import on a fresh volume gave the same asks, answers and cursor in that run, and passes in CI's [`container` job](https://github.com/innovestrum/keelboard/actions/runs/50921980257/job/157192724706); Alpine image (PR #36) |
| 3 | Tokens, calls and CLI | keelboard's own asks go through keelboard (#4): pushed with a role token, answered by the signed-in owner, settled by the agent; that board's backup, restored into an empty data directory, has the same asks, answers and cursor | Closed 2026-12-22 (#14): on the board on the owner's Mac, the first real ask, `q65-1`, was pushed with a role token, answered by the signed-in owner (`auth: owner-key`) and settled by the agent ([run](https://github.com/innovestrum/keelboard/issues/4#issuecomment-7957364255), PR #91); a backup that board wrote by itself, imported into an empty volume, gave the same asks, answers and cursor, every row and file compared ([restore](https://github.com/innovestrum/keelboard/issues/14#issuecomment-7970340204)). The board wrote it when started with an empty backup folder; CI's [`container` job](https://github.com/innovestrum/keelboard/actions/runs/51079632826/job/157721041708) restores one made the same way (#64, PR #79). Not covered: restoring a backup from a later daily round, which the same code writes; answering from a phone; a hosted board |
| 3b | Richer default page | On the default page the owner flips a before and after picture, goes through a set of 25, plays a sound and answers, by keyboard on a wide screen and by touch on a phone | |
| 3d | Set-up and plugin | On a computer without keelboard, two steps, to install the plugin and to open Claude Code, end with a first ask answered on the board, with no key typed; in a second project the next question is on the same board with nothing done; a question that Claude asks by itself is in the chat and on the board, and an answer in one of the two ends it in the other, in the terminal and in the desktop app | |
| 3c | Wake | Several answers and one "Done" wake the role's session once, and it settles them all; shown for a session that is busy, idle and closed | |
| 4 | Parallel week | cruiso moves all its roles at once, and each ask is on one board only; for a week, every ask of theirs is answered and settled on keelboard | |
| 5 | Pictures with marks and project pages | The owner answers two marks on one zoomable picture separately; a project's own page, built from the same parts, shows a real ask, and the answer goes through keelboard's confirm step | |
| 6 | Integration agent | `tune-the-harness` and `adopt-keelson` generalised in keelson; cruiso adopts it, then one other repo | |

The order from step 3 on is [ADR-0010](decisions/0010-tools-first.md) (owner, 2026-12-21). Older texts use other numbers: project pages were 3b, wake was 5.

Templates that agents write ([ADR-0017](decisions/0017-templates.md)) come in step 3b, not with the project pages of step 5 (owner, 2026-12-23, #94).

The passkey for `sensitive` asks is no longer part of step 3b's exit: it comes with hosting (owner, 2026-12-24, [#71 decision](https://github.com/innovestrum/keelboard/issues/71#issuecomment-8049217109)). Until then the board refuses such asks.

Step 3d comes before 3c: the owner wants it worked on now (voice call, 2026-12-25, #141). First one project (#141, #145, #146, #147). Several on one board (#142) came after it: with the plugin on, a question in any project is on the one board ([#142 decision](https://github.com/innovestrum/keelboard/issues/142#issuecomment-8099082377), [ADR-0025](decisions/0025-one-board-for-all-projects.md)). In each project an agent says its role itself, and an answer goes to the session that asked (#183, [ADR-0026](decisions/0026-roles-and-sessions.md)). Each project has a closed set of templates (#175, [ADR-0017](decisions/0017-templates.md#the-set-of-a-project-and-the-owners-yes-175)). The owner accepted its place and exit with the plugin ([#146](https://github.com/innovestrum/keelboard/issues/146#issuecomment-8071228917)), and later the two steps in place of one sentence ([#141](https://github.com/innovestrum/keelboard/issues/141#issuecomment-8080231211)).

Step 3 adds the owner's call that keelboard becomes its own first client before cruiso moves (2026-12-08).

Step 4 starts beside what is left of 3b, 3c and 3d, and with all of cruiso's roles at once in place of one first (owner, voice call, 2026-12-27, [#19 decision](https://github.com/innovestrum/keelboard/issues/19#issuecomment-8122736155)).

Step 3c starts with a throwaway test against a live session that is busy, idle and closed. Nothing is built on waking before its result is on the issue; if one of the three can't be woken, this step's exit changes first.

Hosting has no step yet: everything runs locally first, and where a client's board lives is decided after that (#20). The passkey comes with it, so #71 waits for #20.
