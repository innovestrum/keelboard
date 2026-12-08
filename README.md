# keelboard

A self-contained escalation board for AI agents. One small container with a web page for the human, an MCP server for agents and an append-only event log, all state on one volume.

It is the board half of [keelson](https://github.com/innovestrum/keelson): agents do the mechanical work and bring strategic calls to a human as asks with options and a recommendation. The first client is cruiso, whose `ask-board` skill runs on a claude.ai Artifact today ([ADR-0117](https://github.com/innovestrum/cruiso/blob/main/docs/v2/ADRs/0117-ask-board.md)).

## Status

Step 1 of the plan: the store. Asks, answers and the event log in SQLite, with the refusals ADR-0117 relies on, covered by contract tests. The HTTP page, MCP server, CLI and wake listeners come next.

## Develop

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo run -- /tmp/board.db
```

## Layout

- `schema/question.schema.json`: the ask shape, copied unchanged from cruiso so existing asks validate.
- `src/store.rs`: the event log and its `asks` and `answers` projections, one transaction per write.
- `tests/contract.rs`: the behaviour the cruiso skill depends on.
- `docs/decisions/`: why things are the way they are.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in keelboard by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
