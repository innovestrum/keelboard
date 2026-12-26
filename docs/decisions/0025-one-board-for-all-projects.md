# 0025: One board for all projects of a computer

- Status: Proposed
- Issue: #174, part of #142. Decided by the owner there ([2026-12-26](https://github.com/innovestrum/keelboard/issues/142#issuecomment-8099082377)): the plugin is installed once, one board starts in whatever project Claude Code opens, and nothing is set up per project
- Changes: point 6 of [0007](0007-universal-board.md), one project per board; in [0022](0022-set-up-with-the-plugin.md) the set-up in each project, and that a project nobody has connected is left alone
- Builds on: [0008](0008-ask-format.md), [0014](0014-agent-calls.md), [0018](0018-claude-code-plugin.md), [0019](0019-two-doors.md), [0024](0024-every-question-on-the-board.md)

## Context

A board was for one project, and each project had to be connected. Somebody who works on three has three pages, three ports and three set-ups, and a question in the fourth is lost in its chat. 0007 turned several projects on one board down because every ask, role and key would have to name its project, and because ids of two repositories can clash. 0022 turned a common board down because a project would ask on another one's board. Both hold only as long as the board doesn't know what a project is. Now it does.

## Decision

### What the board knows

- **A role belongs to a project.** `engineering` of the garden shop and `engineering` of the café are two roles. Each reads, corrects, settles and withdraws only its own asks, as 0001 has it for roles.
- **A project has a key,** up to 32 lower-case letters, digits and `-`, a letter first: `garden-shop`.
- **The id of an ask has its project in front,** `garden-shop:q1`: in the database, in the address `/#garden-shop:q1` and for the owner's page. Two projects can both have a `q1`. Agents go on writing and reading `q1`.
- **The board's own project** is the one that `KEELBOARD_PROJECT_NAME` names. Its asks have ids without a project. All asks from before are its own, so nothing in an old board is rewritten, and every old link works. Without that variable they are shown under "no project".
- **One new table,** `projects`, has each one's name and its `KEELBOARD_REF_LINKS` (schema 9). The language is the board's.

### What a caller says

- The project stands before the role in the one header there is: `Authorization: Role garden-shop:engineering`. Without it the board's own project is meant. So a program from before, and an agent with a token file, go on as they did.
- **A newer program and an older board:** the board refuses the header, `401`, before it writes anything, and the program says that the board has to be brought up to date. A second field or header would have been ignored there, and the ask would have come up among another project's.
- **A token is for the board's own project,** at both doors, and wherever it is used: the owner made it for a role there. So an agent of another project comes to the board under its name, at home. Nobody has asked for agents of several projects from other computers yet.
- `POST /api/agent/project` says the project's name and links. The page gets them in `projects` of `GET /api/board`, in place of `name` and `refLinks`.

### Which project a folder is

It is written down in `~/.keelboard`, never in the project and never read out of it:

| Folder | Project |
|---|---|
| under `.claude/worktrees` | the one that the worktree is of |
| in a git repository | the top of the repository. A worktree elsewhere is one of its own |
| any other | itself, or a known one that it lies in |
| the home folder, `/`, or a temporary one | none: no board, no ask, no line |

The key is made of the folder's name. A second folder of that name gets `garden-shop-2`, and one without a Latin letter a key made of the whole name, `project-e833a4f7`: the board makes the key of its own project by the same rule. The page shows the folder's own name in any case, `b/shop` for a second `shop`. In `~/.keelboard`, `<key>/project.json` is a project on the one board, `<key>/board.json` one with a board of its own, as in 0022, and `_board/` the one board.

### What starts it

