# Work on keelboard

## Build and test

Rust 1.89 or newer (`rust-version` in `Cargo.toml`). In a clone of the repository:

```sh
cargo test
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo deny check          # cargo install cargo-deny
cargo run --example demo                  # the page with sample asks: http://127.0.0.1:8080
KEELBOARD_DATA_DIR=/tmp/kb cargo run      # an empty board on the same address
KEELBOARD_DATA_DIR=/tmp/kb KEELBOARD_OUTSIDE_PORT=8081 cargo run      # the same with an outside door, and -- owner-key makes the key for it
curl http://127.0.0.1:8080/healthz        # ok
```

The page's browser test needs Node 22 or newer and Chrome, so `cargo test` leaves it out; `CHROME` names another browser binary:

```sh
cargo test --test page -- --include-ignored
PAGE_CHECK=archive cargo test --test page -- --ignored   # only the checks with this in their name
```

It runs eight browsers beside each other and ends itself after 300 s: then it names the check that it was in, and says whether that one hangs or the computer may be too slow. No check may go by how quick the computer is. It waits for what the page says, holds up itself what it needs late, and gives keys the time at which they were pressed (`tests/page/keys.mjs`).

The demo keeps its board in a temporary directory and deletes it at the end; `KEELBOARD_PORT` moves it off a taken port. `KEELBOARD_AUTO_SEND_SECS=20` shows in 20 seconds what the page otherwise does after 3 minutes.

Ctrl-C or SIGTERM stops the board: in-flight requests, and the store calls they started, get the drain time; then SQLite closes cleanly.

The container's smoke test, which CI runs, takes an image and needs `cargo` too: `docker build -t keelboard:dev . && .github/scripts/container_smoke.sh keelboard:dev`.

Working on keelboard, human or agent: [`AGENTS.md`](../AGENTS.md) holds the rules, gates and the issue-driven loop; the [roadmap](roadmap.md) the steps. Agent sessions in Claude Code pick up the skills and roles in `.claude/`; the engineering standards are in `AGENTS.md` §7.

The module of the plugin has tests of its own, for which Claude Code brings the kit. They need no sign-in. **Look at a change of it in a real session too:** the kit doesn't show whether the pane opens, or how it looks.

```sh
(cd plugin && claude plugin test) && claude plugin validate ./plugin
claude --plugin-dir ./plugin          # with the installed keelboard plugin off, and the new program first in the PATH
```

**After each change in `plugin/`,** or in one of the three pictures that go over as well (`assets/logo.svg`, `one-place.svg`, `bridge.svg`), make the plugin for Claude's plugin directory anew ([ADR-0033](decisions/0033-a-plugin-that-downloads-nothing.md)). `pr-check` is red without it. Its README, `first-start.sh`, `install.txt`, the description and the last part of its `/keelboard:settings` are written by hand, in `directory-plugin/`:

```sh
python3 .github/scripts/directory_plugin.py
python3 -m unittest discover -s .github/scripts -p test_directory_plugin.py      # is it the same, and does nothing in it fetch?
claude plugin validate ./directory-plugin --profile directory --strict
cargo test --test directory_plugin                                               # without the program, and with an old one
```

## What CI runs

The jobs are in [`AGENTS.md`](../AGENTS.md) §6. A push of code to a PR starts 13 of them with `pr-check`, a push of documents alone 4; GitHub runs 20 at once for all of the organisation.

**After a push of documents alone** the heavy jobs show as skipped. The first job, `changes`, has then found a commit that differs from what would be merged now only in documents and that GitHub has a green run for, with no job skipped. That commit is one of the PR's own that holds today's tip of `main`, or that tip itself. Anything else is a whole run: code pushed before that was red or never got to its end, a rebase, a `main` that has moved, no answer from GitHub. The summary of `changes` says which it was.

A document is `README.md`, `AGENTS.md`, `SECURITY.md`, a `.md` in `docs/` or `.claude/`, or a picture in `assets/`. `plugin/`, `schema/` and `docs/examples/*.html` are code: users get them, or a test reads them. **A test can't find its document in CI?** The jobs that can be skipped delete the documents first, so that none comes to need one unnoticed. What a test reads is code: move the file, or take it off the list in [`what_changed.py`](../.github/scripts/what_changed.py).

