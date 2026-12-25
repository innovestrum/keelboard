# ADR-0002: a static musl binary built on rust:alpine, run on alpine as a non-root user.
# Both images are pinned by their multi-arch index digest (an arm64 Mac builds natively); the tag
# is for the reader. Bump both through a `chore(container)` PR.
FROM rust:1.100.1-alpine3.25@sha256:1906bb6dd3d6de828a5b0707f06fb35c1f1de4e79c3bceb0193df54e7caa6d32 AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY schema schema
COPY src src
# The touch: every checkout on this machine shares the cached target, and cargo goes by file times. Sources
# older than another checkout's build would count as built, and the image would hold that one's program.
# The explicit --target keeps +crt-static off build scripts and proc-macros, which can't link
# statically, while the binary stays static whatever rustc's musl default becomes.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    set -eux; \
    touch src/lib.rs src/main.rs; \
    target="$(rustc -vV | sed -n 's/^host: //p')"; \
    RUSTFLAGS='-C target-feature=+crt-static' cargo build --release --locked --target "$target"; \
    cp "target/$target/release/keelboard" /keelboard; \
    if readelf -lW /keelboard | grep -q INTERP || readelf -dW /keelboard | grep -q NEEDED; then \
        echo 'keelboard is not statically linked' >&2; exit 1; \
    fi

FROM alpine:3.25@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e
LABEL org.opencontainers.image.source=https://github.com/innovestrum/keelboard \
      org.opencontainers.image.licenses="MIT OR Apache-2.0"
# A fixed UID, so a named volume created from the image is owned by the user that writes it.
RUN addgroup -S -g 10001 keelboard \
    && adduser -S -D -H -h /data -u 10001 -G keelboard keelboard \
    && install -d -o keelboard -g keelboard -m 0700 /data
COPY --from=build /keelboard /usr/local/bin/keelboard
# Both doors (ADR-0019) listen to everything in here: who gets to them is up to how the host publishes them.
# SQLITE_TMPDIR: the bundled SQLite spills temp files to disk, and under --read-only only /data is writable.
ENV KEELBOARD_HOME_BIND=0.0.0.0 \
    KEELBOARD_BIND=0.0.0.0 \
    KEELBOARD_DATA_DIR=/data \
    SQLITE_TMPDIR=/data
USER 10001:10001
VOLUME /data
# No EXPOSE: `docker run -P` would publish the door without a key to the whole network.
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --start-interval=1s \
    CMD wget -q -T 2 -O /dev/null "http://127.0.0.1:${KEELBOARD_PORT:-8080}/healthz" || exit 1
# Exec form: keelboard is PID 1 and gets docker stop's SIGTERM itself.
ENTRYPOINT ["/usr/local/bin/keelboard"]
