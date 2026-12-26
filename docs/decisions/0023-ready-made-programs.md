# 0023: Ready-made programs for Mac and Linux

- Status: Accepted (owner, 2026-12-26, [#165 decision](https://github.com/innovestrum/keelboard/issues/165#issuecomment-8081062968))
- Issue: #165. The owner's words (voice calls, 2026-12-26): ready-made programs, Mac and Linux first, Windows later ([#164](https://github.com/innovestrum/keelboard/issues/164)). The first public release is a word of its own, in chat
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
- **GitHub's own runners and GitHub's own actions only.** They cost nothing for a public repository. 0003 pins the actions of others to tags because a moved tag can leak nothing there. Here it could change a program that users start, so there are none.
- **The workflow can't publish.** It has `contents: read` and no secret. The files stay with the run, for 14 days, and only somebody signed in to GitHub gets them.

GitHub [ends its Intel Macs in the autumn of 2027](https://github.com/actions/runner-images/issues/15456). After that the Intel program can be built on Apple silicon, but not tried on its own kind.

### Versions

- **`version` in `Cargo.toml` is the only number.** `keelboard --version` says it, as do the first line of the board, its refusal of a call that it doesn't know, and the MCP server.
- **On `main` it ends in `-dev`,** from now on `0.1.0-dev`. The PR of a release takes that off, and the next one puts `-dev` behind the next number. So a build of `main` doesn't pass for a release, as long as nothing else is merged between those two PRs. Two builds with `-dev` can't be told apart.
- **Before 1.0,** the middle number goes up when a board and a program of different numbers may not understand each other, the last one otherwise.
- **The program and the board can be compared** once there are two releases: the board says its number when it refuses a call that it doesn't know, so an older one names itself already. The place for it is `keelboard doctor`, planned in [#141](https://github.com/innovestrum/keelboard/issues/141).

### Getting it

`plugin/get.sh [<folder>]`, 80 lines of shell that need `curl`. It is part of the plugin, so a skill has it where the user has the plugin, and somebody can read it first. Nothing calls it yet: how the set-up uses it is [#141](https://github.com/innovestrum/keelboard/issues/141).

- **It picks the file, compares its checksum, starts it once with `--version`,** and only then renames it to `keelboard`. A rename leaves the program that runs its own file. If anything fails, the old one stays.
- **`~/.local/bin`** needs no administrator, and Claude Code installs itself there too. Neither macOS nor every Linux has it on the `PATH`. The script says so, with the line to add, and names another `keelboard` that comes first. Claude's desktop app takes the `PATH` from the shell's profile when it starts (found for #141), so the same line serves it once it is opened again. It changes no profile: that takes the user's yes.
- **HTTPS only,** after a redirect too. `KEELBOARD_DOWNLOAD_URL` names another place than the newest release, such as one release: `https://github.com/innovestrum/keelboard/releases/download/v0.1.0`.
- **No ready one,** for FreeBSD say, or no release yet: it says how to build it.

### What a checksum is worth

`SHA256SUMS` lies beside the programs. It finds a damaged or a mixed-up file. It doesn't help against somebody who can change a release: they change both. Two things of GitHub's do, and both belong to the first release:

- **[Immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases):** nobody can change the files of a release afterwards, nor move its tag. One switch in the settings, and no code. **Turn it on before the first release.**
- **[Attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations):** a signed note of which workflow and commit a file comes from. Not now: each one goes into a public log that nobody can delete from, so it would publish something. The workflow would need two write permissions, and `gh attestation verify` wants a user who is signed in to GitHub. Worth it when somebody asks for it, or when more than one person can release.

### macOS

- **Apple silicon starts nothing without a signature.** The linker puts one in that names nobody ("ad hoc"), and that is enough. Tried on macOS 27: without it the program is killed at once (exit code 137), with a new `codesign -s -` it runs. An Intel Mac doesn't need one, and that program has none.
- **What `curl` fetches has no quarantine mark,** so macOS doesn't ask. Tried on the same Mac, with Gatekeeper on.
- **A browser sets that mark.** macOS then refuses the program, because no developer known to Apple has signed it. The way round it is [Apple's "Open Anyway"](https://support.apple.com/en-us/102445) in the settings, under Privacy & Security, or `xattr -d com.apple.quarantine <file>`. This is from Apple's page and not tried: it opens a window.
- **CI can't hold these three.** GitHub's Macs start a program without a signature, and one with the mark, too.
- **A developer's certificate** ("Developer ID", with Apple's check of each release, "notarization") would change the download in a browser only: no refusal. For `get.sh` nothing changes. It takes the Apple Developer Program, [99 USD a year](https://developer.apple.com/support/enrollment/), a secret in this repository, and a step in the workflow. Apple's note [can't be attached to a bare program](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow), so the first start needs the internet. The owner decides.

### The first release, step by step

None of this has happened. Each step is a person's, or an agent's after the owner's word in chat.

1. Before it, once: the licence texts of the crates inside go beside the programs ([#166](https://github.com/innovestrum/keelboard/issues/166)), and immutable releases are turned on.
2. A PR takes `-dev` off the version. The plugin gets a `version` then too (0018).
3. `gh workflow run programs` on `main`, and the run is green.
4. `gh run download <run> -n keelboard-programs`, then `sha256sum -c SHA256SUMS`.
5. `gh release create v0.1.0 --draft --target <commit of the run>` with the five files. Look at it. **Publishing the draft makes it public:** the tag, the four programs, the checksums and the text. It can be deleted, but copies stay, and with immutable releases `v0.1.0` can't be used a second time.
6. `sh plugin/get.sh` on a Mac and on Linux, as a user does it. From then on it finds the newest release by itself.
7. A PR puts `0.2.0-dev` on `main`, and takes the paragraph under `TODO(ADR-0023)` out of the README. Between step 2 and this one nothing else is merged.

No image goes to a registry, and nothing to crates.io.

## Rejected

- **[cargo-dist](https://github.com/axodotdev/cargo-dist)** 0.34.0. It is maintained and does all of this and more. Its own generated workflow has 395 lines, starts with `contents: write` and publishes when a tag is pushed. Here that is a person's step.
- **[upload-rust-binary-action](https://github.com/taiki-e/upload-rust-binary-action)** and the like: they upload to a release, with the right to write.
- **`cargo binstall`:** only for people who have cargo.
- **One Mac program for both processors:** twice the size, and it saves one line in the script.
- **Building the Intel program on Apple silicon now:** it couldn't be tried on its own kind.
- **`/usr/local/bin`:** on every `PATH`, but it needs an administrator.
- **A build number or the commit in the version:** a build script more, for a difference that only we would look at.
- **Only `curl … | sh`:** 0022 has the reasons against it. The script allows it; no text of ours tells a user to do it.

## Failure and abuse cases

- A crash or kill mid-operation: `get.sh` writes into a hidden file of its own beside the program. The old program is whole, and at most that file is left.
- A concurrent or repeated call: two calls have two such files, and the last rename wins. If a release comes out between the checksums and the program, they don't match, and a second try gets both from the new one.
- A hostile or malformed input: a wrong or missing checksum, `http`, a redirect to it, and a server without a valid certificate are refused. Whoever controls the release or this repository controls the program.
- A resource exhausted: with a full disk the download fails before anything is replaced.

## Compliance

The workflow `programs`; `.github/scripts/test_get.py` has a test for each refusal of `get.sh`, runs on every PR with a stand-in and on the four runners with the real program. A review refuses a write permission, a secret, or an action of somebody else in `programs.yml` without a new record.
