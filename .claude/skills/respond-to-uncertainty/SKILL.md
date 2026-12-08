---
name: respond-to-uncertainty
description: Activate when a keelboard requirement is ambiguous or two project docs appear to disagree.
---

1. Precedence: `AGENTS.md` > a decision record > `docs/roadmap.md` > `README.md` > the concept doc. Within a level, the more specific wins.
2. cruiso's ADR-0117 and `ask-board` skill are the client contract: keelboard behaving differently from them is a conflict, not a choice.
3. Still ambiguous → escalate (`AGENTS.md` §2). Don't infer silently.
4. Must keep moving → the conservative option, recorded as an issue comment for the owner to ratify.
