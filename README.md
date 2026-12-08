# keelboard

A self-contained escalation board for AI agents. One small container with a web page for the human, an MCP server for agents and an append-only event log, all state on one volume.

It is the board half of [keelson](https://github.com/innovestrum/keelson): agents do the mechanical work and bring strategic calls to a human as asks with options and a recommendation. The first client is cruiso, whose `ask-board` skill runs on a claude.ai Artifact today ([ADR-0117](https://github.com/innovestrum/cruiso/blob/main/docs/v2/ADRs/0117-ask-board.md)).

## Status

Step 1 of the plan: the store. Asks, answers and the event log in SQLite, with the refusals ADR-0117 relies on, covered by contract tests. The HTTP page, MCP server, CLI and wake listeners come next.

## Develop

Rust 1.89 or newer (`rust-version` in `Cargo.toml`).

```sh
cargo test
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo deny check          # cargo install cargo-deny
cargo run -- /tmp/board.db
```

Working on keelboard, human or agent: [`AGENTS.md`](AGENTS.md) holds the rules, gates and the issue-driven loop; [`docs/roadmap.md`](docs/roadmap.md) the steps. Agent sessions in Claude Code pick up the skills and roles in `.claude/` and the InnoVestrum standards plugin declared in `.claude/settings.json` (accept the marketplace prompt on first start).

## Layout

- `schema/question.schema.json`: the ask shape, copied unchanged from cruiso so existing asks validate.
- `src/store.rs`: the event log and its `asks` and `answers` projections, one transaction per write.
- `tests/contract.rs`: the behaviour the cruiso skill depends on.
- `docs/decisions/`: why things are the way they are.
- `docs/roadmap.md`: the steps and their exit criteria.
- `.claude/`, `AGENTS.md`: the agent harness, ported from cruiso through [keelson](https://github.com/innovestrum/keelson).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in keelboard by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