- **The plugin's start hook,** in any project: it writes the project down, starts the board if it doesn't run, and tells it the name. The very first time on a computer it says one line in the chat, with the address. After that it is silent.
- **With nobody at the session,** as with `claude -p`, a project that isn't known yet stays unknown. If the session names a board itself, by `KEELBOARD_URL`, and comes with no token, the project is written down, so that the next session finds its asks. One with a token is in the board's own project and leaves nothing behind. In the home folder or a temporary one it takes a token: there is no project that a role's name could belong to.
- **The commands,** which nobody has to know: `keelboard disconnect` leaves a project out, `join` brings it back, `connect` gives it a board of its own, `board` changes the one board, or names one that runs in Docker.
- **A project that was connected before** keeps its board. `keelboard join` moves it over; the asks on the old board stay there.
- **`/keelboard:setup`** is needed only for the program, for other devices and to look what is wrong. It writes nothing into a project any more, and the first question on the board is gone with it.

### What the page shows

With asks from two projects or more: whose each ask is, in the list, on the ask and in the archive; and in place of the buttons for roles one for each project. It narrows the list and the archive to that project. With one project the page is as before, to the pixel.

## What it doesn't do

- **`KEELBOARD_PROJECT_NAME` of a board isn't to be changed** once several projects are on it. The asks without a project in their id would go to the new name. A name whose project has asks with it in front is refused at the start: its agents could no longer reach them.
- **A name without a Latin letter that somebody types** for a board has to be spelled as the folder's is, `й` as one character or as two. The board compares it byte by byte, but for upper and lower case.
- **A folder that is moved or renamed** is a new project. Its asks stay under the old one.
- **A repository that you clone** into a folder with the name of the board's own project, before that one has been opened, gets its key, and so its asks. Open your own first.
- **Projects aren't shut off from each other** at the home door: any program of yours can name any project (0019). It is an order, not a wall.
- **All projects share** the one store, its quota for files, its backups, templates and keys.
- **Role by role** the page doesn't narrow while there are several projects.

## Rejected

- **A board for each project, with a page over all of them.** A second program that has to know every port and key, for what is one query in one store.
- **A project as a field beside the id.** Two asks with one id in each table, each statement and each address, and a migration of every old row. In front of the id it is one place in the code, and the old rows stay.
- **A field or a second header for the project.** An older board ignores it: see above.
- **The key out of the repository's address,** or a file in the project. A cloned repository could take any name.
- **The whole path as the key.** Unique by itself, but it would stand in every link in a chat.
- **A guess that whatever runs on 8080 is the one board.** It could be another one, and all questions would go there. For Docker one command says it once.
- **The home folder as a project like any other.** Everything below it would be that project.

## Failure and abuse cases

- **A crash or kill mid-operation:** the record of a project is written beside and renamed. An ask and its project are one row in one transaction.
- **A concurrent or repeated call:** sessions that open at once take turns at `~/.keelboard`: they make one board, and no two folders get one key. A name that the board has already changes nothing and wakes no page.
- **A hostile or malformed input:** a repository can bring settings for Claude Code along, with `KEELBOARD_*` variables in it. Called through the plugin, none of them changes the project, and one that names another board makes the hook start nothing. A token opens the board's own project, and a repository can bring along only the path of its file, which it would have to guess; the file is readable by you alone. A project's name is text on the page. An id that names another project is not found, and the reply doesn't say whether it is there.
- **A resource exhausted:** one project can fill the common quota with files. Files of open asks are never removed, and a push that has no room is refused, for all.
- **A record that can't be read,** after an edit by hand: it could be a project that was left out. No new project is written down until it is mended, and the chat says which file it is.
- **The board can't start:** the line in the chat says why, as in 0022, and the questions stay in the chat.

## Compliance

`tests/contract.rs`: two projects with one role and one id, each kept from the other. `tests/one_board.rs`, with the plugin's own lines: a new project's question is on the board; two that open at once share one board; a second folder of one name; a repository that names another project; a left-out project, the home folder and `claude -p` leave no trace; an export from before opens with its asks under their project; an older board gets nothing. `tests/home.rs`: the header at both doors. `tests/page/projects.mjs`: the page with one project and with several. A review refuses any reading of a project's key, name or board out of the project's own files.
