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
    subgraph box["Container (built)"]
      G["HTTP server with<br/>address check<br/>(built)"]
      PG["Board page<br/>(built)"]
      AP["Page routes: sign in, read,<br/>wait, answer, remove,<br/>reopen, delete (built)"]
      AR["Agent routes: push, inbox,<br/>settle, withdraw, mine<br/>(built)"]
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
| **Container image** | Runs the program with one command. | Built |
| **Export and import** | Backs up a running board into one file, or restores it into an empty data directory, on this machine or another. | Built |
| **Backups** | The board makes one a day while something changes, and one before an upgrade changes the database. Each stays for 7 days after the next one, the newest always ([decision record 0013](decisions/0013-backups.md)). The owner's page says when they have stopped. | Built |
| **Page routes** | What the board page calls: sign in, read the asks, wait for a change, answer, remove, reopen, delete ([decision record 0009](decisions/0009-default-page-and-api.md)). | Built |
| **Agent routes** | The five calls for agents, each with the token of a role. A new ask brings its files in the same request ([decision record 0014](decisions/0014-agent-calls.md)). | Built |
| **Board page** | Shows asks to the owner, updates by itself and takes answers. Says whether an agent is listening, and keeps what has ended in an archive. Part of the program: it loads nothing from the internet. | Built, as the default template |
| **Templates** | Show the data of an ask in a closed frame of the board page, where the owner can choose. Three come with keelboard: before and after, a gallery and a table. The page draws every picture, clip and sound in such a frame, never by itself ([decision record 0017](decisions/0017-templates.md)). | Built. Saving an agent's own is planned: [#46](https://github.com/innovestrum/keelboard/issues/46) |
| **MCP server** | Gives agents their five calls as tools ([decision record 0016](decisions/0016-mcp-server.md)). MCP is a common standard for giving tools to AI models. It runs on the agent's machine and is part of the same program. | Built |
| **Keys** | One for the owner and a token for each role, to prove who is calling ([decision record 0011](decisions/0011-keys-and-sign-in.md)). | Built |
| **Command-line tool** | Offers the same five calls in a terminal on the agent's machine. `push` also sends the files of an ask, and `inbox --wait` ends when the owner has answered. It talks to the board over HTTP and never opens the data directory ([decision record 0015](decisions/0015-command-line-for-agents.md)). | Built |
| **Wake** | Tells a running agent that its answer arrived, or resumes a stopped one. | Planned: [#23](https://github.com/innovestrum/keelboard/issues/23), [#24](https://github.com/innovestrum/keelboard/issues/24) |
| **Project pages and UI kit** | See [Concepts](02-concepts.md). | Planned: [#45](https://github.com/innovestrum/keelboard/issues/45), [#46](https://github.com/innovestrum/keelboard/issues/46) |

## Who can reach what

By default, only programs on the same computer can connect. The owner can open the board to other devices, for example a phone on a private network, by changing the settings.

**Only the signed-in owner can read the whole board, open files, answer, remove, reopen and delete.** The owner makes a key with a command and pastes it on the page. A signed-in browser then signs the owner's other devices in with a link or a QR code. A new board, or one from an older version, stays closed until there is a key. A role's token doesn't open any of this. It opens the agent routes, and there only the asks of its own role and the drafts of others, with their files ([decision record 0011](decisions/0011-keys-and-sign-in.md)).

Before the key, the HTTP server checks two things in every request: which address the caller used (`Host`) and, if the browser says so, which website the request came from (`Origin`). This is what the check does and doesn't do:

| Who is calling | Result today |
|---|---|
| A foreign website that sends a request and names itself in `Origin` | Stopped. |
| A foreign website that points its own name at your computer | Stopped. |
| A sandboxed page, which has no origin of its own (`Origin: null`) | Stopped, when the browser sends that header. It can only read what the secret address of its own frame opens. |
| A link or a picture on a foreign website | Not stopped by this check, because browsers usually send no `Origin` for these. Without a sign-in it gets no ask and no file. |
| Any program on the same computer, agents included | Not stopped by this check, because such programs send no `Origin`. Without a sign-in or a role's token it gets no ask and no file. |
| Any device that can reach the port, once it is opened to a network | The same. |

The page routes and the files check two more things. They refuse a request that the browser marks as coming from another page, even one on the same computer. And they take changes only as JSON, which a foreign website can't send without the server's permission.

So these checks protect the owner's browser from other websites. The keys tell the owner, the roles and everybody else apart.

Four more limits to know:

- **The text of an ask is not trusted.** The page shows it as plain text and never runs it, and a policy in the browser blocks foreign scripts even if the page made a mistake. Stored files are served so that a browser doesn't run them.
- **The data directory and the backups are not encrypted.** Anyone who can read them can read the whole board.
- **A local board trusts the owner's user.** An agent that runs under the owner's user can write to the database file directly. The sign-in doesn't stop that, and the planned passkey won't either. Where a board is hosted is decided later, and until then this risk stays open ([decision record 0010](decisions/0010-tools-first.md)).
- **The code of a template is not trusted either.** It runs in a sandboxed frame without the owner's key, and only the owner sends an answer. It may load nothing from another website. In Chrome it can't send anything there either; in a browser that doesn't know the newest rules a hostile one still could, in small pieces. In Safari one that hangs can freeze the tab until it is closed ([decision record 0017](decisions/0017-templates.md)). A project page, in step 5 of the [roadmap](roadmap.md), will run the same way.

Back to the [index](README.md).
