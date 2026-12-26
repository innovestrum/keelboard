#!/bin/sh
# Gets the ready-made keelboard program for this computer, compares its checksum, starts it once and puts it in
# place (ADR-0023). A program that is there already goes on running, and stays if anything fails.
#
#   sh get.sh [<folder>]        ~/.local/bin if there is none
#
# KEELBOARD_DOWNLOAD_URL is the place it comes from, the newest release if it isn't set. HTTPS only.
set -eu

url="${KEELBOARD_DOWNLOAD_URL:-https://github.com/innovestrum/keelboard/releases/latest/download}"
tmp=

stop() {
    echo "keelboard: $1. No program was changed." >&2
    exit 1
}

stop_and_build() {
    echo "You can build it on this computer, with Rust (https://rustup.rs) and a C compiler. It is in ~/.local/bin then:
  cargo install --git https://github.com/innovestrum/keelboard --locked --root ~/.local" >&2
    stop "$1"
}

# <name> <where to>. curl refuses anything but HTTPS, after a redirect too.
fetch() {
    curl --proto '=https' --tlsv1.2 -fsSL --retry 3 --connect-timeout 20 --speed-limit 1000 --speed-time 30 \
        -o "$2" "$url/$1"
}

sha256() {
    if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi <"$1" | cut -d ' ' -f 1
}

main() {
    system=$(uname -s)
    machine=$(uname -m)
    # In a shell under Rosetta, uname says x86_64 on Apple silicon.
    if [ "$system" = Darwin ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then machine=arm64; fi
    file="keelboard-$system-$machine"
    case "$file" in
    keelboard-Darwin-arm64 | keelboard-Darwin-x86_64 | keelboard-Linux-x86_64 | keelboard-Linux-aarch64) ;;
    *) stop_and_build "there is no ready-made program for $system on $machine" ;;
    esac
    command -v curl >/dev/null || stop "this needs curl, and there is none"
    sums=$(fetch SHA256SUMS -) || stop_and_build "there is nothing to download at $url"

    dir="${1:-$HOME/.local/bin}"
    mkdir -p "$dir"
    dir=$(cd "$dir" && pwd)
    program="$dir/keelboard"
    [ ! -d "$program" ] || stop "$program is a folder"
    trap '[ -z "$tmp" ] || rm -f "$tmp"' EXIT
    trap 'exit 1' HUP INT TERM
    # In the same folder: a rename replaces the program at once, and the one that runs keeps its own file.
    tmp=$(mktemp "$dir/.keelboard.XXXXXX")
    fetch "$file" "$tmp" || stop "$url/$file did not download"

    expected=$(printf '%s\n' "$sums" | awk -v file="$file" '$2 == file { print $1 }')
    [ -n "$expected" ] || stop "the checksums at $url don't name $file"
    [ "$(sha256 "$tmp")" = "$expected" ] ||
        stop "$file is not the file its checksum was made for. If a second try says so too, don't use it, and report it"
    chmod 755 "$tmp"
    version=$("$tmp" --version) || stop "$file was fetched, but does not start here"

    replaced=
    [ ! -e "$program" ] || replaced=yes
    mv -f "$tmp" "$program"
    echo "$version is in $program"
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
