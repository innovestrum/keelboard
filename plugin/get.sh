#!/bin/sh
# Gets the ready-made keelboard program for this computer and the licence texts of what is in it, starts the program
# once and puts both in place (ADR-0023). Which ones stands beside this script, in program.txt: one version, and the
# SHA-256 of each file. Any other is refused, wherever it comes from. A program that is there already goes on running,
# and stays if anything fails.
#
#   sh get.sh [--if-none] [<folder>]        ~/.local/bin if there is none
#
# --if-none: a program that somebody else puts there meanwhile stays.
#
# KEELBOARD_DOWNLOAD_URL names a mirror of that release. HTTPS only.
set -eu

tmp=

# <why> [<exit code>]
stop() {
    echo "keelboard: $1. No program was changed." >&2
    exit "${2:-1}"
}

# Exit code 3: another try doesn't help.
stop_and_build() {
    echo "You can build it on this computer, with Rust (https://rustup.rs) and a C compiler. It is in ~/.local/bin then:
  cargo install --git https://github.com/innovestrum/keelboard --tag v$version --locked --root ~/.local" >&2
    stop "$1" 3
}

# What program.txt has beside this name.
beside() {
    awk -v name="$1" '!/^#/ && $2 == name { print $1 }' "$named"
}

# <name> <where to>. curl refuses anything but HTTPS, after a redirect too. Its exit code isn't enough: 8.14.1, which
# macOS 27 has, calls a failure that it doesn't retry a success (https://curl.se/bug/?i=17554).
fetch() {
    expected=$(beside "$1")
    [ -n "$expected" ] || stop "$named has no checksum for $1"
    failed=
    status=$(curl --proto '=https' --tlsv1.2 -fsSL --retry 3 --connect-timeout 20 --speed-limit 1000 --speed-time 30 \
        --max-time 500 --retry-max-time 500 -w '\n%{http_code}' -o "$2" "$url/$1") || failed=yes
    case "${status##*[!0-9]}$failed" in
    200) ;;
    404*) stop_and_build "there is no $1 at $url" ;;
    *) stop "$url/$1 did not download" ;;
    esac
    [ "$(sha256 "$2")" = "$expected" ] ||
        stop "$1 from $url is not the one of keelboard $version. If a second try says so too, don't use it, and report it"
}

sha256() {
    if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi <"$1" | cut -d ' ' -f 1
}

main() {
    if_none=
    [ "${1:-}" != --if-none ] || { if_none=yes && shift; }
    command -v curl >/dev/null || stop "this needs curl, and there is none"
    named="$(dirname "$0")/program.txt"
    version=$(beside version 2>/dev/null) || version=
    [ -n "$version" ] || stop "$named is missing or names no version, so nothing says which program is the right one"
    url="${KEELBOARD_DOWNLOAD_URL:-https://github.com/innovestrum/keelboard/releases/download/v$version}"
    system=$(uname -s)
    machine=$(uname -m)
    # In a shell under Rosetta, uname says x86_64 on Apple silicon.
    if [ "$system" = Darwin ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then machine=arm64; fi
    file="keelboard-$system-$machine"
    case "$file" in
    keelboard-Darwin-arm64 | keelboard-Darwin-x86_64 | keelboard-Linux-x86_64 | keelboard-Linux-aarch64) ;;
    *) stop_and_build "there is no ready-made program for $system on $machine" ;;
    esac

    dir="${1:-$HOME/.local/bin}"
    mkdir -p "$dir" || stop "the folder $dir could not be made"
    dir=$(cd "$dir" && pwd)
    program="$dir/keelboard"
    licences="$dir/keelboard-LICENSES.txt"
    [ ! -d "$program" ] || stop "$program is a folder"
    [ ! -d "$licences" ] || stop "$licences is a folder"
    trap '[ -z "$tmp" ] || rm -rf "$tmp"' EXIT
    trap 'exit 1' HUP INT TERM
    # In the same folder: a rename replaces the program at once, and the one that runs keeps its own file.
    tmp=$(mktemp -d "$dir/.keelboard.XXXXXX") || stop "nothing can be written into $dir"
    fetch "$file" "$tmp/program"
    fetch LICENSES.txt "$tmp/licences"
    chmod 755 "$tmp/program"
    chmod 644 "$tmp/licences"
    started=$("$tmp/program" --version) || stop "$file was fetched, but does not start here"
    [ "$started" = "keelboard $version" ] || stop "$file says that it is $started, and not keelboard $version"

    replaced=
    [ ! -e "$program" ] || replaced=yes
    if [ -n "$if_none" ] && [ -n "$replaced" ]; then stop "$program is there by now"; fi
    # The texts first, so that no new program is ever without them.
    mv -f "$tmp/licences" "$licences" || stop "$licences could not be replaced"
    mv -f "$tmp/program" "$program" || stop "$program could not be replaced. Only the licence texts beside it are new"
    echo "$started is in $program"
    echo "The licences of what is in it are in $licences"
    [ -z "$replaced" ] || echo "What runs already, a board or a session, keeps the old one until it is started again."
    found=$(command -v keelboard || true)
    case "$found" in
    "$program") ;;
    "") printf '%s\n' "This terminal doesn't find it yet. Add this line to ~/.zshrc or ~/.bashrc, and open a new one. A desktop app has to be opened again too:" \
        "  export PATH=\"$dir:\$PATH\"" ;;
    *) echo "This terminal starts another one first: $found" ;;
    esac
}

# The last line, so that half a script does nothing.
main "$@"
