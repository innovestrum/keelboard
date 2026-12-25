#!/usr/bin/env bash
# Container smoke test, run by CI's `container` job and by hand against a local image:
#   .github/scripts/container_smoke.sh keelboard:dev
# The image starts on a read-only root with one volume, runs non-root, goes healthy, stops cleanly
# on docker stop's SIGTERM and starts healthy again on the same store file. Its home door needs no key and
# answers to this computer's names only; its outside door needs one, whatever the name. A board exported from
# the running container and imported on a fresh volume comes back whole, without the keys made there: its
# outside door starts closed, and opens to the key made next. So does the backup the container made by itself, on its
# volume and in a mounted folder; a target that is full or not mounted costs the backup, not the board, and
# the owner's page is told.
# Needs cargo besides Docker.
set -euo pipefail

image="${1:?usage: container_smoke.sh <image>}"
home="${SMOKE_PORT:-18080}"
# The outside door: from "Let other devices in" of docs/run.md. All that needs a key is tried there.
port="${SMOKE_OUTSIDE_PORT:-18081}"
name="keelboard-smoke-$$"
volume="$name"
manifest="$(dirname "$0")/../../Cargo.toml"
work="$(mktemp -d)"

cleanup() {
  docker rm -f "$name" >/dev/null 2>&1 || true
  docker volume rm -f "$name" "$name-seeded" "$name-restored" "$name-backup" "$name-folder" >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

fail() {
  echo "smoke: $*" >&2
  docker logs "$name" >&2 2>&1 || true
  exit 1
}

# Arguments go to docker run.
start() {
  docker run -d --name "$name" --read-only -v "$volume:/data" -p "127.0.0.1:$home:8080" \
    -e KEELBOARD_OUTSIDE_PORT=8081 -e KEELBOARD_ALLOWED_HOSTS=board.example -p "127.0.0.1:$port:8081" "$@" "$image" >/dev/null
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

# Signs in with the commands of docs/run.md, "Keys". The sign-in goes to curl in a file, so none is printed
# or in the process list.
sign_in() {
  docker exec "$name" keelboard owner-key --copy 2>"$work/said" | cat >"$work/owner" || fail "owner-key --copy failed"
  if grep -q kbo_ "$work/said"; then fail "owner-key --copy shows the key beside the pipe"; fi
  printf '{"key":"%s"}' "$(cat "$work/owner")" \
    | curl -fsS -H 'Content-Type: application/json' -d @- "http://127.0.0.1:$port/api/sign-in" >"$work/reply" \
    || fail "the owner's key doesn't sign in"
  sed -E 's/.*"(kbs_[0-9a-f]{64})".*/Authorization: Bearer \1/' "$work/reply" >"$work/signed-in"
}

# The board just imported on $volume.
has_no_keys() {
  local files
  files="$(docker run --rm -v "$volume:/data" --entrypoint ls "$image" -A /data)"
  if grep -q access <<<"$files"; then fail "the restored board has keys: $files"; fi
}

# The restored board on $volume takes no earlier sign-in, opens to a key made now and shows the seeded
# files. It is left running; arguments go to docker run.
opens_to_a_new_key() {
  start "$@"
  wait_healthy
  [ "$(status -H "@$work/signed-in" "http://127.0.0.1:$port/api/board")" = 401 ] || fail "the restored board isn't closed"
  sign_in
  local blob
  for blob in "$work"/seeded/blobs/*; do
    curl -fsS -H "@$work/signed-in" "http://127.0.0.1:$port/_blob/$(basename "$blob")" | cmp - "$blob" || fail "blob $(basename "$blob") differs"
  done
}

same_as_seeded() {
  rm -rf "$work/restored"
  mkdir "$work/restored"
  volume_tar -c board.db blobs | tar -C "$work/restored" -x
  board_test container_smoke_restored_the_seeded_board
}

# The name of the backup the running container has made by itself, once `keelboard backups` lists it.
own_backup() {
  local listed
  for _ in $(seq 30); do
    listed="$(docker exec "$name" keelboard backups)" || fail "keelboard backups: $listed"
    if grep -o '^board-[0-9TZ]*\.keelboard' <<<"$listed"; then return 0; fi
    sleep 1
  done
  fail "no backup after 30 s: $listed"
}

# The board started with these arguments runs, and its log says that the backup failed and why. The signed-in
# owner's page gets the word for it.
runs_without_backup() {
  local why="$1" word="$2"
  shift 2
  start "$@"
  wait_healthy
  for _ in $(seq 30); do
    if grep 'backing up to' <<<"$(docker logs "$name" 2>&1)" | grep -q "$why"; then
      sign_in
      curl -fsS -H "@$work/signed-in" "http://127.0.0.1:$port/api/board" >"$work/reply"
      grep -q "\"why\":\"$word\"" "$work/reply" || fail "the page isn't told that the backups have stopped: $word"
      stop_clean
      return 0
    fi
    sleep 1
  done
  fail "no word in the log that the backup failed: $why"
}

# As a visitor to each door sends it. The board sees one and the same address for all of them.
two_doors() {
  local at_home="http://127.0.0.1:$home" outside="http://127.0.0.1:$port" got
  [ "$(status "$at_home/api/board")" = 200 ] || fail "the home door asks for a key"
  [ "$(status "$outside/api/board")" = 401 ] || fail "the outside door is open without a key"
  [ "$(status -H 'Host: localhost' "$outside/api/board")" = 401 ] || fail "a name opens the outside door"
  [ "$(status -H 'Host: board.example' "$outside/api/board")" = 401 ] || fail "the outside door doesn't know its name"
  for got in 'Host: board.example' 'Host: rebind.example' 'X-Forwarded-For: 203.0.113.7'; do
    [ "$(status -H "$got" "$at_home/api/board")" = 421 ] || fail "the home door lets in $got"
  done
  for got in 'Origin: https://evil.example' 'Origin: null' 'Sec-Fetch-Site: cross-site' 'Sec-Fetch-Site: same-site'; do
    [ "$(status -H "$got" "$at_home/api/board")" = 403 ] || fail "the home door lets in $got"
    [ "$(status -H "$got" "$outside/api/board")" = 403 ] || fail "the outside door lets in $got"
  done
  [ "$(status -H 'Authorization: Role engineering' "$at_home/api/agent/inbox")" = 200 ] || fail "a role's name isn't enough at home"
  [ "$(status -H 'Authorization: Role engineering' "$outside/api/agent/inbox")" = 401 ] || fail "a role's name is enough outside"
  if docker image inspect -f '{{json .Config}}' "$image" | grep -q ExposedPorts; then fail "docker run -P would publish the home door"; fi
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
two_doors
stop_clean
inode="$(store_inode)"

start
wait_healthy
stop_clean
# The same file, opened again, not a new store created in its place.
[ "$(store_inode)" = "$inode" ] || fail "board.db was recreated on restart"

# By a test: answers, removals and reopened asks are the owner's, so agents' calls can't make them.
board_test container_smoke_seeds_a_board
volume="$name-seeded"
tar -C "$work/seeded" -c board.db blobs | volume_tar -x -o
start
wait_healthy
backup="$(own_backup)"
modes="$(docker exec "$name" stat -c '%a %u' /data/backups "/data/backups/$backup" | tr '\n' ' ')"
[ "$modes" = "700 $uid 600 $uid " ] || fail "others can read the backups: $modes"
# From here to the import, the commands of docs/run.md, "By hand".
docker exec "$name" keelboard export /data/board.keelboard
docker cp -q "$name:/data/board.keelboard" "$work/board.keelboard"
docker exec "$name" rm /data/board.keelboard
# The commands of docs/run.md, "Keys". No key is printed here, not even a dead one.
docker exec "$name" keelboard role-token engineering >"$work/token"
grep -qxE 'kbr_[0-9a-f]{64}' "$work/token" || fail "role-token printed no token"
[ "$(wc -l <"$work/token")" -eq 1 ] || fail "role-token printed more than the token"
[ "$(docker exec "$name" stat -c '%a %u' /data/access.db)" = "600 $uid" ] || fail "access.db is not the board's own"
if docker exec "$name" keelboard owner-key >"$work/key" 2>&1; then fail "owner-key ran without a terminal"; fi
if docker exec -t "$name" keelboard owner-key --copy >"$work/key" 2>&1; then fail "owner-key --copy ran on a terminal"; fi
docker exec -t "$name" keelboard owner-key >"$work/key" || fail "owner-key failed on a terminal"
grep -qE '^kbo_[0-9a-f]{64}' "$work/key" || fail "owner-key showed no key"
sign_in
sed 's/^/Authorization: Bearer /' "$work/token" >"$work/role"
[ "$(status -H "@$work/signed-in" "http://127.0.0.1:$port/api/board")" = 200 ] || fail "the owner can't read the board"
[ "$(status -H "@$work/role" "http://127.0.0.1:$port/api/board")" = 403 ] || fail "a role token reads the owner's board"
# "An ask with pictures" of docs/http.md, as a draft, and its file read back.
printf '\211PNG\r\n\032\n\0' >"$work/shot.png"
{
  echo '{"id":"smoke-files","ask":{"title":"t","question":"q","status":"draft","files":[{"name":"n","url":"upload:0"}]},"uploads":[{"type":"image/png","size":'"$(wc -c <"$work/shot.png")"'}]}'
  cat "$work/shot.png"
} | curl -fsS -H "@$work/role" -H 'Content-Type: application/vnd.keelboard.push' --data-binary @- \
  "http://127.0.0.1:$port/api/agent/push" >/dev/null || fail "a push with a file is refused"
curl -fsS -H "@$work/role" "http://127.0.0.1:$port/api/agent/mine?id=smoke-files" >"$work/reply"
file="$(sed -E 's|.*/_blob/([0-9a-f]{32}).*|\1|' "$work/reply")"
curl -fsS -H "@$work/role" "http://127.0.0.1:$port/api/agent/mine?id=smoke-files&file=$file" | cmp - "$work/shot.png" \
  || fail "the pushed file differs"
docker exec "$name" keelboard revoke engineering
[ -z "$(docker exec "$name" keelboard roles)" ] || fail "a revoked role is still listed"
stop_clean

volume="$name-restored"
docker run --rm --read-only -v "$volume:/data" -v "$work/board.keelboard:/board.keelboard:ro" \
  "$image" import /board.keelboard
has_no_keys
opens_to_a_new_key
stop_clean
same_as_seeded

# "Back up and restore" of docs/run.md: what the board made by itself, from its volume and from a folder of the
# host, which the container's user can write on Linux only if everybody can.
volume="$name-backup"
docker run --rm -v "$name-seeded:/old:ro" --entrypoint ls "$image" /old/backups | grep -qx "$backup" || fail "no $backup"
docker run --rm --read-only -v "$volume:/data" -v "$name-seeded:/old:ro" "$image" import "/old/backups/$backup"
has_no_keys
mkdir -m 777 "$work/backups"
opens_to_a_new_key -v "$work/backups:/backups" -e KEELBOARD_BACKUP_DIR=/backups
backup="$(own_backup)"
stop_clean
same_as_seeded
[ -f "$work/backups/$backup" ] || fail "$backup is not in the mounted folder"
volume="$name-folder"
docker run --rm --read-only -v "$volume:/data" -v "$work/backups:/old:ro" "$image" import "/old/$backup"
has_no_keys
opens_to_a_new_key
stop_clean
same_as_seeded

runs_without_backup 'is it mounted' missing -e KEELBOARD_BACKUP_DIR=/backups
runs_without_backup 'full' full -e KEELBOARD_BACKUP_DIR=/small --tmpfs "/small:size=16k,uid=$uid,mode=700"
echo "smoke: ok (uid $uid, read-only root, clean stop, same store reopened, export and import on a fresh volume, own backups restored, a full and a missing target, keys, sign-in, a push with a file, two doors)"
