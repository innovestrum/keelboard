# How it works

This document follows one ask from an agent to the owner and back.

**What is built today:** the store, which is the part that keeps the asks and guards the rules. The owner's page is built too: it shows the asks, updates by itself, takes answers and removals, says whether an agent is listening, and reopens and deletes asks that have ended. Agents have eight calls over HTTP: put up an ask, read the answers, settle one, relay one that the owner gave elsewhere, withdraw an ask, list their own, take over those of another session, and read the project's templates or propose one ([decision record 0014](decisions/0014-agent-calls.md)). An ask brings its pictures and other files along. The same eight calls are commands in a terminal, and one of them waits until the owner has answered ([decision record 0015](decisions/0015-command-line-for-agents.md)). An MCP server offers them to AI agents as tools ([decision record 0016](decisions/0016-mcp-server.md)). The owner's answer wakes a session of Claude Code that has the plugin, also a closed one of a terminal or the desktop app ([decision record 0029](decisions/0029-an-answer-wakes-a-closed-session.md)). Every rule below is in the code.

## The path of an ask

```mermaid
%%{init: {"theme":"base","themeVariables":{"lineColor":"#33415c","actorBkg":"#eef1f6","actorBorder":"#33415c","actorTextColor":"#0b1324","actorLineColor":"#7a8699","signalColor":"#33415c","signalTextColor":"#0b1324","noteBkgColor":"#f5f7fa","noteBorderColor":"#33415c","noteTextColor":"#0b1324","sequenceNumberColor":"#ffffff"}}}%%
sequenceDiagram
  autonumber
  participant A as Agent
  participant K as keelboard<br/>(store, page and<br/>agent calls built)
  participant O as Owner
  rect rgb(255,255,255)
    A->>K: puts up an ask
    K->>O: shows the question, options and recommendation
    Note over O: decides
    O->>K: answers
    K->>A: says that an answer arrived
    Note over A: writes the decision<br/>in the project's<br/>own records
    A->>K: settles the answer, which locks it
    Note over A: acts on it
    Note over K: clears the ask<br/>after 7 days
  end
```

Three details matter:

