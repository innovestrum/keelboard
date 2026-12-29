# 0023: Ready-made programs for Mac and Linux

- Status: Accepted (owner, 2026-12-26, [#165 decision](https://github.com/innovestrum/keelboard/issues/165#issuecomment-8081062968))
- Issue: #165, and #166 for the licence texts. The owner's words (voice calls, 2026-12-26): ready-made programs, Mac and Linux first, Windows later ([#164](https://github.com/innovestrum/keelboard/issues/164)). The first public release is a word of its own, in chat
- Changed by #177 (accepted by the owner, 2026-12-27, [#177](https://github.com/innovestrum/keelboard/issues/177#issuecomment-8106191273)): [the first start](#the-first-start) gets the program by itself. That nothing has to be set up is the owner's word ([#142 decision](https://github.com/innovestrum/keelboard/issues/142#issuecomment-8099082377)); how it is done here is new
- Changed by #176, accepted (owner, 2026-12-27, [#176 decision](https://github.com/innovestrum/keelboard/issues/176#issuecomment-8108174941)): the README's Install for after the release is the one that is there, without its paragraph on building. The set-up is `/keelboard:settings` ([0022](0022-set-up-with-the-plugin.md))
- Changed by #248 (accepted, owner, 2026-12-28, [#248 decision](https://github.com/innovestrum/keelboard/issues/248#issuecomment-8134085394)): CI makes a release up to a draft, a person publishes it ([who does what](#a-release)); the plugin has the program's number, and users get the plugin of a release ([which plugin a user gets](#which-plugin-a-user-gets))
- Changed by #288 (accepted, owner, chat, 2026-12-28, [#288](https://github.com/innovestrum/keelboard/issues/288)): each release has an entry in the official MCP registry ([what it says](#the-entry-in-the-mcp-registry))
- Changed by #287, accepted (owner, chat, 2026-12-28, [recorded](https://github.com/innovestrum/keelboard/issues/287#issuecomment-8154788291)): the plugin names one version of the program and the checksums of its files, and takes no other ([what that is worth](#what-a-checksum-is-worth)). The tag of a release is therefore one commit after the built one ([the commit with the checksums](#the-commit-with-the-checksums)). What the owner does at a release stays the same
- Changed by [0033](0033-a-plugin-that-downloads-nothing.md#the-line), accepted (owner, 2026-12-29, [#323 decision](https://github.com/innovestrum/keelboard/issues/323#issuecomment-8187525318)): for the directory's plugin alone there is a `curl … | sh`, `install.sh`, which brings `get.sh` and `program.txt`. For the one of our marketplace the refusal below stays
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
- **A PR doesn't wait for Apple silicon** (owner, 2026-12-26, [#181](https://github.com/innovestrum/keelboard/issues/181)). GitHub often has no such Mac free: 6 times in a day the job was ended without a start, three of them in a row on #178. So on a PR that build is left out, and with it the step that puts all four together. On `main`, by hand and for a release all four are built and tried. What breaks on Apple silicon alone is seen after the merge.
- **GitHub's own runners and GitHub's own actions only.** They cost nothing for a public repository. 0003 pins the actions of others to tags because a moved tag can leak nothing there. Here it could change a program that users start, so there are none, and GitHub's own are pinned to a commit.
- **The workflow can't publish.** It has `contents: read` and no secret. The files stay with the run for 14 days, and only somebody signed in to GitHub gets them. [`release`](#a-release) calls the same workflow, so a release has no build of its own.

GitHub [ends its Intel Macs in the autumn of 2027](https://github.com/actions/runner-images/issues/15456). After that the Intel program can be built on Apple silicon, but not tried on its own kind.

### Versions

- **`version` in `Cargo.toml` is the number.** `keelboard --version` says it, as do the first line of the board, its refusal of a call that it doesn't know, and the MCP server. The plugin's `plugin.json` has the same one, also on `main`, and `tests/plugin.rs` compares the two.
- **On `main` it ends in `-dev`,** such as `0.2.0-dev`. The PR of a release takes that off, and the one after it puts `-dev` behind the next number. A release is built from one commit, so `main` can go on between the two, but for [the plugin at the first release](#which-plugin-a-user-gets). Only who builds `main` themselves in that time has a program that says the number of the release and isn't it. Two builds with `-dev` can't be told apart.
- **It is [semver](https://semver.org) with a 0 in front** (owner, 2026-12-28, [#248 decision](https://github.com/innovestrum/keelboard/issues/248#issuecomment-8134577219)). Claude Code takes any string as a plugin's `version` and only looks whether it has changed; Cargo, and Claude Code for `engines` and dependencies, want semver. Before 1.0 the middle number goes up when a board and a program of different numbers may not understand each other, the last one otherwise.
- **1.0.0 is the owner's word.** It promises that things stay as they are.
- **The program and the board can be compared** once there are two releases: the board says its number when it refuses a call that it doesn't know, so an older one names itself already. The place for it is `keelboard doctor`, planned in [#141](https://github.com/innovestrum/keelboard/issues/141).

### Getting it

`plugin/get.sh [<folder>]`, about 100 lines of shell that need `curl`. It is part of the plugin, so it is there where the user has the plugin, and somebody can read it first. [The first start](#the-first-start) and `/keelboard:settings` call it ([0022](0022-set-up-with-the-plugin.md)).

- **It takes one version and no other.** `plugin/program.txt`, beside the script, has the version and the SHA-256 of each of its files. The address is that of this release, never the newest one. A file with another checksum, a file without one, and a program that says another version are refused, wherever they come from.
- **So a newer program comes with a newer plugin.** After an update of the plugin the old program stays, as before, until the user asks for the newer one: `/keelboard:settings`, or `get.sh` and [`keelboard upgrade`](0027-upgrade-of-a-board-in-use.md). In a clone, `main` names the last release.
- **It picks the file, compares its checksum, starts it once with `--version`,** and only then renames it to `keelboard`. A rename leaves the program that runs its own file. If anything fails, the old one stays.
- **The licence texts come with it** (#168), as `keelboard-LICENSES.txt` in the same folder, and the script says where they are. Both files are fetched and compared before either is put in place, the texts first. So a new program is never without its texts. If the second rename fails, the old program stays with the new texts beside it, the script says so, and a second try mends it.
- **Why beside the program:** the script writes only into the folder that it was given, whichever that is, and one rule fits all. A file that isn't executable is no command, also in a folder on the `PATH`.
- **`~/.local/bin`** needs no administrator, and Claude Code installs itself there too. Neither macOS nor every Linux has it on the `PATH`. The script says so, with the line to add, and names another `keelboard` that comes first. Claude's desktop app takes the `PATH` from the shell's profile when it starts (found for #141), so the same line serves it once it is opened again. It changes no profile: that takes the user's yes.
- **HTTPS only,** after a redirect too. `KEELBOARD_DOWNLOAD_URL` names a mirror, a folder with the files of the same release. The tests use it, and somebody whose network doesn't reach GitHub can, by hand. It can't bring another program. The plugin itself never uses it: the first start and `/keelboard:settings` take it away.
- **No ready one,** for FreeBSD say, or the release is gone: it says how to build the same version, and ends with exit code 3. A place that can't be reached is no reason to build, and gets a 1 like all else.

### The first start

Install the plugin, open Claude Code, and the board is there. The plugin holds no program, so its start hook gets a missing one: `plugin/first-start.sh`, which `run.sh` calls if no program here knows the hooks.

- **Behind the session's back.** The hook ends at once, and `get.sh` goes on without it, also if the session ends (tried: a window closed in the middle of the download, with the board there 10 seconds later). A hook that Claude Code itself runs in the background (`async`) can't show the user anything, says [its page](https://code.claude.com/docs/en/hooks#how-async-hooks-execute).
- **The board starts in the same session,** as soon as the program is there, and Claude's next question is on it: the hooks look for the program each time. The board for all projects starts even if the session that fetched has none, such as one in the home folder, since others may be open. Only for a session that names a board itself, by `KEELBOARD_URL` or a token, nothing is started (0025).
- **The MCP tools come with the next session,** or after `/mcp` and "Reconnect". The server of the first one has started without a program, so it has no tools and no instructions, and `/mcp` shows it connected with none. Claude notices nothing, or reads in the skill `ask` that without tools it asks in the chat. That is where the hooks take the question from.
- **The user reads one line, once,** above Claude's reply to their next message: that the program was fetched, where it and its licences are, and the board's address. A second entry on `UserPromptSubmit` shows it. Of several open sessions one has it.
- **A failure is one line too,** with the reason, and it isn't said again until the reason is another one. Otherwise everybody without a network would have it in each session. What `get.sh` and `curl` said in full is in the plugin's own folder, `~/.claude/plugins/data/keelboard-keelboard/log`.
- **It tries at most once an hour, for the whole computer,** and only when a session opens. An hour, because a network is mostly back by then and a try without a release is one small request; and because a slow download has to be over before another session begins one: `get.sh` gives each of its two files 500 seconds, and as many again for second tries. A line below 10 KB a second is too slow for that.
- **Two sessions at once fetch once.** Whoever makes the file `turn` in the plugin's folder looks whether the last try is old enough, and if so renames the file to `tried`, the sign of the new one. That counts for nothing after an hour, so a try that was killed is in nobody's way. The shell itself makes the file (`set -C`): the `mkdir` of Ubuntu 26.04 told two at the same moment that they had made the folder, in 108 of 400 rounds of eight (#196).
- **A program that is there is never replaced here,** also if it comes while this one is fetched. One that is too old for the hooks, or doesn't start, on the `PATH` or in `~/.local/bin`, is named once and left: the user may have built it. `/keelboard:settings` brings a newer one with their yes.
- **With nobody at the session** (`claude -p`, CI, the Agent SDK) nothing is fetched, by the rule of 0024, and no line is used up. Nor in Claude Code's cloud sessions, where nobody could open the board.
- **Installing the plugin is the user's yes, so they have to know it before.** The README says it above the command, and the plugin's description says it. The place is written down in the plugin: `KEELBOARD_DOWNLOAD_URL` doesn't count here, since a project can bring variables along for its own agents. Other variables lead `curl` elsewhere too, but no file from there passes the checksums. That is no wall against a project: one that the user trusts can run any command anyway. What the checksum is worth is [below](#what-a-checksum-is-worth).
- **The two hosts** stand in `plugin.json` too, under [`network`](https://code.claude.com/docs/en/plugins/manifest-reference). It only declares them, and `claude plugin validate` lists them: nothing is allowed or blocked by it.
- **Who has the plugin already** gets this with its next update, and has read nothing before. There was no release then, so these are few, and the line tells them.

### What a checksum is worth

The checksums are in the plugin, in `program.txt`, and Claude Code has fetched that from the repository, apart from the program. So they find a damaged or a mixed-up file, and also one that somebody has changed in a release or on the way, together with the checksums beside it. The plugin of 0.1.0 had them only from beside the program (#287), where whoever changes one changes both.

- **What they don't help against:** somebody who can write to this repository. They can make a release, and name it on `main`.
- **Catalogs of plugins ask for this.** One with a security check wants the checksums in the plugin, and no variable that leads the download elsewhere ([buildwithclaude#1126](https://github.com/davepoon/buildwithclaude/issues/1126)). It is no promise that they take us: the same person refused another plugin because it fetches a ready-made program at all, "even with SHA-256 pins" ([#1051 there](https://github.com/davepoon/buildwithclaude/issues/1051)), and so may Claude's own directory ([#247](https://github.com/innovestrum/keelboard/issues/247)).
- **`SHA256SUMS` stays beside the programs:** the plugin of 0.1.0 reads it, and so can a person.

Two things of GitHub's go further:

- **[Immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases):** nobody can change the files of a release afterwards, nor move its tag. One switch in the settings, on since 2026-12-28. GitHub then makes a note of its own for each release, with the tag, the commit and the files, which `gh release verify` reads.
- **[Attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations):** a signed note of which workflow and commit a file comes from. Not now: each one goes into a public log that nobody can delete from, so it would publish something. The build would need two write permissions, and `gh attestation verify` wants a user who is signed in to GitHub. Worth it when somebody asks for it, or when more than one person can release.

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

### A release

**CI makes it, a person publishes it.** The workflow [`release`](../../.github/workflows/release.yml) starts by hand, on `main` and with the number, and ends in a draft: the tag to be, the four programs, `LICENSES.txt`, `SHA256SUMS` and the text. People with write access see a draft, nobody else does, and it makes no tag. All that can be seen before is [the branch with the checksums](#the-commit-with-the-checksums). Publishing it is one press, and [can't be taken back](#if-something-is-wrong-after-it).

1. **The number.** A PR takes `-dev` off in `Cargo.toml`, `Cargo.lock` and `plugin.json`, and brings the text, `.github/releases/<number>.md`. It is written by hand, for somebody who has never seen keelboard, and reviewed like all else. The one of `0.1.0` also takes out what says that there is no release, each marked `TODO(ADR-0023)`: in the README, twice in `docs/agents.md` and in `docs/develop.md`.
2. **The draft.** Once `ci` is green on `main`: `gh workflow run release -f number=0.1.0`. A job that ended without a start, or a `ci` that wasn't through yet: `gh run rerun <run> --failed`, as often as it takes. If a later merge has cancelled that commit's `ci`, run that one again first. The programs that are there already are kept for 14 days. At the first release the README promises, from the merge of step 1 until step 3, a download that isn't there yet, so do them in one sitting.
3. **A look at the draft,** and the owner's word in chat. The links in the text that name the tag lead nowhere until it is published. Then the owner presses "Publish release" on its page. This makes it public: the tag on the commit with the checksums, the six files, the text.
4. **The trial from outside.** The workflow [`released`](../../.github/workflows/released.yml) starts by itself, gets the program with the released `plugin/get.sh` and its checksums from the public address on all four kinds of computer, starts a board and asks. By hand: the two steps of the README on a computer, or in a home folder, without keelboard.
5. **The next number.** A PR puts `0.2.0-dev` into the same three files and the released tag into `.claude-plugin/marketplace.json`, [below](#which-plugin-a-user-gets), and `server.json`. It takes `plugin/program.txt` over from the tag. `tests/plugin.rs` refuses one without the others, `test_release.py` a tag that isn't there, and `release.py fits` checksums that aren't those of the release: so not before step 3.
6. **The entry in the MCP registry,** after that PR: `gh workflow run registry`, [below](#the-entry-in-the-mcp-registry).

**No draft is made** if the run isn't on `main`, the number differs from one of the files or has `-dev`, a tag, a release or a draft of that number is there, the text is missing, a program didn't build or didn't pass its trial, `ci` has no whole green run for the commit, a file is missing or too many, or a checksum doesn't fit. Nor is one made if the commit with the checksums changes anything else. After it is made, the job compares what GitHub has with what it sent. A draft that is wrong is deleted by a person, and the run can begin again.

- **One job may write contents,** the one that makes the draft and the commit with the checksums. It builds nothing, and has the files from the jobs before it. `test_release.py` holds that no other job in the repository has a right to write, but for what CodeQL finds: `security-events`, which publishes nothing (#249), and `id-token` for [the entry in the MCP registry](#the-entry-in-the-mcp-registry). GitHub knows no smaller right than `contents: write`: with it the job could publish too. It is `--draft` in `release.py` that keeps it from that.
- **By hand and not by a pushed tag:** a tag is public before anything has been built, and with immutable releases it would be the wrong thing to have to take back.
- **Tried on 2026-12-28** up to the draft, with the number `0.0.0-trial` on a branch of its own ([run](https://github.com/innovestrum/keelboard/actions/runs/52189930013)): all four programs, the six files and the text as sent, seen by nobody without a sign-in, and no tag. The branch had gone on by then. The same job once more refused a second draft. The draft is deleted. For the trial three checks of `release.py` were changed: that it is on `main`, the form of the number, and the green `ci`, which a branch without a PR has none of. The first two have tests only. The question for a green `ci` was asked from there, and by hand about two commits of `main`, with the right answers. Not tried, since each would publish: the last press, and `released` against a real release. That one ran there against nothing, and said so on a Mac and on Linux.

#### The commit with the checksums

The plugin of a release has to name the checksums of its programs, and they are known only once these are built. So the last job of `release` puts one commit on top of the built one. It changes `plugin/program.txt` and nothing else, and the job asks GitHub whether that is so before it makes the draft. The tag goes on this commit.

| | More steps at a release | What users get if it stops half-way |
|---|---|---|
| **`release` writes them in** | none | the release before, whole |
| The marketplace names a commit after the release | two PRs, one after the other: the second one names the commit of the first. `plugin/` stands still from the release until then | the release before. The tag's own plugin names the program before it |
| The programs are built before, and a PR brings their checksums | one PR, and the release takes the files of an earlier run. A merge between the two begins it all again | the release before |
| The plugin is a zip in the release, which the marketplace names (`archive`) | none | the release before. But no commit has the plugin with its own checksums, and catalogs name a commit |

- **It is on the branch `release/<number>`,** not on `main`. GitHub can aim a draft at any commit, but says nothing about one that is on no branch. The branch stays: without it GitHub would say of the released commit that it belongs to none. `main` gets the same file with step 5.
- **Anybody can look:** `git diff v<number>^ v<number>` is the whole difference between what was built and tested and what was released.
- **`git describe` on `main` doesn't find these tags,** and nothing here uses it.
- **`ci` was green for the commit before it.** Its own trial is `released`, on four kinds of computer.
- **If GitHub refuses the last press** because of the commit, nothing is public. Somebody with write access then sets the tag by hand, `git push origin origin/release/<number>:refs/tags/v<number>`, and the owner presses again: a draft takes a tag that is there.
- **If `main` has changed a workflow since the run began,** GitHub may refuse the branch or the draft: a workflow's token can't get [the right for that](https://docs.github.com/en/rest/releases/releases#create-a-release). Another try doesn't help then; a new run from today's `main` does.
- **Tried on 2026-12-28** by hand, with a branch `release/0.0.0-trial` that is deleted again: the commit, the comparison, a second time over the first, and Claude Code installing the plugin from it. **Not tried:** the same with the workflow's own token, a draft on such a commit, and the press.

#### Which plugin a user gets

Claude Code brings a plugin anew only when its `version` [is another one](https://code.claude.com/docs/en/plugins/loading.md#versions-and-updates). Tried on 2026-12-28 with Claude Code 2.1.358, a home folder of its own and a copy of this repository on the same computer:

| The marketplace on `main` names | Who has 0.1.0 | Who installs a day after the release |
|---|---|---|
| `./plugin`, and it changed under the same number | gets nothing, and isn't told | gets the changed one, which says 0.1.0 too, and keeps it: the real 0.1.0 has the same number |
| `./plugin`, with `0.2.0-dev` | gets what `main` has today, with the program of 0.1.0. If that lacks one of its hooks, it is "too old for this plugin", and there is no newer one | the same |
| the plugin of the tag `v0.1.0` | has the right one | gets 0.1.0, as the program |

So **from the first release on the marketplace names the tag of the last one,** with `git-subdir`. What `main` has reaches nobody before its release, and then everybody who updates. `tests/plugin.rs` knows the last release by its text in `.github/releases/`, and refuses a marketplace that names another one, so step 5 can't be forgotten by half. A number that was given up before it was public has its text deleted, or the marketplace would have to name a tag that nobody made.

- **Between publishing and step 5** a new user still gets the plugin of the release before, with the program of that release. Only the plugin of 0.1.0 brings the newest program. That goes well: a program knows the hooks of older plugins, or `run.sh` passes over it.
- **At the first release there is none before,** and `./plugin` is what users get until step 5. So from step 1 to step 5 of `0.1.0`, and only then, nothing that changes `plugin/` is merged.
- **From now until the first release** a plugin that is there already goes to `0.1.0-dev` once, and then stays as it is until `0.1.0`.
- **The marketplace itself is read from `main`,** its description too.
- **Who works on the plugin** starts it from the clone, `claude --plugin-dir ./plugin`: the marketplace doesn't lead there any more.

#### If something is wrong after it

What is public stays so: copies stay, and a number can't be used a second time, not even after the release and its tag are deleted. The way on is the next number, `0.1.1`, made like any other. Until it is there, new users can get the release before:

- **Before step 5** they get its plugin anyway. That one brings its own program, but for the plugin of 0.1.0, which brings the newest: there the bad release has to be deleted too.
- **After step 5** a PR takes the marketplace back: the tag and the number of the release before, its `plugin/program.txt`, and the text of the bad one deleted. Claude Code brings each plugin whose number is another one, a lower one too (tried). `v0.1.0` has no `program.txt`: it is in the history of `main`, and there too the bad release has to be deleted.
- **Deleting a release that the marketplace names** leaves new users without a program, and `get.sh` says so. Its tag stays: a marketplace that a user hasn't updated still names it.

No image goes to a registry, and nothing to crates.io.

#### The entry in the MCP registry

The workflow [`registry`](../../.github/workflows/registry.yml) puts [`server.json`](../../server.json) into the [official MCP registry](https://registry.modelcontextprotocol.io), where clients and other lists look for MCP servers. It is a name, a sentence, the number of the release and a link to [our instructions](../agents.md#mcp-server). It names no file to fetch: keelboard's MCP server needs a board, and the instructions bring one.

- **It is for good.** The text is [in the public domain, CC0](https://modelcontextprotocol.io/registry/terms-of-service). A version there can't be changed or taken away, only marked as `deprecated`, or as `deleted`, which hides it from the lists. So the heading that the link names has to stay: `test_release.py` holds it.
- **One job has `id-token: write`.** With it GitHub confirms to the registry whose repository this is, and no secret is needed. The registry looks at the owner only, not at the repository, branch or workflow: any job of innovestrum with this right can publish under `io.github.innovestrum/`. A PR from a fork can't get it.
- **The publisher is the registry's own program,** a fixed version with its checksum in the workflow. It gets our proof, so it is at least seven days old, as Dependabot's cooldown has it for the actions of others.
- **Marking an entry** is done by hand, by an owner of the organization: `mcp-publisher login github --token <token>`, a classic one with `read:org` alone, then `mcp-publisher status --status deprecated --message "<why>" io.github.innovestrum/keelboard <number>`. The sign-in without a token [doesn't reach an organization](https://github.com/modelcontextprotocol/registry/issues/1468).

## Rejected

- **[cargo-dist](https://github.com/axodotdev/cargo-dist)** 0.34.0. It is maintained and does all of this and more. Its own generated workflow has 395 lines, starts with `contents: write` and publishes when a tag is pushed. Here that is a person's step.
- **A branch or tag that moves with each release,** for the marketplace to name: it saves the PR after a release, and needs a second job that may write, to the repository itself. A tag that is locked needs neither.
- **No `version` in the plugin,** as before: each commit on `main` would reach users the same day, with a program of the last release.
- **The text out of the PR titles:** they are written for who works on keelboard, not for who uses it.
- **The number taken from `Cargo.toml`** and not typed: typing it is the moment to look at it.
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
- **Only `curl … | sh`:** 0022 has the reasons against it. Since #287 it doesn't work either: the checksums lie beside the script. For the directory's plugin alone 0033 lifts this, with an `install.sh` that brings both.
- **The checksums in `get.sh` itself:** the job that may write would change a program, not a list.

## Failure and abuse cases

- A crash or kill mid-operation: `get.sh` writes into a hidden folder of its own beside the program. The old program is whole, and at most that folder is left. Between the two renames the old program has the new texts.
- A concurrent or repeated call: two calls have two such folders, and the last rename wins. A release that comes out meanwhile changes nothing. Two calls from plugins of different versions at the same moment can leave the program of one with the texts of the other. There is no lock against that: the next call puts it right.
- A hostile or malformed input: a wrong or missing checksum, of the program or of the texts, a `program.txt` that is missing or names no version, a program of another version, `http`, a redirect to it, and a server without a valid certificate are refused. Whoever controls this repository controls the program.
- A resource exhausted: with a full disk the download fails before anything is replaced.

At the first start:

- A crash or kill mid-operation: as above, and the next try is an hour later. If the program is there and the board isn't, the next session starts it as always; only the line may be lost.
- A concurrent or repeated call: one fetches, also if the last try is an old one. Two can only if one was killed in the milliseconds while it looked, and an hour later two come at the same moment; `get.sh` can take that.
- A hostile or malformed input: a reason is text from the system, with paths in it. It is cut to one sentence, and what could end the JSON is made harmless. A project that the user trusts can run commands of its own anyway; without that trust Claude Code starts no hooks.
- A resource exhausted: if the plugin's own folder can't be written either, nothing is begun and nobody is told, since it couldn't be remembered.

At the entry in the MCP registry:

- A crash or kill mid-operation: the version is there or it isn't. The next run finds out.
- A concurrent or repeated call: a version that is there with the same text ends green and says so. With another text, or marked as outdated, it is red and says why, and nothing changes.
- A hostile or malformed input: the workflow takes none. A publisher with another checksum isn't started, and a `server.json` that the registry wouldn't take ends the run before the sign-in.
- A resource exhausted: a registry that is down is red. The run can begin again.

At a release:

- A crash or kill mid-operation: before the last step there is nothing to see. Within it the branch may be left without a draft, and the next run sets it anew; or a draft without all files, and the next run refuses because of it, and names it.
- A concurrent or repeated call: a second run waits for the first, and then finds its draft or its tag. Two drafts of one number would need somebody who makes one by hand in the same second.
- A hostile or malformed input: the number has to be three numbers with dots, and gets into the shell as a variable. Whoever may start the workflow may also publish without it.
- A resource exhausted: no free Mac ends the job, and a re-run goes on from there.

## Compliance

The workflow `programs`; `.github/scripts/test_release.py` has a test for each refusal of `release.py`, tries `released_try.sh` with a stand-in, and holds which job may write and which actions are used, runs the commands of `registry.yml` with stand-ins, and has the plugin of 0.1.0 fetch a later release; `release.py fits`, on each PR, compares `plugin/program.txt` with the release that the marketplace names, as GitHub has it; `tests/plugin.rs` the numbers and what the marketplace and `server.json` name; `.github/scripts/test_get.py` has a test for each refusal of `get.sh`, runs on every PR with a stand-in and on the four runners with the real program. `tests/first_start.rs` holds the first start, with the plugin's own lines and a stand-in for `curl`: the session isn't held up, two fetch once, each failure is said once, an older program stays, nobody at the session means no request, and `KEELBOARD_DOWNLOAD_URL` names no other place. `test_licences.py` does the same for a crate without a licence text, and the job `licences` in `programs` holds it for the real ones. A review refuses a write permission, a secret, or an action of somebody else in `programs.yml`, `registry.yml`, `release.yml` and `released.yml` without a new record.
