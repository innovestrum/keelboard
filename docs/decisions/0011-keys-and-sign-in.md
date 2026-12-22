# 0011: Keys for the owner and the agents

- Status: Accepted (owner, 2026-12-22, [#16 decision](https://github.com/innovestrum/keelboard/issues/16#issuecomment-7931941704))
- Issue: #16
- Builds on: [0009](0009-default-page-and-api.md), [0010](0010-tools-first.md). Moves [0005](0005-blob-storage-and-rotation.md) and, with the second PR, 0009; see [What this moves](#what-this-moves).

## Context

Any program that reaches the port can read the asks and answer as the owner (0009). The owner chose two things ([#16 decision](https://github.com/innovestrum/keelboard/issues/16#issuecomment-7931054840)): the owner signs in with a key that the board makes once and the owner keeps in a password manager, and `sha2` comes in so that the board stores only hashes.

It is built in two PRs. **The first makes the keys and changes no route:** a board that asked for a key before its page has a form would lock the owner out. The second puts the check on the routes and the form on the page.

## Decision

### Keys and commands (first PR)

| Command | What it does |
|---|---|
| `owner-key` | Makes the owner's key and shows it once. Refused unless it writes to a terminal |
| `role-token <role>` | Makes the role's token and prints it once, and nothing else, so it can go straight into a file |
| `revoke <role>` | Ends the role's token. Its asks stay |
| `roles` | Lists the roles that have a token, with the time it was made |

- **A new key or token ends the one before it at once.** There is one per holder.
- **A key** is `kbo_` (owner) or `kbr_` (role) and 32 bytes from the operating system, as hex. The prefix lets a secret scanner find a leaked one.
- **The board stores its SHA-256.** A slow password hash isn't needed: 256 random bits can't be guessed.
- **They live in `access.db`, a file of its own in the data directory,** readable by the board's user only. So an export never carries them, and the board's own schema and migrations don't change. It uses SQLite's rollback journal, not WAL: writes are rare, and at rest there is one file.
- **The commands run beside a live server,** through `docker exec`. The server is to open the file for every request and keep nothing of it, so a revoked token stops at once. A file that was removed, to end all keys, or replaced counts at once too; a handle kept open would go on accepting the old keys.
- **They take the shared lock of the data directory,** like a server ([0006](0006-export-archive-format.md)), so none runs during an import.
- **They refuse a directory without a board.** Otherwise a mistyped path would get a keys file, and an import needs an empty directory.
- **No command takes a key as an argument,** because the process list would show it.

### The check (second PR)

- One check for the owner's routes and files, one for the agents' routes (#63). Both come before any store call.
- The browser keeps the sign-in in `localStorage` and sends it in a header. A cookie would also go to every other port of the same address, `__Host-` ones too (tested in Chrome 159). Pictures need a cookie, because `<img>` sends no header; that one opens files only.
- Each answer records `"auth": "owner-key"`.

### What a key stops, and what it doesn't

| | |
|---|---|
| Another device or program that has no key | Stopped, once the second PR is in |
| An agent that uses its role token to answer | Stopped, once the second PR is in |
| An agent that makes itself a new owner key with the command | **Not stopped, but it shows:** the owner's key stops working, and the owner is signed out |
| An agent that copies the owner's key, from a terminal or a browser profile | **Not stopped, and it doesn't show** |
| An agent that writes to `access.db` or `board.db` | **Not stopped, and it doesn't show** |

The last three need an agent under the owner's user or with access to Docker. That is the open risk of 0010, and it stays open until hosting is decided. For the same reason, tokens keep honest agents apart: under one user, any agent can read another role's token file.

### Smaller decisions, accepted with this record

1. A sign-in ends after 30 days without use. This is fixed, not a setting.
2. The page's own three files load without a sign-in: they contain no board data, and the form has to load.
3. A board without an owner's key starts closed, with its asks kept. After a restore the owner's key and the tokens are made again.
4. The roles are the ones a token was made for. "From the environment or the host's keychain" in #16 is about where the agent keeps its token.
5. An agent may make a role token itself. The owner's key is for the owner to make, in their own terminal.

### What this moves

- **0005 rejected `getrandom` as a direct dependency,** because blob ids need only be unique. Keys have to be secret, so it comes in. The second PR also draws blob ids from it, because the cookie for files relies on them.
- **0009's `401 not_owner` splits in the second PR:** `401 signed_out` without a valid key, `403 not_owner` for a role token.

### Dependencies

`getrandom` 0.4 was already in the binary through `jsonschema`. `sha2` 0.11 brings six small crates. The PR states the size before and after.

## Rejected

- **A one-time link for each sign-in** (the owner's choice was the key). An agent that runs the command would get in while the owner stays signed in.
- **A passkey from the start.** #71 adds it for `sensitive` asks.
- **Tokens in the board's environment.** `docker inspect` shows them, and each change needs a restart.
- **Making the owner's key at the first start.** It would end up in the log.
- **The keys inside `board.db`.** Every export would carry their hashes.
- **Our own SHA-256.** Little code, but a mistake in it would be silent.

## Failure and abuse cases

- A crash or kill mid-operation: each change is one SQL statement, so the old key or the new one is stored, never none. If the kill comes before the new key is shown, the command is run again.
- A concurrent or repeated call: a second command waits up to 5 s for the first. Two runs for one role: the last one wins.
- A hostile or malformed input: only the exact form of a key is hashed and looked up. A role name is checked before use, and a refusal doesn't repeat it, since it may be a token pasted by mistake. Any other database under the name `access.db` is refused and left alone.
- A resource exhausted: on a full disk the old key stays. There is one short row per role.

## Compliance

`tests/access.rs` drives the commands: a token replaced and revoked beside a running server, a keys file removed, a running import, a killed `owner-key`, eight commands that race to create the file, `owner-key` with and without a terminal, an export and its restore. `container_smoke.sh` does it in the read-only container. `Secret` has no `Display` and a mute `Debug`; a review refuses a key in a log line, an error or an argument, and a server that keeps the file open or remembers who held one.
