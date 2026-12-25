# Setup, once per computer

The board runs already (`docs/run.md`, Container). **Owner's yes** = ask in chat before the step; one question can cover all three.

1. **Owner's yes (installs a program).** In the primary checkout on `main`: `cargo install --path . --locked`. It needs Rust, and `~/.cargo/bin` in the session's `PATH`. The same again after an upgrade of the board that brings `unknown_call` or a new option.
2. **Owner's yes (makes a key; an earlier token of this role stops working at once).** The token goes straight into a file outside the repo, never onto the screen:

   ```sh
   mkdir -p -m 700 ~/.config/keelboard
   (umask 077 && docker exec keelboard keelboard role-token engineering > ~/.config/keelboard/engineering.new) &&
     mv ~/.config/keelboard/engineering.new ~/.config/keelboard/engineering.token
   ```

   No `-t`, or the file gets a carriage return.
3. **Owner's yes (changes their Claude settings).** In `.claude/settings.local.json` of the primary checkout, which git ignores. The path is absolute: nothing expands `~` there.

   ```json
   { "env": { "KEELBOARD_TOKEN_FILE": "/<home>/.config/keelboard/engineering.token" } }
   ```

   Then a new session. Until then, put `KEELBOARD_TOKEN_FILE=…` before each command.
4. **Check:** `keelboard mine` prints `{"asks":[…]}`.

The owner's own key isn't part of this: they make it in their own terminal (`docs/run.md`, Keys).
