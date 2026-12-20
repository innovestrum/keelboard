# 0004: axum and tokio as the HTTP server and async runtime

- Status: Accepted (owner, 2026-12-21)
- Issue: #8

## Context

Step 2 puts the store behind one long-running HTTP process: the page, blobs and export routes hang on it, and in step 3 rmcp's Streamable HTTP service mounts on the same port (`AGENTS.md` §9: one port). rmcp 3.16 depends on tokio unconditionally, so whatever serves step 2 either runs on tokio or gets rewritten in step 3.

Measured 2026-12-20 in the release profile (`opt-level = "z"`, LTO, strip; Linux x86_64 glibc), each variant serving `/healthz` with an Origin guard and a graceful SIGTERM ([issue #8](https://github.com/innovestrum/keelboard/issues/8#issuecomment-7893398253)):

| Variant | Release binary | Δ | Crates in lock |
|---|---|---|---|
| main (baseline) | 1,424,560 B | — | 91 |
| `tiny_http` 0.12 + `signal-hook` 0.4 | 1,574,648 B | +150 KB | 100 |
| `hyper` 1.13 + `hyper-util` 0.1 + `tokio` | 1,725,688 B | +301 KB | 110 |
| `axum` 0.8.9 (`http1`, `tokio`) + `tokio` | 1,825,656 B | +401 KB | 121 |
| step 3: hyper + rmcp 3.16 | 2,979,320 B | +1.55 MB | — |
| step 3: axum + rmcp 3.16 | 3,072,504 B | +1.65 MB | 155 |

All pass `cargo deny`; MSRVs (axum 1.80, tokio 1.85) are under ours (1.89). As locked (tokio 1.55, 31 new crates, 1,840,112 B in CI's `size` job against 1,420,328 B on main), the one new duplicate is `windows-link` (0.101 via tokio, 0.2 via `parking_lot` and `windows-sys`), Windows-only and so never in the Linux or macOS binary; `deny` warns on duplicates, it doesn't fail. The step-3 axum total matches ADR-0001's prototype (3.1 MB).

## Decision

- **axum 0.8, `default-features = false`, features `http1` and `tokio`.** Routing, extractors and middleware come ready for the routes to come; no HTTP/2, JSON or query extractors until a route needs one.
- **tokio with only `rt`, `net`, `signal`, `time`, `sync`, `macros`** (`macros` adds no crate: axum's `tokio` feature already pulls `tokio-macros`). A **current-thread** runtime: a board serves a handful of clients. Store calls queue on one async `Mutex`, so a waiting request holds no thread, and run on the blocking pool, so a slow write never stalls the reactor.
- **A guard on every route**, the fallback included: a `Host` (and an absolute-form URI authority) outside loopback plus `KEELBOARD_ALLOWED_HOSTS` → `421`; an `Origin` that is present and whose host isn't allowed → `403`, `null` included. No `Origin` passes: CLI, `wget` and MCP clients send none.
- **A bounded drain.** SIGTERM or SIGINT stops accepting, waits up to `KEELBOARD_DRAIN_SECS` (default 8, under Docker's 10 s stop timeout) for in-flight requests and for any store call they started, even one whose client went away, drops what's left, then closes the `Store` explicitly so SQLite checkpoints the WAL.

## Rejected

- **hyper + hyper-util, no framework.** 100 KB lighter now, 93 KB lighter once rmcp lands, but every later route needs hand-written routing and body parsing.
- **tiny_http, no async runtime.** Smallest now, last released 2022-10, synchronous: it can't host rmcp, so step 3 would add tokio and hyper anyway and either rewrite the server or open a second port.
- **std-only HTTP.** Zero bytes, but a hand-written HTTP/1.1 parser on a network endpoint.
- **A multi-thread runtime.** More threads and memory for no measured need; switching is one builder call if a load test shows it matters.
- **Origin checked against `Host` exactly, port included.** A reverse proxy in front (Tailscale serve) may rewrite `Host`; telling one local origin from another is the role tokens' job (step 3).

## Failure and abuse cases

- A crash or kill mid-operation: each write is one transaction (ADR-0001), so SIGKILL leaves a WAL SQLite recovers on the next open; SIGTERM drains first, then closes.
- A concurrent or repeated call: one async `Mutex` serialises store calls, and the lock moves into the blocking task, so the drain sees a call that outlived its request; a second signal during the drain is absorbed by the installed handler and doesn't restart or extend it.
- A hostile or malformed input: DNS rebinding and cross-site requests stop at the guard before any handler; wildcards, ports and URLs are refused in `KEELBOARD_ALLOWED_HOSTS`; the bind defaults to `127.0.0.1`.
- A resource exhausted: a hung request can't hold the stop past the drain; a store call still running then is left to WAL recovery rather than waited on. `axum::serve` sets no header-read timeout and no connection cap, so a local client can hold connections open until the drain; those limits and request-body limits are #35, due before the live-update and body routes (#9, #10).

## Compliance

`tests/server.rs` drives each case: a foreign Host on a known and an unknown path, a foreign and a `null` Origin, a stop fired while a write holds the store (the write lands, the WAL is gone, the database reopens with it), a store call that outlived its request holding the drain open, a drain cut by a hung request, and the binary under a real SIGTERM. A new route sits behind `http::router`'s guard layer; a new tokio or axum feature is a change to this record.