**A new job in `ci.yml`** goes into the `needs` of `green`, the last one there, which stands for all of them when `main` asks whether a PR is green. `pr-check` is red without it.

**A new file in `tests/`** gets into one half of `rust` by its first letter, and a new check of the page into one of the three parts by its number. One part by hand: `PAGE_PART=2/3 cargo test --test page -- --ignored`.

**A test that needs a port again,** or before the board has it, takes `free_port` (`tests/common/port.rs`), never one that the system picks: that one goes to somebody else while the board is down. `start_at` does so by itself.

## Holes

How somebody reports one: [`SECURITY.md`](../SECURITY.md). **One that can be used never gets into an issue, a PR or a commit before it is mended.** What an attacker would try, and which test holds against it, is the list at the top of [`tests/attacks.rs`](../tests/attacks.rs).

- **`advisories` is red:** one of our crates has a known hole, nobody looks after it any more, or that version was withdrawn. The log names it and the version that is mended. GitHub mails that to the person who last changed the `cron` line. GitHub's own alerts are on too, but they name fewer of them, and none that nobody looks after.
- **`codeql` is red:** it found something in what is on `main`, and shows it under Security, only to those who may write here. Real, and it is mended. Not real, and it is dismissed there with the reason, so that it doesn't come again.
- **After 60 days without anything new in the repository** GitHub turns off both workflows, because they have a schedule. Somebody has to turn them on again.
- **The actions of others stand in the workflows by their commit,** the version behind it, because a tag can be moved. Dependabot has the newer ones in one PR a month. A person reads what changed and puts `Refs #249` into its text; until then `pr-check` is red.
- **The workflows for the usual mistakes,** by hand after a larger change: `uvx zizmor .`

## The ready-made programs

The workflow [`programs`](../.github/workflows/programs.yml) builds them for Mac and Linux, tries each one, and leaves them for 14 days with a run on `main` or by hand, with the licence texts of all that is in them. It publishes nothing ([ADR-0023](decisions/0023-ready-made-programs.md)).

```sh
gh workflow run programs                          # by hand; --ref <branch> for another one than main
gh run download <run> -n keelboard-programs       # the four, LICENSES.txt and SHA256SUMS. chmod +x: the download loses it
.github/scripts/program_try.sh target/release/keelboard "$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)"      # what each of them goes through
python3 -m unittest discover -s .github/scripts -p test_get.py         # plugin/get.sh and install.sh against a place of their own
cargo test --test first_start                     # what the plugin does with it where there is no program
```

**The workflow is red and names a crate without a licence text?** Copy the text from the crate's repository into [`.github/licences/`](../.github/licences/README.md). `LICENSES.txt` on your own computer, with the Rust version of the `Dockerfile`:

```sh
rust=$(sed -n 's/^FROM rust:\([0-9.]*\)-.*/\1/p' Dockerfile)
rustup toolchain install "$rust" --profile minimal --component rust-src
RUSTUP_TOOLCHAIN=$rust python3 .github/scripts/licences.py /tmp/LICENSES.txt
```

## Make a release

