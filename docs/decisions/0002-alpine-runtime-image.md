# 0002: Alpine runtime image with a static musl binary

- Status: Accepted (owner, 2026-12-21)
- Issue: #2
- Changed by [0022](0022-set-up-with-the-plugin.md): on the owner's own computer the board runs without a container; this image is the second way, for a server for example

## Context

The concept doc proposes a distroless or scratch base for the container. The InnoVestrum standard says "Prefer Alpine-based images for containers", and cruiso's `AGENTS.md` reads it as "Alpine-based images unless a hard reason exists". A deviation needs a hard reason; this record checks whether there is one.

keelboard is one static binary (rusqlite with bundled SQLite, no C runtime dependencies beyond libc), one volume and one port. Step 2 builds the container.

## Decision

- **Build** on `rust:alpine` against musl, producing a fully static binary.
- **Run** on `alpine` (pinned minor), as a non-root user with a fixed UID, `/data` the only writable path, the binary as entrypoint.
- Pin both images by digest in the Dockerfile; bumps go through a `chore(container)` PR.
- The same source builds the CLI and the wake client for the agent's machine. A Linux agent machine can use this static musl binary; macOS needs its own build: from source with `cargo install` ([0015](0015-command-line-for-agents.md)), or a ready-made one ([0023](0023-ready-made-programs.md)).

## Rejected

- **distroless static or scratch.** A few MB smaller and no shell, so a smaller attack surface. Not a hard reason here: the board runs on the owner's Mac behind `127.0.0.1` and Tailscale, the image size difference is a few MB against a binary of a few MB, and Alpine's shell and `sqlite` package are what an owner uses to inspect `/data` or take a `VACUUM INTO` snapshot by hand during the parallel week. A `HEALTHCHECK` can use busybox `wget` instead of a bespoke subcommand.
- **Debian slim.** Larger than both, with no gain for a static binary.

Revisit when: the board is deployed somewhere public (step 4's remote test), or an image scan flags Alpine packages the binary doesn't use. Then measure both images and decide on numbers.

## Failure and abuse cases

- A crash mid-write: SQLite WAL on the `/data` volume; nothing else in the image is writable.
- A concurrent or repeated call: unchanged by the base image.
- Hostile input: the shell exists in the image, so the process runs non-root with a read-only root filesystem where the runtime allows it (`docker run --read-only`).
- Disk exhausted: `/data` is the only volume; blob rotation (step 2) bounds it.

## Compliance

The Dockerfile's final `FROM` is `alpine@sha256:…`, `USER` is non-root, and CI's container job (step 2) builds it on a GitHub-hosted runner. musl's allocator is slower than glibc's; if a measurement in step 2 shows it matters, that is a new record, not a silent base swap.
