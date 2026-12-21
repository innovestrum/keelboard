# keelboard documents

keelboard is a board where AI agents bring their important questions to a person, and the person decides. These documents explain the idea and how it works. Reading them all takes about ten minutes.

Read in this order:

1. [Vision](01-vision.md): the problem, who the board is for, and what it is not.
2. [Concepts](02-concepts.md): the parts of the platform, an example ask and a glossary.
3. [How it works](03-how-it-works.md): the path of an ask from an agent to the owner and back.
4. [Architecture](04-architecture.md): what runs where, what is built, and who can reach what.
5. [Open decisions](05-open-decisions.md): what the owner still has to decide.

For more detail:

- [Roadmap](roadmap.md): the steps and how we know each one is done.
- [Decision records](decisions/): why the technical choices were made.

## Built, planned, proposed

Much of keelboard doesn't exist yet. Every document uses the same three words, and the diagrams use the same three colours:

| Word | Meaning | In diagrams |
|---|---|---|
| **Built** | The code is on `main` and has tests. | Green, solid border |
| **Planned** | A GitHub issue describes it. The code is not on `main`. | Blue, dashed border |
| **Proposed** | A design idea. The owner has not confirmed it, and it has no issue. | Purple, dotted border |

The status was checked on 2026-12-21 against commit `30bb05b`.
