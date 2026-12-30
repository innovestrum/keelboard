# Setup, once per computer

**Owner's yes** = ask in chat before the step; one question can cover both. The board is on their computer, not in a container ([ADR-0025](../../../docs/decisions/0025-one-board-for-all-projects.md)).

1. **Owner's yes (installs a program, starts the board).** Without a program, in the primary checkout on `main`: `cargo install --path . --locked --root ~/.local`, where the plugin looks too; `~/.local/bin` belongs in the session's `PATH`. One that is there is replaced only by `keelboard upgrade` (`docs/run.md`, Upgrade). Then `keelboard start` in the primary checkout prints the board's address.
2. **No role in the settings.** A `KEELBOARD_ROLE_NAME` or `KEELBOARD_TOKEN_FILE` in `.claude/settings.local.json` hides from the board which session asks: with the owner's yes take it out, then a new session. The role comes with each command ([SKILL.md](SKILL.md#store)).
3. **Check:** `keelboard doctor` has no `MEND`, and `keelboard list-asks --role engineering` prints `{"asks":[…]}`.

No key is part of this. The owner's own, for other devices, they make in their own terminal (`docs/run.md`, Keys).
