# Setup, once per computer

The board runs already (`docs/run.md`, By hand). **Owner's yes** = ask in chat before the step; one question can cover both.

1. **Owner's yes (installs a program).** In the primary checkout on `main`: `cargo install --path . --locked --root ~/.local`, where the plugin looks too. It needs Rust, and `~/.local/bin` in the session's `PATH`. After that it comes with each upgrade of their board, which needs no new yes (`update-issue-status`).
2. **Owner's yes (changes their Claude settings).** In `.claude/settings.local.json` of the primary checkout, which git ignores:

   ```json
   { "env": { "KEELBOARD_ROLE_NAME": "engineering" } }
   ```

   A `KEELBOARD_TOKEN_FILE` from before goes on working: leave it, and set no name beside it.

   Then a new session. Until then, put `KEELBOARD_ROLE_NAME=engineering` before each command.
3. **Check:** `keelboard mine` prints `{"asks":[…]}`.

No key is part of this. The owner's own, for other devices, they make in their own terminal (`docs/run.md`, Keys).
