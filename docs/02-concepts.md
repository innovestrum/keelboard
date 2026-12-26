# Concepts

keelboard has four parts: a small core, tools for agents, a UI kit and a page for each project.

```mermaid
%%{init: {"theme":"base","flowchart":{"wrappingWidth":320},"themeVariables":{"lineColor":"#33415c","edgeLabelBackground":"#ffffff","tertiaryTextColor":"#0b1324"}}}%%
flowchart TB
  subgraph canvas[" "]
    direction TB
    O["Owner"]
    A["Agents"]
    subgraph look["What the owner sees"]
      direction LR
      D["Default template<br/>(built)"]
      P["Project page<br/>any HTML or JS<br/>(planned)"]
      K["UI kit<br/>windows, forms, ask card<br/>(planned)"]
      P -. "can use" .-> K
    end
    subgraph tools["Tools for agents"]
      direction LR
      T1["Asks and events<br/>(built)"]
      T2["Pages and their data<br/>(planned)"]
    end
    C["Core: asks, answers, roles, events, files<br/>(built)"]
    O --> look
    A --> tools
    look --> C
    T1 --> C
    T2 -- "creates and updates" --> P
  end
  classDef agent fill:#eef1f6,stroke:#33415c,color:#0b1324
  classDef owner fill:#f7e9d0,stroke:#8a5a16,color:#241a0b
  classDef built fill:#d6ece6,stroke:#2f6b53,color:#0b1f16,stroke-width:2px
  classDef planned fill:#e3ecf9,stroke:#2c4a73,color:#0b1324,stroke-dasharray:6 4
  class A agent
  class O owner
  class C,D,T1 built
  class P,K,T2 planned
  style canvas fill:#ffffff,stroke:#c5ccd8
  style look fill:#f5f7fa,stroke:#33415c,color:#0b1324
  style tools fill:#f5f7fa,stroke:#33415c,color:#0b1324
```

## The core

The core is the same for every project. It keeps asks, options, recommendations, answers, roles, events and files, and it guards the rules, for example that an old answer can't land on a new question.

This part is built. Each agent says its own role, or the project names it. An ask has five required fields, a few optional ones and one free field, `data`, for the project's own data ([decision record 0008](decisions/0008-ask-format.md)).

## Tools for agents

An agent works with the board through tools, which are commands it can call:

- **Asks and events** (built): put up an ask, read everything not settled yet, settle an answer, take an ask back, and list its own asks ([decision record 0016](decisions/0016-mcp-server.md)).
- **Templates** (built): use the forms of the project that show a question's data. When you want another one, an agent writes it, tries it in a browser without a board, and puts it before you as an ask ([decision record 0017](decisions/0017-templates.md)).
- **Pages** (planned): create and update the project's page, and keep that page's data.

## The UI kit

The kit (planned, [#45](https://github.com/innovestrum/keelboard/issues/45)) is a set of ready parts for a page: windows, forms and a card that shows an ask. It comes with a small JavaScript interface to the core. An agent can build a useful page from these parts quickly. It can also add any HTML or JavaScript of its own.

## The project page

Each project describes how its own board looks (planned, [#44](https://github.com/innovestrum/keelboard/issues/44)). keelboard knows nothing about the project's subject. One board is for all projects of a computer: every ask shows whose it is, and the page can show one project alone ([decision record 0025](decisions/0025-one-board-for-all-projects.md)).

keelboard also brings one plain **default template** (built). A project that designs nothing still gets a working board. An ask can name a **template** that shows its data, and the owner answers in it. Three come with keelboard: before and after, a gallery and a table. They are the set of each project. An agent can change one or write a new one for it, and it comes into the set only when you say yes on the board, where you see it with an example ([decision record 0017](decisions/0017-templates.md)). Without one the page shows the data as text, and the pictures, clips and sounds of the ask as a gallery.

A free page brings one risk: its JavaScript could press "answer" for the owner. So the page will run as a template does today, in a sandboxed frame: a closed area of the browser page that holds no owner key. It can only prepare an answer. keelboard then shows the ask and the chosen option in its own area, and the owner confirms there.

## An example ask

An agent works on an online shop. While fixing the checkout, it finds that half of the errors come from guest orders. Fixing them takes a week. Removing guest orders takes an hour, but changes what the shop offers. That is not the agent's call, so it asks:

> **Guest orders at checkout**
>
> **Question:** Do we keep orders without an account?
>
> **Why now:** Half of last month's checkout errors came from guest orders.
>
> **Waits for your answer:** The new checkout page.
>
> - **a. Keep and repair them.** One week of work. Nothing changes for customers.
> - **b. Remove them.** One hour of work. Every customer must create an account.
>
> **The agent recommends:** a, because one order in three is a guest order.
>
> **From:** engineering

The owner can choose **a** or **b**, put it off with **later**, or write their own answer: "Keep them, but only for small orders."

This is the same ask as the agent sends it, under an id the project picks, such as `guest-orders`:

```json
{
  "title": "Guest orders at checkout",
  "question": "Do we keep orders without an account?",
  "status": "open",
  "createdAt": "2026-12-21T09:00:00Z",
  "role": "engineering",
  "why": "Half of last month's checkout errors came from guest orders.",
  "blocks": "The new checkout page.",
  "options": [
    { "key": "a", "label": "Keep and repair them", "detail": "One week of work. Nothing changes for customers." },
    { "key": "b", "label": "Remove them", "detail": "One hour of work. Every customer must create an account." }
  ],
  "recommended": "a",
  "refs": { "topic": "checkout", "resume": "agent-7" },
  "data": { "failedOrders": [{ "order": 5012, "step": "payment" }] }
}
```

`refs` are short labels of the shop's own. They come back with the answer, so the agent knows what it was about without reading the whole ask again. Asks with the same `topic` belong together, and the page shows them next to each other. A ref that leads somewhere, such as an issue, is a link for the owner.

The last field is the shop's own too: here, a list of the failed orders. The shop's page could show it as a table. The core stores the field without reading its meaning, with one exception: a file named there is kept as long as the ask is open or a draft.

## Glossary

| Word | Meaning |
|---|---|
| **Agent** | An AI model that works on a task by itself and can use tools. |
| **Owner** | The person who decides. |
| **Ask** | A question on the board, with context and usually options and a recommendation. |
| **Draft** | An ask that only agents can see until it is published. |
| **Answer** | The owner's choice, a note, or both. |
| **Decision** | What the project does after the answer. The project writes it in its own records. |
| **Project** | A folder in which agents work, as a rule a git repository. Its agents see only its own asks. |
| **Role** | The name an agent acts under. It says it itself, if its instructions give it one, or the project sets it. An agent can change only the asks of its own role. |
| **Session** | One conversation with Claude Code. The answer to an ask goes to the session that asked, and once that has ended, to the next one with the same role ([decision record 0026](decisions/0026-roles-and-sessions.md)). |
| **Refs** | Short labels of the project's own that come back with the answer. |
| **Data** | The free part of an ask or an answer. The board stores it, and the project gives it meaning. |
| **Event** | One line in the board's history: what happened, when, and who did it. |
| **File** | A picture, a sound or another attachment shown with an ask. The code calls it a "blob". |
| **Template** | A form that shows an ask's data, with code of its own. Each project has a set: three come with keelboard, and others get in by your yes. |

Next: [How it works](03-how-it-works.md).
