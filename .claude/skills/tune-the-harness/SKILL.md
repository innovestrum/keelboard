---
name: tune-the-harness
description: Main only, in a plain session — "/tune-the-harness", "як відпрацювали скіли", a weekly run; an incident ("чому X зламалось") starts at step 3.
---

Harness = `AGENTS.md`, `.claude/skills`, `.claude/agents`, `.claude/settings.json`, `.github/`. A change to it carries a `Check after:` line (`frame-the-change`); this skill closes the loop. Log: the pinned issue `harness log` (create it on the first run, label `harness`).

1. **Window.** The newest log comment's JSON gives `since` and the baseline; none → 14 days back.
2. **Judge what is due.** Closed issues with a `Check after:` date in the window and no verdict comment: `gh api -X GET search/issues -f q='repo:innovestrum/keelboard is:closed in:body "Check after:"'`. Re-measure; comment `kept | tune | revert` with the numbers; a line with no counter gets `not measurable` once.
3. **Signals**, every run, even a quiet one, since the next run compares against them. All are GitHub counts, no transcripts:
   - first `code-reviewer` verdict `clean` rate (PR comments starting `<!-- code-review`);
   - `fix(` PRs repairing a PR merged ≤ 4 days earlier;
   - owner decision lines `Owner (board` and `Owner (chat`, and asks that took 2+ rounds;
   - `ESCALATE`s that the owner answered with the recommendation (an escalation that wasn't needed);
   - CI reds on `main` and re-runs.

   For tokens, dispatches and compactions, cruiso's transcript reader runs here too: `uv run <cruiso checkout>/.claude/skills/tune-the-harness/harness_stats.py --repo . --since <date>` (its role names are cruiso's; read the totals). Exit 2 is transcript format drift: never report zeros. Dig only into outliers.
4. **At most 3 changes**, cheapest first: one line naming the trap → a skill or agent edit → a new skill → a script or hook → a new role. Each with evidence, its metric and target.
5. **Ask once** (`ask-board`), a/b/c per change with a recommendation.
6. **File** each yes through `frame-the-change`. A lesson any repo would want gets the label `keelson: port` and a line on [keelson](https://github.com/innovestrum/keelson) issues.
7. **Log** one comment: the signals, the verdicts, what was filed, and the JSON (window + signals) in `<details>`. Numbers only, never transcript text.
