# Setup, once per computer

**Owner's yes** = ask in chat before the step; one question can cover both. The board is on their computer, not in a container ([ADR-0025](../../../docs/decisions/0025-one-board-for-all-projects.md)).

1. **Owner's yes (installs a program, starts the board).** Without a program, in the primary checkout on `main`: `cargo install --path . --locked --root ~/.local`, where the plugin looks too; `~/.local/bin` belongs in the session's `PATH`. One that is there is replaced only by `keelboard upgrade` (`docs/run.md`, Upgrade). Then `keelboard start` in the primary checkout prints the board's address.
2. **Owner's yes (changes their Claude settings).** The role, or asks go up under the project's name. In `.claude/settings.local.json` of the primary checkout, which git ignores:

   ```json
   { "env": { "KEELBOARD_ROLE_NAME": "engineering" } }
   ```

   A `KEELBOARD_TOKEN_FILE` from before goes on working: leave it, and set no name beside it. Then a new session; until then, put `KEELBOARD_ROLE_NAME=engineering` before each command.
3. **Check:** `keelboard doctor` has no `MEND`, and `keelboard mine` prints `{"asks":[…]}`.

No key is part of this. The owner's own, for other devices, they make in their own terminal (`docs/run.md`, Keys).
