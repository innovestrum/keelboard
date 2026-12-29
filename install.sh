#!/bin/sh
# Installs keelboard, for whoever has no file of it yet (ADR-0033): gets plugin/get.sh and plugin/program.txt, which
# names one version and its checksums, and starts get.sh. That fetches the program and refuses any other file.
#
#   curl -fsSL https://github.com/innovestrum/keelboard/raw/main/install.sh|sh
#   curl -fsSL https://github.com/innovestrum/keelboard/raw/main/install.sh|sh -s -- <folder>        not into ~/.local/bin
set -eu

from=https://github.com/innovestrum/keelboard/raw/main/plugin
dir=

stop() {
    echo "keelboard: $1. No program was changed." >&2
    exit 1
}

# An empty script would end well and install nothing.
fetch() {
    { curl --proto '=https' --tlsv1.2 -fsSL --connect-timeout 20 --max-time 60 -o "$dir/$1" "$from/$1" </dev/null &&
        [ -s "$dir/$1" ]; } || stop "$from/$1 did not download"
}

main() {
    command -v curl >/dev/null || stop "this needs curl, and there is none"
    trap '[ -z "$dir" ] || rm -rf "$dir"' EXIT
    trap 'exit 1' HUP INT TERM
    dir=$(mktemp -d) || stop "no temporary folder could be made"
    fetch get.sh
    fetch program.txt
    # Standard input can be the pipe that this script comes through.
    sh "$dir/get.sh" "$@" </dev/null
}

# In braces: if the end didn't arrive, not even `main` without its folder runs.
{ main "$@"; }
