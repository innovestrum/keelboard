# 0017: Templates that agents write

- Status: Accepted for what is built (owner, 2026-12-23, [#44 decision](https://github.com/innovestrum/keelboard/issues/44#issuecomment-7977073243)). The rest is the plan; each part is shown to the owner before it is built in
- Issues: #94 (the design), #44, #66, #46, #67 (building it)
- Built so far: [the first part of #44](#order-of-building): the format, the store and its migration, the route for an answer, what agents read. Everything else here is the plan for the parts after it, and each of them checks it again
- Changes [0007](0007-universal-board.md), [0008](0008-ask-format.md), [0009](0009-default-page-and-api.md), [0010](0010-tools-first.md), and a line each in 0004, 0005, 0011, 0014, 0015 and 0016: [what changes where](#what-changes-where)

## Context

The owner turned down a page that every function is glued to (#70), and then a closed list of elements as too little freedom ([#94, 2026-12-22](https://github.com/innovestrum/keelboard/issues/94)): an agent makes templates of its own, saves one under a name and uses it with an elementary command. keelboard brings a few for the most common cases. An agent may run code on the board: the owner uses it with agents they have checked, which run code on that computer anyway. One board is one project with one level of trust.

What stays: the answer block is fixed, everything works wide and as a strip, and it is simple. The owner said yes to templates, without the internet (#94, 2026-12-23). The first client then tried them and found three holes in the answer: words over 2,000 characters were cut without a word, they could go along with another option than the one they were made for, and with a question that had been corrected since. [The answer](#the-answer-words-and-data) and [a corrected ask](#a-corrected-ask) close them.

**Built in part 1, and where it differs from the prototype,** is under [What the board stores and replies](#what-the-board-stores-and-replies).

Everything said here about browsers was tried in a prototype, in Chrome 159 on a Mac and in the WebKit build of Playwright, headless, wide and at 375 px. Safari itself, Firefox and a real phone weren't.

## Decision

### A template

- **One HTML file with its own CSS and JS, up to 1 MiB.** An ask names it and brings only `data`. Free code, no list of allowed elements.
- **`<title>` says what it is for, and `<script type="application/json" id="example">` shows its `data`.** Both are required, because they are all that another session needs to use it; `list` returns them. The board checks nothing else in the file.
- **The board writes the version of the interface into the file at `save`,** as `<meta name="keelboard" content="1">` behind the title, if there is none. See [below](#the-version-of-the-interface).
- **`ask` is there before the first line runs:** `data`, `options`, `version`, `current`, `answer({choice, words, data})`, `onchange`.
- **Files:** `{"path": "a.png"}` anywhere in `data` sends the file, and the template gets its address as a text. A `type` may stand beside `path`, as in `files`. An object with any other field, `{"path": "M0 0", "colour": "red"}`, is data and stays. The stored value is a `/_blob/` address, so the rules for files (0005, 0014) hold as they are.

### Commands

```
keelboard template guide                             how to write one, 4.9 KB
keelboard template list                              ours and saved ones: name, what for, example of data
keelboard template try seats.html [--data ask.json]  a file to open in any browser: a bar shows the answer and plays the owner
keelboard template save seats seats.html             {"name":"seats","version":1}
keelboard template read seats --out seats.html
keelboard template remove seats --version 1
keelboard push hall-friday friday.json               "template": "seats", "data": {…} in the ask
```

In MCP it is one more tool, `template`, with `action` and an absolute `path`. The guide comes only when asked for. The tools' texts grow from 4.6 to 6.1 KB.

- **`push` and `template save` can both be sent again.** Another file under a used name is `version_required`, like an ask: two agents may pick one name by chance.
- **Any role may replace or remove any template.** One project, one level of trust. The event log names the role.
- **`push` and `try` say in `dataLacks` what the example has and the data doesn't,** down into lists: `marks[].at: 3 of 12`. Only the top level isn't enough, because the items are what is usually wrong. A name that ends in `?` in the example may be left out. It isn't a refusal.
- **An ask brings no HTML of its own.** A one-off costs one more command, and there is one way to do it. The next session finds it in the list.

### An ask keeps its look

- An ask keeps the version that was current at its push. `template` stays the name the agent sent, so a push sent again compares equal; the version of a saved one goes into a field that only the board writes (#46). A correction of the ask takes the current one.
- An older version stays for as long as an ask on the board uses it or an answer there was made with it, and goes with the last one. `read --version` gives it. The same after `remove`: only new pushes are refused (`unknown_template`).
- Templates are a table in `board.db`, so an export and a backup carry them. An import has to copy the table.
- **Not covered:** a newer keelboard may draw its own templates and elements differently, as it may its page.

### In a sandboxed frame

`<iframe sandbox="allow-scripts allow-forms" src="/_frame/<key>/">`. The same code in both places:

| | In the frame | In the page itself |
|---|---|---|
| Reads the owner's sign-in, presses Send | no | **yes** |
| Its CSS reaches the answer block | no | **yes** |
| Hangs | the board goes on, and stops it after 5 to 6 s | **the board freezes, the answer block too** |
| Leaves for another address with the data | no | **yes** |
| Pictures, clips, canvas, `fetch` of the ask's files, dark mode | yes | yes |
| Keys, full window, choosing | through messages | direct |
| Needs in the page's policy | `frame-src 'self'` | inline scripts for the whole page |

The frame costs an agent nothing we found, and "only the owner answers" also holds against a mistake.

- **The key** is random, for one ask and one sign-in, in memory, and opens that ask's document and files only. The frame has no origin, so the files cookie doesn't reach it and `/_blob/` refuses it. The route takes foreign requests and `Origin: null`, for reading only, and ends with the sign-in.
- **Its headers:** a policy with scripts from the file itself, media and `fetch` only from its own key, and `sandbox` once more, so that the address opened by itself is harmless too.
- **`Document-Isolation-Policy: isolate-and-credentialless`** gives each frame a process of its own in Chrome. Without it one template that hung kept every later one from starting, even in a new tab.
- **A browser without such processes freezes with the template,** WebKit for as long as the loop runs. The tab has to be closed. The page therefore keeps a note of each one that runs, and doesn't start a frozen one by itself again.
- **Height:** the frame reports that of its content. **Width:** its own, so `@media` is the strip.
- **Full window** is the frame made as large as the window by our page, under a bar of ours with the choice and "Close". It works where a browser has no full screen for frames.
- **Broken:** if it throws while it loads or hangs, a box with the error and the raw data stands in its place. A later error is a line below. The question, the options and the answer block never depend on it.
- **Nothing from the internet.** What an ask shows stays on the board, the page works offline and looks the same next week. A library goes into the file. A refused address shows as a line below the template.

### Choosing from inside

- **`answer` prepares, the answer block sends.** It shows the option and "Goes with your answer: …". This replaces the confirm step of 0007, with no extra click.
- **It counts only while the owner is in the frame,** so a template can't preselect anything, not from `onchange` either.
- **Keys** pressed in the frame work as on the page. But a template could send such a message itself, so Enter and L only move the focus to Send and Later, and the next Enter is the page's own. After 1 to 9 the focus is back on the page and Enter sends at once.
- **Fingers.** A finger that drags a slider gives the frame no focus until it is lifted, and in WebKit not even then. What was prepared waits for that moment. Where the pointer is coarse and the browser reports a press that wasn't on the page, the page gives the focus itself.
- **Scrolling.** The page scrolls, not the frame. WebKit doesn't carry `scrollIntoView()` out of a frame, so our script in the frame does.

### The answer: words and data

`ask.answer({choice, words, data})` prepares it. `words` are for the owner, `data` is an object for the agent, and the board never interprets it.

- **One call for both,** instead of `say` and a second call beside it: each call replaces words and data together, so they can't come from two different moments. `ask.current` holds the same three and `askVersion`, also after leaving the ask, a reload and a reopening. That is the template's memory.
- **In the format** an answer gains `words` and `data`; `data` is today's `project` of an answer under the name it has on an ask. `note` stays what the owner typed, so an agent can tell the owner's words from the template's.
- **Limits:** `words` 4,000 characters, `data` 16,384 bytes as JSON; the whole answer 64 KiB as today. **Nothing is cut.** Over a limit the answer block says by how much, Send is off, and the board refuses it too (`too_long`, `too_big`). The author sees it in `try`, and `answer()` returns it.
- **The owner sees all that goes:** the words, and the data as it is under "Data for the agent, 6.1 KB". Without words the data is open at once.
- **Another name than these three is refused,** as is `data` that isn't an object or can't be JSON: `{word: "x"}` would otherwise be lost with an "ok". Nothing is prepared then, the owner sees a line, the agent gets a `problem`. So a name can be added later without breaking anything; the first may be `fits: ["b", "c"]`, words that go with several options.
- **`answer(null)` takes all three back,** the option too. Two fresh agents and the first client's template all took it for that.
- **Words belong to an option** when `choice` came with them. If another one is chosen on the page, the answer block says so and Send is off, until the owner goes back to that option or removes the words. Words without `choice` go with any option.
- **Removed words are gone in the template too.** It hears of it in `onchange`. One that has no `onchange` is loaded anew by the page and reads `ask.current`. What is left to the author: to draw from `ask.current` in `onchange`. One that has it and doesn't draw shows old marks, but they don't go along. "Bring back" undoes the removal.
- **Unsent work** is kept in the tab through a reload.

| | What an agent gets |
|---|---|
| beside `words` or `data`, everywhere | `askVersion`, the version of the ask the owner answered, and `template: {"name"}`, the one that made them; one that an agent has saved has its `version` there too (#46). The session that reads is often not the one that wrote it. `madeFor` if the marks are from an older version and the owner kept them |
| `inbox` | `words` whole; `data` up to 2 KiB, over that `dataBytes`. Ten maps with long notes would otherwise be 160 KB in one reply. A list never cut stays true: it says what isn't in it |
| `mine <id>` | everything, whatever its size |
| `mine` | with `later`, which is in no inbox: `words`, and `data` as in `inbox` |
| `settle`, and the refusals `answer_moved` and `answered` | the answer whole, `data` included |
| the ask corrected after it was sent | as in 0014: the answer stands, can be settled, `corrected: true` in place of `label`. `words` and `data` come whole and unchanged; `askVersion` says for which ask. So `data` should have a readable name beside each id, and the guide says so |
| changed before it is settled | a new `answerVersion`, words and data replaced together |
| reopened | the template gets its marks back. The old answer doesn't count and has no `answerVersion`, `inbox` has only `dataBytes`; sending it again as it is counts |
| "Later" | what is prepared is kept with it. Over a limit it stays in the tab only |

### A corrected ask

What the owner marked belongs to the version of the ask it was made for. Under the same letter or id there may be something else after a correction. This is the rule of #96, for asks with a template and without:

- **An answer names the `askVersion` the owner saw,** beside the `createdAt` it names today. The board refuses an older one with 409 `ask_corrected` and the current `version`, also when the correction comes while the answer is on its way.
- **The page keeps the option, the note and what the template made, each with its version.** If one is older, the answer block says "The question has changed since you marked this" and names what is old, with the option's text of then: "option *Yes, but only in winter*, and then it was *Yes, except these*". Send and Enter are off. Two ways out: **"Checked, keep it"** and **"Remove all"**, which can be undone.
- **Another option chosen now is a new one.** The note and the template's part stay old until the owner has checked. One more press in the template doesn't make the rest checked.
- **The template can tell:** `ask.current.askVersion` is below `ask.version`. It gets the old marks and shows those whose items are still there. If it doesn't look, the answer block says it anyway.
- **After a sent, unsettled answer** the same, with "The question has changed since your answer. The agent sees that it is for an older one." Nothing has to be done. Checked and sent again, it is an answer to the corrected ask.
- **With "Later"** what is old isn't sent along and stays in the tab.
- **With nothing marked** the new text comes and nothing is asked.

### The version of the interface

Saved files live long. Without a number `ask` could only grow.

- **The board writes it, no author has to know it.** But into the file, not into a column beside it: a file that is read, edited and saved, or taken to another board, keeps the number it was written for. A column would give an old file today's number.
- **It goes up only when something a template may use changes or goes:** a name, its meaning, an element. Something new needs no new number.
- **An older template in a newer board** gets the interface of its number. The board keeps the older ones. To drop one takes a decision record, and `template list` shows each template's `interface`, so what would stop is known before.
- **A newer template in an older board** is refused at `save` (`newer_interface`). If it came by an import, the box for a broken template says so.
- The same file with the number and without it is the same template, so sending it again changes nothing.

### A template that breaks

`inbox` has `problems` for its ask, with `askVersion` and `template`, and up to five in `seen`: `{"what": "TypeError: … (reading 'toFixed')", "line": 4, "when": "while loading"}`. It names the line of the author's own file. The same for a hang, a blocked address, and an answer that was refused. The page sends it, 300 characters each at most, and to the agent it is data. A new version of the ask clears it. `inbox --wait` ends when one comes, and at once for one that no inbox has held yet: the page may tell it before the agent begins to wait. One that the agent has had doesn't end the next wait, as with a reopened ask. WebKit gives neither text nor line (`Script error.`): then it says to look in `try`.

### What the board stores and replies

- **Migration 6** renames `project` to `data` in every ask and answer and leaves the content as it is, the marks of old answers included. An answer from before that has more than 16 KiB of it keeps it. The migration also makes the table `problems`. An older build refuses such a board and its archives, as before (0008).
- **`data` without a `template` is allowed.** It is the free field that `project` was, and a client that keeps something there loses nothing. The page says that there is some.
- **An ask that names a template this board doesn't have is refused** (`unknown_template`), with the names it has. **Until the page can draw templates there are none, so every name is refused:** nothing half shown gets to the owner. A push sent again and an ask that came in an archive aren't refused.
- **The board checks what comes with an answer,** although only the owner's page can send it: the two limits; that `wordsFor`, the option the words were made for, is the one chosen; that `madeFor` is a version the ask has had. "Later" goes with words for any option of the ask. `wordsFor` is stored, so the page still knows it after a reload; an agent doesn't get it, because it is always its `choice`.
- **`askVersion` is what #96 stores:** the version the ask had when the answer came. Settling and reopening raise it, so after a reopening it can be above the version that a push returned, and never below: an answer with `askVersion` 3 or more was given to the text that was pushed as version 3, or to a later one. `madeFor` is the version of a push.
- **An answer with a choice and with `words` or `data` is `choice_with_note`** for an agent, as with a note: whatever comes along can limit the choice.
- **`dataLacks` is worked out for each reply,** so a push that is sent again gets the same.
- **Problems are a table in `board.db`,** one row for an ask, and not kept in memory like who listens: an agent may come hours later, after a restart. The page tells them with `POST /api/asks/{id}/problem`. `when` is "while loading" or "in use". The log gets an `ask.problem` without the text. One that is told twice, a sixth one, and one for an older version, for an ask that has ended or for one without a template change nothing.
- **Files that only `data` names are listed in `downloads` too** if a browser wouldn't show them: a template can fetch such a file, but not put it into a picture.

### Ready parts, for a template to use or leave

| | Why not the agent |
|---|---|
| `kb-media`: picture with full window and magnifier, video, sound, "missing" and "can't be shown" | long to write, and easy to get wrong for touch and for broken files |
| `kb-compare`: flip on the same spot, side by side, one magnifier for all. One picture alone is just that picture; sounds and videos stand side by side as players | the same |
| `kb-pick`: a button with an option's own label | must say what the answer block says |

Plus the board's colours for light and dark as variables, and plain styles for bare HTML. No row, table, window or form: HTML has them.

### Our own templates

| | For |
|---|---|
| `compare` | "does the change go live?": before and after. Without a `before` it shows the one picture as "new" |
| `gallery` | "which one?" among pictures, clips or sounds, each tied to an option; and sets of 25 |
| `table` | a decision by numbers; a row can stand for an option |

They are files like any other: `read` one to start from it. **An ask without a template** shows its `context` as text and its `files` with `gallery`, so old asks look right and the page itself draws no media.

### What changes where

| Record | |
|---|---|
| 0007 | Point 1 stays; its confirm step is the answer block. Point 3: asks stay data, and templates join project pages in holding code. Point 4: they come now. "HTML in asks" stays rejected for its reason, code in front of the owner in the page itself |
| 0008 | New: `template` and `data`, both optional. `data` is `project` under a name that says what it is for, by a migration; there aren't two such fields. An answer gains `words`, and its `project` becomes `data` too. `before` and `look` (#66) aren't built |
| 0001 | `unknown_template`, and the limits of what comes with an answer |
| 0009 | What an answer takes, and the route for problems. `hasProject` is `hasData`. With part 2 `frame-src 'self'` and the frame's route come, and `hasData` and its line go |
| 0010 | Point 1: the rich parts are in our templates. Point 5: no confirm step on a project page |
| 0004, 0011 | `Origin: null` on the frame's route. The key of a frame |
| 0005 | A second route serves files, by that key |
| 0014, 0015, 0016 | `path` inside `data`, `dataLacks`, and `words`, `data`, `dataBytes`, `askVersion`, `template`, `madeFor` and `problems` in the replies. With #46 the sixth call and its refusals |

**From step 5 comes forward:** #44 (the frame, choosing without sending, hostile tests, export; "other websites" is settled here), #46 (saving through MCP), and the elements and JavaScript interface of #45. **Its windows and forms aren't needed.** #73, marks with an answer each, is a template now: a map with 12 marks and long notes arrives whole. **What stays:** a page of a project's own over all its asks, until somebody needs one.

### Order of building

| | PR | What the owner sees |
|---|---|---|
| 1 | Archive: ended asks in a table of their own, delete one or all, reopen; who listens (#70, done). An answer prepared before a correction (#96, done) | the old asks are off the page, and can be deleted |
| 2 | #44, first part: `template` and `data` in `push`, words and data in the answer route, `problems`, the replies, the migration | nothing new |
| 3 | One button that sends all prepared answers (#102, owner, 2026-12-23) | that button |
| 4 | #44, second part: the frame, its route and key, `ask`, the answer block, our `table` | a decision by numbers, on today's page |
| 5 | The parts, `compare` and `gallery`, `files` drawn by `gallery` (#66) | before and after, sets, clips |
| 6 | `template` with its six actions, the guide, the interface's version, MCP (#46) | what agents make |
| 7 | The wide page: list, frame, answer column, strip, keys for the whole page (#67, #68) | the page of the prototype |

7 touches other files than 6 and can run beside it. #56 (ranges, `mp4`) belongs before 5, for clips on an iPhone.

## Rejected

- **A closed list of elements,** with a markup of our own that the board parses and rebuilds. It was built as a prototype and is safer: no code at all. The owner turned it down: it gives an agent too little freedom, and with agents they have checked its safety buys little. Its parser and `show` go; its elements live on as the parts.
- **Templates in the page itself.** See the table.
- **HTML directly in an ask, beside templates.** Two ways to do one thing, and an agent would pay for the HTML each time.
- **An older ask that follows a newer template.** An answered question would change its look unnoticed.
- **Checking `data` against a schema.** Another language to write for every template. The example is one the agent writes anyway.
- **Placeholders such as `{{price}}` beside JavaScript.** Two ways again.
- **A host name of its own per frame** (`a1.localhost`), to separate processes. It worked too, but not at a Tailscale name.
- **The template sends the answer.** 0007.
- **Cutting what is too long,** even with a mark. Half of an answer looks like an answer.
- **Dropping what was marked when the ask is corrected,** or sending it with a mark for the agent only. The first loses the owner's work, the second has them approve a text they haven't seen.
- **Asking authors to write the interface's version.** The first one to forget it makes the number worthless.
- **Data and words by two calls.** They drift apart, and every author has to remember both.
- **Making up the words from the data.** They would be JSON in other clothes. The author knows what the owner has to read.
- **Letting the page drop the words when another option is chosen.** The owner's work would vanish by a slip of a key.

## Failure and abuse cases

- A crash or kill mid-operation: saving is one transaction. So are the migration with its number, an answer with its event, and a problem with its event. A key is lost with a restart, and the page asks for a new one.
- A concurrent or repeated call: the same file again changes nothing. Of two different ones, the second gets `version_required`.
- A hostile or malformed input: a template can show false text and pictures, in its frame, with our answer block beside it. It can stop the owner's browser for seconds. In a browser without processes for frames it can freeze the tab until it is closed. Texts in `data` are data to the template too, and the guide says so. On a touch screen a hostile template could change the choice within seconds after a touch; the owner sees it before sending.
- A resource exhausted: 16 KiB of data and 4,000 characters of words per answer, five problems of 300 characters per ask. 1 MiB per template, and versions go with their asks. The number of templates has no limit. A loop costs a processor for up to 6 s.

## Compliance

Part 1: `tests/contract.rs` has the refusals, both limits to the character and the byte, `madeFor`, what forgets a problem, and the migration of a board that the last build before it wrote (`tests/fixtures/schema-5.sql`), also one that fails halfway. `tests/archive.rs` takes a board with all of it through an export and an import. `tests/agent.rs` drives the replies and the wait that a problem ends, `tests/api.rs` and `tests/door.rs` the page's two routes, `tests/cli.rs` and `tests/mcp.rs` the paths in `data`.

The parts after it:

- A hostile template in `tests/page.rs`: it can't read the sign-in, answer, choose without the owner, reach the page's document, leave for another address or load from one.
- One that throws, one that hangs, and another that starts after it; the agent reads which line.
- An ask corrected while something is marked, by a real push: with the page open, through a load, and while the answer is on its way; with a template that has `onchange`, with one that has none, and with none at all. Nothing goes before the owner has checked.
- `{word: "x"}` prepares nothing and is seen by the owner and the agent.
- An answer over each limit isn't sent, by the page or by the route. Words made for one option don't go with another. Removed words are gone in a template with and without `onchange`. Marks come back after leaving, a reload and a reopening.
- `tests/contract.rs`: an open and an answered ask keep their version through a change and a removal; an export carries both versions.
- A review refuses `allow-same-origin` on the frame, a message of the frame that sends an answer, and a second way to draw media on the page.
