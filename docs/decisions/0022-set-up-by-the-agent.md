# 0022: The user's agent sets the board up, and a command checks it

- Status: Proposed
- Issue: #141. What the owner decided is there: one project first, the user's agent does the set-up from one sentence, one question, and then it checks what it has opened
- Builds on: [0015](0015-command-line-for-agents.md), [0018](0018-claude-code-plugin.md), [0019](0019-two-doors.md)

## Context

To get to a first answer took six steps by hand, and each is one that an agent can do. Two things are different from an ordinary installation: the board has a door without a key, so one wrong `-p` opens it to a network, and at the start nothing of ours is on the computer that could run.

## Decision

**One sentence, one page, one command.**

- **The sentence** has the address of the page: "Set up keelboard for this project: https://raw.githubusercontent.com/innovestrum/keelboard/main/docs/setup.md". It works before anything is installed.
- **The page, [`docs/setup.md`](../setup.md),** is written for the agent. At its top stands what the agent never does: install unasked, open the board to a network, touch a key, answer a question. Its address is the plain text, and it asks to be read with `curl`, because Claude Code's own tool for addresses [may hand on a summary](https://code.claude.com/docs/en/tools-reference#webfetch-tool-behavior).
- **The command, `keelboard doctor`,** looks at three things and says for each what to do. Exit code 1 if one is wrong.

| It looks at | And finds |
|---|---|
| The program | not on the `PATH` of the session, or another `keelboard` before it |
| The board | none there, something else there, or a caller that it refuses. If all is well: the role under which this project's agents ask |
| The home door | whether it opens without a key at the computer's own address in the network |

**How it looks at the door:** as a program elsewhere in the network would try it, with `Host: 127.0.0.1` and a role's name. It asks the system for the address that this computer has in its network. Docker publishes `-p 8080:8080` on all addresses at once, so one is enough. It never sends a token there. "Closed" it says only if that address refused it. With no network, or no reply, it says that it couldn't look. If `KEELBOARD_URL` is that of the outside door, it says that the home door wasn't looked at.

**The first question is a real one:** which decisions the user wants to be asked about. The answer goes into `CLAUDE.md`. So the set-up shows the whole way of a question, and the project's file changes by the user's own word.

**The plugin and the place it comes from are noted for this project only** (`--scope local` for both), with the user's yes to step 2. The role is named after the folder (0018), so no setting is written for it.

**The desktop app has to be opened again.** It takes the `PATH` from the shell's profile, but only when it starts. A setting can't replace that: [Claude Code ignores](https://code.claude.com/docs/en/settings-reference#env) a `PATH` from its settings file in a session of the desktop app.

## What it doesn't do

- **It downloads nothing finished.** On a Mac the program is built, with Rust. A finished one is a release, and the first release is the owner's own decision.
- **`doctor` doesn't compare the builds** of board and program: both say 0.1.0 until there are releases. A call that an older board doesn't know is refused and says so.
- **It doesn't see** a tunnel or a proxy to the home door, Docker before 28 on Linux, or a port that somebody published on one chosen address. The page and `run.md` name them.
- **It doesn't read the project's settings.** In a session of Claude Code it has them from the environment; in a terminal the address of another board has to be said.
- **It says nothing of the plugin.** That is Claude Code's, and `claude plugin list` shows it.

## Rejected

- **The page alone,** with `curl` and an address to look up. The commands for that address differ between systems, an agent has to judge the reply, and no test can hold it.
- **A command that installs,** `keelboard setup`. It needs the program first, which is the longest step.
- **An install script,** `curl … | sh`. It asks for trust in what nobody reads, and an agent can explain and ask where a script can't.
- **No program on a Mac, but `docker exec`** in its place. It would save Rust. But a program in the container sees none of the project's files, so no pictures, and it doesn't notice when Claude Code ends.
- **A board without Docker as the usual way.** One build less on a Mac, but nothing keeps it running.
- **Writing the role into the project's settings.** The plugin has it from the folder, and `doctor` says which it is.
- **JSON from `doctor`,** as from the other commands. A person runs it too, and an agent reads the lines as well.

## Failure and abuse cases

- A crash or kill mid-operation: each step of the page looks first at what is there, so it can be followed again. A board that is there is never removed.
- A concurrent or repeated call: `doctor` changes nothing. Before the first question the page has the agent look whether it was asked already.
- A hostile or malformed input: what answers at an address is a board only if it speaks like one. What `doctor` prints has nothing in it that a terminal obeys. The page comes from this repository over HTTPS: whoever can change `main` can change it, as they can change the program.
- A resource exhausted: each look has a limit of 3 s.

## Compliance

`tests/doctor.rs` runs the binary on a board that is closed, one that is open to the network, an outside door, another service and none. A review refuses a line in `docs/setup.md` that has the agent open a port to a network, make a key or answer an ask, and compares its commands with those in the README and `run.md`.
