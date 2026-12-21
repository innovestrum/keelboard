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
      W["Command-line tool<br/>and wake helper<br/>(planned)"]
    end
    subgraph box["Container (planned)"]
      G["HTTP server with<br/>address check<br/>(built)"]
      PG["Board page<br/>(planned)"]
      M["Agent tools, MCP<br/>(planned)"]
      H["Health check,<br/>file download<br/>(built)"]
      S["Store: asks,<br/>answers, events<br/>(built)"]
    end
    V[("Data directory:<br/>database, files<br/>(built)")]
    B --> G
    A --> G
    W --> G
    G --> PG --> S
    G --> M --> S
    G --> H --> S
    S --> V
  end
  classDef agent fill:#eef1f6,stroke:#33415c,color:#0b1324
  classDef owner fill:#f7e9d0,stroke:#8a5a16,color:#241a0b
  classDef built fill:#d6ece6,stroke:#2f6b53,color:#0b1f16,stroke-width:2px
  classDef planned fill:#e3ecf9,stroke:#2c4a73,color:#0b1324,stroke-dasharray:6 4
  class A agent
  class B owner
  class G,H,S,V built
  class PG,M,W planned
  style canvas fill:#ffffff,stroke:#c5ccd8
  style machine fill:#f5f7fa,stroke:#33415c,color:#0b1324
  style box fill:#f5f7fa,stroke:#2c4a73,color:#0b1324,stroke-dasharray:6 4
```

## The parts

| Part | What it does | Status |
|---|---|---|
| **Store** | Keeps asks and answers in a SQLite database and guards the rules. | Built |
| **Event log** | A list of everything that happened, only ever added to. A reader remembers its place and continues from there. | Built |
| **Files** | Attachments, kept next to the database under a total size limit. When space runs out, the oldest files that no open ask uses go first. | Built. Sending a file in is planned: [#17](https://github.com/innovestrum/keelboard/issues/17) |
| **HTTP server** | Answers a health check (`/healthz`) and serves stored files. Limits slow and too many connections. | Built |
| **Container image** | Runs the program with one command. | Planned: [#12](https://github.com/innovestrum/keelboard/issues/12), in review as [PR #36](https://github.com/innovestrum/keelboard/pull/36) |
| **Export and import** | Backs up a board or moves it to another machine. | Planned: [#11](https://github.com/innovestrum/keelboard/issues/11), being written |
| **Board page** | Shows asks to the owner and takes answers. | Planned: [#9](https://github.com/innovestrum/keelboard/issues/9), as the default template |
| **MCP server** | The tools for agents. MCP is a common standard for giving tools to AI models. | Planned: [#15](https://github.com/innovestrum/keelboard/issues/15) |
| **Role tokens** | Secret keys that prove who is calling. | Planned: [#16](https://github.com/innovestrum/keelboard/issues/16) |
| **Command-line tool** | Attaches a file to an ask from the agent's machine. | Planned: [#17](https://github.com/innovestrum/keelboard/issues/17) |
| **Wake** | Tells a running agent that its answer arrived, or resumes a stopped one. | Planned: [#23](https://github.com/innovestrum/keelboard/issues/23), [#24](https://github.com/innovestrum/keelboard/issues/24) |
| **Project pages and UI kit** | See [Concepts](02-concepts.md). | Planned: [#44](https://github.com/innovestrum/keelboard/issues/44), [#45](https://github.com/innovestrum/keelboard/issues/45), [#46](https://github.com/innovestrum/keelboard/issues/46) |

## Who can reach what

By default, only programs on the same computer can connect. The owner can open the board to other devices, for example a phone on a private network, by changing the settings.

**There are no passwords or tokens yet** ([#16](https://github.com/innovestrum/keelboard/issues/16)). Today this risks little: over the network, the server can only report its health and hand out stored files. It becomes important when the page and the agent tools arrive.

The HTTP server checks two things in every request: which address the caller used (`Host`) and, if the browser says so, which website the request came from (`Origin`). This is what the check does and doesn't do:

| Who is calling | Result today |
|---|---|
| A foreign website that sends a request and names itself in `Origin` | Stopped. |
| A foreign website that points its own name at your computer | Stopped. |
| A sandboxed page, which has no origin of its own (`Origin: null`) | Stopped, when the browser sends that header. |
| A link or a picture on a foreign website | **Not stopped.** Browsers usually send no `Origin` for these. The website normally can't read the reply. |
| Any program on the same computer, agents included | **Not stopped.** Such programs send no `Origin`. |
| Any device that can reach the port, once it is opened to a network | **Not stopped.** The check doesn't know who is calling. |

So the check protects the owner's browser from other websites. It doesn't tell the owner from an agent. That is the job of the tokens.

Four more limits to know:

- **The board page will come before the tokens.** Until then, any program on the computer could answer as the owner. The owner accepted this on the condition that no real asks go on the board before the tokens exist ([#9](https://github.com/innovestrum/keelboard/issues/9)). Project pages come after the tokens, in step 3b.
- **The text of an ask is not trusted.** The page must show it as plain text and never run it. Stored files are served so that a browser doesn't run them.
- **The data directory is not encrypted.** Anyone who can read it can read the whole board.
- **A project page will not be trusted either.** It will run in a sandboxed frame without the owner's key, and only the owner can confirm an answer ([decision record 0007](decisions/0007-universal-board.md)). The frame alone doesn't stop a page from sending what it shows to another website. Whether that is allowed is still to be decided ([#44](https://github.com/innovestrum/keelboard/issues/44)).

Back to the [index](README.md).
