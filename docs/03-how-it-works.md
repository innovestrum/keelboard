# How it works

This document follows one ask from an agent to the owner and back.

**What is built today:** the store, which is the part that keeps the asks and guards the rules. The owner's page is built too: it shows the asks, updates by itself, and takes answers and removals. Every rule below is in the code. **What is not built:** the agent tools ([#15](https://github.com/innovestrum/keelboard/issues/15)). So no agent can put up an ask over the network yet.

## The path of an ask

```mermaid
%%{init: {"theme":"base","themeVariables":{"lineColor":"#33415c","actorBkg":"#eef1f6","actorBorder":"#33415c","actorTextColor":"#0b1324","actorLineColor":"#7a8699","signalColor":"#33415c","signalTextColor":"#0b1324","noteBkgColor":"#f5f7fa","noteBorderColor":"#33415c","noteTextColor":"#0b1324","sequenceNumberColor":"#ffffff"}}}%%
sequenceDiagram
  autonumber
  participant A as Agent
  participant K as keelboard<br/>(store and page built,<br/>agent tools planned)
  participant O as Owner
  rect rgb(255,255,255)
    A->>K: puts up an ask
    K->>O: shows the question, options and recommendation
    Note over O: decides
    O->>K: answers
    K->>A: says that an answer arrived
    A->>K: closes the ask, which freezes it
    Note over A: writes the decision<br/>in the project's<br/>own records
    A->>K: drops the ask, which deletes it and its answer
    Note over A: acts on it
  end
```

Three details matter:

- **Every answer goes to its agent by itself.** There is no "submit all". Each saved answer is one line in the history, and that line is what will wake the agent.
- **Close comes before the decision is written down.** Closing freezes the ask, so the owner's answer can't change while the agent is recording it. The owner can still remove the ask completely.
- **Drop deletes the texts.** The history keeps a line saying that an ask was put up, answered, closed and dropped. It doesn't keep the question or the answer. The project's own records must hold the decision ([decision record 0007](decisions/0007-universal-board.md)).

## The states of an ask

```mermaid
%%{init: {"theme":"base","themeVariables":{"lineColor":"#33415c","transitionColor":"#33415c","transitionLabelColor":"#0b1324","edgeLabelBackground":"#ffffff","labelBackgroundColor":"#ffffff","primaryColor":"#f5f7fa","primaryTextColor":"#0b1324","primaryBorderColor":"#c5ccd8","compositeBackground":"#ffffff","compositeTitleBackground":"#f5f7fa","compositeBorder":"#c5ccd8"}}}%%
stateDiagram-v2
  state "States in the store (built)" as life {
    direction LR
    state "Dropped: gone from the board" as Dropped
    [*] --> Open: agent asks
    Open --> Closed: agent closes
    Open --> Removed: owner removes
    Open --> Dropped: agent drops
    Closed --> Removed: owner removes
    Closed --> Dropped: agent drops
    Removed --> Dropped: agent drops
  }
  classDef built fill:#d6ece6,stroke:#2f6b53,color:#0b1f16,stroke-width:2px
  class Open,Closed,Removed,Dropped built
```

| State | What it means |
|---|---|
| **Open** | The ask waits for the owner. An answered ask is still open, and the owner can change the answer until the agent closes it. |
| **Closed** | Frozen: no new answer and no correction. The agent is recording the decision. |
| **Removed** | The owner took the ask off the board. Its answer is deleted. This is never treated as an answer. |
| **Dropped** | The ask and its answer are deleted. Only their lines in the history remain. |

The answer **later** means "not now". The ask stays open.

## What the board refuses

The board checks every change. When it refuses one, nothing is changed, and the caller learns the exact reason. These are the main cases:

| Situation | Why it is refused |
|---|---|
| The ask doesn't match the required format. | A broken ask could break the page. |
| An agent uses the role name `owner`, or a name with capital letters, spaces or other symbols. | It could pass for the owner or for another role. |
| An ask or an answer is bigger than 64 KiB. | One caller could fill the board. Bigger data goes in as a file. |
| An agent changes an ask from an old copy, or doesn't say which version it read. | It would overwrite a newer version without seeing it. |
| An agent touches an ask of another role. | Each role manages only its own asks. |
| An answer was given to an earlier ask with the same id. | The owner answered a different question. |
| The owner removes an ask, but the id now holds a different one. | The owner hasn't seen the new question. |
| An answer chooses an option that doesn't exist, or is empty. | The agent couldn't act on it. |
| Someone changes or answers a closed or removed ask. | It is frozen, or the owner has taken it away. |
| An agent drops an ask, but the answer changed after the agent read it. | The new answer would be lost. |
| A correction to an ask changes its creation time. | A new time means a new question, and that needs a new ask. |
| A file is too big for the space that open asks leave free. | Files the owner still needs are never deleted to make room. |
| Another program holds the database for more than five seconds. | Nothing was saved. The page says so, and the owner can try again. |
| The disk is full. | A half-saved change would be worse than none. |

The page explains each refusal in plain words and keeps the text the owner has typed. If the ask is gone, the text stays on the page until the owner dismisses it.

To change the question itself, the agent puts up a new ask. A correction in place is only for small fixes such as a typo.

Next: [Architecture](04-architecture.md).