- **The owner prepares answers and sends them together.** One button on the page sends all that is prepared, and the page can do it by itself once the owner has been away for 3 minutes ([decision record 0009](decisions/0009-default-page-and-api.md#one-button-for-all-that-is-prepared-102)). The board saves them in one step, so an agent that waits is woken once. Each answer is still one line in the history, and one that is refused holds up no other.
- **The decision is written down before the answer is settled.** If the agent stops in between, the ask is still unsettled, and the agent finds it again. If the owner changes the answer in between, settling is refused and brings the new one.
- **The board only has a short memory.** A settled ask stays readable for 7 days, files included. Then it goes, and the history keeps only lines saying that it was put up, answered and settled, never the question or the answer. The project's own records must hold the decision ([decision record 0012](decisions/0012-how-an-ask-ends.md)). The board's own backups, while they work, keep a deleted text for up to 8 more days ([decision record 0013](decisions/0013-backups.md)).

## The states of an ask

```mermaid
%%{init: {"theme":"base","themeVariables":{"lineColor":"#33415c","transitionColor":"#33415c","transitionLabelColor":"#0b1324","edgeLabelBackground":"#ffffff","labelBackgroundColor":"#ffffff","primaryColor":"#f5f7fa","primaryTextColor":"#0b1324","primaryBorderColor":"#c5ccd8","compositeBackground":"#ffffff","compositeTitleBackground":"#f5f7fa","compositeBorder":"#c5ccd8"}}}%%
stateDiagram-v2
  state "States in the store (built)" as life {
    direction LR
    state "Gone from the board" as Gone
    [*] --> Open: agent asks
    [*] --> Draft: agent drafts
    Draft --> Open: agent publishes
    Draft --> Gone: withdrawn, or 7 days
    Open --> Settled: agent settles
    Settled --> Open: owner reopens
    Open --> Settled: agent relays your answer
    Open --> Withdrawn: agent withdraws
    Withdrawn --> Open: put off by you in the chat
    Open --> Removed: owner removes
    Removed --> Settled: agent acknowledges
    Settled --> Gone: 7 days, or owner deletes
    Withdrawn --> Gone: 7 days, or owner deletes
  }
  classDef built fill:#d6ece6,stroke:#2f6b53,color:#0b1f16,stroke-width:2px
  class Draft,Open,Settled,Withdrawn,Removed,Gone built
```

| State | What it means |
|---|---|
| **Draft** | Only agents can see it, so that another agent can review it first. The owner's page doesn't show it. |
| **Open** | The ask waits for the owner. An answered ask is still open, and the owner can change the answer until the agent settles it. |
| **Settled** | Locked: no new answer and no correction. The agent has recorded the decision and acts on it. |
| **Withdrawn** | The agent took the ask back and gave a reason, because nobody needs the answer any more. Or it replaced the ask with a newer one in the same step. |
| **Removed** | The owner took the ask off the board. Its answer is deleted. This is never treated as an answer. The ask waits until the agent has seen it. |
| **Gone** | The ask, its answer and its files are deleted. Only their lines in the history remain, and the id is never used again. The owner can also delete a settled or withdrawn ask at once. |

The answer **later** means "not now, but within days". The ask stays open, and the agent can still withdraw it. If the owner says that in the chat, the agent can put the ask off for them, with their words.

**An answer given elsewhere,** in a chat for example, can be put on the board by the agent that asked, with the owner's own words, a link to them, or both. The ask is then settled at once. The archive says which agent did it, and shows the words and the link. If the owner never said so, they reopen the ask, and from then on only an answer on the board counts ([decision record 0021](decisions/0021-relayed-answer.md)).

When the owner **reopens** a settled ask, it waits for a new answer. The old one stays visible, but the agent can't settle it again. Reopening doesn't undo what the agent has already done.

**What the owner sees of it.** The page says whether an agent is listening that would be told of the answer, then that one has fetched the answer, and once it is settled that the agent has taken it on. It doesn't say when the work is done, because no agent tells the board. Asks that have ended leave the open ones for the archive, a table of what was decided, when, and where it was written down. There the owner reopens one or deletes one, several or all, after a question that says what can't be undone ([decision record 0009](decisions/0009-default-page-and-api.md#the-archive-70)).

## What the board refuses

The board checks every change. When it refuses one, nothing is changed, and the caller learns the exact reason. These are the main cases:

| Situation | Why it is refused |
|---|---|
| The ask doesn't match the required format. | A broken ask could break the page. |
| An agent uses the role name `owner`, or a name with capital letters, spaces or other symbols. | It could pass for the owner or for another role. |
| An ask or an answer is bigger than 64 KiB. | One caller could fill the board. Bigger data goes in as a file. |
| An agent changes an ask from an old copy, or doesn't say which version it read. | It would overwrite a newer version without seeing it. |
| An agent touches an ask of another role. | Each role manages only its own asks. A session also manages what it has asked under another one, and what nobody said a role for. |
| An answer was given to an earlier ask with the same id. | The owner answered a different question. |
| The owner removes an ask, but on a restored board the id holds a different one. | The owner hasn't seen that question. |
| An answer chooses an option that doesn't exist, or is empty. | The agent couldn't act on it. |
| Someone changes or answers a settled, withdrawn or removed ask. | It is locked, or one side has taken it away. |
| An agent puts up an ask under an id that was used before. | An old answer or link could be taken for the new one. |
| An agent settles an answer that changed after the agent read it. | The new answer would be lost. The refusal contains it. |
| A second session settles an answer that is already settled. | Both would act on it. |
| An old page reopens an ask that was reopened, answered and settled once more since. | The newer answer would be undone. When an old page deletes, that ask is left out. |
| An agent withdraws an ask the owner has answered, or replaces it with a new one. | The answer would be lost. |
| An agent brings an answer from elsewhere with neither the owner's words nor a link, or after the owner has answered on the board. | Nobody could look at where it comes from, or the owner's own answer would be lost. |
| An agent publishes a draft that changed after it was reviewed. | The owner would get a text that nobody checked. |
| A text is more than ten times as long as reads well on a phone. | Nobody would read it to the end. A text that is only a bit long is accepted, and the agent gets a warning. |
| An ask is marked `sensitive`. | Only the owner's passkey may answer it, and the board can't check one yet. |
| A correction to an ask changes its creation time. | A new time means a new question, and that needs a new ask. |
| An ask names a file that the board doesn't have, or that belongs to another role's ask. | The owner would see a gap, or one role's file on another role's ask. |
| The files of an ask are too big for the space that open asks and drafts leave free. | Files the owner still needs are never deleted to make room. |
| The files of an ask take more than 64 MiB together, or there are more than 100. | One caller could fill the memory. The owner can change the size. |
| A file comes without being named in its ask, or the ask names one that didn't come. | Nobody could open it, or the owner would see a gap. |
| Another program holds the database for more than five seconds. | Nothing was saved. The page says so, and the owner can try again. |
| The disk is full. | A half-saved change would be worse than none. |

The page explains each refusal in plain words and keeps the text the owner has typed. If the ask is gone, the text stays on the page until the owner dismisses it.

To change the question itself, the agent puts up a new ask. A correction in place is only for small fixes such as a typo.

Next: [Architecture](04-architecture.md).
