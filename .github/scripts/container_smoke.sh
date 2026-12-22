#!/usr/bin/env bash
# Container smoke test, run by CI's `container` job and by hand against a local image:
#   .github/scripts/container_smoke.sh keelboard:dev
# The image starts on a read-only root with one volume, runs non-root, goes healthy, stops cleanly
# on docker stop's SIGTERM and starts healthy again on the same store file. A board exported from the
# running container and imported on a fresh volume comes back whole, without the keys made there: it
# starts closed, and opens to the key made next.
# Needs cargo besides Docker.
set -euo pipefail

image="${1:?usage: container_smoke.sh <image>}"
port="${SMOKE_PORT:-18080}"
name="keelboard-smoke-$$"
volume="$name"
manifest="$(dirname "$0")/../../Cargo.toml"
work="$(mktemp -d)"

cleanup() {
  docker rm -f "$name" >/dev/null 2>&1 || true
  docker volume rm -f "$name" "$name-seeded" "$name-restored" >/dev/null 2>&1 || true
  rm -rf "$work"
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

# One of the ignored tests in tests/archive.rs. Cargo exits 0 when no test has the name, hence the count.
board_test() {
  local out
  out="$(SMOKE_DIR="$work" cargo test --locked --manifest-path "$manifest" --test archive -- --ignored --exact "$1" 2>&1)" \
    || fail "$1: $out"
  grep -q '^test result: ok. 1 passed' <<<"$out" || fail "$1 did not run: $out"
}

# tar as the image's own user, so what it unpacks on the volume is the board's.
volume_tar() {
  docker run --rm -i --read-only -v "$volume:/data" --entrypoint tar "$image" -C /data "$@"
}

status() {
  curl -s -o /dev/null -w '%{http_code}' "$@"
}

# Signs in with the commands of README's "Keys". The sign-in goes to curl in a file, so none is printed
# or in the process list.
sign_in() {
  docker exec -t "$name" keelboard owner-key >"$work/key" || fail "owner-key failed on a terminal"
  grep -oE '^kbo_[0-9a-f]{64}' "$work/key" >"$work/owner" || fail "owner-key showed no key"
  printf '{"key":"%s"}' "$(cat "$work/owner")" \
    | curl -fsS -H 'Content-Type: application/json' -d @- "http://127.0.0.1:$port/api/sign-in" >"$work/reply" \
    || fail "the owner's key doesn't sign in"
  sed -E 's/.*"(kbs_[0-9a-f]{64})".*/Authorization: Bearer \1/' "$work/reply" >"$work/signed-in"
}

store_inode() {
  docker run --rm -v "$volume:/data" --entrypoint stat "$image" -c %i /data/board.db
}

start
wait_healthy
uid="$(docker exec "$name" id -u)"
[ "$uid" != 0 ] || fail "runs as root"
[ "$(curl -fsS "http://127.0.0.1:$port/healthz")" = ok ] || fail "/healthz from the host is not ok"
foreign="$(status -H 'Host: rebind.example' "http://127.0.0.1:$port/healthz")"
[ "$foreign" = 421 ] || fail "foreign Host got $foreign, want 421"
stop_clean
inode="$(store_inode)"

start
wait_healthy
stop_clean
# The same file, opened again, not a new store created in its place.
[ "$(store_inode)" = "$inode" ] || fail "board.db was recreated on restart"

# TODO(#15): once agents push asks over MCP, seed through the running container and drop the seed test.
board_test container_smoke_seeds_a_board
volume="$name-seeded"
tar -C "$work/seeded" -c board.db blobs | volume_tar -x -o
start
wait_healthy
# From here to the import, the commands of README's "Back up and restore".
docker exec "$name" keelboard export /data/board.keelboard
docker cp -q "$name:/data/board.keelboard" "$work/board.keelboard"
docker exec "$name" rm /data/board.keelboard
# The commands of README's "Keys". No key is printed here, not even a dead one.
docker exec "$name" keelboard role-token engineering >"$work/token"
grep -qxE 'kbr_[0-9a-f]{64}' "$work/token" || fail "role-token printed no token"
[ "$(wc -l <"$work/token")" -eq 1 ] || fail "role-token printed more than the token"
[ "$(docker exec "$name" stat -c '%a %u' /data/access.db)" = "600 $uid" ] || fail "access.db is not the board's own"
if docker exec "$name" keelboard owner-key >"$work/key" 2>&1; then fail "owner-key ran without a terminal"; fi
sign_in
sed 's/^/Authorization: Bearer /' "$work/token" >"$work/role"
[ "$(status -H "@$work/signed-in" "http://127.0.0.1:$port/api/board")" = 200 ] || fail "the owner can't read the board"
[ "$(status -H "@$work/role" "http://127.0.0.1:$port/api/board")" = 403 ] || fail "a role token reads the owner's board"
docker exec "$name" keelboard revoke engineering
[ -z "$(docker exec "$name" keelboard roles)" ] || fail "a revoked role is still listed"
stop_clean

volume="$name-restored"
docker run --rm --read-only -v "$volume:/data" -v "$work/board.keelboard:/board.keelboard:ro" \
  "$image" import /board.keelboard
files="$(docker run --rm -v "$volume:/data" --entrypoint ls "$image" -A /data)"
if grep -q access <<<"$files"; then fail "the restored board has keys: $files"; fi
start
wait_healthy
[ "$(status -H "@$work/signed-in" "http://127.0.0.1:$port/api/board")" = 401 ] || fail "the restored board isn't closed"
sign_in
for blob in "$work"/seeded/blobs/*; do
  curl -fsS -H "@$work/signed-in" "http://127.0.0.1:$port/_blob/$(basename "$blob")" | cmp - "$blob" || fail "blob $(basename "$blob") differs"
done
stop_clean
mkdir "$work/restored"
volume_tar -c board.db blobs | tar -C "$work/restored" -x
board_test container_smoke_restored_the_seeded_board
echo "smoke: ok (uid $uid, read-only root, clean stop, same store reopened, export and import on a fresh volume, keys, sign-in)"
