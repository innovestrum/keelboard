# 0027: A newer program for a board in use

- Status: Accepted (owner, 2026-12-27, [#190 decision](https://github.com/innovestrum/keelboard/issues/190#issuecomment-8107476365))
- Issue: #190, part of #142
- Builds on: [0013](0013-backups.md) (the backup before a migration), [0022](0022-set-up-with-the-plugin.md) (who may start and stop a board), [0023](0023-ready-made-programs.md) (where the program is), [0025](0025-one-board-for-all-projects.md)

## Context

A board that is in use has answers in it, and got a newer program by hand: export, stop, copy the data, swap, start, compare. A script for that was turned down in the review of #189. A session of Claude Code starts the board between two of its steps, so a copy is torn. An answer that is given meanwhile is thrown away by the way back. A run that is interrupted leaves a state that nobody knows.

All of that comes from the copy of the data that is put back. The store already makes a backup before it changes the database, and doesn't start without it (0013). What was missing is a way to know before the swap whether the new program can open this board.

## Decision

`keelboard upgrade [<program>]`, called as the new program, for the board for all projects. **The data are never moved, replaced or put back.** So older data can't end up over newer, whatever fails.

1. **Try.** The new program starts a board on a copy of the two databases, taken in one moment from the board in use, which goes on. The copy is in `_board/.trial`, its door is on a port that the system picks, and of the settings it has only the project's name: no outside door, no folder for backups. It goes through all that a start does, a migration and its backup too. If the door doesn't open, that is the end, and nothing was changed or stopped. The copy is deleted in any case.
2. **Swap.** The board stops as with `keelboard stop`. The old program gets the name `keelboard.before`, and a rename puts the new one in its place, so there is a whole program at every moment.
3. **Start,** on the data where they are. It waits up to 10 minutes for the door, not the 5 seconds of a session, and a board that is still starting isn't called a good one.
4. **If it doesn't start,** the old program comes back and gets the data as they are then. If the new one has changed the database by then, the old one refuses to open it, and changes nothing. Then the new one stays in its place. If neither starts and nothing was changed, the old one stays. In both cases the board is off, and the command says which program is in place and what each of the two said.

- **One lock from the first step to the last,** the one that each start and stop of this board needs. A session that opens meanwhile starts nothing, and a second upgrade waits.
- **The way back after the owner has answered** is the same command with the old program: `keelboard upgrade ~/.local/bin/keelboard.before`. If the database has the same schema, it goes back with every answer. If not, it says so and nothing changes. After a migration there is only the backup from before it, without anything that came later. No command does that: it is a [restore](../run.md#restore), by a person who knows what is lost.
- **What is left:** `keelboard.before` until the next upgrade, a program without data; and after a migration of the asks the store's own backup, for its 7 days. The file with the keys is migrated without one, as before. No copy of the texts or the keys.
- **It replaces `~/.local/bin/keelboard` only,** a file and not a link, because the plugin looks there. If the `PATH` has another one first, it stops before it begins.

## What it doesn't do

- **A board that one project has for itself** goes on with the old program until it is started again. The command names those that run. Each makes its own backup if the new program migrates it. If the program comes back after that, such a board doesn't open until it is upgraded again.
- **A board in Docker** is refused: there the image is the program.
- **It doesn't compare what is on the board before and after.** The numbers change by themselves when an ask runs out or the owner answers. That a migration keeps everything is tested with the store, and the backup is there for the case that it doesn't.
- **The try doesn't know the outside door, the folder for backups or the port.** If the new program refuses one of them, step 4 comes. A setting or the folder is refused before the database changes, so the old one runs again. That another program has taken the port in that moment shows only after it: if the database has changed, the board is off until the port is free, with all its data.
- **A new program that opens its door and then ends** is a success for the command if that takes longer than the moment in which it looks.

## Rejected

- **A copy of the data as the way back.** It has to be put back over what may be newer by then, there is a moment without any data between two renames, and it holds every text and the keys for as long as it lies there.
- **The new program works on the copy, and the copy becomes the board.** The same two renames, and what the owner answers while the copy is made is in the other one.
- **A script of the harness.** It hasn't got the locks, and an adopter hasn't got the harness.
- **Only a swap and a start,** without the try. A program that can't open the board would be noticed when the board is off, and perhaps after a migration.
- **The old program does the upgrade.** What is wrong in it could never be mended for the step to the next one, and the boards of today have no such command.

## Failure and abuse cases

- **A crash or kill mid-operation:** the data are whole at every moment, and so is the program in its place. The next session or `keelboard start` starts that one. The try has a process beside it that notices when the upgrade is gone, ends its board and deletes the copy: the old program, which is in its place then, may know nothing of a try. That process holds the board's lock until the copy is deleted, so no other try is mixed up with this one. After a power cut there is only the folder left, `_board/.trial`, until the next start with a program that knows it, or the next upgrade. `.keelboard.new`, a program, and `.keelboard-LICENSES.new` may lie in `~/.local/bin` until the next upgrade. After a kill on the way back, in the one moment before the old program is in its place again, the new one is there and says at each start why it doesn't. The same command with `keelboard.before` ends that. If going back with that command is itself killed between its last two renames, the newer program stays, and the old one, not the data, has to be fetched or built again.
- **A board that doesn't stop in time** keeps its program. It may end after that, and is off until the next session or `keelboard start`.
- **A concurrent or repeated call:** the second one waits up to 30 seconds and is refused then. The same program again starts the board again and keeps `keelboard.before`.
- **A hostile or malformed input:** the program that is named runs as the user, as anything that they start. Nothing of a project is read. While the try runs, a program on this computer that guesses its port reads what it can read at the home door too ([0019](0019-two-doors.md)); an answer that it gave there would be lost with the copy.
- **A resource exhausted:** without room for the copy or the backup in it, the try fails and nothing was changed. If the disk fills up later, the store doesn't migrate without its backup, and the old program comes back.

## Compliance

`tests/upgrade.rs` fails each step in turn, those of the way back too, and kills the run at each: afterwards the board has the same asks, answers, file, roles and token, takes an answer, and the program that is said to run does. There too: a session, an answer and a `keelboard stop` in the middle; a new program that only opens the copy, one that migrates and then ends, one that takes longer than a session waits; a board that doesn't stop, one in Docker, a program that is only a link. The steps are the calls of `at` in `src/project/upgrade.rs`, which do nothing in a release; a new step gets one, and its line in both tests. `tests/common/computer.rs` refuses to run anything in the home folder of whoever runs the tests. A review refuses any write into the board's `data` from `upgrade.rs`.
