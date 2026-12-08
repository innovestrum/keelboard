# Agents working on keelboard

- Every behaviour cruiso's `ask-board` skill relies on has a test in `tests/contract.rs`. A change to a refusal changes its test in the same PR, and says why.
- `schema/question.schema.json` mirrors cruiso's. Change it in both places or extend it, never fork it silently.
- Keep the binary small: a new dependency states what it costs in the PR body (`cargo bloat` or the release binary size before and after).
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` gate every PR in CI.
