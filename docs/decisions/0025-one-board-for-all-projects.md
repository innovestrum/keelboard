# 0025: One board for all projects of a computer

- Status: Accepted (owner, 2026-12-26, [#174 decision](https://github.com/innovestrum/keelboard/issues/174#issuecomment-8103622644))
- Issue: #174, part of #142. Decided by the owner there ([2026-12-26](https://github.com/innovestrum/keelboard/issues/142#issuecomment-8099082377)): the plugin is installed once, one board starts in whatever project Claude Code opens, and nothing is set up per project
- Changes: point 6 of [0007](0007-universal-board.md), one project per board; in [0022](0022-set-up-with-the-plugin.md) the set-up in each project, and that a project nobody has connected is left alone
- Changed by [0026](0026-roles-and-sessions.md) (accepted, #183): an agent says its role itself, and of one role each session has its own answers. A role shows beside the mark wherever an agent has said one
- Changed by #176, accepted (owner, 2026-12-27, [#176 decision](https://github.com/innovestrum/keelboard/issues/176#issuecomment-8108174941)): [two folders can be one project](#two-folders-as-one-project-176), by the owner's word. `/keelboard:settings` in place of `/keelboard:setup` ([0022](0022-set-up-with-the-plugin.md))
- Changed by [0016](0016-mcp-server.md#a-client-that-nothing-prepares-a-board-for-367), accepted (owner, 2026-12-31, [#367 decision](https://github.com/innovestrum/keelboard/issues/367#issuecomment-8253384639)): the MCP server puts a project on the board too, where no plugin does. What it asks in the home folder, `/` or a temporary one is under the project "Other apps"
- Builds on: [0008](0008-ask-format.md), [0014](0014-agent-calls.md), [0018](0018-claude-code-plugin.md), [0019](0019-two-doors.md), [0032](0032-a-question-in-the-chat-is-answered-there.md)

## Context

A board was for one project, and each project had to be connected. Somebody who works on three has three pages, three ports and three set-ups, and a question in the fourth is lost in its chat. 0007 turned several projects on one board down because every ask, role and key would have to name its project, and because ids of two repositories can clash. 0022 turned a common board down because a project would ask on another one's board. Both hold only as long as the board doesn't know what a project is. Now it does.

## Decision

### What the board knows

- **A role belongs to a project.** `engineering` of the garden shop and `engineering` of the café are two roles. Each reads, corrects, settles and withdraws only its own asks, as 0001 has it for roles.
- **A project has a key,** up to 32 lower-case letters, digits and `-`, a letter first: `garden-shop`.
- **The id of an ask has its project in front,** `garden-shop:q1`: in the database, in the address `/#garden-shop:q1` and for the owner's page. Two projects can both have a `q1`. Agents go on writing and reading `q1`.
- **The board's own project** is the one that `KEELBOARD_PROJECT_NAME` names. Its asks have ids without a project. All asks from before are its own, so nothing in an old board is rewritten, and every old link works. Without that variable they are shown under "no project".
- **One new table,** `projects`, has each one's name, its `KEELBOARD_REF_LINKS`, its place in the order and its letters (schema 9). The language is the board's.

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

### Two folders as one project (#176)

A shop and its API in two repositories are one project to their owner. `keelboard join --with <folder>` says so, and `--apart` takes it back.

- **The folder's own record gets a line,** `part_of`, with the other one's key. Its key stays reserved, so `--apart` brings back the project with all its asks.
- **The sessions in it are the other project's in everything:** role, asks, rule, templates, name, a board of its own, and being left out.
- **Nothing moves.** What the folder has asked before keeps its id and stays on the page under the old name. No agent reads new answers there, and the command says so. To move asks would change ids that stand in chats, links and records.
- **A board that the folder had for itself** isn't used any more and keeps all, as with `join`. The command says so, and how it comes back.
- **No part has parts:** whatever was a part of the folder goes along to the new one, and a folder can't become a part of its own part. So there is no ring, and one step finds the project.
- **If the other folder is gone,** the project goes on without it. If its record is, the folder is a project of its own again.
- **An older program doesn't know the line** and takes the folder for a project of its own.

### What starts it

- **The plugin's start hook,** in any project: it writes the project down, starts the board if it doesn't run, and tells it the name. The very first time on a computer it says one line in the chat, with the address. After that it is silent.
- **With nobody at the session,** as with `claude -p`, a project that isn't known yet stays unknown. If the session names a board itself, by `KEELBOARD_URL`, and comes with no token, the project is written down, so that the next session finds its asks. One with a token is in the board's own project and leaves nothing behind. In the home folder or a temporary one it takes a token: there is no project that a role's name could belong to.
- **The commands,** which nobody has to know: `keelboard disconnect` leaves a project out, `join` brings it back, `connect` gives it a board of its own, `board` changes the one board, or names one that runs in Docker.
- **A project that was connected before** keeps its board. `keelboard join` moves it over; the asks on the old board stay there.
- **Nothing has to be set up in a project.** `/keelboard:settings` ([0022](0022-set-up-with-the-plugin.md)) is for somebody who wants something else, and writes nothing into a project either.

### What the page shows

With asks from two projects or more; with one the page is as before, to the pixel. The owner chose this among four prototypes that ran ([2026-12-26](https://github.com/innovestrum/keelboard/issues/174#issuecomment-8102412845)). Before that each project had a button in place of those for roles: with twelve of them these took the room of the asks, and all asks looked alike.

- **Each project has a mark:** two letters on a colour. The board gives the letters when it first sees the project, by its name or its first ask, and they stay: the first letters of two words, or two of the first word. A later project gives way, `guest-shop` is GS and then `garden-shop` GA, and КК in Cyrillic takes KK too. The colour follows from the place in that order. There are eight, and then they come again, so no colour says anything alone. The name stands beside the mark wherever it matters which project it is, and a screen reader has it everywhere.
- **At the top** is the name of the chosen project, or "All projects", behind [the house](0009-default-page-and-api.md#the-way-home-317). It opens a list of all of them, with what waits and the archive of each; from eight on, a field finds one by its name. On a phone the list comes up from below, without that field. Under the name a row has the marks of those with asks in the list, and a number for the rest. It stands where "Updates by itself" did and takes no more room. A lost connection shows in the line with the count, which is out of date then.
- **In the list** the asks of one project stand beside each other. Each has its mark, and its role only where the project has several. Under the pointer the mark unfolds to the name, over its own row, and a press leads into the project. With one project chosen the marks are gone from the list, and a role is said there alone.
- **Moving:** `P` opens the list, and Shift and Alt with ↑ ↓ go to the previous and the next project. Each opens at the ask where the owner left it, with all that was marked and written, unless that one was put off (#244). An ask that is new in another project puts a dot on its mark, and moves nothing.
- **Only what the list shows is sent,** by the button and by itself. A line above the button says how many are ready in other projects, and leads there. So an answer never goes to a project that the owner isn't looking at.
- **The time until it sends by itself** begins anew when the owner goes to another project, and is then about the answers there; the others wait until the owner is back at them. If the list comes to show other projects and the owner had no hand in it, the time stands still until they are there. On a phone the archive takes the place of the list, and nothing is sent from there.
- **Each project has its own archive,** `/#archive/garden-shop:`. `A` opens that of the project at hand: the chosen one, or that of the open ask. The heading says that it is the archive and whose, and what is still open in the same project stands beside it. An address from before, `/#archive`, leads to one of them.

## What it doesn't do

- **`KEELBOARD_PROJECT_NAME` of a board isn't to be changed** once several projects are on it. The asks without a project in their id would go to the new name. A name whose project has asks with it in front is refused at the start: its agents could no longer reach them.
- **A name without a Latin letter that somebody types** for a board has to be spelled as the folder's is, `й` as one character or as two. The board compares it byte by byte, but for upper and lower case.
- **A folder that is moved or renamed** is a new project. Its asks stay under the old one.
- **A repository that you clone** into a folder with the name of the board's own project, before that one has been opened, gets its key, and so its asks. Open your own first.
- **Projects aren't shut off from each other** at the home door: any program of yours can name any project (0019). It is an order, not a wall.
- **All projects share** the one store, its quota for files, its backups and keys. Templates were common too, until each project got [a set of its own](0017-templates.md#the-set-of-a-project-and-the-owners-yes-175) (#175).
- **Role by role** the page doesn't narrow while there are several projects.
- **The letters can't be chosen,** and they stay when a project is called something else. A new name for the board's own project makes it a new one.

## Rejected

- **A board for each project, with a page over all of them.** A second program that has to know every port and key, for what is one query in one store.
- **A project as a field beside the id.** Two asks with one id in each table, each statement and each address, and a migration of every old row. In front of the id it is one place in the code, and the old rows stay.
- **A field or a second header for the project.** An older board ignores it: see above.
- **The key out of the repository's address,** or a file in the project. A cloned repository could take any name.
- **The whole path as the key.** Unique by itself, but it would stand in every link in a chat.
- **A guess that whatever runs on 8080 is the one board.** It could be another one, and all questions would go there. For Docker one command says it once.
- **The letters made by the page.** They would change with each project that comes or goes, and nobody could learn them.
- **One archive for all, with a filter.** It was built first. In it nothing said whose it was, and whether it was the archive (owner).
- **"Send" for all projects at once.** With one project chosen it would send what is out of sight.
- **The home folder as a project like any other.** Everything below it would be that project.

## Failure and abuse cases

- **A crash or kill mid-operation:** the record of a project is written beside and renamed. An ask and its project are one row in one transaction, and the project's letters come with its first ask in the same one.
- **A concurrent or repeated call:** sessions that open at once take turns at `~/.keelboard`: they make one board, and no two folders get one key. A name that the board has already changes nothing and wakes no page. The letters are given in the write that needs them, so two projects can't get the same.
- **A hostile or malformed input:** a repository can bring settings for Claude Code along, with `KEELBOARD_*` variables in it. Called through the plugin, none of them changes the project, and one that names another board makes the hook start nothing. A token opens the board's own project, and a repository can bring along only the path of its file, which it would have to guess; the file is readable by you alone. A project's name is text on the page. An id that names another project is not found, and the reply doesn't say whether it is there.
- **A resource exhausted:** one project can fill the common quota with files. Files of open asks are never removed, and a push that has no room is refused, for all.
- **A board that says no letters,** or a project it doesn't know: the page takes the first letters of the name and goes on.
- **A record that can't be read,** after an edit by hand: it could be a project that was left out. No new project is written down until it is mended, and the chat says which file it is.
- **The board can't start:** the line in the chat says why, as in 0022, and the questions stay in the chat.

## Compliance

`tests/contract.rs`: two projects with one role and one id, each kept from the other. `tests/one_board.rs`, with the plugin's own lines: a new project's question is on the board; two that open at once share one board; a second folder of one name; a repository that names another project; a left-out project, the home folder and `claude -p` leave no trace; an export from before opens with its asks under their project; an older board gets nothing. `tests/home.rs`: the header at both doors. `tests/page/projects.mjs`: the page with one project and with several, what is sent and what isn't, the time that stands still, each archive, a lost connection, and that nothing moves when a name unfolds. `tests/contract.rs` also: no two projects with letters that look alike. A review refuses any reading of a project's key, name or board out of the project's own files.
