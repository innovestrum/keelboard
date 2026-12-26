---
name: setup
description: Connect this project to keelboard, the user's own board for Claude's questions
disable-model-invocation: true
allowed-tools: Bash(docker ps *) Bash(command -v cargo) Bash(curl -fsIL https://github.com/innovestrum/keelboard/releases/latest/download/SHA256SUMS) Bash(keelboard doctor) Bash(keelboard mine *) Bash(keelboard push what-to-ask *) Bash(keelboard inbox *) Bash(keelboard settle what-to-ask *) Bash(~/.local/bin/keelboard doctor) Bash(~/.local/bin/keelboard mine *) Bash(~/.local/bin/keelboard push what-to-ask *) Bash(~/.local/bin/keelboard inbox *) Bash(~/.local/bin/keelboard settle what-to-ask *)
---

The user wants a keelboard board for this project: a page on their own computer where your questions wait for them. When you are done, the board runs, the project is connected, and they have answered a first question on it. Speak their language, in plain words, and spare them the commands.

**Never, whatever happens:**
- install, start or change anything before the yes of step 2;
- open the board to a network, or point a tunnel at its door on this computer, which asks for no key. Other devices get a second door, step 5;
- make, read or ask for a key;
- answer a question on the board, not even for a test;
- work around a failure that isn't named here. Say what happened, and stop.

## 1. Look, and change nothing

In the project's folder run `keelboard doctor`, and if there is no such command, `~/.local/bin/keelboard doctor`. The one that runs is the program: write it so wherever `keelboard` stands below. If neither does, there is none yet, and after step 3 it is `~/.local/bin/keelboard`. Then `docker ps --filter name=keelboard`; without Docker there is nothing to see there. And look for the project's rules for agents: `CLAUDE.md`, or `AGENTS.md`. If it has neither, `CLAUDE.md` will be new.

- **Connected already:** say so, with what `doctor` says. Offer what fits: mend what it names, open the board to other devices (step 5), or a newer program (step 3, then `keelboard stop` and `keelboard start`). Do only what they choose.
- **`doctor` is an unknown command,** or `connect` is: the program is an old one. Step 3 brings a new one; say so in step 2. If the old one stays first on the `PATH`, such as in `~/.cargo/bin`, use `~/.local/bin/keelboard` below, as the plugin does, and offer to remove the old one: `cargo uninstall keelboard`.
- **No program yet:** see whether there is one to download, `curl -fsIL https://github.com/innovestrum/keelboard/releases/latest/download/SHA256SUMS`. If not, no ready-made one is published. It can be built here with Rust and a C compiler, if `command -v cargo` finds one: then step 2 says so, a minute or two, in place of the download. Without Rust tell the user now, name https://rustup.rs, and stop: they can type `/keelboard:setup` again later.
- **A board in Docker:** if one runs, ask in step 2 whether that board is this project's. If it is, step 4 is `keelboard connect KEELBOARD_URL=http://127.0.0.1:8080`, with its port. If not, leave it alone.

## 2. Say what you will do, and ask once

Say this in a few short lines, without what is there already:

- the program keelboard, one file of about 5 MB, goes into `~/.local/bin`;
- this project gets a board of its own, a page on this computer. Its data is in `~/.keelboard`, and nothing goes to the internet;
- it starts by itself when Claude Code opens in this project;
- one line goes into the project's `CLAUDE.md`, or into the file with rules for agents that it has: which decisions they want to be asked about. They choose that on the board, as the first question. Name the file, and say if it is new.

Then one call of `AskUserQuestion` with both questions:

1. "Shall I set it up?" Yes, or no.
2. "Who opens the board?" **Only this computer** (recommended): no key, nothing to sign in to. **Also my phone or another computer**: those need a key, this computer doesn't.

After a no, stop.

## 3. Get the program

```sh
sh "${CLAUDE_PLUGIN_ROOT}/get.sh"
```

It prints where the program is. What it says about the `PATH` is only for a user who wants to type `keelboard` in a terminal: the plugin finds it without that, and a shell profile is never yours to change unasked.

**To build it instead,** if there is nothing to download and they have said yes to that:

```sh
cargo install --git https://github.com/innovestrum/keelboard --locked --root ~/.local
```

## 4. Connect the project, and check it

In the project's folder. If the user writes Ukrainian or Russian, the page can speak it too: add `KEELBOARD_LANGUAGE=uk` or `KEELBOARD_LANGUAGE=ru`.

```sh
keelboard connect
keelboard doctor
```

`connect` starts the board and prints its address. `doctor` says `ok` or `MEND` for each thing it looked at, and what to do.

- **`door` has to say "closed to your network".** At "OPEN TO YOUR NETWORK" stop the board at once and tell the user: `keelboard stop`, or for one in Docker `docker stop` with its name. `doctor` says how it is mended.
- **The board didn't start:** `connect` says why. If another program has the port, take another one: `keelboard connect KEELBOARD_PORT=8090`.

## 5. Other devices, only if they chose that

1. Ask how the other device reaches this computer. **Tailscale** or another tunnel is what you recommend: it is encrypted. In the same Wi-Fi works too, but whoever listens there can read along, the key as well.
2. Give the board its second door, which always asks for a key. Its port is the one of the board's address plus one, and the name is the one under which the other device will open it:

   ```sh
   keelboard connect KEELBOARD_OUTSIDE_PORT=8081 KEELBOARD_ALLOWED_HOSTS=mac.tailnet.ts.net
   ```

   For the Wi-Fi the name is this computer's address there, and `KEELBOARD_BIND=0.0.0.0` goes with it.
3. `keelboard doctor`: `outside door` has to say "asks for a key". Otherwise take the door away again, `keelboard connect KEELBOARD_OUTSIDE_PORT= KEELBOARD_ALLOWED_HOSTS= KEELBOARD_BIND=`, and tell the user.
4. Only now the tunnel, with their yes: `tailscale serve --bg 8081`, this door's port and never the other one.
5. **The key is theirs.** Give them this to do in a terminal of their own, in the project's folder: `keelboard owner-key`, with the program's whole path. It shows the key once, for their password manager. With it they sign in at the new address, on this computer first. "Add a device" there shows a code for the phone.

## 6. The first question

`keelboard mine what-to-ask` says `not_found`, with exit code 3, if it is new. Otherwise it was asked before: `open` or `later`, give them its address and wait; `answered`, go on with what `keelboard inbox` has; `settled`, skip this step.

A new one goes up like this:

```sh
keelboard push what-to-ask "${CLAUDE_SKILL_DIR}/what-to-ask.json"
```

If the user doesn't write English, read that file and push your translation of it, with `-` in place of the file and the JSON on standard input.

The reply has its address in `page`. Give it to the user on a line of its own, and say that they answer there. In the desktop app you can open it beside the chat. Then wait, in the background: `keelboard inbox --wait 8h` ends when they have answered.

**Once they have:** write it as one line into that file, such as "Ask the user about money, releases, what users see, and what is hard to undo: with `AskUserQuestion`, or on keelboard." Only what they said, with their `note`, which can limit the choice. In the language of that file, or theirs if it is new. Then lock the answer, with its `answerVersion`: `keelboard settle what-to-ask --answer 1 --record CLAUDE.md`. Say in the chat that you have it, and show them the line.

## 7. Say how it goes on

- Each question of yours is now in the chat and on the board. They answer in one of the two.
- The board is there when Claude Code is open in this project, and stays when it is closed. After a restart of the computer it comes back with the next session here.
- To stop it: `keelboard stop`. To leave this project without it: `keelboard disconnect`, which keeps the asks. The rest: https://github.com/innovestrum/keelboard/blob/main/docs/run.md
