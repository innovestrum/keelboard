#!/usr/bin/env bash
# Container smoke test, run by CI's `container` job and by hand against a local image:
#   .github/scripts/container_smoke.sh keelboard:dev
# The image starts on a read-only root with one volume, runs non-root, goes healthy, stops cleanly
# on docker stop's SIGTERM and starts healthy again on the same store file.
set -euo pipefail

image="${1:?usage: container_smoke.sh <image>}"
port="${SMOKE_PORT:-18080}"
name="keelboard-smoke-$$"
volume="keelboard-smoke-$$"

cleanup() {
  docker rm -f "$name" >/dev/null 2>&1 || true
  docker volume rm -f "$volume" >/dev/null 2>&1 || true
}
trap cleanup EXIT

fail() {
  echo "smoke: $*" >&2
  docker logs "$name" >&2 2>&1 || true
  exit 1
}

start() {
  docker run -d --name "$name" --read-only -v "$volume:/data" -p "127.0.0.1:$port:8080" "$image" >/dev/null
}

wait_healthy() {
  for _ in $(seq 60); do
    [ "$(docker inspect -f '{{.State.Running}}' "$name")" = true ] || fail "exited before healthy"
    case "$(docker inspect -f '{{.State.Health.Status}}' "$name")" in
      healthy) return 0 ;;
      unhealthy) fail "unhealthy" ;;
    esac
    sleep 1
  done
  fail "not healthy after 60 s"
}

# A stop that times out ends in SIGKILL (exit 137) and leaves the WAL behind.
stop_clean() {
  docker stop "$name" >/dev/null
  local code
  code="$(docker inspect -f '{{.State.ExitCode}}' "$name")"
  [ "$code" = 0 ] || fail "docker stop: exit $code, want 0"
  grep -q 'keelboard stopped: store closed' <<<"$(docker logs "$name" 2>&1)" || fail "no clean store close in the log"
  docker rm "$name" >/dev/null
  local files
  files="$(docker run --rm -v "$volume:/data" --entrypoint ls "$image" -A /data)"
  grep -qx 'board.db' <<<"$files" || fail "no board.db on the volume: $files"
  if grep -qx 'board.db-wal' <<<"$files"; then fail "board.db-wal left after a clean stop"; fi
}

store_inode() {
  docker run --rm -v "$volume:/data" --entrypoint stat "$image" -c %i /data/board.db
}

start
wait_healthy
uid="$(docker exec "$name" id -u)"
[ "$uid" != 0 ] || fail "runs as root"
[ "$(curl -fsS "http://127.0.0.1:$port/healthz")" = ok ] || fail "/healthz from the host is not ok"
foreign="$(curl -s -o /dev/null -w '%{http_code}' -H 'Host: rebind.example' "http://127.0.0.1:$port/healthz")"
[ "$foreign" = 421 ] || fail "foreign Host got $foreign, want 421"
# TODO(#11): an ask round-trip (push, answer, export, import on a fresh volume) goes here once #11's export/import lands.
stop_clean
inode="$(store_inode)"

start
wait_healthy
stop_clean
# The same file, opened again, not a new store created in its place.
[ "$(store_inode)" = "$inode" ] || fail "board.db was recreated on restart"
echo "smoke: ok (uid $uid, read-only root, clean stop, same store reopened)"
