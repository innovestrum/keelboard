# Architecture

keelboard is one small program. It keeps everything in one directory and answers on one network port. There is no separate database server.

```mermaid
%%{init: {"theme":"base","flowchart":{"wrappingWidth":320},"themeVariables":{"lineColor":"#33415c","edgeLabelBackground":"#ffffff","tertiaryTextColor":"#0b1324"}}}%%
flowchart LR
  subgraph canvas[" "]
    direction LR
    B["Owner's browser"]
    subgraph machine["Agent's machine"]
      A["Agent"]
      M["MCP server<br/>(built)"]
      C["Command-line tool<br/>(built)"]
      W["Wake helper<br/>(planned)"]
    end
    subgraph box["The board: a program or a container (built)"]
      G["HTTP server with<br/>address check<br/>(built)"]
      PG["Board page<br/>(built)"]
      AP["Page routes: sign in, read,<br/>wait, answer, remove,<br/>reopen, delete (built)"]
      AR["Agent routes: push, inbox,<br/>settle, relay, withdraw,<br/>mine, take, template (built)"]
      H["Health check,<br/>file download<br/>(built)"]
      S["Store: asks,<br/>answers, events<br/>(built)"]
      E["Export and import<br/>(built)"]
    end
    V[("Data directory:<br/>database, files<br/>(built)")]
    B --> G
    A --> M --> G
    A --> C --> G
    A --> W --> G
    G --> PG
    G --> AP --> S
    G --> AR --> S
    G --> H --> S
    S --> V
    E <--> V
    E <--> F[("Backup file<br/>(built)")]
  end
  classDef agent fill:#eef1f6,stroke:#33415c,color:#0b1324
  classDef owner fill:#f7e9d0,stroke:#8a5a16,color:#241a0b
  classDef built fill:#d6ece6,stroke:#2f6b53,color:#0b1f16,stroke-width:2px
  classDef planned fill:#e3ecf9,stroke:#2c4a73,color:#0b1324,stroke-dasharray:6 4
  class A agent
  class B owner
  class C,G,H,M,PG,AP,AR,S,V,E,F built
  class W planned
  style canvas fill:#ffffff,stroke:#c5ccd8
  style machine fill:#f5f7fa,stroke:#33415c,color:#0b1324
  style box fill:#f5f7fa,stroke:#2f6b53,color:#0b1324,stroke-width:2px
```

## The parts

