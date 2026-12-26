#!/bin/sh
# Brings the owner's own board up to date: the one for all projects, without Docker (docs/run.md, By hand).
# If anything goes wrong, the old program goes on with the data as they were, keys too.
#
#   upgrade_board.sh <new program, its whole path> <issue>
#
# HOME decides whose board it is. TRY_PORT is a free port for the copy, 18990 if it isn't set.
set -eu
unset KEELBOARD_URL KEELBOARD_TOKEN KEELBOARD_TOKEN_FILE KEELBOARD_ROLE_NAME KEELBOARD_DATA_DIR

new=$1
name="before-$2"
program="$HOME/.local/bin/keelboard"
data="$HOME/.keelboard/_board/data"
backups="$HOME/keelboard-backups"
trial=$(mktemp -d)
swapped=

say() { echo "upgrade: $1"; }

# The counts of the whole board, of all its projects, without the line that names the folders.
counts() { sed -n '/^asks: /p' "$1"; }

back() {
    code=$?
    trap - EXIT
    HOME="$trial" "$new" stop >/dev/null 2>&1 || true
    if [ "$code" != 0 ] && [ -n "$swapped" ]; then
        "$program" stop >/dev/null 2>&1 || true
        mv -f "$program.$name" "$program"
        mv "$data" "$data.failed-$2"
        mv "$data.$name" "$data"
        "$program" start && say "FAILED. The old program runs again with the data from before. What the new one left is in $data.failed-$2"
    elif [ "$code" != 0 ]; then
        "$program" start >/dev/null 2>&1 || true
        say "FAILED before the swap. Nothing was changed"
    fi
    rm -rf "$trial"
    exit "$code"
}

[ -d "$data" ] || { say "no board at $data"; exit 1; }
[ ! -e "$data.$name" ] && [ ! -e "$backups/$name.keelboard" ] || { say "$name is there already"; exit 1; }
"$new" --version >/dev/null
mkdir -p "$backups"
cd "$HOME" # `start` puts the project of the folder it is called in on the board; this is none
trap 'back "$@"' EXIT
trap 'exit 1' HUP INT TERM

# On a copy, in a home of its own: nothing here reaches the owner's board.
"$program" export "$backups/$name.keelboard" >"$trial/before"
chmod 600 "$backups/$name.keelboard"
(cd "$trial" && HOME="$trial" "$new" board --import "$backups/$name.keelboard" "KEELBOARD_PORT=${TRY_PORT:-18990}") >"$trial/said" 2>&1 || { cat "$trial/said"; exit 1; }
HOME="$trial" "$new" export "$trial/copy.keelboard" >"$trial/after"
[ "$(counts "$trial/before")" = "$(counts "$trial/after")" ] || { say "the copy isn't the same"; exit 1; }
HOME="$trial" "$new" stop >/dev/null
say "the copy has all: $(counts "$trial/after")"

# Stopped from here on, so nobody writes until it is either new or old again.
"$program" stop >/dev/null
cp -Rp "$data" "$data.$name"
"$program" export "$trial/last.keelboard" >"$trial/before"
cp -p "$program" "$program.$name"
swapped=yes
cp "$new" "$program.new" && chmod 755 "$program.new" && mv -f "$program.new" "$program"
"$program" start
"$program" export "$trial/new.keelboard" >"$trial/after"
[ "$(counts "$trial/before")" = "$(counts "$trial/after")" ] || { say "the counts differ: $(counts "$trial/before") and $(counts "$trial/after")"; exit 1; }
swapped=
say "done: $(counts "$trial/after")"
say "to be deleted with the next upgrade: $program.$name and $data.$name"
