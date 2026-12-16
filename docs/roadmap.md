# Roadmap

The steps come from the concept doc's plan. Each is a GitHub milestone, worked in order (`AGENTS.md` §8). A step closes when its exit criterion holds, with the evidence linked here.

| # | Step | Exit criterion | Evidence |
|---|---|---|---|
| 1 | Store and contract | Every ADR-0117 refusal has a passing contract test; the harness is in place (#2) | Closed 2026-12-16 (#6): each ADR-0001 carried-over rule has its test in `tests/contract.rs` (PR #1), green in [CI](https://github.com/innovestrum/keelboard/actions/runs/49687112315); harness PRs #5, #29; `cargo deny` with no advisory ignore (PR #30) |
| 2 | Container | `docker run` with one volume serves the board page on `127.0.0.1`; export → import on a fresh volume restores every ask, answer and the event cursor; the image is Alpine per ADR-0002 | |
| 3 | MCP and CLI | The six MCP tools and `keelboard upload` work with role tokens; keelboard's own asks go through keelboard (#4) | |
| 4 | Parallel week | cruiso runs both boards for a week; a week with no visit to the Artifact board | |
| 5 | Wake | `keelboard channel` wakes a live session; `keelboard runner` resumes a stopped one | |
| 6 | Integration agent | `tune-the-harness` and `adopt-keelson` generalised in keelson; cruiso adopts it, then one other repo | |

Step 3 adds the owner's call that keelboard becomes its own first client before cruiso moves (2026-12-08).
