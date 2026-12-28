#!/bin/sh
# After a release is public (ADR-0023): gets the program with plugin/get.sh from the place that everybody gets it from,
# into a home folder of its own, and tries it. This get.sh is the one of the release, with the checksums in it. It can't undo a release, it only says at once that something is wrong.
#
#   released_try.sh <number>
#
# TRY_WAIT: seconds between two tries. A new release may take a moment until GitHub hands it out everywhere.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
number=$1
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
program="$home/.local/bin/keelboard"

tries=0
until HOME="$home" sh "$here/../../plugin/get.sh" && [ "$("$program" --version)" = "keelboard $number" ]; do
    tries=$((tries + 1))
    if [ "$tries" -ge 5 ]; then
        echo "::error::Release $number is public, but plugin/get.sh doesn't get it on $(uname -sm)" >&2
        exit 1
    fi
    sleep "${TRY_WAIT:-30}"
done
"$here/program_try.sh" "$program" "$number"
