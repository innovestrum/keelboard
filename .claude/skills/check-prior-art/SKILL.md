---
name: check-prior-art
description: Activate the moment you're about to invest real effort solving a hard problem alone — a stubborn failure, or a component, protocol or algorithm you're about to write from scratch. Search the public world first.
---

The pull to go deep alone is the trigger. Someone has almost certainly hit it or built it.

- **Timebox ~5 min.** Delegate the outward search to `scout`: crates.io and lib.rs, docs.rs, the RustSec advisory DB, GitHub issues of the crates involved (rusqlite, rmcp, jsonschema, axum or whatever the step adds), the MCP spec. It returns the top 1–3 hits `{URL, crate + version, why it matches, fixed-in vs the version in Cargo.lock}` or `no clear hit`.
- **Bug:** compare the resolved version in `Cargo.lock` with the fixed-in version; the fix is often a bump.
- **Build:** prefer a maintained crate over bespoke code, but weigh the binary-size cost (`AGENTS.md` §7): a crate pulled in for one function is often worse than twenty lines. A new runtime dependency is strategic: escalate it.
- Record the link and version chosen on the issue or PR so nobody re-investigates.
