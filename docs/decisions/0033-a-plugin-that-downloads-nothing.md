# 0033: A plugin for Claude's directory that downloads nothing

- Status: Accepted (owner, 2026-12-29, on the board, q323-1, [recorded](https://github.com/innovestrum/keelboard/issues/323#issuecomment-8187525318))
- Issue: #323, part of #247. The owner, asked whether to prepare a plugin for the directory that doesn't download the program, so that a person installs it with one command: "well, try it" (voice call, 2026-12-29)
- Builds on: [0018](0018-claude-code-plugin.md), [0022](0022-set-up-with-the-plugin.md), [0023](0023-ready-made-programs.md). Changes nothing for whoever has the plugin of our marketplace
- Changed on 2026-12-29 (#328, the owner's words are in [0030](0030-beside-the-chat.md)): the pane beside the chat says too that the program is missing, in each session until it is closed. Its link leads to the README, which the owner has agreed to in simpler words ([recorded](https://github.com/innovestrum/keelboard/issues/328#issuecomment-8190400290)), with all that the plugin does under "What exactly it does"
- Changes: in 0022 and 0023 that there is no `curl … | sh`, [for this plugin alone](#the-line)

## Context

Claude's plugin directory says of a command that fetches code: "[Remove it. Ship the code in the plugin, or ask people in your README to install it](https://claude.com/docs/plugins/pre-submission-checklist)" (read on 2026-12-29). Our plugin fetches its program at the first start (0023). In the plugin the program would be a compiled file, which is held for a reviewer, and four of them are 25 MB, with at most 5 MiB for a file.

## Decision

**`directory-plugin/`, a second folder,** because a submission is a folder in a repository. It differs from `plugin/` in how the program gets to the computer, and in nothing else but the README, which has pictures of its own.

### One source

[`directory_plugin.py`](../../.github/scripts/directory_plugin.py) makes it out of `plugin/`, and the result is committed. `test_directory_plugin.py` makes it again on each PR and compares. A new file in `plugin/` goes over too, so forgetting one is red.

| | |
|---|---|
| The same, byte for byte | `run.sh`, the module, the skill `ask`, the types, the icon, and three pictures of our main README |
| Made of ours, with one thing less | `hooks.json` without the line that says what came of the download; `.mcp.json` without the project's folder, which Claude Code gives a server anyway (tried with 2.1.358); `plugin.json` with this computer as the only host |
| Written by hand there | the README, `first-start.sh`, `install.txt`, the description and the address in `plugin.json`, and section 3 of `/keelboard:settings` |
| Made by [`show.mjs`](../../examples/show.mjs) | the clip in the README |
| Not there | `get.sh`, `program.txt`, the tests |

**The listing has pictures** (owner, 2026-12-29, [recorded on #328](https://github.com/innovestrum/keelboard/issues/328)), since the directory shows the README there. The clip has three of the main README's five questions: all five are 353 KiB with 256 colours for each picture, and the directory holds every SVG of 256 KiB or more for a reviewer.

### Without the program

- **Everything is as without the plugin,** and the server has no tools, as in 0022.
- **One line says so when a session opens,** and below it stands what installs the program. It comes once for the computer, and once more if there is a program later that is too old or doesn't start. Two sessions at once: one has it. With nobody at the session, or in the cloud, there is none, and it isn't used up.
- **In the chat it is said once and not again,** also if the user does nothing. `/keelboard:settings` and the README have it too.
- **The pane beside the chat has it as well,** in each session until a person closes it, and then in none ([0030](0030-beside-the-chat.md#without-the-program)).
- **After the line** the next session starts the board.
- **Where a board already runs with the program in `~/.local/bin`,** the line for one that is too old leads to `/keelboard:settings` first. The command would put the new program in the old one's place at once; there it goes into a folder of its own, and `keelboard upgrade` tries it on a copy of the data ([0027](0027-upgrade-of-a-board-in-use.md)). No released program is too old today: it is one that somebody built before 0.1.0, or a damaged one. Where `upgrade` would refuse, the command as it is remains: for a board in Docker, whose program is the image, and for a program elsewhere or behind a link. In the last two the new program opens the board's data without that trial, and only the backup that the store makes before it changes them (0013) is there.
- **`/keelboard:settings` shows the line and never runs it.** A skill that has Claude fetch something is a command that fetches.

### Nothing in it fetches

`test_directory_plugin.py` reads every file, whatever it is called: no command that downloads or installs, no address but this computer's in what runs, no file that can't be read, none by which Claude Code itself installs packages. The line stands in `install.txt` and in the README, letter for letter the same, and nowhere else. `first-start.sh` prints that file, for the chat and for the pane, and has no such command itself. The address behind the pane's link it takes from the manifest, so no file that runs has one. What the test lets through is written at its top.

### The line

It has to work without the plugin's files, and get the one version with its checksums (0023). The owner chose the short one:

```sh
curl -fsSL https://github.com/innovestrum/keelboard/raw/main/install.sh|sh
```

- **[`install.sh`](../../install.sh)** gets `get.sh` and `program.txt` as they are on `main`, starts `get.sh`, and takes its own folder away again. So the version is the last release, and `get.sh` refuses any other file. HTTPS only.
- **It is the `curl … | sh` that 0022 and 0023 turned down,** because nobody reads it before it runs. That is lifted for this plugin alone. Here the plugin may not bring `get.sh` along, and every other line that a person can copy fetches and runs at once too: the longer one below hides it better and does the same. The README says so, and links the scripts for whoever wants to read them first. **Our marketplace's plugin stays as it is,** with `get.sh` in it, to be read.
- **It rests on this repository,** as our marketplace does, which is read from `main` too. The checksums help against a file that was changed in the release or on the way, not against somebody who can write here.
- **It is 74 characters, so that it stays whole in a window of 80 columns.** Claude Code puts five spaces before it and breaks by itself what is longer, and what is copied out of a terminal has these breaks in it. Measured with 2.1.358: whole at 79, 80 and 81 columns, broken at 78. A test holds it at 75 or less.
- **If only a part of it arrives, nothing runs:** its last line stands in braces. Without them a cut right before `"$@"` would lose the folder, and put the new program in the place of the one in use.
- **Behind a board in use** it ends in `|sh -s -- <folder>`, and `keelboard upgrade` does the rest, [as above](#without-the-program).

| Instead | Characters | Why not |
|---|---|---|
| `(cd "$(mktemp -d)" && curl -fsSLO "…/raw/main/plugin/{get.sh,program.txt}" && sh get.sh)` | 127 | needs nothing new, but breaks in a window under 132 columns |
| `install.sh` out of a release, `…/releases/latest/download/install.sh` | 92 | a seventh file in each release, from the next one on, and longer |
| `brew install innovestrum/tap/keelboard` | 38 | a second repository that each release changes, and Homebrew at the user's. The program is then where Homebrew has it, and `keelboard upgrade` puts the next one elsewhere |
| `cargo install --git …` | 98 | Rust, a C compiler and some minutes |

**Others there do the same** ([looked at on 2026-12-29](https://github.com/innovestrum/keelboard/issues/247#issuecomment-8186620293)): Anthropic's own plugins for languages and `altimate-code` start a program that the user has installed apart, and the one of SonarQube shows a `curl … | bash`. That is no promise that ours gets in.

### Both plugins on one computer

Both are called `keelboard`, so that every text about `/keelboard:settings` is right. Claude Code loads one plugin of a name:

- **One from a marketplace goes before one that comes from the directory,** which is `keelboard@synced` ([its rules](https://code.claude.com/docs/en/plugins/loading#name-conflicts)). `claude plugin list` shows the other one as not loaded. Tried with the plugin in `~/.claude/skills`, which stands behind a marketplace by the same rule. With one that is really synced nobody has tried it: that takes a listing.
- **Both from marketplaces:** each hook ran once, from the one that was loaded first (tried). If that is this one, the program doesn't come by itself.

### What the directory follows

The tag of a release, as our marketplace does (0023): "[If the submission follows a tag, release a new version by changing the tag](https://claude.com/docs/plugins/submit#update-a-published-plugin)". On `main` the plugin can know a hook that no released program has. `v0.1.0` hasn't got the folder, so the first tag that can be sent is the next release's. Nothing is sent before the owner's word.

### What a reviewer will still look at

It is on [#247](https://github.com/innovestrum/keelboard/issues/247), with the reasons. The largest: `run.sh` looks for a program on the computer and starts it, there is a module, and the server starts through `sh`. A file that starts by itself would need its mark as a program to survive the way through the directory, which nobody has tried.

## Rejected

- **Links from one folder to the other:** the directory blocks them.
- **A repository or a branch of its own,** which CI fills: one more place that a job may write to, and a reader would find the source elsewhere.
- **One plugin for both,** which downloads only if a file is there: it changes what the users of our marketplace get, and a reviewer reads the download all the same.
- **Made only at a release and not committed:** a PR wouldn't show what the directory gets.
- **Another name for the plugin:** both would run side by side, with each question on the board twice.
- **The line in the chat in each session until the program is there:** somebody who doesn't want it would have to remove the plugin to be left alone. The pane can be closed for good.
- **`git clone` in the line:** shorter, but it leaves a folder wherever the user stands, fails the second time, and opens a dialog for Apple's tools on a Mac without them.

## Failure and abuse cases

- A crash or kill mid-operation: killed between its note and the line, the line is lost for this computer. `/keelboard:settings` still says it. Nothing is ever half installed by the plugin; what `get.sh` does when killed is in 0023.
- A concurrent or repeated call: the shell itself makes the note (`set -C`), which one of several can.
- A hostile or malformed input: the path of an old program is text. Control characters are taken out and quotes escaped before it goes into the JSON.
- A resource exhausted: if the note can't be written, nothing is said, or it would be in every session.
- No network: the plugin needs none. Of the line only curl's own words tell that it failed, and nothing is changed. Its exit code is 0 then, as `sh` had nothing to do: a program that installs keelboard with it has to look whether the program is there.
- `install.sh` is killed, gets one of its two files only, or an empty one, or there is no `curl` for its second step: the program that is there stays, and its own folder goes. Only after a SIGKILL that folder is left, among the temporary files.

## Compliance

`test_directory_plugin.py` and the job `plugin` as above. `tests/directory_plugin.rs` runs the plugin's own lines: without a program, with an old one, eight sessions at once, nobody there, a folder that can't be written, what the pane gets, and commands that would note any use of the network. `test_get.py` runs the line of `install.txt` and `install.sh` with the files of the commit, from a place of its own, and drives each failure above. That GitHub hands `install.sh` out under that address can only be seen once it is on `main`. A review refuses a second difference between the two plugins without a change here, and a README that leaves out something the plugin runs, reads, writes or starts.
