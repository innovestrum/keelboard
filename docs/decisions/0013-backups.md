# 0013: Backups the board makes by itself

- Status: Accepted (owner, 2026-12-22, [#64 decision](https://github.com/innovestrum/keelboard/issues/64#issuecomment-7934074910))
- Issue: #64
- Changed by #78, accepted (owner, 2026-12-22, [#78 decision](https://github.com/innovestrum/keelboard/issues/78#issuecomment-7952723026)): a damaged newest backup is made up for [at once](#when), and [the owner's page](#on-the-owners-page-78) says when backups have stopped
- Builds on: [0006](0006-export-archive-format.md) (the file and its import), [0012](0012-how-an-ask-ends.md) (the hourly round, the seven days). Extends what 0012 says about deleted texts.

## Context

Export and import work, but only when somebody runs them. The board runs in a container on the owner's Mac. The Mac sleeps, the container may be stopped for days, and nobody checks. Decisions wait on the board until an agent has settled them, so losing the volume loses them.

## Decision

### When

- **The server does it, in its hourly round:** at the start, then every hour, always after the clearing of overdue asks. Nothing is installed on the host.
- **One backup a day, and none while nothing has changed.** Changed means a new event, or another set of undamaged files. Nothing is remembered between rounds: the files and the event log say what is due, so a Mac that slept or a board that was off catches up in its first round.
- **At once if the newest one turns out damaged** (#78), also within a day of the one before it, unless that has everything. So after a round that worked, the newest backup can be restored or an older one lacks nothing.
- **Before a migration:** a start that would migrate the database makes a backup first, unless the newest one has everything. If it can't, the server doesn't start and leaves the database as it is. Damaged keys ([0011](0011-keys-and-sign-in.md)) stop the start even before that. An older build can't open the database afterwards, so this is the only way back.

### Where

| | A wrong deletion, a bad upgrade | The volume is lost | The disk breaks |
|---|---|---|---|
| `backups/` in the data directory (the default) | survives | lost | lost |
| `KEELBOARD_BACKUP_DIR`, a folder of the host mounted into the container | survives | survives | survives if something copies the folder, such as Time Machine |

- **The default needs nothing from the owner.** The mounted folder is one step, once, and [run.md](../run.md#back-up-and-restore) recommends it.
- **The board never creates `KEELBOARD_BACKUP_DIR`.** Where a mount is missing, a directory made in its place would be on the disk the backups are meant to survive.
- **A mounted folder that is missing, not writable or full** costs the backup, not the board. The log says why, the older backups stay, and the next round tries again.
- **In the default place the backups can fill the board's own disk,** and then the board can't save either. There are up to nine copies of the database and the files, a tenth in the week after an upgrade, and one more while it is written. The board doesn't check the free space: the standard library can't, and a crate for it wasn't worth it yet.

### What stays

- **A backup goes 7 days after a later one was made,** in the first round after that. The newest one that can be restored never goes. The days don't count from the backup's own time: on a board that had rested for a month, a wrong deletion would trigger a new backup, and the only one from before it would go an hour later.
- **A backup gets its name only after it was synced and read back:** the page structure, every ask, answer and event as JSON, every file in its full size. The newest is read again once a day, and so is a backup that lets an older one go. One that fails counts as no backup, so nothing older is removed for its sake.
- **The board removes only its own history.** The last event of a backup must be in the board's log, at the same place. A backup of another board, or one newer than the point a board was restored to, may be the only copy of something. It stays until a person removes it. So does a file the board can't read.
- **A file that is missing or damaged on the volume** makes one more backup, without it, and not one every day. The last backup that has it stays its 7 days, so there is a week to notice, as with anything else that is lost. `keelboard backups` names the file and a backup that has it, and exits 1. It does the same for a file that rotation took ([0005](0005-blob-storage-and-rotation.md)) before its ask was reopened, as long as a backup has it. **A missing file of an ask that has ended is named only until the next start:** then the board forgets it, and it looks like one that rotation took.
- **After a change of `KEELBOARD_BACKUP_DIR`** the backups in the default place go too, 7 days after the first one in the new place. Those in another earlier folder don't.
- **Old ones are removed before the new one is written,** so a full target can free itself.
- **The interval and the 7 days are fixed.** Nobody needs others yet.

### Whether it works

- **`keelboard backups`** lists the files, reads the newest in full, and exits 1 if a backup is late: an event from more than 2 hours ago is in none, and the last one is more than 26 hours old. It works this out from the files and the log, so it also notices a round that never ran.
- **`/healthz` doesn't change.** Docker restarts nothing because of it, and the board does work. A red container would send people looking in the wrong place.
- **The owner's page says it,** as follows.

### On the owner's page (#78)

- **The hourly round works it out** from what it has just found, and keeps it in memory. A page that asks starts no reading of a backup and waits for none. The state is *unknown* after a start until a round has settled it, then *working* or *stopped*. As a rule the first round does. A running round changes nothing, nor does a failure that isn't told yet.
- **The page is silent while backups work,** and it says nothing about *unknown* either: a page that shows the notice keeps it over a restart, until a round has worked.
- **At once** when the folder is missing, not writable or full, because only a person can put that right. That is up to two hours before `keelboard backups` calls it late. **Any other failure** may pass by the next round, so it is told once a backup is late, or if the newest one can't be restored. When a round can't even look at the backups, nobody knows whether one is late: the third such round in a row is told, two hours after the first.
- **A round that has run for over 2 hours** is told too: a network disk that no longer answers would hold it for good, and no later round would come. The 2 hours count only while the computer is awake.
- **A Mac that slept for days isn't told of a late backup** when it wakes: its next round makes one within the hour.
- **The time of the last good backup comes from its name.** After a start without the folder the board can't know it and says so. Storing it elsewhere would be one more thing that can be wrong. A time still to come was written by a wrong clock, and isn't shown.
- **The notice has the page's own words,** no path and no system error: those are in the log. Only the signed-in owner gets it, in `GET /api/board` ([0009](0009-default-page-and-api.md)); `/healthz` and the agents' calls say nothing of it.

### How long a deleted text stays

A text can stay in the backups for up to 8 more days after it has left the board, by its own 7 days or by "Delete now": up to a day until the next backup, then 7. A backup is private to the board's user (`0600`, in a `0700` directory), not encrypted, and removed like any file, without overwriting it. This holds while backups work. If the board is stopped, or no new backup can be made, the newest one stays with all it has. So do the backups that the board never removes ([What stays](#what-stays)). Copies that something else makes of the folder follow their own rules.

## Rejected

- **A command for the host's scheduler.** Something to install and to forget, and it fails silently when Docker isn't running. `keelboard export` is there for whoever wants it.
- **Only a mounted folder,** with no default. A board whose owner skipped the step would have no backup.
- **Not starting without the target.** An unplugged disk would take the board down.
- **A backup every hour.** Seven days of them are 168 copies of every picture. An answer waits on the board for hours, not weeks; the project's own records keep the decision.
- **Keeping a number of backups instead of days.** On a quiet board a deleted text would stay for months.
- **Older weekly ones.** The same, on purpose.
- **Holding a backup back for as long as an ask names a file that only it has.** The 7 days would no longer hold for all the other texts in it.
- **"Delete now" rewriting the backups.** A deletion by mistake is one of the things they are for.
- **Trusting the time in a name alone.** After a clock that was years ahead, the board would make no backup, or keep one, until that year.
- **A lock on the directory.** `flock` doesn't work on every mount, and two rounds at once do no harm.

## Failure and abuse cases

- A crash or kill mid-operation: the half file has a name of its own, starting with a dot, and a later round removes it once it is an hour old. `docker stop` waits for a running backup within the drain; past that it is a kill.
- A concurrent or repeated call: two rounds, or a round and an export by hand, write separate files. In the same second one of them fails and says so. Two servers on one volume make at most a few backups more. A half file of the last hour, or up to an hour ahead, is left alone, because another process may be writing it.
- A hostile or malformed input: before anything in a file is read, its header and table definitions are checked as in an import (0006). A program that can write to the folder can put a false or an endless one there: the owner's own user can, as with the database itself ([0010](0010-tools-first.md)).
- A wrong clock can cost older backups, never the newest. One that was ahead removes them early. The date it wrote doesn't count afterwards: a backup is taken to be no younger than those that know more.
- A resource exhausted: a full target leaves no half file. For the default place see [Where](#where).

## Compliance

`src/backup.rs` tests the rules with a clock it moves: a week of rounds, a resting board, weeks switched off, an old backup beside a new change, a damaged newest file, a damaged picture, a migration after a long rest, a change of directory, the default place under another name, a foreign history, a clock ahead and back, a missing target, four rounds and an export at once, and what the page is told after each kind of failure. `src/server.rs` tests a folder that comes back, and a round that hangs. `tests/archive.rs` runs the binary: it restores a backup the board made by itself, kills and stops a server in the middle of one, fills the target, and migrates an older board with and without one. `container_smoke.sh` runs the steps of [run.md](../run.md#back-up-and-restore) in the read-only container, with a full and a missing target, and reads what the page is told. A change that adds state without an event must extend `Backup::is_behind`.
