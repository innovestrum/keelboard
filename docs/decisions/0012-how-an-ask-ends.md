# 0012: How an ask ends

- Status: Accepted (owner, 2026-12-22, [#61 decision](https://github.com/innovestrum/keelboard/issues/61#issuecomment-7931054818))
- Issue: #61
- Extended by #62 (accepted by the owner, 2026-12-22, [#62 decision](https://github.com/innovestrum/keelboard/issues/62#issuecomment-7931941755)): [replacing](#replacing) and [drafts](#drafts)
- Changed by #70, accepted (owner, 2026-12-23, [#70 decision](https://github.com/innovestrum/keelboard/issues/70#issuecomment-7974957149)): [what the owner names](#what-the-owner-names-70) to reopen or delete, and what a deletion tells an agent
- Changed by #96, accepted (owner, 2026-12-23, [#96 decision](https://github.com/innovestrum/keelboard/issues/96#issuecomment-7975986603)): [what an answer is to](#what-an-answer-is-to-96)
- Changed by #256 (owner, 2026-12-28, [#256](https://github.com/innovestrum/keelboard/issues/256)): a role may put an ask off for the owner, also one that it has withdrawn ([0021](0021-relayed-answer.md#put-off-elsewhere-256))
- Changed by #217, accepted (owner, 2026-12-28, [#217 decision](https://github.com/innovestrum/keelboard/issues/217#issuecomment-8148030880)): the board takes back a question of a chat that nobody would hear the answer to, or that has stood for three days
- Changed by #305 ([0032](0032-a-question-in-the-chat-is-answered-there.md), owner, 2026-12-29): such a question takes no answer, and only the three days count
- Builds: [0010](0010-tools-first.md), points 3 and 4. Changes [0001](0001-rust-sqlite-event-log.md), [0005](0005-blob-storage-and-rotation.md), [0008](0008-ask-format.md) and [0009](0009-default-page-and-api.md).

## Context

Until now an agent closed an ask, wrote the decision down and dropped the ask. If it stopped in between, the ask looked handled and the decision was written nowhere. A dropped ask was gone at once, and its id was free again.

0010 turned the order around: the agent records the decision, calls `settle`, then acts. A settled ask stays readable for 7 days. This record says which moves an ask can make, and what is left of it afterwards.

## Decision

### States and moves

| From | Move | Who | To |
|---|---|---|---|
| nothing | push, with an id never used before | role | open or draft |
| draft | push the same content | role | draft, nothing is written |
| draft | push other content, naming the version | role | draft |
| draft | publish, naming the version | role | open |
| draft | withdraw, with a reason | role | gone |
| draft | 7 days pass since its last change | board | gone |
| open | push the same content | role | open, nothing is written |
| open | push other content, naming the version | role | open |
| open | answer, "later" included | owner | open |
| open, answered | settle, naming the answer | role | settled |
| open, no answer or "later" | relay the owner's answer from elsewhere, naming the version ([0021](0021-relayed-answer.md)) | role | settled |
| open, no answer or "later" | relay that the owner has put it off elsewhere, naming the version ([0021](0021-relayed-answer.md#put-off-elsewhere-256)) | role | open, "later" |
| withdrawn, not replaced | the same | role | open, "later" |
| open, no answer or "later" | withdraw, with a reason | role | withdrawn |
| open, no answer or "later" | a new ask that `replaces` it goes up | role | withdrawn |
| open, waits in the chat of its session ([0032](0032-a-question-in-the-chat-is-answered-there.md)) | 3 days pass since the last change | board | withdrawn |
| the same | remove | owner | gone |
| open | remove; the answer goes | owner | removed |
| removed | settle, naming no answer | role | settled, still marked as removed |
| settled | reopen | owner | open |
| settled or withdrawn | delete now | owner | gone |
| settled or withdrawn | 7 days pass | board | gone |

Every other move is refused, and a refused move changes nothing. A second removal and reopening an open ask aren't refused; they also change nothing.

- **`settle` names the version of the answer it read.** If the owner has changed the answer since, it is refused with the new one (`AnswerMoved`). It returns the ask and the answer.
- **Only the first `settle` succeeds.** The next one gets `AlreadySettled` with the time and the record link of the first. A caller that lost the reply recognises its own link. A second session sees that it must not act.
- **The record link** says where the decision was written down: a path, a commit, an address. It is optional and kept with the answer.
- **An answered ask can't be withdrawn** (`Answered`), and neither can a reopened one before its new answer: the owner has just asked for it back.
- **"Later" is no decision.** It can't be settled, and the ask can still be withdrawn. `withdraw` returns the note the owner wrote with it.
- **A reopened ask waits for a new answer.** The old one stays visible, marked `reopened`, and can't be settled again (`NotAnswered`). Otherwise an agent that polls could lock the ask before the owner has changed anything. Sending the same choice again counts as a new answer. Reopening doesn't undo what the agent has already done.
- **Only a settled answer can be reopened.** The agent no longer needs a withdrawn ask, unless the owner has [put it off elsewhere](0021-relayed-answer.md#put-off-elsewhere-256), and a removal was the owner's own decision.
- **"Delete now" is refused for an open or freshly removed ask** (`NotEnded`): its role would never learn how it ended.

**The text `settle` returns** is the ask as it stands when it is locked, and it can't change after that. If the role corrected the ask after the answer, that is the corrected text. The answer's `askVersion` says which version was live when the answer arrived.

### What an answer is to (#96)

Accepted (owner, 2026-12-23, [#96 decision](https://github.com/innovestrum/keelboard/issues/96#issuecomment-7975986603)).

- **An answer names the version of the ask the owner saw** (`askVersion`), beside its `createdAt`. If the role has corrected the ask since, it is refused (`AskCorrected`), "later" included. Both are one transaction, so a correction and an answer that meet can't mix: the second one sees the first.
- **Only a correction counts.** Settling and reopening move the version too, but not the text. So the board takes every version from the last push up to the one of now. The event log knows the last push, as `ask.pushed` carries its version. This needs no column and travels in an export. Publishing a draft keeps its version.
- **A version still to come is refused as well:** the board was restored from a backup, and the owner saw a text that it no longer has. If the ask is corrected again after that, up to the same number, the board can't tell the two apart.
- **A correction after the answer** changes nothing here: the answer stands, and the agent sees `corrected: true` ([0014](0014-agent-calls.md)).

### What the owner names (#70)

- **The end they saw,** its `settledAt` or `withdrawnAt`. A page can be old: another browser of the owner's has reopened the ask, given a new answer, and the agent has settled that. A click on the old page must not undo it, nor delete it. Reopening is refused then (`EndMoved`), and a deletion leaves that ask alone and says so.
- **Many asks are deleted in one write.** Those that no longer have the end the owner saw stay, and are named. One that is gone already is what the owner wanted.
- **A removed ask can be deleted once its role has seen the removal,** which is the rule above. The page shows it until then, and says why it stays.
- **If the agent settles in the same moment** as the owner reopens, its call is refused, before (`AlreadySettled`) or after (`NotAnswered`). If it comes before the owner's changed answer, that answer is refused, and the page keeps the text and offers to reopen.
- **An agent learns of a reopening through `inbox`.** It isn't told of a deletion, because nothing is left for it to do: `mine` no longer has the ask, and its id stays used. So a deletion doesn't move its cursor ([0014](0014-agent-calls.md#inbox)).

### Replacing

An ask with `"replaces": "<id>"` withdraws that ask when it goes up on the owner's board: on its push, or, if it is a draft, when it is published. Both happen in one transaction.

- **The older ask becomes `withdrawn`,** with `replacedBy` in place of a reason. The owner sees "The agent has replaced this ask with a newer one." for 7 days.
- **It is refused with the answer if the older ask was answered** (`Answered`), a reopened one included. An older ask that is settled, withdrawn, removed, a draft, unknown or another role's is refused too. A refused replacement writes nothing.
- **"Later" doesn't stop it.** The push returns the older ask with the note the owner wrote.
- **It names no version of the older ask.** A version protects a correction by another session of the same role, and the new ask takes over the whole question. What must not be lost is the owner's answer.
- **A repeated push or publish** succeeds, changes nothing and returns the older ask again, while that is on the board.
- **A correction must keep `replaces`** (`ReplacesChanged`). The older ask was withdrawn when this one went up, so it would come too late.

### Drafts

A push with `"status": "draft"` puts an ask beside the board, so that another agent can review it first.

- **For the owner it doesn't exist.** It isn't on the page or in its counts, and an answer or a removal gets `NotFound`. Its events are `draft.pushed`, `draft.withdrawn` and `draft.expired`, and the page's cursor skips them, so a draft wakes no page.
- **Its role** lists, corrects, publishes and withdraws it. **Any other role** can read it by its id and do nothing else.
- **`publish` names the version the reviewer read** and is refused if the draft has changed since. It changes nothing but the state, so no unreviewed text goes up with it. The version stays the same.
- **No push turns a draft into an open ask** (`NotOpen`, "draft") **or an open ask into a draft** (`NotDraft`).
- **A published ask goes to the end of the list,** because it reaches the owner now. It keeps its `createdAt`. Publishing writes `ask.pushed`, like any ask that goes up.
- **After that it is an ordinary ask.** Its role can correct it as before, and nobody has to review the correction.
- **A withdrawn draft goes at once,** with the files only it named. Nobody but agents saw it, so its reason is kept nowhere.
- **A forgotten draft goes 7 days after its last change.** A repeated push of the same content is none. Until then rotation leaves its files alone.

The review itself isn't recorded: the board can't know whether an agent has read a text with care.

### Seven days

- **The time is fixed,** not a setting. It counts from `settledAt` or `withdrawnAt`, and a reopened ask starts again at its next `settle`.
- **The server clears overdue asks and files when it starts and then every hour.** So one can stay up to an hour longer while the board runs. A stopped board clears nothing until its next start. Export and import clear nothing and carry every state.
- **Besides these and drafts, only a question of a chat ever expires:** the board takes it back after three days ([0032](0032-a-question-in-the-chat-is-answered-there.md)). No other open one does, no answer waiting to be settled, no removal its role hasn't seen.
- **A wrong clock can only cost this short memory,** and a file that waits for its push. One that is far ahead clears them early, and drafts too, and takes back questions of chats, which the chat still has. One that was set back keeps them longer.
- **Files go with the last ask on the board that names them.** A file no ask names goes 7 days after its upload: a correction took it out, a repeated push uploaded it twice, or its push never came. A push deletes no file, because the next one may name it.

### What stays

- **An id is never used again.** The event log names every id that was ever pushed, and nothing is deleted from it. A push is refused with `IdUsed` when the log knows the id and no ask holds it. This needs no list of its own, travels in an export, and covers ids dropped before this record. **Anyone who ever shortens the log has to keep the ids.**
- **The log holds no text:** only ids, roles, times, versions and what happened. The record link and the reason for a withdrawal stay with the ask. The id stays in the log, so it shouldn't say anything private.
- **"Delete now" takes the files the ask names at that moment.** A picture that a correction replaced earlier, or the second copy from a repeated push, is in no ask any more. It goes 7 days after its upload.
- **Deleted text is overwritten in the database file** (SQLite's `secure_delete`), and the write-ahead log is emptied. If an export is reading at that moment, the next hourly round empties it. An export made earlier still has the text, and so do the board's own backups, as a rule for up to 8 more days ([0013](0013-backups.md)).

### The same content again

A push whose reply was lost can be repeated. It succeeds without its version if the content is the same: equal as JSON, `createdAt` included. Two files are the same if their bytes and type are, because a repeated push uploads them under new ids. The ask keeps the files it had.

### Existing boards

Migration 4 changes data only.

| Before | After |
|---|---|
| closed | **open**, with its answer |
| removed | removed, until its role acknowledges it |
| dropped | the id stays refused |

"Closed" meant that the role was still writing the decision down. As an open ask it comes back to that role. As a settled one it could have been cleared at the first start, if it was closed more than 7 days before. A closed ask without an answer shows up as waiting again; its role can withdraw it. `closedAt` and `removedFrom` are gone.

## Rejected

- **A second `settle` that succeeds.** Two sessions of one role would both act on one answer.
- **Letting a reopened answer be settled again.** See above.
- **Removing a settled ask.** The role has already acted, so a removal would tell it nothing it can use. Reopening or deleting says what the owner means.
- **Remembering every file an ask ever had,** so that "Delete now" takes those too. It needs a table that every push keeps in step, for files that no ask shows and that go within a week anyway.
- **A table of used ids.** It would repeat what the log already says, and could disagree with it.
- **Deleting a file as soon as no ask names it.** An agent that uploads one picture for two asks could lose it before the second push, and nobody would be told.
- **Clearing on every write.** A quiet board would never clear anything.
- **Clearing asks closed by the old build.** Little code saved, and a decision could be lost.
- **Counting only the days the board was running.** It would survive a wrong clock, but nobody could say when an ask goes.

- **Publishing with a push of the final text.** The push could change what was reviewed.
- **Keeping drafts until somebody withdraws them.** An agent that is gone withdraws nothing, and its files would hold their space for good.
- **A state "replaced".** Everything that knows "withdrawn" would need to learn it, for one line of text.

## Failure and abuse cases

- A crash or kill mid-operation: each move, and each round of clearing, is one transaction. Files are deleted after it. A file left behind can't be loaded any more and goes at the next start.
- A concurrent or repeated call: `settle` names an answer and `withdraw` a version, so neither overwrites what it hasn't read. A repeated push changes nothing. When a decision and a replacement arrive together, the first one wins and the other is refused. So it is with a reopening and a deletion.
- A hostile or malformed input: the record link and the reason are 1 to 500 characters and only data, like all text on the board. A role reaches only its own asks. "Delete now" and "Reopen" are for the owner, behind the sign-in ([0009](0009-default-page-and-api.md)).
- A resource exhausted: ended asks take space for a week. When the file quota is full, their files make room for new ones (0005); their texts stay. The log grows by a few short lines per ask, as before.

## Compliance

`tests/contract.rs` has a test for each rule above, among them: two sessions settling one answer, a write that fails at its last step and at the commit, a kill before the files are deleted, an end the owner hasn't seen, two deletions of which one fails, a clock set ahead and back, a search of every file on disk for the text of a deleted ask, and a migration from `tests/fixtures/schema-3.sql` that fails halfway. For what an answer is to: a correction before it, one at the same moment, and every other move in between. For replacing and drafts: an answer and a correction that land at the same moment, and a failure between the two asks. An export that meets an expiry is in `src/archive/export.rs`, the start and the hourly round in `tests/server.rs` and `src/server.rs`. A new move or state changes the table and adds a test.