[ADR-0023](decisions/0023-ready-made-programs.md#a-release) has the steps and the reasons. The owner's word to publish comes first, in chat.

```sh
# 1. The PR of the release: the number without -dev in Cargo.toml, Cargo.lock and plugin/.claude-plugin/plugin.json, and the
#    text in .github/releases/<number>.md. Then .github/scripts/directory_plugin.py, here and in step 5: it takes the
#    number over. Merged, and `ci` is green on main:
gh workflow run release -f number=<number>
gh run rerun <run> --failed              # no Mac was free, or `ci` wasn't through: as often as it takes
gh release view v<number>                # 2. the draft: text and six files. Only who may write sees it
git fetch && git diff origin/release/<number>^ origin/release/<number>      # what gets the tag: the built commit with the checksums in the plugin
                                         # 3. the owner presses "Publish release" on its page. It is for good
gh run watch                             # 4. `released` gets it as a user does. Red: say so at once
# 5. The next PR: the next number with -dev in the same three files, and v<number> in .claude-plugin/marketplace.json. tests/plugin.rs says
#    what has to be there. <number> in server.json too, and the checksums:
git fetch --tags && git checkout v<number> -- plugin/program.txt
gh workflow run registry                 # 6. once that is merged: the entry in the MCP registry. It is for good
python3 -m unittest discover -s .github/scripts -p test_release.py     # the scripts of both workflows
```

**Glama** keeps an image of its own. It says that it builds a new one at each release on GitHub ("Auto-Release"), but the program comes from `plugin/program.txt`, and on `main` that names the release before until the PR of step 5 is merged. So once that is merged, look at the log of the latest build: "keelboard <number> is in /usr/local/bin/keelboard". If it is the old one, the owner presses "Build & Release" at [Admin → Dockerfile](https://glama.ai/mcp/servers/innovestrum/keelboard/admin/dockerfile). It takes no Dockerfile. It clones `main` on a Debian with Node and curl, runs its field "Build steps", `["sh plugin/get.sh /usr/local/bin"]`, and starts "CMD arguments", `["keelboard", "mcp"]`, behind its own `mcp-proxy`. The program is then the one in `plugin/program.txt`, and nothing there has to be changed by hand. Both fields are entered once, and none that names a commit is filled in: it would build that one for good. Who may do all this says `glama.json`.

`version` in `Cargo.toml` is the number, `keelboard --version` says it, and the plugin has the same. On `main` it ends in `-dev`.

## Layout

Nearly every source and test file says in its first lines what it is for, and many name the decision record they follow. This is the way to the right one:

| Where | What |
|---|---|
| `schema/question.schema.json` | The ask format ([ADR-0008](decisions/0008-ask-format.md)) |
| `src/store.rs`, `src/store/` | The event log and what follows from it: asks, answers, drafts, files, each project's set of templates, the owner's rule for it, and what is proposed for both. One transaction per write, and all refusals |
| `src/api.rs`, `src/api/` | What the page and the agents call; `door.rs` decides who may, `refusal.rs` has every status and code ([ADR-0009](decisions/0009-default-page-and-api.md), [ADR-0014](decisions/0014-agent-calls.md)) |
| `src/page.rs`, `src/page/` | The owner's page: plain HTML, CSS and JavaScript with no build step, and the policy it is served with. `keys.js` is the keyboard, `session.js` the way to a session of the desktop app ([ADR-0031](decisions/0031-the-way-to-the-session.md)), `home.js` the way back to what waits, `waits.js` the sessions that wait in their chats ([ADR-0032](decisions/0032-a-question-in-the-chat-is-answered-there.md)), `lower.js` the groups below the asks that wait: these, what was put off and what was sent, `words/` has a file of all its texts for each language |
| `src/templates.rs`, `src/templates/` | The three templates that come with keelboard, and the guide for writing one ([ADR-0017](decisions/0017-templates.md)) |
| `src/access.rs`, `src/access/` | The owner's key, the sign-ins and the role tokens, as hashes in a file of their own ([ADR-0011](decisions/0011-keys-and-sign-in.md)) |
| `src/http.rs`, `src/server.rs`, `src/config.rs` | The routes behind the Host and Origin check, start and stop, the environment ([ADR-0004](decisions/0004-axum-tokio-http-server.md)) |
| `src/blobs.rs`, `src/archive.rs`, `src/backup.rs` | Files on the volume ([ADR-0005](decisions/0005-blob-storage-and-rotation.md)), a whole board in one file ([ADR-0006](decisions/0006-export-archive-format.md)), the board's own backups ([ADR-0013](decisions/0013-backups.md)) |
| `src/client.rs`, `src/cli.rs`, `src/mcp.rs` | The agent's side: the calls, and the two ways to them ([ADR-0015](decisions/0015-command-line-for-agents.md), [ADR-0016](decisions/0016-mcp-server.md)). `src/cli.rs` also has the commands for the board itself |
| `src/asker.rs`, `src/store/whose.rs`, `src/session.rs`, `src/client/identity.rs` | Whose an ask is and who is told of its answer: the rule, the board's side of it, which sessions of Claude Code there are, and what a call says of itself ([ADR-0026](decisions/0026-roles-and-sessions.md)) |
| `src/project.rs`, `src/project/` | Which project a folder is, which board it is on, and starting and stopping that ([ADR-0025](decisions/0025-one-board-for-all-projects.md), [ADR-0022](decisions/0022-set-up-with-the-plugin.md)); `upgrade.rs` gives it a newer program ([ADR-0027](decisions/0027-upgrade-of-a-board-in-use.md)) |
| `src/hook.rs`, `src/hook/`, `plugin/`, `.claude-plugin/` | Claude Code's own questions, through its hooks; the plugin that starts them, with the skill `/keelboard:settings`, and the marketplace that names the plugin ([ADR-0018](decisions/0018-claude-code-plugin.md), [ADR-0032](decisions/0032-a-question-in-the-chat-is-answered-there.md), [ADR-0022](decisions/0022-set-up-with-the-plugin.md)) |
| `plugin/hooks/register.js`, `plugin/hooks/waiting.js`, `plugin/hooks/no-program.js`, `src/hook/pane.rs`, `src/api/waiting.rs` | What waits, beside the chat: the module that Claude Code runs and what can be tested without it, what it says without a program, where the board is, and the route ([ADR-0030](decisions/0030-beside-the-chat.md)) |
| `src/waits.rs`, `src/hook/in_text.rs`, `src/hook/permission.rs`, `src/session/asked.rs`, `src/store/in_chat.rs` | What a session waits for in its chat: how the board says it, the hooks that put a question or a permission prompt up, and what the store does with it ([ADR-0032](decisions/0032-a-question-in-the-chat-is-answered-there.md)) |
| `src/wake.rs`, `src/wake/claude.rs`, `src/wake/copy.rs` | Has a closed session go on once the owner has answered: when, at most once, the calls of `claude`, and the end of one of the desktop app ([ADR-0029](decisions/0029-an-answer-wakes-a-closed-session.md)). A debug build takes `KEELBOARD_TEST_WAKE` from `tests/wake.rs`: shorter times, and a step at which it ends |
| `tests/contract.rs` | What a client relies on. The other files in `tests/` are named after what they drive; `tests/page/` and `tests/try/` need a real Chrome; `tests/page/keys.mjs` has a check for each rule of the keyboard |
| `examples/demo.rs` | A board with sample asks, to try the page. `examples/show.mjs` makes the README's pictures of it |
| `Dockerfile`, `.github/` | The image, the CI jobs and their scripts, the ready-made programs, the releases and their texts |
| `plugin/get.sh`, `plugin/program.txt`, `plugin/first-start.sh` | Fetches the ready-made program, the one version and the checksums that it takes, and does so by itself where there is none ([ADR-0023](decisions/0023-ready-made-programs.md)) |
| `directory-plugin/`, `.github/scripts/directory_plugin.py`, `install.sh` | The plugin for Claude's plugin directory, which downloads nothing, what makes it out of `plugin/` and three of our pictures, and the script behind the line that it shows. **That line leads to `install.sh` on `main`: a user's next install has what is merged** ([ADR-0033](decisions/0033-a-plugin-that-downloads-nothing.md)) |
| `docs/decisions/` | Why things are the way they are |
| `.claude/`, `AGENTS.md` | The agent harness ([ADR-0003](decisions/0003-harness-ported-from-cruiso.md)) |

## How light and fast it is

The numbers in `assets/light.svg`, the README's picture, measured on 2026-12-27 with keelboard at `bebcdda` on an Apple M2 Max, macOS 27.3, Docker 29.10 in OrbStack, while the computer was busy with other work. The times are from the same day at `41e3491`, on the same computer with nothing else to do (load below 3 of 12 cores). A row or a value with † is from 2026-12-25, at `edcb3ce`, and wasn't measured again. Time things only when nothing else runs, and with the pauses that a person makes: on a busy computer a start took from 13 to 229 ms, in medians of ten, and an answer right after another request is quicker than one after a pause, most likely because the processor is still awake. The comparison is no race: Claude Code does the work, keelboard only holds the questions. The README has no small print of its own, only the link to here; the picture keeps a short label on a number where it needs one (with or without Docker, how many asks, packed). New ones go into this table, the picture (its bars and its `desc` too) and its `alt` in the README in one change.

| What | Value | How |
|---|---|---|
| Memory, keelboard | 3.8 to 4.6 MB just started, 4.7 to 5.2 with 100 asks without files | `footprint <pid>` on macOS, without Docker, 6 runs |
| Memory, Claude Code 2.1.358 † | 67 to 172 MB, 8 sessions, median 90 | `footprint <pid>`, the `claude` process alone, without what it starts |
| Memory in the container | 5.6 MB with 100 asks without files; † at most 6.5 with 100 pictures and 20 agents waiting, and at most 7.6 on the board in use. The board's process alone: what Docker itself needs isn't counted | `docker exec keelboard grep -E 'VmRSS\|VmHWM' /proc/1/status`. Another meter than `footprint`: never in one row with it |
| Program on a Mac | 5.0 MB; Claude Code 340 MB | `ls -lL` on both files, `cargo build --release --locked` |
| Image | 7.4 MB packed, 16.3 MB of files, 10.3 of them Alpine | `docker save keelboard \| gzip -c \| wc -c`; the files from `docker history` |
| CPU in Docker † | 0.08% of one core with 100 asks and nobody there, over 9 minutes; 0.13% on the board in use, over 43. The board alone 0.01% and 0.05%, the rest mostly Docker's health check | `docker exec keelboard head -1 /sys/fs/cgroup/cpu.stat`; the board alone: fields 14 and 15 of `/proc/1/stat`, in 1/100 s. Read them twice and divide by the time between |
| Start in Docker | 58 ms | from `docker start` until `/healthz` is 200, median of 30 |
| Start without Docker | 11 ms | the same from the start of the program, on an empty board, median of 40 |
| The owner's answer reaches a waiting agent | 9.3 ms, without Docker | on one computer, from `POST /api/asks/{id}/answer` until `GET /api/agent/inbox?since=` returns, on a board with 100 asks, 3 s after the last request, median of 24. After 50 ms it is 7.3, after 5 ms 3.2 |
| An agent puts up an ask | 1.9 ms in Docker, 0.4 without | `POST /api/agent/push`, one right after the other, median of 100 |

Memory is in units of 1024 × 1024 bytes, as `footprint` prints it; sizes of files and of the image are in millions of bytes. The board in use is the owner's own on 2026-12-25, with agents asking on it; what they did wasn't recorded, so its two numbers show the size and can't be repeated exactly. The answer wasn't timed in Docker. `cargo run --release --example demo` needs no key, so it can be timed without Docker on a board that goes away; it is the way of the answer alone, from the request that Send makes, without the drawing on the page.

## The README and its pictures

The README is for somebody who has never heard of keelboard: common words, short sentences, no fact that only a user of the board needs. Those go into these documents.

`assets/*.svg` aren't Mermaid, an exception that [`AGENTS.md`](../AGENTS.md) §7 makes. They are drawn like [keelson's](https://github.com/innovestrum/keelson), edited by hand, and animated with CSS only: GitHub shows them through `<img>`, where scripts and web fonts don't run.

- **Text never moves, fades or hides.** The styles without animation are the finished picture, and it stays for at least 5 seconds.
- Amber is the owner, blue the agent, coral what goes wrong, green the work that goes on.
- No text under 18 px at a width of 800, or a phone can't show it. `terminal` and `desktop` stand side by side, 400 px each, and one below the other on a phone: there it is 14 px at a width of 460.
- **`terminal` and `desktop` show Claude Code** in keelboard's own colours, without its logo. The words of the pane, the line and the group "Waits in the chat" are those of `src/page/words/en.json`, so a change of these, or of what `plugin/hooks/register.js` draws, changes both. `terminal` shows what the owner decides on the board, `desktop` what they have to do first and say in the chat ([ADR-0032](decisions/0032-a-question-in-the-chat-is-answered-there.md)). Both work in the terminal and in the app, but for the link to the session, which only one of the app has.

**`assets/show*.svg` are the real page,** five questions of the [examples](agents.md#examples-to-try), one after the other, for 5.5 seconds each. A change that can be seen in them brings new ones. `node examples/show.mjs http://127.0.0.1:8099` makes all four, light and dark, wide and phone, and [the plugin's](#the-readme-and-its-pictures-of-the-directorys-plugin) as a fifth, in two minutes or more. In them every ask is from "just now", also if it isn't.

- **They are screenshots inside an SVG,** as lossless WebP in `data:` addresses. In an `<img>` on GitHub they show in Chrome, Firefox and Safari's WebKit (tried 2026-12-27). Opened by itself at `raw.githubusercontent.com`, the file has a sign for a missing picture and the five words: there the `Content-Security-Policy` counts. CSS fades from one to the next. A GIF or an animated WebP can't stand still for a reader who wants no motion: here the first question does. Each file has to stay below 512 KiB, so what a picture has in common with the first one and the one before it is left out, as far as that is a whole rectangle.
- **Text fades here,** with its picture and in 0.4 seconds, and is as small as on the page: the exceptions to the rules above. The five words below the pictures stay, and only the dot goes on. In the second one the two leaves of the gate and its slider move, in the third the frame goes from week to week, in the fourth it gets dark, and in the fifth the dot goes along the tops of the bars. The frame and the dot come to rest on the recommended option. `show.mjs` draws the gate, the frame and the dot itself.
- **All options are seen at once, and the picture itself shows which one is best and why** (owner, [#262](https://github.com/innovestrum/keelboard/issues/262)). Before a change of a question goes in, somebody who has never seen it gets one still picture of it, and says what is asked, what is recommended and what makes it better.
- **The board for it** is one of its own, with its own `HOME` and port and no outside door. Four folders are on it with `keelboard join KEELBOARD_PROJECT_NAME=…`: `cafe` (Café Linden), `shop` (Garden shop), `trip` (Trip planner) and `music` (Music school), before the board starts: one that it sees without its name keeps other letters, CA in place of CL. Save the templates there, `new-floor` in `cafe`, `school-front` in `music` and the others in `shop`, accept them on the page and settle that. Then put up, in this order, `floor` in `cafe`, `second-shop`, `gate` and `free-delivery` in `shop`, `front` in `music`, each the `.json` of its example, and any short ask in `trip`. An `read-answers --wait` runs in each folder, so an agent is listening. No ask has a role: beside one, the list at this width cuts "Ready" off.
- **All of it is invented.** A real map would bring the licence of its data.
- **The window is 1000 × 640 px,** or 390 × 860 with touch in place of a mouse, or the options have numbers there too. Any wider, and the forms are too small in the README.

In the README a `<source>` for the dark wide picture comes before the one for a dark phone. For a reader who has set GitHub itself to dark, GitHub takes the first source with `dark` in it, whatever else its condition says. The addresses in the `<source>` are whole, because sites that copy the README mend the `src` of an `<img>` but not a `srcset`: so on a branch only the light wide picture is the branch's own, the other three are `main`'s.

### The README and its pictures of the directory's plugin

Claude's plugin directory shows `directory-plugin/README.md` as the text of the listing. What [its checklist](https://claude.com/docs/plugins/pre-submission-checklist) wants of the pictures, tests hold:

- **Each stands in `directory-plugin/assets/` and in Markdown's own way,** `![…](assets/logo.svg)`. So there is no `<picture>`, and one version for light and dark.
- **Every file that is no PNG, JPEG, GIF, WebP or font stays below 256 KiB,** and an SVG is a text there. So its clip, `show.svg`, has three of the five questions, place, movement and colour, light and wide only, 16.5 seconds, and 256 colours for each picture. That makes 225 KiB. `show.mjs` draws it out of the shots for `show-light.svg`.
- **Three are copies** out of `assets/`, made by `directory_plugin.py`: change them there.

### The sign

**`assets/icon.svg` is the sign alone,** for 16 px and up. Two files are made from it, by hand after a change. Look at 16 and 32 px on a light and a dark ground before it goes in. `plugin/hooks/no-program.js` has it letter for letter, and a test compares them:

```sh
rsvg-convert -w 64 assets/icon.svg -o src/mcp/icon.png                      # to MCP clients (ADR-0016)
rsvg-convert -w 512 assets/icon.svg -o plugin/.claude-plugin/icon.png       # to Anthropic's directory (ADR-0018)
claude plugin validate plugin --profile directory --strict                  # says what the directory wants of it
```

## Licence

keelboard is under [MIT](../LICENSE), and so is what you contribute, unless you say otherwise. Before 0.1.0 this repository offered Apache-2.0 as a choice too: what was in it then can still be used under either.