| Part | What it does | Status |
|---|---|---|
| **Store** | Keeps asks and answers in a SQLite database and guards the rules. | Built |
| **Event log** | A list of everything that happened, only ever added to. A reader remembers its place and continues from there. | Built |
| **Files** | Attachments, kept next to the database under a total size limit. When space runs out, the oldest files that no open ask and no draft uses go first. | Built |
| **HTTP server** | Answers a health check (`/healthz`), serves stored files and carries the page and agent routes. Limits slow and too many connections, and the size of what they send. | Built |
| **Projects** | Says which project a folder is, and whether it is on the board for all, has one of its own or is left out. This is in the user's own folder and not in the project. The board starts when Claude Code opens in a project, and goes on when that is closed ([decision record 0025](decisions/0025-one-board-for-all-projects.md)). | Built |
| **Container image** | The second way to run a board, for a server for example. | Built |
| **Export and import** | Backs up a running board into one file, or restores it into an empty data directory, on this machine or another. | Built |
| **Backups** | The board makes one a day while something changes, and one before an upgrade changes the database. Each stays for 7 days after the next one, the newest always ([decision record 0013](decisions/0013-backups.md)). The owner's page says when they have stopped. | Built |
| **Page routes** | What the board page calls: sign in, read the asks, wait for a change, answer, remove, reopen, delete ([decision record 0009](decisions/0009-default-page-and-api.md)). | Built |
| **Agent routes** | The calls for agents, each under the name of a role in its project. A new ask brings its files in the same request ([decision record 0014](decisions/0014-agent-calls.md)). | Built |
| **Board page** | Shows asks to the owner, updates by itself and takes answers. Says whether an agent is listening, and keeps what has ended in an archive. Part of the program: it loads nothing from the internet. | Built, as the default template |
| **Templates** | Show the data of an ask in a closed frame of the board page, where the owner can choose. Three come with keelboard: before and after, a gallery and a table. Each project has a set of its own, and another one gets in only when the owner says yes to it in an ask. An ask keeps the version it was sent with until it is corrected. The page draws every picture, clip and sound in such a frame, never by itself ([decision record 0017](decisions/0017-templates.md)). | Built |
| **MCP server** | Gives agents their eight calls as tools ([decision record 0016](decisions/0016-mcp-server.md)). MCP is a common standard for giving tools to AI models. It runs on the agent's machine and is part of the same program. | Built |
| **Two doors** | One for this computer, without a key. One for other devices, with a key, only if the owner opens it ([decision record 0019](decisions/0019-two-doors.md)). | Built |
| **Keys** | For the outside door: one for the owner and a token for each role, to prove who is calling ([decision record 0011](decisions/0011-keys-and-sign-in.md)). | Built |
| **Command-line tool** | Offers the same eight calls in a terminal on the agent's machine. `create-or-update-ask` also sends the files of an ask, and `read-answers --wait` ends when the owner has answered. It talks to the board over HTTP and never opens the data directory ([decision record 0015](decisions/0015-command-line-for-agents.md)). | Built |
| **Wake** | Tells a running agent that its answer arrived, or resumes a stopped one. | Planned: [#23](https://github.com/innovestrum/keelboard/issues/23), [#24](https://github.com/innovestrum/keelboard/issues/24) |
| **Project pages and UI kit** | See [Concepts](02-concepts.md). | Planned: [#45](https://github.com/innovestrum/keelboard/issues/45) |

## Who can reach what

The board has two doors, each a port of its own ([decision record 0019](decisions/0019-two-doors.md)).

**The home door is for this computer, and asks for no key.** Whoever uses the computer can read and answer there. An agent says the name of its role, and is then kept from what is the owner's. That is a rule for honest agents, not a lock: one that says nothing passes for the owner.

**The outside door is for other devices, for example a phone on a private network.** It is there only if the owner opens it. Only the signed-in owner can read the whole board there, open files, answer, remove, reopen and delete. The owner makes a key with a command and pastes it on the page. A signed-in browser then signs the owner's other devices in with a link or a QR code. Without a key this door stays closed. A role's token doesn't open any of this. It opens the agent routes, and there only the asks of its own role and the drafts of others, with their files ([decision record 0011](decisions/0011-keys-and-sign-in.md)).

The board knows the door by its port, not by who calls: behind Docker, this computer and a phone in the same network look alike.

At both doors the server checks every request: which address the caller used (`Host`), which website the request came from (`Origin`), and whether the browser marks it as coming from another page. It takes changes only as JSON, which a foreign website can't send without the server's permission. At home this is all that keeps others out:

| Who is calling | At home | Outside |
|---|---|---|
| A foreign website in the owner's browser: a request, a picture, a form, a link | Stopped. In a browser from before 2023 a picture's request gets an answer that the website can't read | Stopped |
| A foreign website that points its own name at your computer | Stopped | Stopped |
| A page on another port of this computer | Stopped | Stopped |
| A template, which has no origin of its own | Stopped. It can only read what the secret address of its own frame opens | The same |
| A tunnel or a proxy on this computer | Stopped by its name or by the headers it adds. **One that hides both isn't** | Needs a key |
| Any program on this computer, agents and other containers included, and other user accounts | **Not stopped** | Needs a key |
| A device in the network | Can't connect. If the port was opened to the network by mistake, its browser is stopped, **a program on it isn't** | Needs a key |

Four more limits to know:

- **The text of an ask is not trusted.** The page shows it as plain text and never runs it, and a policy in the browser blocks foreign scripts even if the page made a mistake. Stored files are served so that a browser doesn't run them.
- **The data directory and the backups are not encrypted.** Anyone who can read them can read the whole board.
- **A local board trusts the owner's user.** An agent that runs under the owner's user can answer at the home door, or write to the database file directly. The sign-in doesn't stop that, and the planned passkey won't either. The board writes down how each answer came, which shows slips and not somebody who hides ([decision record 0020](decisions/0020-trace-of-an-answer.md)). Where a board is hosted is decided later, and until then this risk stays open ([decision record 0010](decisions/0010-tools-first.md)).
- **The code of a template is not trusted either.** It runs in a sandboxed frame from which it can't reach the board, and only the owner sends an answer. It may load nothing from another website. In Chrome it can't send anything there either; in a browser that doesn't know the newest rules a hostile one still could, in small pieces. In Safari one that hangs can freeze the tab until it is closed ([decision record 0017](decisions/0017-templates.md)). A project page, in step 5 of the [roadmap](roadmap.md), will run the same way.

Back to the [index](README.md).
