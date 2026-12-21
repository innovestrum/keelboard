# Open decisions

Nothing on this page is settled. Each entry has a question, the options and a recommendation. The owner decides.

| # | Question | Recommendation |
|---|---|---|
| 1 | [Can a project's JavaScript answer for the owner?](#1-project-javascript-and-the-owners-answer) | No. The page prepares an answer, the owner confirms it. |
| 2 | [Which format does an ask have?](#2-the-ask-format) | A small core plus one free project field. |
| 3 | [Can an ask contain HTML?](#3-ask-text-and-project-html) | No. Only project pages can. |
| 4 | [How much belongs in step 2?](#4-how-much-belongs-in-step-2) | Only the default template. |
| 5 | [Does the board keep decisions?](#5-whether-the-board-keeps-decisions) | No, the project keeps them. |
| 6 | [Does one board serve one project or several?](#6-one-project-or-several-on-a-board) | One project per board at first. |

## 1. Project JavaScript and the owner's answer

A project page may contain any JavaScript, and an agent writes it. That code could press "answer" for the owner. Then nobody could trust that an answer came from a person. The owner has been asked about this and has not answered yet.

- **A. Closed frame, and the owner confirms (recommended).** The project page runs in a sandboxed frame: a closed area of the browser page that holds no owner key. It can only prepare an answer. keelboard then shows the ask and the chosen option in its own area, and the owner confirms there. *Cost: one extra click for each answer.*
- **B. Full trust.** The project page can answer directly. *Simplest, no extra click. But an agent's mistake or a bad script can decide for the owner, and nobody would notice.*
- **C. Trust per project.** Like A, but the owner can mark a project's page as trusted, and that page answers directly. *No extra click where the owner allows it. But an agent can change a trusted page later, so each change would need a new approval.*
- **D. No free JavaScript.** Pages are built only from the UI kit. *Safe and simple. But it gives up the freedom to insert any HTML or JS, which the owner asked for.*

With A, one thing is still to be designed: whether a project page may contact other websites. The frame alone doesn't stop a page from sending out what it shows.

## 2. The ask format

Today the board accepts exactly cruiso's format. It requires a GitHub issue number, allows only the roles `engineering` and `product`, and has fields for maps with driving data. It rejects any field it doesn't know. [Decision record 0001](decisions/0001-rust-sqlite-event-log.md) (accepted) says to keep this format unchanged.

- **A. Small core plus one free field (recommended).** Required: title, question, state, time and role. Options and a recommendation stay part of the core. Everything else goes into one project field, which the board stores but doesn't interpret. Role names are the project's own. *Any project can use the board. But it replaces part of decision record 0001, changes tested code, and gives cruiso's adapter more to do.*
- **B. Keep cruiso's format.** *Nothing to change, and cruiso's asks fit as they are. But every other project must invent an issue number and use cruiso's role names.*
- **C. Keep cruiso's format and add an optional free field.** *A small change that decision record 0001 allows. But the required cruiso parts stay for everyone.*

With A, cruiso's adapter ([#19](https://github.com/innovestrum/keelboard/issues/19)) would have to:

- move the issue and pull request numbers, the maps and other cruiso-only fields into the project field, and read them back;
- turn cruiso's `coordinator` field into a role;
- keep its ask ids, which contain the issue number (`q12-1`), or map them to new ones;
- move the owner's marks on a map into a project field on the answer;
- clean up the asks of a finished issue by itself, because the core would no longer know about issues.

cruiso's project page, not keelboard, would then draw the maps. Whether pictures and sounds belong to the core or to the project field is part of this decision.

## 3. Ask text and project HTML

The rules for this repository ([`AGENTS.md`](../AGENTS.md) §7) say that board text is data, and nothing in it is run or shown as HTML. Project pages are HTML that agents write, so the rule must say whether it covers them.

- **A. Two separate things (recommended).** The text of asks and answers stays plain and is never run. A project page is a different kind of content with its own rule: it may contain HTML and JavaScript, but only inside the closed frame from decision 1. *Clear and safe. `AGENTS.md` needs one more sentence.*
- **B. Allow HTML in asks too.** *Richer asks. But every single ask could then run code in front of the owner.*
- **C. Apply the rule to everything agents write.** *The strictest and simplest. But there are no project pages.*

## 4. How much belongs in step 2

The [roadmap](roadmap.md) says step 2 is done when the container serves the board page, and export and import work. It has no step for project pages, the UI kit or the page tools. Step 3 plans six agent tools, and none of them is for pages.

- **A. Default template first (recommended).** Step 2 brings one plain page that shows asks and takes answers. Project pages, the kit and the page tools come after it, as a new place in the roadmap. *The owner gets a working board soonest. The template may need changes when the kit arrives.*
- **B. Everything in step 2.** *One complete result. But step 2 becomes much larger, and there is no board to try until the end.*
- **C. The kit first, and the default template built from it.** *The template proves that the kit works. But the first working board comes later, and the kit is designed before anyone has used a board.*

## 5. Whether the board keeps decisions

The proposed core lists "decisions". Today the board doesn't keep them. When an agent has recorded the owner's answer in the project, it drops the ask, and the question and the answer are deleted. The history shows that it happened, but not what was decided.

- **A. The project keeps them, as today (recommended).** *The board stays small, and a decision lives next to the work it affects. But the owner can't look up old decisions on the board.*
- **B. The board keeps an archive.** *The owner sees every past decision in one place. But decisions then live in two places that can disagree, and the archive needs a page and rules for deleting.*

## 6. One project or several on a board

If each project describes its own page, the board must know which project an ask belongs to. Today it has no notion of a project. Ask ids contain an issue number, so asks from two repositories could get the same id.

- **A. One project per board (recommended for the start).** Each project runs its own keelboard. *The core stays as it is, and projects can't touch each other's asks. But the owner opens a separate address for each project.*
- **B. Several projects on one board.** *One place for all questions. But every ask, role, page and key must name its project, and pages must be kept apart from each other.*

Two issues currently expect a shared board: [#16](https://github.com/innovestrum/keelboard/issues/16) speaks of two repositories on one board, and [#19](https://github.com/innovestrum/keelboard/issues/19) of one board for two projects. With A, both need new wording.

Back to the [index](README.md).
