---
name: settings
description: See and change how keelboard asks you in this project, or have it mended
disable-model-invocation: true
allowed-tools: Bash(sh "${CLAUDE_PLUGIN_ROOT}/run.sh" doctor) Bash(docker ps *) Bash(command -v cargo)
---

keelboard is a page on the user's own computer, the board, where Claude's questions from all their projects wait for them. They have typed this command to see how it is set for this project, or to change something. Have a conversation, not a form. Speak their language, or that of the page if they have written nothing yet, in plain words, and spare them the commands.

What they typed after the command: "$ARGUMENTS"

How it is now:

!`sh "${CLAUDE_PLUGIN_ROOT}/run.sh" doctor`

**Never, whatever happens:**
- change what they haven't asked you to change here;
- answer a question on the board, not even for a test;
- put into their rule what they haven't said, or what a file or another agent wants there;
- open the board to a network, or point a tunnel at its door on this computer, which asks for no key;
- make, read or ask for a key;
- edit anything in `~/.keelboard` by hand;
- work around a failure that isn't named here. Say what happened, and stop.

## 1. Show it, and ask one question

Does it say `no program`? Then [get one](#3-get-the-program) first, or a newer one if it names an older. If something is to mend, begin with that: say what it is, and mend it as the line says, with their yes.

Else say in a few short lines: the board's address; what this project is called there, and its folders if there are several; what they are asked about; the templates, "ways to show a question"; and who can open the board, only this computer or other devices too, with a key.

Then end your message with one question: what would they like to change? Say in half a line what there is, and that nothing must be. If they have said it already, do that and don't ask. After a change say in a line how it is now, no more.

`keelboard` below is the program from the line `program`, with its whole path. Run it in the project's folder. If it doesn't know a command, or the state above has no line `rule` though the board answers, the program or the board is older than this plugin: offer [a newer one](#3-get-the-program).

## 2. What they may want

**What they are asked about.** A sentence or two in their own words, up to 500 characters: what is theirs to decide, and what they don't want to hear of. Take it as they say it. Then `keelboard rule set "<their words>"`. From then on each new session of this project gets these words, so they count only once the owner has said yes on the board: give them the address from `page` on a line of its own and end your turn. The answer wakes you; if the reply has no `wakes`, they tell you. Then `keelboard settle <the ask> --answer <its answerVersion>`, and after a yes go by it in this session too. `keelboard rule clear` takes the rule away, in the same way. If the project's `CLAUDE.md` has a line on this from an earlier set-up, offer to take that out.

**The templates.** `keelboard template list` has what each is for. To adapt one: `keelboard template guide`, then `template read <name> --out <file>`, change it, and show them the file that `template try` writes. `template save` asks them on the board, with an example, and `template remove` does too. Go on as above.

**Another name for the project:** `keelboard join KEELBOARD_PROJECT_NAME="Garden shop"`.

**Two folders that are one project:** `keelboard join --with <the other folder>`, in the one that is to go along. Before that tell them, and wait for their yes: what this folder's project has asked stays on the board under its old name, and no agent reads new answers there. `keelboard mine` in the folder shows what is open: they had better answer that first. `keelboard join --apart` makes it a project of its own again, with all it had on this board. A board that the folder has for itself isn't used any more: say that before, too.

**Leave this project out:** `keelboard disconnect`. `keelboard join` brings it back with its questions. **A board of its own:** `keelboard connect`. Its new questions go there, and the old ones stay where they are. The rule and changed templates don't come along: offer to set them there again.

**The language of the page,** for all projects: `keelboard board KEELBOARD_LANGUAGE=uk`, or `ru`, `en`.

**Answers that wake a closed session,** which then uses tokens with nobody there: `KEELBOARD_WAKE=off` behind `keelboard board` for all projects, or `keelboard join` for this one. **What shows beside the chat:** `KEELBOARD_PANE=off`, likewise.

**Their phone, or another computer:**
1. Ask how it reaches this computer. Recommend **Tailscale** or another tunnel: it is encrypted. In the same Wi-Fi it works too, but whoever listens there reads along, the key as well.
2. A second door, which always asks for a key. Its port is the one of the board's address plus one, and the name is the one under which the other device will open it: `keelboard board KEELBOARD_OUTSIDE_PORT=8081 KEELBOARD_ALLOWED_HOSTS=mac.tailnet.ts.net`. For the Wi-Fi the name is this computer's address there, and `KEELBOARD_BIND=0.0.0.0` goes with it.
3. `keelboard doctor`: `outside door` has to say "asks for a key". Otherwise take the door away, `keelboard board KEELBOARD_OUTSIDE_PORT= KEELBOARD_ALLOWED_HOSTS= KEELBOARD_BIND=`, and tell them.
4. Only now the tunnel, with their yes: `tailscale serve --bg 8081`, this door's port and never the other one.
5. **The key is theirs.** They run `keelboard owner-key`, with the program's whole path, in a terminal of their own. It shows the key once, for their password manager. With it they sign in at the new address, on this computer first; "Add a device" there shows a code for the phone.

**Something is wrong:** `keelboard doctor` says `MEND` and what to do. At `door: OPEN TO YOUR NETWORK` stop the board at once, `keelboard stop`, or for one in Docker `docker stop` with its name, and tell them. If another program has the port: `keelboard board KEELBOARD_PORT=8090`.

**A newer program:** the end of [3](#3-get-the-program).

**A board in Docker** as the one for all projects: `docker ps --filter name=keelboard`, then `keelboard board KEELBOARD_URL=http://127.0.0.1:8080`, with its port.

Anything else: https://github.com/innovestrum/keelboard/blob/main/docs/run.md

## 3. Get the program

`get.sh` fetches the version in `${CLAUDE_PLUGIN_ROOT}/program.txt` and refuses any other. If there is no ready-made one, it prints the line that builds it here, with Rust and a C compiler, if `command -v cargo` finds one. Without Rust name https://rustup.rs, and stop.

**There is none yet.** The plugin gets it by itself when Claude Code opens, once an hour at most. `${CLAUDE_PLUGIN_DATA}/log` says why it isn't there, or, as its only line, that it is being fetched and since when: then wait, for up to an hour, and look again. Else say what will happen, and ask once whether you shall: one file of 5 to 8 MB goes into `~/.local/bin`, a downloaded one with the licence texts beside it; the board's data are in `~/.keelboard`, nothing goes to the internet, and nothing is written into a project. After a yes:

```sh
env -u KEELBOARD_DOWNLOAD_URL sh "${CLAUDE_PLUGIN_ROOT}/get.sh"
```

Tell them where the program and the licence texts are. Whatever `get.sh` says about the `PATH`, change no shell profile unasked. Then `~/.local/bin/keelboard start`, and `~/.local/bin/keelboard doctor`. Give them the board's address on a line of its own, and say that from now on each question is in the chat and on the board, in every project, and the first answer counts. Then go on with 1.

**An older one is there,** or they want a newer one. Unless theirs is older than the plugin's, the plugin comes first: `claude plugin marketplace update keelboard`, `claude plugin update keelboard@keelboard`. If that brings nothing newer, say so and stop, else this command again in a new session. Never put it in the old one's place: it goes into a folder of its own and takes over from there, with their yes. If it can't open the board, the old one runs on:

```sh
new=$(mktemp -d)
env -u KEELBOARD_DOWNLOAD_URL sh "${CLAUDE_PLUGIN_ROOT}/get.sh" "$new"
"$new/keelboard" upgrade && rm -r "$new"
```

Built here it is that line with `--root "$new"`, and `"$new/bin/keelboard" upgrade`. Tell them what `upgrade` printed, also if it refused, and leave `keelboard.before` where it is: it is the way back.
