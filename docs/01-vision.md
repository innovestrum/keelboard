# Vision

## The problem

An AI agent is a model that works on a task by itself: it reads code, writes changes and runs tools. Agents are fast. But sooner or later an agent meets a choice that changes the direction of the project, such as what to build, what to drop or what to promise users.

Two things usually go wrong:

- The agent decides alone, and the person finds out too late.
- The agent asks in a chat, and the question gets lost among many messages.

## The idea

keelboard is one place for those questions. An agent puts a question on the board with the possible options and its own recommendation. We call this an **ask**. The person, called the **owner**, reads it, chooses an option or writes their own answer, and the agent continues.

Agents do the everyday work themselves. The owner takes part in the strategy without watching every step.

```mermaid
%%{init: {"theme":"base","flowchart":{"wrappingWidth":320},"themeVariables":{"lineColor":"#33415c","edgeLabelBackground":"#ffffff","tertiaryTextColor":"#0b1324"}}}%%
flowchart LR
  subgraph canvas[" "]
    direction LR
    A["Agents<br/>do everyday work themselves"]
    subgraph kb["keelboard"]
      direction LR
      T["Tools for agents<br/>(planned)"]
      S["Asks and answers<br/>(built)"]
      P["Board page<br/>(planned)"]
      T <--> S
      S <--> P
    end
    O["Owner<br/>decides"]
    A -- "ask" --> T
    T -- "answer" --> A
    P -- "ask" --> O
    O -- "answer" --> P
  end
  classDef agent fill:#eef1f6,stroke:#33415c,color:#0b1324
  classDef owner fill:#f7e9d0,stroke:#8a5a16,color:#241a0b
  classDef built fill:#d6ece6,stroke:#2f6b53,color:#0b1f16,stroke-width:2px
  classDef planned fill:#e3ecf9,stroke:#2c4a73,color:#0b1324,stroke-dasharray:6 4
  class A agent
  class O owner
  class S built
  class T,P planned
  style canvas fill:#ffffff,stroke:#c5ccd8
  style kb fill:#f5f7fa,stroke:#33415c,color:#0b1324
```

## Who it is for

- **The owner**: a person who works with several agents and wants to make the big decisions, not all decisions.
- **Agents**: they need a clear way to ask, and a clear answer to act on.
- **Other projects**: anyone can run their own keelboard. It is open source and is not made for one project. The first client will be a project called cruiso, but the board should need no knowledge of it.

## The link to keelson

[keelson](https://github.com/innovestrum/keelson) is a set of working rules for agents. It draws a line: an agent makes the mechanical moves itself, and brings anything that touches the design, the plan or the strategy to a person.

keelson says **when** to ask. keelboard is **where** the question is asked and answered. The board should also work for a project that doesn't use keelson.

## What keelboard is not

- **Not an orchestrator.** It doesn't split work or assign it to agents.
- **Not a task tracker.** Tasks stay in GitHub or wherever the project keeps them.
- **Not an agent runner.** Agents run elsewhere. A planned helper can wake an agent when its answer arrives ([#23](https://github.com/innovestrum/keelboard/issues/23), [#24](https://github.com/innovestrum/keelboard/issues/24)), but the board doesn't run the agent's work.

Next: [Concepts](02-concepts.md).
