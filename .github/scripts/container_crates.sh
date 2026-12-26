#!/usr/bin/env bash
# Takes the compiled crates out of the cache mount that the Dockerfile builds in, or puts them into it, so that CI's
# `container` job can keep them between its runs (no cache of GitHub's reaches such a mount):
#   .github/scripts/container_crates.sh get|put <folder>
# keelboard itself is always compiled anew: the Dockerfile sees to that. Not for your own computer: `put` writes into the
# mount that all checkouts there share.
set -euo pipefail

usage='usage: container_crates.sh get|put <folder>'
folder="${2:?$usage}"
alpine="$(sed -n 's/^FROM \(alpine:[^ ]*\).*/\1/p' "$(dirname "$0")/../../Dockerfile")"
mkdir -p "$folder"

# Not with --no-cache: Docker then gives the step an empty mount. A step that it has run before it doesn't run again, but
# each runner is new.
case "$1" in
  get)
    docker build --output "type=local,dest=$folder" - <<EOF
FROM $alpine AS mount
RUN --mount=type=cache,target=/src/target ls /src/target/*/release >/dev/null && tar -cf /crates.tar -C /src/target .
FROM scratch
COPY --from=mount /crates.tar /
EOF
    ;;
  put)
    docker build -f - "$folder" <<EOF
FROM $alpine
RUN --mount=type=bind,target=/from --mount=type=cache,target=/src/target tar -xf /from/crates.tar -C /src/target
EOF
    ;;
  *)
    echo "$usage" >&2
    exit 2
    ;;
esac
