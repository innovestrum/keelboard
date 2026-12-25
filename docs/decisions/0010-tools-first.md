# 0010: Tools first, then a framework

- Status: Accepted (owner, 2026-12-21, [#57 decision](https://github.com/innovestrum/keelboard/issues/57#issuecomment-7923895391))
- Issue: #57
- Changed by [0017](0017-templates.md) (accepted for what is built, #44): the rich parts of point 1 come as templates, and templates that agents write come before project pages; no extra confirm step (point 5)
- Changed by #71, accepted (owner, 2026-12-24, [#71 decision](https://github.com/innovestrum/keelboard/issues/71#issuecomment-8049217109)): the passkey of point 5 comes with hosting (#20), not in step 3b
- Changed by [0019](0019-two-doors.md) (#141, proposed): the open risk below is wider. At the home door an agent needs no key to answer; that it doesn't is a rule. The outside door holds against the network
- Changed by [0021](0021-relayed-answer.md) (#145, proposed): an agent may bring an answer that the owner gave elsewhere, with evidence and marked as such, so there is a seventh call, `relay`
- Moves: [0007](0007-universal-board.md), points 4 and 5, and names a risk for point 1. The rest of 0007 stands.

## Context

The first client was interviewed as an outside user: what does it need before it can move to keelboard ([#57](https://github.com/innovestrum/keelboard/issues/57))? The default page lacks things a client's own page already does, such as before and after pictures and keyboard control. Under 0007 each project would have to build them again on a page of its own.

This record sets the direction, and nothing in it is built yet. Exact fields, limits, routes and migrations are settled by the PR that builds each part, in the record named under [What changes where](#what-changes-where).

## Decision

1. **The default page carries the rich parts:** before and after, side by side, picture sets, keyboard, sound, links to an ask, roles, language. A project's own page comes later, from the same parts.
2. **Agents get five calls** (six since #46, [0017](0017-templates.md#commands)), in the CLI and in a local MCP server, both in the `keelboard` binary. They replace the concept's six tools.

   | Call | What it does |
   |---|---|
   | `push` | Uploads the files and puts up the ask |
   | `inbox` | Returns everything not settled yet, every time |
   | `settle` | Locks the answer, or acknowledges that the owner removed the ask |
   | `withdraw` | Takes back an ask that is no longer needed |
   | `mine` | Lists the role's own asks, without their texts |

3. **A client records the decision, calls `settle`, then acts.** Until `settle` the owner can change the answer, and `settle` is refused if the answer has changed. "Reopen" on the page undoes the lock, and the ask comes back through `inbox`. It doesn't undo what the agent has already done.
4. **A settled ask stays readable for 7 days, then goes.** The project still keeps the decision; the board has only a short memory.
5. **An ordinary answer needs no confirmation on the default page. A `sensitive` ask needs the owner's passkey:** spending, a release, a deletion, a public statement. A project page keeps the confirm step of 0007, point 1. The passkey comes with hosting (#20). Until then the board refuses `sensitive` asks ([0008](0008-ask-format.md)), and these four are confirmed in chat (`AGENTS.md` §10).
6. **One wake per role,** when the owner says "Done" or after a long quiet time. Each answer stays its own event ([0009](0009-default-page-and-api.md)). A wake carries no answers; the agent reads `inbox`.
7. **Everything runs locally first.** Where a client's board is hosted is decided after that.

### Open risk: a local board trusts the owner's user

An agent that runs under the owner's user can write to the local database file. The planned tokens, sign-in and passkey will guard the network, and such a write goes around all three. **Until hosting is decided, "only the owner answers" will hold against the network once sign-in is built, but not against that user's own programs.** Before sign-in it holds against neither (0009). A board on another machine or under another user would close this.

### What changes where

| Record | What the building PR settles there |
|---|---|
| [0001](0001-rust-sqlite-event-log.md) | `settle` and `withdraw` in place of close and drop, with their refusals |
| [0005](0005-blob-storage-and-rotation.md) | A settled ask's files stay for its 7 days. Today rotation may take them as soon as an ask is closed |
| 0007 | How the default page and project pages share parts |
| [0008](0008-ask-format.md) | The new ask fields, `sensitive` among them. An id can't be used again after its ask is settled, withdrawn or removed; today a dropped id can |
| 0009 | Sign-in on the page's routes and on files, "Reopen", "Done", and settled asks in what the page reads |

## Rejected

- **Project pages before a richer default page.** Every project would build the same parts, and one that builds no page would never get them.
- **The parallel week before waking.** The owner would still have to go back to the chat to say that the answers are there.
- **One tool per store method** (the concept's six). An agent would reread whole asks to learn one letter, and put the close and drop steps together itself.
- **MCP only in the board's server.** It can't read the agent's files, so their contents would pass through the model's context.
- **Lock first, record after,** as the store's close and drop do today. An agent that stops in between leaves an ask that looks handled and a decision written nowhere.
- **Confirming every answer.** The default page is keelboard's own code, so a second click protects from nothing there.
- **A wake for every answer.** Five answers would interrupt the agent five times.
- **Deleting an ask as soon as it is settled.** The owner couldn't look back at a recent decision or reopen it. An archive without an end stays rejected, as in 0007.
- **A separate server from the start.** It was recommended because of the risk above. The owner put hosting off, and the risk stays open.

## Failure and abuse cases

- A crash or kill mid-operation: an agent that stops before `settle` finds the ask in `inbox` again, so it checks its own records before writing the decision a second time. One that stops between `settle` and acting gets no reminder from the board: the project's record has to show what is still to be done.
- A concurrent or repeated call: `settle` names the answer it read and `withdraw` is refused if an answer has arrived, so neither loses an answer. With two sessions of one role, the first `settle` wins. A lost or doubled wake does no harm, because `inbox` always returns everything not settled.
- A hostile or malformed input: a role token can't answer, reopen or say "Done". An agent can leave `sensitive` off, so the mark helps an honest agent and doesn't stop a hostile one. For the owner's own user, see the open risk.
- A resource exhausted: settled asks and their files take space for 7 days. The PR that builds this says what goes first when the file quota is full.

## Compliance

- Each building PR changes its record from the table and ships a contract test for every new refusal.
- A `sensitive` ask must never be answerable without the passkey: the PR that adds the field to 0008 ships it with that refusal, or refuses the whole ask while there is no passkey yet, and tests it in `tests/contract.rs`.
- The PR that builds the passkey (#71) has to settle `http://127.0.0.1:8080` and a phone on a private network. What limits it ([looked up 2026-12-24](https://github.com/innovestrum/keelboard/issues/71#issuecomment-8044856811), not tried):
  - Browsers offer passkeys only over HTTPS or on `localhost`, and never for an IP address.
  - A passkey belongs to one host name, so the owner registers once for each name of the board.
  - It doesn't stop a program under the owner's user on a local board (see the open risk).
- Until hosting is decided, 0007 (point 1) and `docs/04-architecture.md` name the open risk where they say that only the owner answers.
