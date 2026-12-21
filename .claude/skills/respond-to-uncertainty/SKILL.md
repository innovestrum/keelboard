---
name: respond-to-uncertainty
description: Activate when a keelboard requirement is ambiguous or two project docs appear to disagree.
---

1. Precedence: `AGENTS.md` > a decision record > `docs/roadmap.md` > `README.md` > the concept doc. Within a level, the more specific wins.
2. The client contract is keelboard's own: the refusals in `tests/contract.rs` and the ask format in `schema/question.schema.json` as it stands (ADR-0007: where it is going). A client adapts to it; behaviour that differs from it is a conflict, not a choice.
3. Still ambiguous → escalate (`AGENTS.md` §2). Don't infer silently.
4. Must keep moving → the conservative option, recorded as an issue comment for the owner to ratify.
