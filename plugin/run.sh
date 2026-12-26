#!/bin/sh
# Starts the keelboard program for the plugin's hooks and its MCP server (ADR-0018, ADR-0022):
#   run.sh hook <name> [...]    run.sh mcp
#
# Every session of every project comes here, so without the program it does nothing and shows no error.

# A desktop app may not know the folder that get.sh puts it into.
PATH="$PATH:$HOME/.local/bin"
export PATH KEELBOARD_PROJECT_DIR="$CLAUDE_PROJECT_DIR"

# With `exec`: a shell in between would keep the program from noticing the end of Claude Code.
if [ "$1" = hook ]; then
    # One that doesn't know the hook would end with 2, and Claude Code would refuse the question.
    case "$(keelboard hook --help 2>/dev/null)" in
    *"hook $2"*) exec keelboard "$@" ;;
    esac
    echo "keelboard: no program here that knows the hook $2" >&2
    exit 0
fi

command -v keelboard >/dev/null && exec keelboard "$@"

# A server without tools. Claude Code would mark one that ends at once as failed.
while read -r line; do
    id=$(printf '%s' "$line" | sed -nE 's/.*"id" *: *([0-9]+|"[^"\\]*").*/\1/p')
    case "$line" in
    *'"initialize"'*) result='{"protocolVersion":"2025-06-18","capabilities":{},"serverInfo":{"name":"keelboard","version":"0"}}' ;;
    *) result='{"tools":[]}' ;;
    esac
    [ -z "$id" ] || printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$result"
done
