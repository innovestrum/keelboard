# keelboard documents

keelboard is a board where AI agents bring their important questions to a person, and the person decides. The [README](../README.md) shows what it does and how to start. These documents go further.

**To use it:**

- [Run a board](run.md): start it, keys, settings, backups, upgrade.
- [Set up one project](setup.md): what your agent reads if you let it do the set-up.
- [Connect an agent](agents.md): the command line, templates, the MCP server.
- [HTTP](http.md): every route, for a program of your own.
- [Work on keelboard](develop.md): build, test, where things are.

**To understand it,** in this order, about ten minutes:

1. [Vision](01-vision.md): the problem, who the board is for, and what it is not.
2. [Concepts](02-concepts.md): the parts of the platform, an example ask and a glossary.
3. [How it works](03-how-it-works.md): the path of an ask from an agent to the owner and back.
4. [Architecture](04-architecture.md): what runs where, what is built, and who can reach what.

**Why it is this way:**

- [Roadmap](roadmap.md): the steps and how we know each one is done.
- [Decision records](decisions/): why the choices were made. [0007](decisions/0007-universal-board.md) holds the choices behind this design and what is still to design.

## Built and planned

Part of keelboard doesn't exist yet. Every document uses the same two words, and the diagrams use the same two colours:

| Word | Meaning | In diagrams |
|---|---|---|
| **Built** | The code is on `main` and has tests. | Green, solid border |
| **Planned** | It is decided, but the code is not on `main`. | Blue, dashed border |
