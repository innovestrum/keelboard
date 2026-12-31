# 0022: The plugin connects a project, and the board runs as a plain program

- Status: Accepted (owner, 2026-12-26, [#141 decision](https://github.com/innovestrum/keelboard/issues/141#issuecomment-8082946645))
- Issue: #141. Decided by the owner there (2026-12-26): the plugin once on the computer, `/keelboard:setup` in each project, and a board without Docker that a hook starts when Claude Code opens
- Changed by [0025](0025-one-board-for-all-projects.md) (accepted, #174): one board for all projects. The plugin puts each project on it by itself, and `connect` is for one that is to have a board of its own
- Changed by #177 (accepted by the owner, 2026-12-27, [#177](https://github.com/innovestrum/keelboard/issues/177#issuecomment-8106191273)): the start hook gets a missing program by itself ([0023](0023-ready-made-programs.md#the-first-start)), so `/keelboard:setup` isn't needed for it once there is a release
- Changed by #176 (that there is one command, `/keelboard:settings`, and what it is for: the owner, 2026-12-26, [#142 decision](https://github.com/innovestrum/keelboard/issues/142#issuecomment-8099082377); how it is done: accepted, 2026-12-27, [#176 decision](https://github.com/innovestrum/keelboard/issues/176#issuecomment-8108174941)): [the settings](#keelboardsettings-176) take the place of the set-up
- Changed by [0033](0033-a-plugin-that-downloads-nothing.md#the-line), accepted (owner, 2026-12-29, [#323 decision](https://github.com/innovestrum/keelboard/issues/323#issuecomment-8187525318)): the plugin for Claude's directory names a `curl … | sh`. For the one of our marketplace the refusal below stays
- Changed by [0016](0016-mcp-server.md#a-client-that-nothing-prepares-a-board-for-367), accepted (owner, 2026-12-31, [#367 decision](https://github.com/innovestrum/keelboard/issues/367#issuecomment-8253384639)): without the plugin the MCP server starts the board, at the first call of a tool. With the plugin all is as it was
- Builds on: [0015](0015-command-line-for-agents.md), [0018](0018-claude-code-plugin.md), [0019](0019-two-doors.md), [0023](0023-ready-made-programs.md)
- Changes: in 0018 the hooks and the MCP server answered wherever the plugin is on, now only in a connected project. Of 0002, the container is the second way to run a board

## Context

To get to a first answer took six steps by hand, among them Docker, a build of a minute or two, and a name for the agent. The first form of this record had the user's agent do them from a page. The owner found neither how to install it nor what goes into a project clear. A plugin for all projects needs a way to tell which of them have a board. And a container comes back after a restart only if somebody starts it.

## Decision

### A project is connected on this computer, not in its files

`keelboard connect`, in the project's folder, gives it a board and starts that. Everything about it is in one folder, which only the user can open:

```
~/.keelboard/garden-shop/board.json     the project's folder, and its settings
                        /board.log
                        /data/          what KEELBOARD_DATA_DIR holds, backups too
```

- **The project's own files say nothing.** So a repository that somebody clones can't connect itself or start a program. (What Claude Code itself takes from a project that the user trusts, such as a `KEELBOARD_URL` in its settings, can name another board on this computer, as before.) Nothing has to be kept out of git, and each person in a team connects for themselves.
- **The folder decides,** or the nearest one above it that is connected. A session in a subfolder or in a worktree under `.claude/worktrees` is the same project. So `connect` refuses the home folder and `/`, and in such a worktree it connects the project itself.
- **The settings are the `KEELBOARD_*` variables** that exist already, by the same names: `keelboard connect KEELBOARD_LANGUAGE=uk`. There is no second format. Three are refused: `KEELBOARD_DATA_DIR`, which is given, `KEELBOARD_HOME_BIND`, which would open the door without a key, and `KEELBOARD_TOKEN`, a secret.
- **A board that runs in another way,** in Docker for example, is connected with its address: `keelboard connect KEELBOARD_URL=http://127.0.0.1:8080`. Nothing is started for it.
- **Every command finds the board by the folder,** the agents' as well as `owner-key` or `backups`. The role is named after the project (0018). A variable of the session goes before a setting of the connection.
- **Ports:** 8080 for the first project, then 8082, 8084 and so on, the first where nobody listens and that no other project has, also in the address of a board elsewhere. The next number up is for its outside door.

### What isn't connected is left alone

The plugin is on in every project. In one that isn't connected its hooks do nothing, and its MCP server has no tools and no instructions. The same without the program, but for the start of a session, which gets it ([0023](0023-ready-made-programs.md#the-first-start)). A session that has `KEELBOARD_URL` or a token counts as connected too, as before. A name alone doesn't: many have it in their shell's profile, for all projects. An older program is passed over and named once, since it would ask on whatever board has port 8080.

**A call goes only to the project's own board.** If that isn't running, something else may have its port, another project's board for example. So a command first looks whether the project's own board has its door open at that port, and says "isn't running" otherwise.

### A hook starts the board

`keelboard hook start-board` on `SessionStart`. It is a command and not a line of shell, so it can be tested.

- **It outlives the session.** It has a process group of its own, reads and writes nothing of the session's, and gets nothing of its environment but `HOME`, `PATH`, `TMPDIR` and `TZ`: a session may have keys to other services in there.
- **Two sessions at once give one board:** a lock on the board's folder, which a change of the settings holds too, and then the board's own.
- **It says nothing when all is well,** and is done in about 0.2 seconds. If the board ends at once, the user sees why, one time in that session. After 5 seconds the session goes on in any case.
- **After a restart of the computer** the board is there once Claude Code is opened in the project, and not before. `keelboard start` does it by hand.
- **It isn't started again in the middle of a session.** The questions are in the chat then.
- **Only one board on a data directory.** From its start to its end it keeps a file there locked, `board.pid`, and a second one is refused, also one that is started by hand. Where a filesystem can't lock, as on some mounts, nothing refuses it. Once its doors are open it writes its process id and its port into it. So whoever finds the file locked has found the board: `keelboard stop` ends that process, and what is left over without the lock counts for nothing.
- **A newer program** takes effect once the board is started again. `doctor` compares the two numbers.

### `/keelboard:settings` (#176)

Until #176 this was `/keelboard:setup`, once in each project and later once on the computer. With one board that starts by itself nothing is left to set up, so the command is for changing something, and for a computer where the program can't be downloaded.

A skill that only the user can start, by typing it, and a conversation, not a form. It shows how the board is for this project, asks one question, what to change, and does that. What is fine costs no question.

| The user wants | It uses |
|---|---|
| to say what they are asked about | `keelboard rule` ([0028](0028-the-owners-rule-for-a-project.md)) |
| other templates, or one adapted | `keelboard template` ([0017](0017-templates.md)) |
| other devices | the outside door with its key, as in 0019. The user makes the key in a terminal of their own |
| the project left out, or a board of its own | `keelboard disconnect`, `join`, `connect` |
| another name, or two folders as one project | `keelboard join` ([0025](0025-one-board-for-all-projects.md#two-folders-as-one-project-176)) |
| to know what is wrong | `keelboard doctor` |
| a newer program | the plugin of the newer version ([0023](0023-ready-made-programs.md#getting-it)), then its `get.sh` into a folder of its own, and `keelboard upgrade` from there ([0027](0027-upgrade-of-a-board-in-use.md)) |

- **It begins with what is there.** `doctor` runs as the skill opens, through `run.sh`, so the first reply needs no call. Claude Code shows no skill whose command fails or isn't allowed by its own `allowed-tools`: `run.sh doctor` therefore ends with 0 whatever it finds, and says so if there is no program. The rule there has to be the command letter for letter, with its quotes; tried with 2.1.358, by hand and in auto mode.
- **It changes only what the user asks for.** It never opens a port to a network without that, never makes or reads a key, never answers an ask, never writes a word into the rule that the user hasn't said, and changes no shell profile.
- **The program goes to `~/.local/bin`.** Where that isn't on the `PATH`, the plugin looks there by itself. The desktop app reads the `PATH` only when it starts, so without this it would have to be opened again.
- **Where there is no ready-made program,** `get.sh` says so and names the line that builds it. The skill offers that, or stops if there is no Rust.

### `keelboard doctor`

It looks at four things and says for each what to do. Exit code 1 if one is wrong. Beside them it says how the project is set (#176): its name and folders, the owner's rule, the templates, the language of the page.

| It looks at | And finds |
|---|---|
| The program | nowhere that the plugin looks, or another `keelboard` before it |
| The board | the project isn't connected, no board there, another service there, a refused role, or a board of another version. If all is well: its address and the role |
| The home door | whether it opens without a key at the computer's own address in the network |
| The outside door, if there is one | whether it is there, and refuses without a key |

**How it looks at the home door:** as a program elsewhere in the network would try it, with `Host: 127.0.0.1` and a role's name. It asks the system for the address that this computer has in its network. Docker publishes `-p 8080:8080` on all addresses at once, so one is enough. It never sends a token there. "Closed" it says only if that address refused it. With no network, or no reply, it says that it couldn't look.

### From Docker to the plain program

`keelboard connect --import <file>` fills the new board from an export (0006) before its first start. An owner's key, the sign-ins and the tokens stay behind, as with every import. The old container and its volume are left as they are. Nobody has to move: `KEELBOARD_URL` connects the container.

## What it doesn't do

- **One board for several projects** is [0025](0025-one-board-for-all-projects.md).
- **A project folder that is moved** is a new one. Its path is in `board.json`, to be changed by hand.
- **A worktree outside the project's folder** isn't connected.
- **`doctor` doesn't see** a tunnel or a proxy to the home door, Docker before 28 on Linux, or a port that somebody published on one chosen address.
- **Two builds with `-dev`** can't be told apart (0023).

## Rejected

- **A setting in the project,** in `.claude/settings.local.json` or a file of ours. Another program would write into Claude Code's file, one made by hand isn't kept out of git, and a cloned repository could bring one along.
- **Connected by default,** with a board on 8080 for all: a project would ask on another one's board.
- **`launchd` and `systemd`,** which start a program with the computer. Two different ways to install and remove, for boards that nobody asks on until Claude Code is open. It can be added.
- **`nohup … &` in `hooks.json`,** as in the trial. It worked, but not even a failed start can be told in it without a script around it.
- **Docker as the first way.** It has to be installed, and to run. On the owner's Mac it restarted by itself one night, and the board stayed off.
- **An address for stopping the board** in place of the process id: one more call that anybody at the home door could make.
- **A page that the user's agent reads,** the first form of this record: it needs an address in the first sentence, and mixes what a person reads with what an agent does.
- **An install script,** `curl … | sh` (lifted for the directory's plugin alone, 0033). It asks for trust in what nobody reads. An agent can say what it will do and ask first, and `get.sh` lies in the plugin, to be read.
- **JSON from `doctor` and `connect`,** as from the agents' commands. A person runs them too.

## Failure and abuse cases

- **A crash or kill mid-operation:** `board.json` is written beside and renamed. A start that is killed leaves the locks free. If a changed setting keeps the board from starting, `connect` puts the old ones back and starts it with those.
- **A concurrent or repeated call:** a second start, connect or stop finds what is there and changes nothing. Two that connect at once take turns, so no two projects get one port. A board that somebody has started by hand on the same data, at another port, is named, and `keelboard stop` ends it.
- **A hostile or malformed input:** a folder's name becomes letters, digits and dashes before it names anything. A `board.json` that can't be read is named and left alone, and is nobody's connection.
- **A resource exhausted:** with a full disk the board doesn't start, and the session says why. A port that another program has taken is named, with the command for another one. The log starts afresh once it is over 1 MiB.
- **Another account of the same computer** can't open `~/.keelboard`, but it reaches the home door (0019).

## Compliance

`tests/connect.rs` and `tests/plugin.rs` hold: a project that isn't connected starts and sends nothing; the board outlives the session that started it; two at once give one; a failed start is said and ends in time; a stopped project's questions don't reach another board on its port; an export is taken over. `tests/doctor.rs` runs the checks of both doors. `tests/settings.rs` holds that the skill gets what there is whatever is wrong, and `tests/plugin.rs` that its command is the one it is allowed. A review refuses a line in the skill that opens a port, makes a key or answers an ask without the user, and any reading of a connection out of the project's files.
