---
name: setup
description: Get keelboard, the user's own board for Claude's questions, running on this computer, or change it
disable-model-invocation: true
allowed-tools: Bash(docker ps *) Bash(command -v cargo) Bash(curl -fsIL https://github.com/innovestrum/keelboard/releases/latest/download/SHA256SUMS) Bash(keelboard doctor) Bash(~/.local/bin/keelboard doctor)
---

The user wants keelboard: a page on their own computer where the questions of Claude wait for them, those of all their projects. This is needed once on a computer. In a project nothing has to be set up: the board starts with Claude Code, and each project is on it by itself. Speak their language, in plain words, and spare them the commands.

**Never, whatever happens:**
- install, start or change anything before the yes of step 2;
- open the board to a network, or point a tunnel at its door on this computer, which asks for no key. Other devices get a second door, step 5;
- make, read or ask for a key;
- answer a question on the board, not even for a test;
- work around a failure that isn't named here. Say what happened, and stop.

## 1. Look, and change nothing

In the project's folder run `keelboard doctor`, and if there is no such command, `~/.local/bin/keelboard doctor`. The one that runs is the program: write it so wherever `keelboard` stands below. If neither does, there is none yet, and after step 3 it is `~/.local/bin/keelboard`. Then `docker ps --filter name=keelboard`; without Docker there is nothing to see there.

- **All is `ok`:** say so, with the board's address. Offer what fits: the language of the page (step 4), other devices (step 5), a newer program (the end of step 3), or to leave this project out, `keelboard disconnect`. Do only what they choose.
- **It names something to mend:** say what, and mend it as it says, with their yes.
- **`doctor` is an unknown command,** or `keelboard --help` has no `keelboard join`: the program is an old one. Step 3 brings a new one; say so in step 2. If the old one stays first on the `PATH`, such as in `~/.cargo/bin`, use `~/.local/bin/keelboard` below, as the plugin does, and offer to remove the old one: `cargo uninstall keelboard`.
- **No program yet:** the plugin tries to get it by itself when Claude Code opens, once an hour at most. `${CLAUDE_PLUGIN_DATA}/log` says why it isn't there, or, as its only line, that it is being fetched and since when: then wait, and look again. After an hour that try is dead: go on here. See whether there is one to download, `curl -fsIL https://github.com/innovestrum/keelboard/releases/latest/download/SHA256SUMS`. If not, no ready-made one is published. It can be built here with Rust and a C compiler, if `command -v cargo` finds one: then step 2 says so, a minute or two, in place of the download. Without Rust tell the user now, name https://rustup.rs, and stop: they can type `/keelboard:setup` again later.
- **A board in Docker:** if one runs and `doctor` doesn't name its address, ask in step 2 whether it is the one for all their projects. If it is, step 4 is `keelboard board KEELBOARD_URL=http://127.0.0.1:8080`, with its port. If not, leave it alone.

## 2. Say what you will do, and ask once

Say this in a few short lines, without what is there already:

- the program keelboard, one file of about 5 MB, goes into `~/.local/bin`, and beside it `keelboard-LICENSES.txt`, the licence texts of what is in it. If it is built here, there is only the program;
- there is one board for all their projects, a page on this computer. Its data is in `~/.keelboard`, and nothing goes to the internet;
- it starts by itself when Claude Code opens in a project. Nothing is written into a project.

Then one call of `AskUserQuestion` with both questions:

1. "Shall I set it up?" Yes, or no.
2. "Who opens the board?" **Only this computer** (recommended): no key, nothing to sign in to. **Also my phone or another computer**: those need a key, this computer doesn't.

After a no, stop.

## 3. Get the program

```sh
sh "${CLAUDE_PLUGIN_ROOT}/get.sh"
```

It prints where the program is, and where the licence texts are: tell the user both. What it says about the `PATH` is only for a user who wants to type `keelboard` in a terminal: the plugin finds it without that, and a shell profile is never yours to change unasked.

**To build it instead,** if there is nothing to download and they have said yes to that:

```sh
cargo install --git https://github.com/innovestrum/keelboard --locked --root ~/.local
```

**A newer one for a board that is there** goes into a folder of its own first, and takes over from there. If it can't open the board, the old one runs on:

```sh
new=$(mktemp -d)
sh "${CLAUDE_PLUGIN_ROOT}/get.sh" "$new"
"$new/keelboard" upgrade && rm -r "$new"
```

Built here it is `cargo install … --root "$new"` and `"$new/bin/keelboard" upgrade`. What get.sh says about the `PATH` doesn't count then. Tell the user what `upgrade` printed, and leave `keelboard.before` where it is: it is the way back. If it doesn't know `upgrade`, or the board is in Docker, stop: https://github.com/innovestrum/keelboard/blob/main/docs/run.md#upgrade

## 4. Start the board, and check it

```sh
keelboard start
keelboard doctor
```

In the project's folder. `start` prints the board's address. If the user writes Ukrainian or Russian, the page can speak it too: `keelboard board KEELBOARD_LANGUAGE=uk`, or `ru`. `doctor` says `ok` or `MEND` for each thing it looked at, and what to do.

- **`door` has to say "closed to your network".** At "OPEN TO YOUR NETWORK" stop the board at once and tell the user: `keelboard stop`, or for one in Docker `docker stop` with its name. `doctor` says how it is mended.
- **The board didn't start:** it says why. If another program has the port, take another one: `keelboard board KEELBOARD_PORT=8090`.

## 5. Other devices, only if they chose that

1. Ask how the other device reaches this computer. **Tailscale** or another tunnel is what you recommend: it is encrypted. In the same Wi-Fi works too, but whoever listens there can read along, the key as well.
2. Give the board its second door, which always asks for a key. Its port is the one of the board's address plus one, and the name is the one under which the other device will open it:

   ```sh
   keelboard board KEELBOARD_OUTSIDE_PORT=8081 KEELBOARD_ALLOWED_HOSTS=mac.tailnet.ts.net
   ```

   For the Wi-Fi the name is this computer's address there, and `KEELBOARD_BIND=0.0.0.0` goes with it.
3. `keelboard doctor`: `outside door` has to say "asks for a key". Otherwise take the door away again, `keelboard board KEELBOARD_OUTSIDE_PORT= KEELBOARD_ALLOWED_HOSTS= KEELBOARD_BIND=`, and tell the user.
4. Only now the tunnel, with their yes: `tailscale serve --bg 8081`, this door's port and never the other one.
5. **The key is theirs.** Give them this to do in a terminal of their own: `keelboard owner-key`, with the program's whole path. It shows the key once, for their password manager. With it they sign in at the new address, on this computer first. "Add a device" there shows a code for the phone.

## 6. Say how it goes on

Give them the board's address on a line of its own. Then, in a few lines:

- From now on each question of yours is in the chat and on the board, in every project. They answer in one of the two.
- The board is there when Claude Code is open, and stays when it is closed. After a restart of the computer it comes back with the next session.
- A project that should not be on it: `keelboard disconnect` in its folder. The rest: https://github.com/innovestrum/keelboard/blob/main/docs/run.md

Then ask them something with `AskUserQuestion`, so that they see it: which questions they want to get from you. The options are the important ones, that is money, releases, what users see and what is hard to undo (recommended); only what can't be undone; every choice between two ways. If they want it remembered, offer to write their answer as one line into the project's `CLAUDE.md`, and do it only after a yes.
