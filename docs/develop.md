# Work on keelboard

## Build and test

Rust 1.89 or newer (`rust-version` in `Cargo.toml`). In a clone of the repository:

```sh
cargo test
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo deny check          # cargo install cargo-deny
cargo run --example demo                  # the page with sample asks: http://127.0.0.1:8080; prints the key to sign in with
KEELBOARD_DATA_DIR=/tmp/kb cargo run      # an empty board on the same address
KEELBOARD_DATA_DIR=/tmp/kb cargo run -- owner-key   # the key to sign in to it with
curl http://127.0.0.1:8080/healthz        # ok
```

The page's browser test needs Node 22 or newer and Chrome, so `cargo test` leaves it out; `CHROME` names another browser binary:

```sh
cargo test --test page -- --include-ignored
PAGE_CHECK=archive cargo test --test page -- --ignored   # only the checks with this in their name
```

The demo keeps its board in a temporary directory and deletes it at the end; `KEELBOARD_PORT` moves it off a taken port. `KEELBOARD_AUTO_SEND_SECS=20` shows in 20 seconds what the page otherwise does after 3 minutes.

Ctrl-C or SIGTERM stops the board: in-flight requests, and the store calls they started, get the drain time; then SQLite closes cleanly.

The container's smoke test, which CI runs, takes an image and needs `cargo` too: `docker build -t keelboard:dev . && .github/scripts/container_smoke.sh keelboard:dev`.

Working on keelboard, human or agent: [`AGENTS.md`](../AGENTS.md) holds the rules, gates and the issue-driven loop; the [roadmap](roadmap.md) the steps. Agent sessions in Claude Code pick up the skills and roles in `.claude/`; the engineering standards are in `AGENTS.md` §7.

## Layout

Nearly every source and test file says in its first lines what it is for, and many name the decision record they follow. This is the way to the right one:

| Where | What |
|---|---|
| `schema/question.schema.json` | The ask format ([ADR-0008](decisions/0008-ask-format.md)) |
| `src/store.rs`, `src/store/` | The event log and what follows from it: asks, answers, drafts, files, saved templates. One transaction per write, and all refusals |
| `src/api.rs`, `src/api/` | What the page and the agents call; `door.rs` decides who may, `refusal.rs` has every status and code ([ADR-0009](decisions/0009-default-page-and-api.md), [ADR-0014](decisions/0014-agent-calls.md)) |
| `src/page.rs`, `src/page/` | The owner's page: plain HTML, CSS and JavaScript with no build step, and the policy it is served with. `keys.js` is the keyboard, `words/` has a file of all its texts for each language |
| `src/templates.rs`, `src/templates/` | The three templates that come with keelboard, and the guide for writing one ([ADR-0017](decisions/0017-templates.md)) |
| `src/access.rs`, `src/access/` | The owner's key, the sign-ins and the role tokens, as hashes in a file of their own ([ADR-0011](decisions/0011-keys-and-sign-in.md)) |
| `src/http.rs`, `src/server.rs`, `src/config.rs` | The routes behind the Host and Origin check, start and stop, the environment ([ADR-0004](decisions/0004-axum-tokio-http-server.md)) |
| `src/blobs.rs`, `src/archive.rs`, `src/backup.rs` | Files on the volume ([ADR-0005](decisions/0005-blob-storage-and-rotation.md)), a whole board in one file ([ADR-0006](decisions/0006-export-archive-format.md)), the board's own backups ([ADR-0013](decisions/0013-backups.md)) |
| `src/client.rs`, `src/cli.rs`, `src/mcp.rs` | The agent's side: the calls, and the two ways to them ([ADR-0015](decisions/0015-command-line-for-agents.md), [ADR-0016](decisions/0016-mcp-server.md)). `src/cli.rs` also has the commands for the board itself |
| `tests/contract.rs` | What a client relies on. The other files in `tests/` are named after what they drive; `tests/page/` and `tests/try/` need a real Chrome; `tests/page/keys.mjs` has a check for each rule of the keyboard |
| `examples/demo.rs` | A board with sample asks, to try the page |
| `Dockerfile`, `.github/` | The image, the CI jobs and their scripts |
| `docs/decisions/` | Why things are the way they are |
| `.claude/`, `AGENTS.md` | The agent harness ([ADR-0003](decisions/0003-harness-ported-from-cruiso.md)) |

## The README and its pictures

The README is for somebody who has never heard of keelboard: common words, short sentences, no fact that only a user of the board needs. Those go into these documents.

`assets/*.svg` aren't Mermaid, an exception that [`AGENTS.md`](../AGENTS.md) §7 makes. They are drawn like [keelson's](https://github.com/innovestrum/keelson), edited by hand, and animated with CSS only: GitHub shows them through `<img>`, where scripts and web fonts don't run.

- **Text never moves, fades or hides.** The styles without animation are the finished picture, and it stays for at least 5 seconds.
- Amber is the owner, blue the agent, coral what goes wrong, green the work that goes on.
- No text under 18 px at a width of 800, or a phone can't show it.

`assets/*.png` are the page of the demo at double density, light and dark: `page` in a window of 1200 × 860 px, high enough for the list of the keys, and, as `page-phone`, of 390 × 800 with touch in place of a mouse, or the options have numbers there too; the others are the middle column in a window of 1000 × 760. `form` is [free-delivery.html](examples/free-delivery.html), saved on the demo's board with a role token. A change that can be seen in them brings new ones.

In the README a `<source>` for the dark wide picture comes before the one for a dark phone. For a reader who has set GitHub itself to dark, GitHub takes the first source with `dark` in it, whatever else its condition says.

## Licence

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in keelboard by you, as defined in the Apache-2.0 license, shall be dual licensed under [Apache-2.0](../LICENSE-APACHE) and [MIT](../LICENSE-MIT), without any additional terms or conditions.
