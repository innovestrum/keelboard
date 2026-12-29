#!/bin/sh
# There is no program on this computer that the plugin can use. Tells the user once how to install it (ADR-0033), and
# that is all: it fetches nothing and starts nothing. run.sh calls it when a session opens.
set -u

# With nobody there to read it: the rule of `is_attended` in src/config/client.rs.
case "${CLAUDE_CODE_SESSION_ATTENDED:-}:${CLAUDE_CODE_ENTRYPOINT:-}" in 0:* | :sdk*) exit 0 ;; esac
# In the cloud nobody could open the board.
[ "${CLAUDE_CODE_REMOTE:-}" != true ] || exit 0
data="${CLAUDE_PLUGIN_DATA:-}"
[ -n "$data" ] || exit 0

kind=none
why="its program isn't on this computer yet"
how="To install it, run this"
for old in "$(command -v keelboard)" "$HOME/.local/bin/keelboard"; do
    if [ -e "$old" ] || [ -L "$old" ]; then
        kind=old
        why="$old is too old for this plugin, or doesn't start"
        break
    fi
done
# The line would replace the program of a board that runs here, and nobody would have tried the new one on its data.
own="$HOME/.local/bin/keelboard"
if [ -d "$HOME/.keelboard/_board/data" ] && [ -f "$own" ] && [ ! -L "$own" ]; then
    how="You have a board already: /keelboard:settings tries a newer program on it first. Without that trial, run this"
fi
# Only shown. It stands in a file of its own, so that no script has it.
line=$(cat "${0%/*}/install.txt") || exit 0

mkdir -p "$data" 2>/dev/null
# Of several sessions the shell lets one make the file. In a subshell: dash ends when `:` can't write.
(set -C && : >"$data/told-$kind") 2>/dev/null || exit 0

# <text>, as it can stand in JSON.
safe() {
    printf '%s' "$1" | LC_ALL=C tr -d '[:cntrl:]' | LC_ALL=C sed 's/[\\"]/\\&/g'
}
printf '{"systemMessage":"keelboard: %s, so questions are in the chat only. %s in a terminal, then open a new session:\\n%s"}\n' \
    "$(safe "$why")" "$how" "$(safe "$line")"
