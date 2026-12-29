#!/bin/sh
# There is no program on this computer that the plugin can use. Tells the user how to install it (ADR-0033), and that is
# all: it fetches nothing and starts nothing. run.sh calls it.
#   first-start.sh        when a session opens: a line in the chat, one time
#   first-start.sh pane   for the pane beside the chat (hooks/no-program.js), in each session: what it needs to say it
set -u

# With nobody there to read it: the rule of `is_attended` in src/config/client.rs.
case "${CLAUDE_CODE_SESSION_ATTENDED:-}:${CLAUDE_CODE_ENTRYPOINT:-}" in 0:* | :sdk*) exit 0 ;; esac
# In the cloud nobody could open the board.
[ "${CLAUDE_CODE_REMOTE:-}" != true ] || exit 0

kind=none
why="its program isn't on this computer yet"
how="To install it, run this"
for old in "$(command -v keelboard)" "$HOME/.local/bin/keelboard"; do
    if [ -e "$old" ] || [ -L "$old" ]; then
        kind=old
        why="$old is too old for this plugin, or doesn't start"
        break
    fi
    old=
done
# The line would replace the program of a board that runs here, and nobody would have tried the new one on its data.
own="$HOME/.local/bin/keelboard"
has_board=false
if [ -d "$HOME/.keelboard/_board/data" ] && [ -f "$own" ] && [ ! -L "$own" ]; then
    has_board=true
    how="You have a board already: /keelboard:settings tries a newer program on it first. Without that trial, run this"
fi
# Only shown. It stands in a file of its own, so that no script has it.
line=$(cat "${0%/*}/install.txt") || exit 0

# <text>, as it can stand in JSON.
safe() {
    printf '%s' "$1" | LC_ALL=C tr -d '[:cntrl:]' | LC_ALL=C sed 's/[\\"]/\\&/g'
}

if [ "${1:-}" = pane ]; then
    # A session in the background has no pane that anybody sees, and the owner can have turned it off here.
    [ -z "${CLAUDE_JOB_DIR:-}" ] && [ "${KEELBOARD_PANE:-}" != off ] || exit 0
    # The README, whose address is in the manifest already.
    page=$(sed -nE 's/.*"homepage": *"([^"#]*).*/\1/p' "${0%/*}/.claude-plugin/plugin.json")
    printf '{"missing":{"line":"%s","page":"%s#install-the-program","old":"%s","hasBoard":%s}}\n' \
        "$(safe "$line")" "$(safe "$page")" "$(safe "$old")" "$has_board"
    exit 0
fi

data="${CLAUDE_PLUGIN_DATA:-}"
[ -n "$data" ] || exit 0
mkdir -p "$data" 2>/dev/null
# Of several sessions the shell lets one make the file. In a subshell: dash ends when `:` can't write.
(set -C && : >"$data/told-$kind") 2>/dev/null || exit 0

printf '{"systemMessage":"keelboard: %s, so questions are in the chat only. %s in a terminal, then open a new session:\\n%s"}\n' \
    "$(safe "$why")" "$how" "$(safe "$line")"
