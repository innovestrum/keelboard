#!/bin/sh
# Starts the keelboard program for the plugin's hooks and its MCP server (ADR-0018, ADR-0025):
#   run.sh hook <name> [...]    run.sh mcp    run.sh doctor
#
# Every session of every project comes here, so without the program it shows no error, and only the start of a
# session and the pane beside the chat do something: what first-start.sh beside this has for them.

export KEELBOARD_PROJECT_DIR="$CLAUDE_PROJECT_DIR"
# The program can be newer than the plugin. This one has the hook `answers`, so an agent needs no wait of its own.
export KEELBOARD_PLUGIN_WAITS=1

# The one on the PATH, or where it is installed, which a desktop app may not know. An older one is passed over:
# it doesn't know which board a project is on, and would ask on whatever board it finds.
for program in keelboard "$HOME/.local/bin/keelboard"; do
    case "$("$program" hook --help 2>/dev/null)" in
    # With `exec`: a shell in between would keep the program from noticing the end of Claude Code.
    *"hook start-board"*)
        # For the skill `settings`: Claude Code doesn't show one whose command fails, as `doctor` does at a fault.
        [ "$1" != doctor ] || { "$program" doctor; exit 0; }
        exec "$program" "$@"
        ;;
    esac
done

if [ "$1" = doctor ]; then
    echo "no program that this plugin can use"
    for old in "$(command -v keelboard)" "$HOME/.local/bin/keelboard"; do
        if [ -e "$old" ] || [ -L "$old" ]; then echo "an older one, or one that doesn't start: $old"; fi
    done
    exit 0
fi

if [ "$1" = hook ]; then
    echo "keelboard: no program here that knows the hook $2" >&2
    case "$2" in
    start-board) sh "${0%/*}/first-start.sh" ;;
    pane) sh "${0%/*}/first-start.sh" pane ;;
    esac
    exit 0
fi

# A server without tools. Claude Code would mark one that ends at once as failed.
while read -r line; do
    id=$(printf '%s' "$line" | sed -nE 's/.*"id" *: *([0-9]+|"[^"\\]*").*/\1/p')
    case "$line" in
    *'"initialize"'*) result='{"protocolVersion":"2025-06-18","capabilities":{},"serverInfo":{"name":"keelboard","version":"0"}}' ;;
    *) result='{"tools":[]}' ;;
    esac
    [ -z "$id" ] || printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$result"
done
