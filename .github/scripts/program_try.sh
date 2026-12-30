#!/bin/sh
# Tries a built program on this computer or in a bare container (ADR-0023): it says its version, serves a board,
# takes an ask, stops when told to, and has the ask after a new start. It needs a shell and nothing else.
#
#   program_try.sh <program> <version>
set -eu

program=$1
version=$2
dir=$(mktemp -d)
board=
trap '[ -z "$board" ] || kill "$board" 2>/dev/null; rm -rf "$dir"' EXIT

unset KEELBOARD_TOKEN KEELBOARD_TOKEN_FILE KEELBOARD_OUTSIDE_PORT KEELBOARD_ALLOWED_HOSTS KEELBOARD_BACKUP_DIR
export KEELBOARD_PORT="${TRY_PORT:-18765}" KEELBOARD_DATA_DIR="$dir/data" KEELBOARD_ROLE_NAME=try
export KEELBOARD_URL="http://127.0.0.1:$KEELBOARD_PORT"

fail() {
    echo "FAILED: $1" >&2
    exit 1
}

start() {
    "$program" &
    board=$!
    tries=0
    until asks=$("$program" list-asks 2>/dev/null); do
        kill -0 "$board" 2>/dev/null || fail "the board ended by itself"
        tries=$((tries + 1))
        [ "$tries" -lt 20 ] || fail "no reply from the board"
        sleep 1
    done
}

stop() {
    kill -TERM "$board"
    wait "$board" || fail "the board stopped with exit code $?"
    board=
}

said=$("$program" --version)
[ "$said" = "keelboard $version" ] || fail "it says '$said', not $version"
start
"$program" create-or-update-ask try-1 - >/dev/null <<'ASK'
{"title": "Try", "question": "Does it work?", "options": [{"key": "a", "label": "Yes"}, {"key": "b", "label": "No"}]}
ASK
stop
start
case "$asks" in
*try-1*) ;;
*) fail "the ask is gone after a new start: $asks" ;;
esac
stop
echo "ok: $said, $(uname -sm), $(sed -n 's/^PRETTY_NAME=//p' /etc/os-release 2>/dev/null || sw_vers -productVersion)"
