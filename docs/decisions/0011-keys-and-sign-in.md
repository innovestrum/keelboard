# 0011: Keys for the owner and the agents

- Status: Accepted (owner, 2026-12-22, [#16 decision](https://github.com/innovestrum/keelboard/issues/16#issuecomment-7931941704))
- Issue: #16
- The second PR adds the details under "How it is built"; the owner accepts them with its merge
- Extended by [#83](https://github.com/innovestrum/keelboard/issues/83): Accepted (owner, 2026-12-22, [#83 decision](https://github.com/innovestrum/keelboard/issues/83#issuecomment-7936553910)): `owner-key --copy`, in [Copying the key](#copying-the-key-83) and in what a key stops
- Builds on: [0009](0009-default-page-and-api.md), [0010](0010-tools-first.md). Moves [0005](0005-blob-storage-and-rotation.md) and, with the second PR, 0009; see [What this moves](#what-this-moves).

## Context

Any program that reached the port could read the asks and answer as the owner (0009). The owner chose two things ([#16 decision](https://github.com/innovestrum/keelboard/issues/16#issuecomment-7931054840)): the owner signs in with a key that the board makes once and the owner keeps in a password manager, and `sha2` comes in so that the board stores only hashes.

It is built in two PRs. **The first makes the keys and changes no route:** a board that asked for a key before its page has a form would lock the owner out. The second puts the check on the routes and the form on the page.

## Decision

### Keys and commands (first PR)

| Command | What it does |
|---|---|
| `owner-key` | Makes the owner's key, shows it once and signs every browser out. Refused unless it writes to a terminal |
| `owner-key --copy` | The same, but hands the key to the program after a pipe (#83) |
| `role-token <role>` | Makes the role's token and prints it once, and nothing else, so it can go straight into a file |
| `revoke <role>` | Ends the role's token. Its asks stay |
| `roles` | Lists the roles that have a token, with the time it was made |

- **A new key or token ends the one before it at once.** There is one per holder.
- **A key** is `kbo_` (owner) or `kbr_` (role) and 32 bytes from the operating system, as hex. The prefix lets a secret scanner find a leaked one.
- **The board stores its SHA-256.** A slow password hash isn't needed: 256 random bits can't be guessed.
- **They live in `access.db`, a file of its own in the data directory,** readable by the board's user only. So an export never carries them, and the board's own schema and migrations don't change. It uses SQLite's rollback journal, not WAL: writes are rare, and at rest there is one file.
- **The commands run beside a live server,** through `docker exec`. The server opens the file for every request and keeps nothing of it, so a revoked token stops at once. A file that was removed, to end all keys, or replaced counts at once too; a handle kept open would go on accepting the old keys.
- **They take the shared lock of the data directory,** like a server ([0006](0006-export-archive-format.md)), so none runs during an import.
- **They refuse a directory without a board.** Otherwise a mistyped path would get a keys file, and an import needs an empty directory.
- **No command takes a key as an argument,** because the process list would show it.

### Copying the key (#83)

The owner wanted one short command, without `grep`: `docker exec keelboard keelboard owner-key --copy | pbcopy`. The page shows it for the owner's system.

- **Standard output gets the key alone,** without a line end, so the clipboard holds exactly the key. Standard error says what to do with it and what has ended, never the key.
- **On a terminal it is refused,** before a key is made. Plain `owner-key` is still refused everywhere else, and its refusal doesn't name `--copy`: an agent that ran it by mistake would follow the hint and print the key.
- **A forgotten pipe is noticed only on a terminal.** `docker exec` without `-t` gives the program a pipe whether or not another program follows, and so does an agent that captures the output, with or without Docker. There `--copy` alone prints the key: on the owner's screen, or into the agent's output. The message beside it says to run the whole command again, which ends that key.
- **If the program after the pipe is missing,** the new key is lost and the old one has ended, and docker doesn't pass on what the board said about it. The next run makes another. So the page names the package that a Linux system may lack, and says to run the command again.
- **Tried:** `wl-copy` and `xclip` in Linux containers. On macOS, the command with `cat` in place of `pbcopy`; `pbcopy` itself took a key on 2026-12-22, before there was `--copy` (#83). `clip` on Windows hasn't been tried, and the page and the README say so.

### The check (second PR)

- One check for the owner's routes and files, one for the agents' routes ([0014](0014-agent-calls.md)). Both come before any store call.
- The browser keeps the sign-in in `localStorage` and sends it in a header. A cookie would also go to every other port of the same address, `__Host-` ones too (tested in Chrome 159). Pictures need a cookie, because `<img>` sends no header; that one opens files only.
- Each answer records `"auth": "owner-key"`.

How it is built:

| | |
|---|---|
| Sign-in | `kbs_` and 32 random bytes. The owner's key makes it and opens nothing else, so the key is sent once per browser |
| Files cookie | `kbf_` and the SHA-256 of a label and the sign-in. So each read of the board can set the same cookie again, although the board stores only hashes. It doesn't lead back to the sign-in. `HttpOnly; SameSite=Strict; Path=/_blob`, until the browser is closed |
| Its name | `keelboard_files_` and a random id of the board, so two boards on one host don't overwrite each other's |
| Stored | One row per sign-in in `access.db`: both hashes, when it was made and last used. Schema 2; a file from the first PR is upgraded when it is opened |
| Last use | Written at most once an hour, so an open page isn't a write per request |
| Clearing | Signing in deletes the ones that have run out |

- **The key is checked when it counts:** after a slow body has come in, and again after a poll's wait. Signing in looks the owner's key up again inside its write, so a sign-in with a key that is being replaced can't outlive it.
- **The role comes from the token.** The agents' routes (0014) ask the same `Door`, never a parameter.
- **What the log says:** signed in, signed out, and refused keys, at most one line a minute with a count. Never a key. A command says what it did on its own terminal; it can't write to the server's log.
- **A damaged `access.db` stops the start.** If it is damaged while the board runs, every request for the board or a file is refused.
- **A browser whose data was cleared** still counts as signed in until its 30 days are over, or until "Sign out everywhere".

### What a key stops, and what it doesn't

| | |
|---|---|
| Another device or program that has no key | Stopped |
| An agent that uses its role token to answer | Stopped |
| A slip: `owner-key` in a script or by an agent, without a terminal | Stopped: no key is made |
| The same with `docker exec -t`, which makes a terminal for a program that has none | **Not stopped:** the key is printed. Running it again ends that key |
| A slip: `owner-key --copy` without the pipe, through `docker exec` or wherever the output is captured, as an agent's is | **Not stopped:** the key is printed. Running it again ends that key |
| An agent that makes itself a new owner key with the command | **Not stopped, but it shows:** the owner's key stops working, and the owner is signed out |
| An agent that copies the owner's key from a terminal or the clipboard | **Not stopped, and it hardly shows:** the page counts one browser more, but only until the agent signs out again. After that only the log has a trace |
| An agent that copies a sign-in from a browser profile | **Not stopped, and it doesn't show** |
| An agent that writes to `access.db` or `board.db` | **Not stopped, and it doesn't show** |

The last four need an agent under the owner's user or with access to Docker. That is the open risk of 0010, and it stays open until hosting is decided. For the same reason, tokens keep honest agents apart: under one user, any agent can read another role's token file.

### Smaller decisions, accepted with this record

1. A sign-in ends after 30 days without use. This is fixed, not a setting.
2. The page's own three files load without a sign-in: they contain no board data, and the form has to load.
3. A board without an owner's key starts closed, with its asks kept. After a restore the owner's key and the tokens are made again.
4. The roles are the ones a token was made for. "From the environment or the host's keychain" in #16 is about where the agent keeps its token.
5. An agent may make a role token itself. The owner's key is for the owner to make, in their own terminal.

### What this moves

- **0005 rejected `getrandom` as a direct dependency,** because blob ids need only be unique. Keys have to be secret, so it comes in. Blob ids come from it too, because the cookie for files relies on them.
- **0009's `401 not_owner` splits:** `401 signed_out` without a valid key, `403 not_owner` for a role token.

### Dependencies

`getrandom` 0.4 was already in the binary through `jsonschema`. `sha2` 0.11 brings six small crates. The PR states the size before and after.

## Rejected

- **A one-time link for each sign-in** (the owner's choice was the key). An agent that runs the command would get in while the owner stays signed in.
- **The owner's key itself with every request.** The browser would have to keep the key itself, and "Sign out" couldn't end it.
- **A limit on attempts.** Guessing 256 random bits can't work, and a lockout would let any local program lock the owner out.
- **A passkey from the start.** #71 adds it for `sensitive` asks.
- **Tokens in the board's environment.** `docker inspect` shows them, and each change needs a restart.
- **Making the owner's key at the first start.** It would end up in the log.
- **The keys inside `board.db`.** Every export would carry their hashes.
- **Our own SHA-256.** Little code, but a mistake in it would be silent.
- **`--copy` that also takes a terminal** (#83). It would show the key to whoever forgot the pipe, where the board can still tell.

## Failure and abuse cases

- A crash or kill mid-operation: each change is one transaction, so the old key or the new one is stored, never none. If the kill comes before the new key is shown, the command is run again.
- A concurrent or repeated call: a second command waits up to 5 s for the first. Two runs for one role: the last one wins.
- A hostile or malformed input: only the exact form of a key is hashed and looked up. A role name is checked before use, and a refusal doesn't repeat it, since it may be a token pasted by mistake. A wrong key gets the same reply whatever is wrong with it, and the refusal of a malformed sign-in doesn't quote it. A cookie that another port plants opens nothing; pictures are missing until the page is loaded again. Any other database under the name `access.db` is refused and left alone.
- A resource exhausted: on a full disk the old key stays. There is one short row per role and per sign-in, and only the owner's key makes a sign-in.

## Compliance

`tests/access.rs` drives the commands: a token replaced and revoked beside a running server, a keys file removed, a running import, a killed `owner-key`, eight commands that race to create the file, `owner-key` with and without a terminal and with `--copy`, a copy that nobody takes, an export and its restore. `tests/door.rs` drives the check: every route with every kind of key, a key that ends during a poll or a slow answer, 30 days without use, sign-ins racing a new key, a board and a keys file from before, a damaged file, and a log without keys. `tests/page/check.mjs` signs in and out in Chrome, and lets a service on another port try. `container_smoke.sh` does it in the read-only container. `Secret` has no `Display` and a mute `Debug`; a review refuses a key in a log line, an error or an argument, and a server that keeps the file open or remembers who held one.
