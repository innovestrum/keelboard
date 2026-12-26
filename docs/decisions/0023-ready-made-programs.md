# 0023: Ready-made programs for Mac and Linux

- Status: Accepted (owner, 2026-12-26, [#165 decision](https://github.com/innovestrum/keelboard/issues/165#issuecomment-8081062968))
- Issue: #165, and #166 for the licence texts. The owner's words (voice calls, 2026-12-26): ready-made programs, Mac and Linux first, Windows later ([#164](https://github.com/innovestrum/keelboard/issues/164)). The first public release is a word of its own, in chat
- Changed by #177 (accepted by the owner, 2026-12-27, [#177](https://github.com/innovestrum/keelboard/issues/177#issuecomment-8106191273)): [the first start](#the-first-start) gets the program by itself. That nothing has to be set up is the owner's word ([#142 decision](https://github.com/innovestrum/keelboard/issues/142#issuecomment-8099082377)); how it is done here is new
- Builds on: [0002](0002-alpine-runtime-image.md), [0015](0015-command-line-for-agents.md), [0018](0018-claude-code-plugin.md)

## Context

Few people have Rust. On a Mac the program is built on the user's computer: about a minute, 560 MB of Rust files, and Apple's tools where they are missing. On Linux it is copied out of the image.

## Decision

### What is built, and where

| File | Built and tried on | Also tried on | Made for |
|---|---|---|---|
| `keelboard-Darwin-arm64` | `macos-15` | macOS 27, by hand | macOS 11 and newer |
| `keelboard-Darwin-x86_64` | `macos-15-intel` | | macOS 11 and newer |
| `keelboard-Linux-x86_64` | `ubuntu-latest` | Alpine 3.25, CentOS 7 | any distribution, static |
| `keelboard-Linux-aarch64` | `ubuntu-24.04-arm` | Alpine 3.25, CentOS 7 | any distribution, static |

- **The names are what `uname` says,** so nothing has to translate them. One bare file each, without an archive.
- **Linux comes out of our `Dockerfile`:** it is the program of the image, and has one build to look after. The Mac takes the Rust version from there too.
- **Tried** means: it says its version, serves a board, takes an ask, stops, and has the ask after a new start. Then `plugin/get.sh` fetches it. CentOS 7 has glibc 2.17, from 2012. In a container the kernel is the runner's, so an old kernel isn't tried, nor is a macOS before 15: GitHub has none.
- **When:** by hand, on `main` when the sources change, and on a PR that touches `Cargo.*`, the `Dockerfile` or the workflow's own files. A source change that breaks only one of these builds is seen after its merge.
- **A PR doesn't wait for Apple silicon** (owner, 2026-12-26, [#181](https://github.com/innovestrum/keelboard/issues/181)). GitHub often has no such Mac free: 6 times in a day the job was ended without a start, three of them in a row on #178. So on a PR that build is left out, and with it the step that puts all four together. On `main` and by hand all four are built and tried, and the files of a release come from such a run. What breaks on Apple silicon alone is seen after the merge.
- **GitHub's own runners and GitHub's own actions only.** They cost nothing for a public repository. 0003 pins the actions of others to tags because a moved tag can leak nothing there. Here it could change a program that users start, so there are none.
- **The workflow can't publish.** It has `contents: read` and no secret. The files stay with a run on `main` or by hand, for 14 days, and only somebody signed in to GitHub gets them.

GitHub [ends its Intel Macs in the autumn of 2027](https://github.com/actions/runner-images/issues/15456). After that the Intel program can be built on Apple silicon, but not tried on its own kind.

### Versions

- **`version` in `Cargo.toml` is the only number.** `keelboard --version` says it, as do the first line of the board, its refusal of a call that it doesn't know, and the MCP server.
- **On `main` it ends in `-dev`,** from now on `0.1.0-dev`. The PR of a release takes that off, and the next one puts `-dev` behind the next number. So a build of `main` doesn't pass for a release, as long as nothing else is merged between those two PRs. Two builds with `-dev` can't be told apart.
- **Before 1.0,** the middle number goes up when a board and a program of different numbers may not understand each other, the last one otherwise.
- **The program and the board can be compared** once there are two releases: the board says its number when it refuses a call that it doesn't know, so an older one names itself already. The place for it is `keelboard doctor`, planned in [#141](https://github.com/innovestrum/keelboard/issues/141).

### Getting it

`plugin/get.sh [<folder>]`, about 100 lines of shell that need `curl`. It is part of the plugin, so it is there where the user has the plugin, and somebody can read it first. [The first start](#the-first-start) and `/keelboard:setup` call it ([0022](0022-set-up-with-the-plugin.md)).

- **It picks the file, compares its checksum, starts it once with `--version`,** and only then renames it to `keelboard`. A rename leaves the program that runs its own file. If anything fails, the old one stays.
- **The licence texts come with it** (#168), as `keelboard-LICENSES.txt` in the same folder, and the script says where they are. Both files are fetched and compared before either is put in place, the texts first. So a new program is never without its texts. If the second rename fails, the old program stays with the new texts beside it, the script says so, and a second try mends it.
- **Why beside the program:** the script writes only into the folder that it was given, whichever that is, and one rule fits all. A file that isn't executable is no command, also in a folder on the `PATH`.
- **`~/.local/bin`** needs no administrator, and Claude Code installs itself there too. Neither macOS nor every Linux has it on the `PATH`. The script says so, with the line to add, and names another `keelboard` that comes first. Claude's desktop app takes the `PATH` from the shell's profile when it starts (found for #141), so the same line serves it once it is opened again. It changes no profile: that takes the user's yes.
- **HTTPS only,** after a redirect too. `KEELBOARD_DOWNLOAD_URL` names another place than the newest release, such as one release: `https://github.com/innovestrum/keelboard/releases/download/v0.1.0`.
- **No ready one,** for FreeBSD say, or no release yet: it says how to build it, and ends with exit code 3. A place that can't be reached is no reason to build, and gets a 1 like all else.

### The first start

Install the plugin, open Claude Code, and the board is there. The plugin holds no program, so its start hook gets a missing one: `plugin/first-start.sh`, which `run.sh` calls if no program here knows the hooks.

- **Behind the session's back.** The hook ends at once, and `get.sh` goes on without it, also if the session ends (tried: a window closed in the middle of the download, with the board there 10 seconds later). A hook that Claude Code itself runs in the background (`async`) can't show the user anything, says [its page](https://code.claude.com/docs/en/hooks#how-async-hooks-execute).
- **The board starts in the same session,** as soon as the program is there, and Claude's next question is on it: the hooks look for the program each time. The board for all projects starts even if the session that fetched has none, such as one in the home folder, since others may be open. Only for a session that names a board itself, by `KEELBOARD_URL` or a token, nothing is started (0025).
- **The MCP tools come with the next session,** or after `/mcp` and "Reconnect". The server of the first one has started without a program, so it has no tools and no instructions, and `/mcp` shows it connected with none. Claude notices nothing, or reads in the skill `ask` that without tools it asks in the chat. That is where the hooks take the question from.
- **The user reads one line, once,** above Claude's reply to their next message: that the program was fetched, where it and its licences are, and the board's address. A second entry on `UserPromptSubmit` shows it. Of several open sessions one has it.
- **A failure is one line too,** with the reason, and it isn't said again until the reason is another one. Otherwise everybody without a network, or everybody at all before the first release, would have it in each session. What `get.sh` and `curl` said in full is in the plugin's own folder, `~/.claude/plugins/data/keelboard-keelboard/log`.
- **It tries at most once an hour, for the whole computer,** and only when a session opens. An hour, because a network is mostly back by then and a try without a release is one small request; and because a slow download has to be over before another session begins one: `get.sh` gives each of its three files 500 seconds, and as many again for second tries. A line below 10 KB a second is too slow for that.
- **Two sessions at once fetch once.** Whoever makes the file `turn` in the plugin's folder looks whether the last try is old enough, and if so renames the file to `tried`, the sign of the new one. That counts for nothing after an hour, so a try that was killed is in nobody's way. The shell itself makes the file (`set -C`): the `mkdir` of Ubuntu 26.04 told two at the same moment that they had made the folder, in 108 of 400 rounds of eight (#196).
- **A program that is there is never replaced here,** also if it comes while this one is fetched. One that is too old for the hooks, or doesn't start, on the `PATH` or in `~/.local/bin`, is named once and left: the user may have built it. `/keelboard:setup` brings a newer one with their yes.
- **With nobody at the session** (`claude -p`, CI, the Agent SDK) nothing is fetched, by the rule of 0024, and no line is used up. Nor in Claude Code's cloud sessions, where nobody could open the board.
- **Installing the plugin is the user's yes, so they have to know it before.** The README says it above the command, and the plugin's description says it. The place is written down in the plugin: `KEELBOARD_DOWNLOAD_URL` doesn't count here, since a project can bring variables along for its own agents. That is order, not a wall: other variables lead `curl` or the shell elsewhere too, and a project that the user trusts can run any command anyway. What the checksum is worth is [below](#what-a-checksum-is-worth).
- **The two hosts** stand in `plugin.json` too, under [`network`](https://code.claude.com/docs/en/plugins/manifest-reference). It only declares them, and `claude plugin validate` lists them: nothing is allowed or blocked by it.
- **Who has the plugin already** gets this with its next update, and has read nothing before. There was no release then, so these are few, and the line tells them.

### What a checksum is worth

`SHA256SUMS` lies beside the programs. It finds a damaged or a mixed-up file. It doesn't help against somebody who can change a release: they change both. Two things of GitHub's do, and both belong to the first release:

- **[Immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases):** nobody can change the files of a release afterwards, nor move its tag. One switch in the settings, and no code. **Turn it on before the first release.**
- **[Attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations):** a signed note of which workflow and commit a file comes from. Not now: each one goes into a public log that nobody can delete from, so it would publish something. The workflow would need two write permissions, and `gh attestation verify` wants a user who is signed in to GitHub. Worth it when somebody asks for it, or when more than one person can release.

### The licence texts

`LICENSES.txt` lies beside the programs, and in `SHA256SUMS`. It is one for all four, about 250 KB: an index with each crate, its version and licence, then each different text once.

- **[`licences.py`](../../.github/scripts/licences.py) makes it,** a script of our own on `cargo tree`. It runs in CI only and adds nothing to the program. A crate counts if its code is in one of the four, so none that only tests or builds. Of a macro crate its own text counts, since what it writes is in the program.
- **Nobody chooses for the reader.** With "MIT OR Apache-2.0" both texts go in. The check is that the texts of a crate cover one side of an OR and both sides of an AND.
- **A crate without a text that fits turns the run red, by name.** A new crate changes `Cargo.lock`, so that happens on its PR. Five of the crates today bring none. Theirs is copied from their repositories into [`.github/licences/`](../../.github/licences/README.md).
- **Not only crates:** SQLite's words, out of the source that is built in; the Rust standard library with the ten crates in it; for Linux musl and LLVM's libunwind too. Rust has a page for its library, `COPYRIGHT-library.html`, but in 1.100.1 it lacks four of those ten (`addr2line`, `adler2`, `miniz_oxide`, `object`). So they come from the source that `rustup` brings as `rust-src`.
- **Not in the image.** Nobody is handed one: whoever wants it builds it. An image in a registry would hand out Alpine's packages too, BusyBox under GPL-2.0 among them, and owe more than this file. It belongs to the decision about a registry.

**What is certain,** from the licences themselves:

- [MIT](https://spdx.org/licenses/MIT.html): the notice "shall be included in all copies or substantial portions of the Software". [BSD](https://spdx.org/licenses/BSD-3-Clause.html): a binary must reproduce it "in the documentation and/or other materials provided with the distribution". [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0), section 4: "You must give any other recipients of the Work or Derivative Works a copy of this License". A program handed out without the texts meets none of the three.
- SQLite is in the public domain and asks for nothing. The LLVM exception waives the copy of the licence for what a compiler puts into a program. Both are in the file all the same.

**What is assumed.** No lawyer has looked at it.

- **A file beside the program in the same release is part of the same distribution.** No licence says so in these words. It is what others ask for: [Kotlin](https://kotlinlang.org/docs/native-binary-licenses.html) wants the files "in your binary distribution", "accessible to users of your distribution in a readable form".
- **For `get.sh` that wouldn't be enough, read strictly.** The program alone on a computer is a copy without the text. [Google's rules](https://opensource.google/documentation/reference/thirdparty/licenses) have a command-line program print the notices, or bring a file with them that the user can open. So `get.sh` brings the file and says where it is ([#168](https://github.com/innovestrum/keelboard/issues/168)). Whoever fetches a program from the release page by hand finds the texts beside it there.
- **A crate's own word on its licence is believed.** Code that it copied from elsewhere without saying so isn't found.
- **The few start files that come from GCC** are taken to be under its runtime exception, which asks for nothing in a program.

### macOS

- **Apple silicon starts nothing without a signature.** The linker puts one in that names nobody ("ad hoc"), and that is enough. Tried on macOS 27: without it the program is killed at once (exit code 137), with a new `codesign -s -` it runs. An Intel Mac doesn't need one, and that program has none.
- **What `curl` fetches has no quarantine mark,** so macOS doesn't ask. Tried on the same Mac, with Gatekeeper on.
- **A browser sets that mark.** macOS then refuses the program, because no developer known to Apple has signed it. The way round it is [Apple's "Open Anyway"](https://support.apple.com/en-us/102445) in the settings, under Privacy & Security, or `xattr -d com.apple.quarantine <file>`. This is from Apple's page and not tried: it opens a window.
- **CI can't hold these three.** GitHub's Macs start a program without a signature, and one with the mark, too.
- **A developer's certificate** ("Developer ID", with Apple's check of each release, "notarization") would change the download in a browser only: no refusal. For `get.sh` nothing changes. It takes the Apple Developer Program, [99 USD a year](https://developer.apple.com/support/enrollment/), a secret in this repository, and a step in the workflow. Apple's note [can't be attached to a bare program](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow), so the first start needs the internet. The owner decides.

### The first release, step by step

Only what is ticked has happened. Each step is a person's, or an agent's after the owner's word in chat.

1. Before it, once:
   - [x] `get.sh` brings the licence texts to the user ([#168](https://github.com/innovestrum/keelboard/issues/168))
   - [ ] immutable releases are turned on
2. A PR takes `-dev` off the version. The plugin gets a `version` then too (0018).
3. `gh workflow run programs` on `main`, and the run is green.
4. `gh run download <run> -n keelboard-programs`, then `sha256sum -c SHA256SUMS`. Look into `LICENSES.txt`: its first line has the version of the release.
5. `gh release create v0.1.0 --draft --target <commit of the run>` with the six files: the four programs, `LICENSES.txt` and `SHA256SUMS`. Look at it. **Publishing the draft makes it public:** the tag, the six files and the text. It can be deleted, but copies stay, and with immutable releases `v0.1.0` can't be used a second time.
6. `sh plugin/get.sh` on a Mac and on Linux, as a user does it. From then on it finds the newest release by itself.
7. A PR puts `0.2.0-dev` on `main`, and the text below in place of the README's Install. Between step 2 and this one nothing else is merged.

The README's Install from then on:

```markdown
## Install

keelboard is a page on your own computer where Claude Code's questions wait for you. It works on a Mac
and on Linux.

The plugin itself is a few small files. **When you open Claude Code after that, it downloads the program:**
one file of about 5 MB, from [keelboard's page on GitHub](https://github.com/innovestrum/keelboard/releases)
into `~/.local/bin`. Then it starts the board. [More about that](docs/agents.md#the-first-start).

In a terminal, once for all your projects:

~~~sh
claude plugin marketplace add innovestrum/keelboard
claude plugin install keelboard@keelboard
~~~

Then open Claude Code in any project. Above the reply to your first or second message it says where the
board is. From then on the questions from every project are there, and each one says which project it is
from. You can also look at one project alone.

**You want to open the board on your phone too?** Type `/keelboard:setup` in Claude Code. Your phone needs a
key, this computer doesn't.

You would rather do it yourself? [Install it by hand](docs/run.md#by-hand).
```

No image goes to a registry, and nothing to crates.io.

## Rejected

- **[cargo-dist](https://github.com/axodotdev/cargo-dist)** 0.34.0. It is maintained and does all of this and more. Its own generated workflow has 395 lines, starts with `contents: write` and publishes when a tag is pushed. Here that is a person's step.
- **[upload-rust-binary-action](https://github.com/taiki-e/upload-rust-binary-action)** and the like: they upload to a release, with the right to write.
- **[cargo-about](https://github.com/EmbarkStudios/cargo-about)** 0.9.3 for the licence texts. For a crate without one it takes the general text, which names no author, and says so [only in its debug log](https://github.com/EmbarkStudios/cargo-about/blob/0.9.3/src/generate.rs#L141-L157). It knows nothing of SQLite's words, the standard library or musl.
- **[cargo-3pl](https://github.com/ankane/cargo-3pl)** 0.2.0: it can fail on a missing text, but lists the crates of all systems and of the tests too.
- **`keelboard` prints the texts:** 250 KB more in the program, and its build would need the file first.
- **`~/.local/share/keelboard/` for the texts:** the usual place beside `~/.local/bin`. But `get.sh ~/tools` would then write into `~/share`, which nobody named, or need a second rule.
- **`cargo binstall`:** only for people who have cargo.
- **One Mac program for both processors:** twice the size, and it saves one line in the script.
- **Building the Intel program on Apple silicon now:** it couldn't be tried on its own kind.
- **`/usr/local/bin`:** on every `PATH`, but it needs an administrator.
- **A build number or the commit in the version:** a build script more, for a difference that only we would look at.
- **At the first start: wait for the download** and have the board's address above the first message. The first impression would be a Claude Code that hangs.
- **At the first start: the MCP server waits for the program** and announces its tools later. That is a program of its own in shell, for one session on each computer.
- **At the first start: ask first.** It is the set-up again, and a question in the chat for the plugin's sake. The owner wants none.
- **At the first start: replace an older program.** It is in the same folder as one that the user built with cargo, and nothing tells the two apart.
- **Only `curl … | sh`:** 0022 has the reasons against it. The script allows it; no text of ours tells a user to do it.

## Failure and abuse cases

- A crash or kill mid-operation: `get.sh` writes into a hidden folder of its own beside the program. The old program is whole, and at most that folder is left. Between the two renames the old program has the new texts.
- A concurrent or repeated call: two calls have two such folders, and the last rename wins. If a release comes out between the checksums and the files, they don't match, and a second try gets all from the new one. Two calls that fetch two different releases at the same moment can leave the program of one with the texts of the other. There is no lock against that: the next call puts it right.
- A hostile or malformed input: a wrong or missing checksum, of the program or of the texts, `http`, a redirect to it, and a server without a valid certificate are refused. Whoever controls the release or this repository controls the program.
- A resource exhausted: with a full disk the download fails before anything is replaced.

At the first start:

- A crash or kill mid-operation: as above, and the next try is an hour later. If the program is there and the board isn't, the next session starts it as always; only the line may be lost.
- A concurrent or repeated call: one fetches, also if the last try is an old one. Two can only if one was killed in the milliseconds while it looked, and an hour later two come at the same moment; `get.sh` can take that.
- A hostile or malformed input: a reason is text from the system, with paths in it. It is cut to one sentence, and what could end the JSON is made harmless. A project that the user trusts can run commands of its own anyway; without that trust Claude Code starts no hooks.
- A resource exhausted: if the plugin's own folder can't be written either, nothing is begun and nobody is told, since it couldn't be remembered.

## Compliance

The workflow `programs`; `.github/scripts/test_get.py` has a test for each refusal of `get.sh`, runs on every PR with a stand-in and on the four runners with the real program. `tests/first_start.rs` holds the first start, with the plugin's own lines and a stand-in for `curl`: the session isn't held up, two fetch once, each failure is said once, an older program stays, nobody at the session means no request, and `KEELBOARD_DOWNLOAD_URL` names no other place. `test_licences.py` does the same for a crate without a licence text, and the job `licences` in `programs` holds it for the real ones. A review refuses a write permission, a secret, or an action of somebody else in `programs.yml` without a new record.
