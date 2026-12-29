#!/bin/sh
# The first start on a computer (ADR-0023): gets the missing program with get.sh and starts the board.
#   first-start.sh        run.sh calls it when a session opens and no program here knows the hooks. It ends at once
#                         and works on in the background, also after the end of the session
#   first-start.sh say    before each message of the user: shows them what came of it, one time
#   first-start.sh pane   nothing: the program comes by itself, so the pane beside the chat has no step to show
set -u

[ "${1:-}" != pane ] || exit 0

# With nobody there to have read what the plugin does: the rule of `is_attended` in src/config/client.rs.
case "${CLAUDE_CODE_SESSION_ATTENDED:-}:${CLAUDE_CODE_ENTRYPOINT:-}" in 0:* | :sdk*) exit 0 ;; esac
# In the cloud nobody could open the board.
[ "${CLAUDE_CODE_REMOTE:-}" != true ] || exit 0
data="${CLAUDE_PLUGIN_DATA:-}"
[ -n "$data" ] || exit 0

if [ "${1:-}" = say ]; then
    [ -e "$data/news" ] || exit 0
    # Of several sessions the rename lets one have it.
    mv "$data/news" "$data/news.$$" 2>/dev/null && cat "$data/news.$$" && rm "$data/news.$$"
    exit 0
fi

own="$HOME/.local/bin/keelboard"

# <JSON>, for `say`.
leave() {
    printf '%s\n' "$1" >"$data/news.new" && mv "$data/news.new" "$data/news"
}

# <why there is no board>. The same again isn't said again, or it would be there in every session.
trouble() {
    text=$(printf '%s' "$1" | LC_ALL=C tr -d '[:cntrl:]' | LC_ALL=C sed 's/[\\"]/\\&/g')
    [ "$text" != "$(cat "$data/trouble" 2>/dev/null)" ] || return 0
    leave "{\"systemMessage\":\"keelboard: $text\"}" && printf '%s' "$text" >"$data/trouble"
}

get_and_start() {
    for old in "$(command -v keelboard)" "$own"; do
        if [ -e "$old" ] || [ -L "$old" ]; then
            trouble "$old is too old for this plugin, or doesn't start, so questions are in the chat only. /keelboard:settings looks after it"
            return
        fi
    done
    # A project can bring variables along. This one would name another place.
    unset KEELBOARD_DOWNLOAD_URL
    echo "Fetching the program, since $(date)"
    sh "${0%/*}/get.sh" --if-none
    case $? in
    0) ;;
    3)
        trouble "there is no ready-made program for this computer yet, so questions are in the chat only. /keelboard:settings can build it here, with Rust"
        return
        ;;
    *)
        # It came in another way meanwhile, and the next session starts the board.
        [ ! -e "$own" ] || return
        # Its last line, up to the end of the first sentence.
        why=$(tail -n 1 "$data/log" | sed 's/^keelboard: //; s/\. .*//')
        trouble "the program could not be fetched, so questions are in the chat only. The reason: $why. It tries again by itself, in an hour at the earliest"
        return
        ;;
    esac
    rm -f "$data/trouble"
    got="fetched its program into ~/.local/bin, the licences beside it"
    said=$("$own" hook start-board)
    case "$said" in
    '{"systemMessage":"keelboard: '*) leave "$(printf '%s' "$said" | sed "s|keelboard: |&$got; |")" ;;
    *)
        # Nothing to say here. The session names a board of its own choice, and then nothing is started for it.
        if [ -n "${KEELBOARD_URL:-}${KEELBOARD_TOKEN:-}${KEELBOARD_TOKEN_FILE:-}" ]; then
            leave "{\"systemMessage\":\"keelboard: $got\"}"
        # Or there was a board before, or this folder is on none. The one for all projects has to run all the same, for
        # the other sessions: from the home folder it is that one.
        elif board=$(cd "$HOME" && "$own" start); then
            url=$(printf '%s\n' "$board" | sed -n 's/^board: *//p')
            leave "{\"systemMessage\":\"keelboard: $got${url:+; the board for all your projects is at $url}\"}"
        else
            trouble "$got; the board didn't start, so questions are in the chat only. /keelboard:settings looks after it"
        fi
        ;;
    esac
}

# One try an hour for all sessions: whoever makes the file `turn` looks whether the last try is old enough, and turns
# the file into the sign of a new one. The shell makes it, since the mkdir of Ubuntu 26.04 lets two win. In a subshell:
# dash ends when `:` can't write.
mkdir -p "$data"
turn="$data/turn"
tried="$data/tried"
# Left by one that was killed right here.
[ -z "$(find "$turn" -prune -mmin +60 2>/dev/null)" ] || rm -f "$turn"
(set -C && : >"$turn") 2>/dev/null || exit 0
if [ -n "$(find "$tried" -prune ! -mmin +60 2>/dev/null)" ]; then
    rm -f "$turn"
    exit 0
fi
# Versions before left a folder, and mv would put the file into it.
[ ! -d "$tried" ] || rmdir "$tried"
mv -f "$turn" "$tried" || exit 0
(
    # With `exec`: dash, the sh of Debian and Ubuntu, would keep the hook's output open beside it, and the session
    # would wait for the end of the download.
    exec </dev/null >"$data/log" 2>&1
    get_and_start
) &
