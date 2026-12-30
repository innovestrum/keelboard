# 0017: Templates that agents write

- Status: Accepted for what is built (owner, 2026-12-23, [#44 decision](https://github.com/innovestrum/keelboard/issues/44#issuecomment-7977073243)); the page part of #44, as shown, accepted (owner, 2026-12-23, [#44 decision](https://github.com/innovestrum/keelboard/issues/44#issuecomment-7993793162)); the parts, `compare`, `gallery` and `files` drawn by `gallery`, as shown, accepted (owner, 2026-12-23, [#66 decision](https://github.com/innovestrum/keelboard/issues/66#issuecomment-8007313647)); saving, trying and reusing templates (#46), with its rules, since changed by #175, accepted (owner, 2026-12-23, [#46 decision](https://github.com/innovestrum/keelboard/issues/46#issuecomment-8010766831)); the wide page (#67) accepted (owner, 2026-12-24, [#67 decision](https://github.com/innovestrum/keelboard/issues/67#issuecomment-8013042930)); the keys (#68) accepted (owner, 2026-12-24, [#68 decision](https://github.com/innovestrum/keelboard/issues/68#issuecomment-8015962378) and [which keys lead to another ask](https://github.com/innovestrum/keelboard/issues/68#issuecomment-8016060014)); the language of the page in the frame, with `ask.labels` (#69), accepted (owner, 2026-12-24, [#69 decision](https://github.com/innovestrum/keelboard/issues/69#issuecomment-8040939486)); the frame beside the text, the tiles of `gallery` and "Recommended" without a box (#118), accepted (owner, 2026-12-24, [#118 decision](https://github.com/innovestrum/keelboard/issues/118#issuecomment-8040939028)); the large picture of `gallery`, `kb-go` and the right button in the full window (#123), accepted (owner, 2026-12-25, [#123 decision](https://github.com/innovestrum/keelboard/issues/123#issuecomment-8050835500)); a picture for each option in `gallery` (#268), accepted (owner, 2026-12-28, [#268 decision](https://github.com/innovestrum/keelboard/issues/268#issuecomment-8148029978)); what the page goes by when the focus goes into a template (#121, #109), accepted (owner, 2026-12-25, [#121 decision](https://github.com/innovestrum/keelboard/issues/121#issuecomment-8067908425)); [a browser that refuses the frame every request](#a-browser-that-refuses-the-frame-every-request-147) (#147), accepted (owner, 2026-12-25, [#147 decision](https://github.com/innovestrum/keelboard/issues/147#issuecomment-8077722316)); [a set for each project](#the-set-of-a-project-and-the-owners-yes-175) (#175): the idea accepted (owner, 2026-12-26, [#142 decision](https://github.com/innovestrum/keelboard/issues/142#issuecomment-8099082377)), [what goes beyond that](#what-the-owner-decided-last) accepted (owner, 2026-12-27, [#175 decision](https://github.com/innovestrum/keelboard/issues/175#issuecomment-8107059782)); that agents may propose a form unasked (#206), accepted (owner, 2026-12-27, [#206 decision](https://github.com/innovestrum/keelboard/issues/206#issuecomment-8108883856)). The rest is the plan; each part is shown to the owner before it is built in
- Issues: #94 (the design), #44, #66, #46, #67, #68, #69, #118, #123, #121 (building it)
- Built so far: [both parts of #44](#order-of-building): the format, the store and its migration, the routes, what agents read, the frame, `ask`, the answer on the card and our `table`; and #66: the ready parts, the full window, `compare`, `gallery`, and the `files` of every ask drawn by `gallery`; and #46: the six commands, saved templates and their versions, and the interface's version; and #67: the wide page; and #68: the keys; and #69: `ask.labels`; and #118: rows of tiles in `gallery`, and a frame beside the text; and #123: one large picture in `gallery`; and #268: a picture for each option there
- Changes [0007](0007-universal-board.md), [0008](0008-ask-format.md), [0009](0009-default-page-and-api.md), [0010](0010-tools-first.md), and a line each in 0004, 0005, 0011, 0014, 0015 and 0016: [what changes where](#what-changes-where)
- Changed by [0016](0016-mcp-server.md#the-names-346) (#346): the MCP tools have names of their own. `template` is `manage_templates` there, and `keelboard manage-templates` on the command line ([0015](0015-command-line-for-agents.md#the-names-351), #351)

## Context

The owner turned down a page that every function is glued to (#70), and then a closed list of elements as too little freedom ([#94, 2026-12-22](https://github.com/innovestrum/keelboard/issues/94)): an agent makes templates of its own, saves one under a name and uses it with an elementary command (since changed: [agents use a closed set](#the-set-of-a-project-and-the-owners-yes-175)). keelboard brings a few for the most common cases. An agent may run code on the board: the owner uses it with agents they have checked, which run code on that computer anyway. One board is one project with one level of trust.

What stays: the answer block is fixed, everything works wide and as a strip, and it is simple. The owner said yes to templates, without the internet (#94, 2026-12-23). The first client then tried them and found three holes in the answer: words over 2,000 characters were cut without a word, they could go along with another option than the one they were made for, and with a question that had been corrected since. [The answer](#the-answer-words-and-data) and [a corrected ask](#a-corrected-ask) close them.

**Built in part 1, and where it differs from the prototype,** is under [What the board stores and replies](#what-the-board-stores-and-replies).

What is built was tried in Chrome 159 on a Mac, wide and at 375 px, and its tests run there. In the WebKit build of Playwright these were tried by hand: a table, a small template, a broken one, the flip, the full window, a set of 25 and a clip. What happens when a template takes the focus was also tried in Chromium 156 and 157 on Linux (#121). Everything else said here about WebKit comes from the prototype. Safari itself, Firefox, a real phone, a screen reader in a template and pinching in WebKit weren't tried.

## Decision

### A template

- **One HTML file with its own CSS and JS, up to 1 MiB** with the line that the board writes into it. An ask names it and brings only `data`. Free code, no list of allowed elements.
- **`<title>` says what it is for, and `<script type="application/json" id="example">` shows its `data`.** Both are required, because they are all that another session sees before it uses it; `list` returns them, a title over 300 characters cut with a mark and in place of an example over 2 KiB its `exampleBytes`. Besides the interface's version the board checks nothing else in the file. A title or an example counts only where a browser finds one: not in a comment, a script or a drawing.
- **The board writes the version of the interface into the file at `save`,** as `<meta name="keelboard" content="1">` behind the title, if there is none. See [below](#the-version-of-the-interface).
- **`ask` is there before the first line runs:** `id`, `version`, `title`, `question`, `options`, `recommended`, `data`, `current`, `answer({choice, words, data})`, `onchange`, and `covers`, which [may be left out](#the-options-stand-once).
- **Files:** `{"path": "a.png"}` anywhere in `data` sends the file, and the template gets its address as a text. A `type` may stand beside `path`, as in `files`. An object with any other field, `{"path": "M0 0", "colour": "red"}`, is data and stays. The stored value is a `/_blob/` address, so the rules for files (0005, 0014) hold as they are.

### Commands

```
keelboard template guide                             how to write one, 5 KB
keelboard template list                              the set of this project: name, version, what for, example of data
keelboard template try seats.html [--data ask.json]  a file to open in any browser: a bar shows the answer and plays the owner
keelboard template save seats seats.html             {"name":"seats","version":1,"state":"proposed","ask":"template-seats-1"}
                                                     --data ask.json to show it with that; --version <n> for a name in use
keelboard template read seats --out seats.html       --version <n> for an older one
keelboard template remove seats --version 1          asks the owner too
keelboard push hall-friday friday.json               "template": "seats", "data": {…} in the ask
```

In MCP it is one more tool, `template`, with `action` and an absolute `path`. The guide comes only when asked for. It begins with [what a picture is for](0018-claude-code-plugin.md#what-a-picture-is-for-266). What the tools' texts may take is in [0016](0016-mcp-server.md#the-tools).

- **`push` and `template save` can both be sent again.** Another file under a used name is `version_required`, like an ask: two agents may pick one name by chance.
- **The same ask pushed again with its current `--version` takes a template mended since.** Without it an agent would have to change a word of the ask. If the template is the same, it changes nothing.
- **`try` needs no board and no token.** It writes one file with the template, the ask and its files, in the same frame and behind the same script as on the page, and refuses the file and the ask as `save` and `push` would. Without `--data` the pictures of the example are placeholders with their names, and no file is read, also if it is there: the template may be another agent's, and its example could name any file of this computer. What it plays of the owner: another option, words and data taken away, the ask opened again, the full window, phone width. With a list of two asks as `--data` it plays the correction from the first to the second; with one ask only its version goes up. It doesn't check the ask's `files`, and has no other templates beside it. The file has a policy like the frame's, but no headers: the four ways out [named below](#in-a-sandboxed-frame) are open in it in every browser. So `try` a template of another agent only with data that may be seen.
- **`try` and `read` write only a file whose name ends in `.html`,** and none over a file of somebody else's: the text may be another agent's, and must not become a program or a setting.
- **`push` and `try` say in `dataLacks` what the example has and the data doesn't,** down into lists: `marks[].at: 3 of 12`. Only the top level isn't enough, because the items are what is usually wrong. A name that ends in `?` in the example may be left out. It isn't a refusal.
- **An ask brings no HTML of its own,** and since #175 there are no one-offs: an ask that no template fits goes up without one.

### The set of a project, and the owner's yes (#175)

Until #175 any role could save, replace and remove any template, and all projects shared them. The owner decided otherwise: agents don't make up templates of their own. Each project has a closed set, `compare`, `gallery` and `table` from the start. A changed or a new one gets into it only by the owner's yes on the board, where they see it with an example, and agents use nothing else ([#142 decision](https://github.com/innovestrum/keelboard/issues/142#issuecomment-8099082377)). So the questions of a project look the same each time, and no agent pays for a new form.

**Since 2026-12-27 agents may propose a form without being asked** (owner, voice call, [#206 decision](https://github.com/innovestrum/keelboard/issues/206#issuecomment-8108883856); before that, only when the owner wanted one). Told in a trial that the owner doesn't know their way round the city, an agent drew a map of letters in the chat. The owner: it shouldn't have to be asked for, but forms aren't to multiply without a real need. So [an agent is told](0018-claude-code-plugin.md#what-agents-are-told-on-showing-206) to take a form that can show it; if one nearly can, to propose a change of it under its own name; and only if none can, to propose a new one, for all questions of a kind. A form costs minutes and many tokens, 18,700 against 4,500 in that trial, and the tool says so. `remove` is still only for when the owner wants a form gone. Nothing else is changed: the owner's yes on the board is the only way into the set, and the ask that uses the form comes after it.

1. **A push may name only a template of its project's set.** Any other name is `unknown_template`. The refusal has the names of the set and says to send the ask without `template` and `data` otherwise. `list` gives the set and nothing else. What a session gets by itself names the tool `template`, and only the tool says when to propose one (#206).
2. **`save` and `remove` propose.** They put up an ask, `template-seats-1` or `template-seats-out`, and change nothing else. Each is an ordinary ask of the role: it is in the list, waits, is answered, settled, withdrawn and archived like any other. The page has no view, button or key for it.
3. **The set goes by the answer that stands.** With `a`, yes, the template is in the set from the same write on. While the ask is open the owner can change the answer, put it off or take the ask off the board, and then what stood there before is back. After a reopening the set stays until there is a new answer. Of two proposals for one name the later yes counts: taking back the earlier one, or saying it again with another note, changes nothing in the set.
4. **Only an answer from the board's page counts.** `relay` is refused, and so is an answer that comes without the page's sign ([0020](0020-trace-of-an-answer.md)): `only_on_page`. Settling gives no yes. The texts of the ask and of its options are the board's own, in the language of the page, and a `push` can't correct them, so no agent can have "yes" stand for something else.
5. **The trust is that of any answer, and no more.** At the home door a program under the owner's user can send what the page sends, sign included ([0010](0010-tools-first.md), [0019](0019-two-doors.md), [0020](0020-trace-of-an-answer.md)). Such a program could say yes to a template, as it could answer any ask. At the outside door the owner's routes take their key, and no role's token.
6. **An ask keeps the version of its template until its agent corrects the ask,** also when the owner has said yes to another one. Then, or when it is pushed again at its current version, it takes the one of the set. The owner sees "The question has changed" only if they had marked or answered something.
7. **Our three are version 0 of their names,** in every set. A changed one takes the place of version 0, and ours is back once that is out. What an agent has written isn't ours for the page, whatever its name and whoever said yes: it waits for a press of the owner like any other.

**How the owner sees it.** The template runs in its usual frame with an example: the one in its file, or with `--data ask.json` (`ask` in the tool) an ask of the project, files included. If the file's own example names files, that ask has to be there, because the board has no files to show in their place. The frame gets the title, the question and the options of the example, never those of the proposal. What is pressed there shows there, and doesn't reach the answer, so a template can't mark the yes for itself. The numbers of the options stand only beside yes and no.

- **The same `save` again** gives the same ask while the owner hasn't answered it. With another file or example a new ask takes its place, if the caller could correct that one. After a no the same file is a new proposal. Two roles may each have one before the owner, and the last yes counts.
- **To propose one under a name of the set, `save` names the version that is there.** Without it the call is refused, as before: two agents may pick one name by chance.
- **A version stays** while an ask or an answer on the board needs it, and the one that a yes has replaced for as long as that yes can be taken back: its ask is on the board, and no later yes for the name has left it. After that its file is gone. A number never comes twice for a name in one project.

**Templates saved before the upgrade** are in the set of every project that the board knew then: each could use them, and nobody has to say yes again. All their versions come along, so asks and answers look as before. A project that comes later begins with our three. The owner can have one taken out of one project, and the others keep theirs.

#### What the owner decided last

They decided first on the closed set, the yes on the board with an example, and that nothing else is used. These go beyond that and were settled in #175, with their yes on the finished thing ([2026-12-27](https://github.com/innovestrum/keelboard/issues/175#issuecomment-8107059782)):

- that taking a template out needs their yes too;
- that a yes counts from the page only, and not when an agent relays it from the chat;
- that a yes works at once, before the agent settles, and can be taken back;
- in whose set the templates from before are.

### An ask keeps its look

- `template` stays the name the agent sent, so a push sent again compares equal. The version of a saved one is in `templateVersion`, which only the board writes. `push`, `mine` and `settle` give it as `template: {name, version}` beside the ask, so an ask that was read can be pushed again.
- `read --version` gives an older version while an ask or a sent answer has it. After it has gone out of the set too, only new pushes are refused (`unknown_template`).
- Templates and proposals are tables in `board.db`, so an export and a backup carry them, and an import takes only a table in which every template can be read.
- **Known limit:** if the owner keeps marks through a correction, the answer names the version that made them. That one may be gone by then, and can't be read any more.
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
| [Keys](#keys-68), full window (#66), choosing | through messages | direct |
| Needs in the page's policy | `frame-src 'self'` | inline scripts for the whole page |

The frame costs an agent nothing we found, and "only the owner answers" also holds against a mistake.

- **The key** is random, for one ask in one version and one sign-in, in memory, and opens that ask's document and the files that its `data` names. The page gets it with `POST /api/asks/{id}/frame`; with `files: true` it is for our `gallery` with the ask's `files`. The frame has no origin, so the files cookie doesn't reach it and `/_blob/` refuses it. Its route takes foreign requests and `Origin: null`, for reading only. The key ends with the sign-in, with a correction, with the ask and with a restart. Of more than 256 the oldest goes, and the page asks for a new one when it opens the ask again. A frame that is open meanwhile goes on, but can't load another file.
- **Its headers:** a policy with scripts from the file itself, media and `fetch` only from its own key, and `sandbox` once more, so that the address opened by itself is harmless too. The addresses in it come from the `Origin` of that `POST`: a proxy may have rewritten `Host`.
- **`Connection-Allowlist: (response-origin)`** closes what the policy leaves open in Chrome. **In a browser that doesn't know this header four ways out stay open:** a call by WebRTC; `preconnect`; the lookup of a name, by `dns-prefetch`; and the connection, with its lookup, for an address that the frame then isn't let go to. None of them is a request, but a name that is looked up, or a call, can carry what the template shows.
- **`Document-Isolation-Policy: isolate-and-credentialless`** gives each frame a process of its own in Chrome. Without it one template that hung kept every later one from starting, even in a new tab.
- **A browser without such processes freezes with the template,** WebKit for as long as the loop runs. The tab has to be closed. The page therefore keeps a note of each one that runs, and doesn't start a frozen one by itself again.
- **Height:** the frame reports that of its content. **Width:** its own, so `@media` goes by the middle column: about 750 px on a laptop, 280 px in the narrowest window with three columns, and at most 1280 px. From 1720 px the frame can stand beside the text ([#118](0009-default-page-and-api.md#one-grid-and-the-middle-of-a-wide-window-118)), and is then about 580 px or more: a wider window can give it less. Only our own `gallery` is told [which places there are](0009-default-page-and-api.md#the-place-of-the-pictures-123), with the width and height of each, and answers with the one it takes; there the 1280 px don't hold. The page offers that by the board's word that the code is ours, and takes from it only one of its own two places. Up to 560 px it can be a phone or that column beside the answer; `pointer: coarse` tells a finger.
- **Full window** is the frame made as large as the window by our page, under a bar of ours with the choice and "Close". It works where a browser has no full screen for frames. Escape, "Close", a right click and the browser's "Back" end it, and everything else on the page is out of reach meanwhile, also an ask that arrives. A template opens it with the ready parts, there is no call of its own for it yet.
- **The full window takes a press in this very frame,** as an answer does, and a new one after "Close" or "Back". Safari and Firefox don't say whose press it was, so there an agent's template waits until the page's own last press is about 5 s old, and what it asked for goes if the owner does something on the page meanwhile. **Our own three don't wait:** they ask only when they were pressed. F pressed on the page opens it for any template, once for each press (#68). **The press in the frame that ends it** counts like one on "Close": the template can't take the window back or choose by it (#123). In Safari and Firefox it therefore waits those 5 s after that too. The board tells the page with `ours` in the reply to that `POST`. It goes by where the code comes from: a file that an agent saves under one of our names isn't ours.
- **Broken:** if it throws while it loads, hangs, sends over 1,000 messages in a second and a half, whatever is in them and also from frames inside it (#132), or has itself loaded anew again and again, a box with the reason and the raw data stands in its place. A later error is a line below. The question, the options and the note never depend on it.
- **Nothing from the internet.** What an ask shows stays on the board, the page works offline and looks the same next week. A library goes into the file. A refused address shows as a line below the template.
- **It runs only while its ask is open on the page.** The archive draws it too, with the marks of the answer, and nothing can be prepared there.

### A browser that refuses the frame every request (#147)

The browser pane of the Claude desktop app gives a frame with `sandbox` and no origin its document and nothing after it, not even from the board (tried 2026-12-25). In Chrome the same frame loads its files.

- **`frame.js` asks for one address of its own by `HEAD`,** if the ask has files, before the template's first line. If that is refused, it tells the page. In every other browser this request is all that changes: a clip still comes in parts.
- **The page takes no template's word for it.** It starts the frame anew at `/_frame/<key>/gate`, a document with the same headers and only our code, which tries again. If that one can load, the page asks no more for as long as it is open, so a template that lied is started once more and nothing else. If not, every later frame starts at the gate and looks again.
- **If it is refused too, the page fetches for the frame** what the frame's own key opens: its document and its files. The list comes from the ask on the screen and never from a message, so a template has nothing to ask with. The files go over as `Blob`s, `ask.data` has a `blob:` address for each before the template's first line, and an answer names them as the board does. The document is written into the gate, so it has the same policy, sandbox and headers.
- **The template waits until all its files are there.** Leaving the ask ends the loading, and the page lets go of the files. When nothing has come for 20 s, the template starts without the rest, and their places say that they can't be loaded now.
- **A template that loads itself anew** comes back to the gate and gets its files again, up to 30 times in a row like any other start of its own. One that says there that it is cut off gets the same.
- **What it costs,** in Chrome with every request of the frame refused, with one clip of 105 MB on the same computer: it can play after 0.32 s in place of 0.16 s, going to another place in it takes 0.07 s in place of 0.14 s, and the browser's main process has 100 MB more (`footprint`) while the ask is open and for about 10 s after. A phone would wait for the whole clip, but no browser on a phone is known to do this.
- **On the first ask with files after a load the template starts twice:** it runs until the page has heard that its files don't come.
- **Tried in the pane itself** by hand (2026-12-25, a window of 432 px): a picture, a canvas drawn from `new Image()`, a CSV by `fetch`, a clip with seeking and a sound. The check can't open that pane, so it has Chrome refuse the requests itself.

### Choosing from inside

- **`answer` prepares, and the one button of the page sends** ([0009](0009-default-page-and-api.md#one-button-for-all-that-is-prepared-102)). The card shows the option and "Goes with your answer: …", and says "Ready". This replaces the confirm step of 0007, with no extra click. No message of a frame sends anything.
- **It counts only while the owner is in the frame and has pressed something there,** so a template can't preselect anything, not from `onchange` either.
- **Another option takes a press or a key in this very frame within the last 30 s:** the focus stays in the frame when the owner gets up and leaves. 30 s is for a long drag. Chrome says with each message of a frame whether that frame was pressed (`includeUserActivation`), so a press on the page, a Tab into the frame or a press in another template doesn't count. The 30 s end with every press on the page and when the focus comes back to it. The page then also uses up what the browser still grants the frame for the last press (it hands over a right nobody takes, `delegate`), whatever the frame has said; otherwise the frame could take the focus back for some seconds. A frame whose script is busy hears of that late and goes on saying that it was pressed, so its word counts only while the browser tells the page itself of a press too (#121). A link or a button of the page acts first. A Tab that a template swallows is a key pressed in it. When the owner goes straight from one template to another, the first can still take the focus back for up to 5 s and choose for its own ask, as it could at the press itself.
- **A template that takes the focus from the page** (#121). Chromium from 158 on refuses that to a frame that wasn't just pressed, but one that was pressed can do it until the browser has heard from the page that the owner has left. A template can't draw that out, a slow computer does. Up to 157 any frame can do it, at any time. The page goes by these:
  - A press in a frame: the browser tells the page of it before the focus moves, however slow the computer is. So it isn't taken for the template's doing. Text that comes to the page without a key, as from dictation, is a press for the browser as well, so the page uses that up too. One exception: in the 0.4 s after a press on a button or a link of the page was let go beside it the page can't tell the two, and takes the focus back.
  - Tab: it was pressed, and nothing on the page has got the focus or a press since. No time counts, so it works while the page stands still too (#109).
  - Neither, within 0.1 s after the owner left the frame: the page takes the focus back. In Chromium also within 1 s after a key or a press on the page, or after Tab out of a frame. With 0.3 CPU a template took it 106 ms after the owner had left, in Chrome 159. In Safari it stays at 0.1 s, because the page can't use up its own press there.
  - More than five times in a row, with no press in it and no change of the marks on the page between: the template is stopped, with "Start it again", and its agent is told.
  - **Later than that it stays,** because a screen reader brings the focus into a frame with neither a press nor a key that the page sees: tried over the accessibility interface of Linux, in 156 and 159. A stricter rule would keep its user out of every template.
- **Safari and Firefox don't say it,** and have no `delegate`. There the page knows only that there was a press in some frame, and goes by the focus and by its own presses. For about 5 s after a press on the page, such as the one that opens the ask or a Tab into the frame, it can't tell a press in the template from its own. What is marked in that time shows in the template at once and on the card when the 5 s are over. A press on the page meanwhile takes it back. On a touch screen a hostile template can tell from that when something is pressed or typed on the page, but not what. This was driven in Chrome with that word taken away.
- **One template can't reach another:** each frame stands in a closed shadow root, outside `parent.frames`. Otherwise one could move the focus into the other.
- **With "auto" on, what was prepared goes by itself like any other answer,** words and data included. What a template adds without a fresh press or key, about 5 s in Chrome and in Playwright's WebKit, waits for the button. So does an answer over a limit or with words for another option, until it is put right.
- **Doing something in the frame starts the time to sending again,** as on the page. A template could make that up, and then only holds up the sending by itself.
- **Fingers.** A finger that drags a slider gives the frame no focus until it is lifted, and in WebKit not even then. What was prepared waits for that moment. In Safari and Firefox, where the pointer is coarse and the browser reports a press that wasn't on the page, the page gives the focus itself, if only one template is in sight. With two in sight a tap in one, or a key, counts for neither, and the options on the page still work. The `files` of an ask are no such second one: their gallery is ours and says when it was pressed, and the page takes that, in every browser, for a press on itself. Where the browser doesn't say whose press it was, a template beside them waits 0.1 s for that word.
- **Scrolling.** The page scrolls, not the frame. What gets the focus by keyboard is scrolled to, clear of the zone with the button. A `scrollIntoView()` of the template's own isn't carried out of the frame in WebKit.

### Keys (#68)

What each key does: [0009](0009-default-page-and-api.md#the-keyboard-68). The focus stays on the page, and it tells the frame only of the keys for our parts: ← →, Space, S and F, if the frame says that it has a use for them. Once an answer is prepared and another ask waits, Space on the page is "Next ask" (#244); in a frame it stays the template's.

- **With the focus in a frame** a number presses the button that shows it there, like a click; so it counts by [the rules for a press](#choosing-from-inside). The rest is passed on.
- **A template could make such a message up, so none marks, writes or sends.** It opens another ask, the archive or [what is home](0009-default-page-and-api.md#the-way-home-317), or moves the focus: to "Send", "Later", "Explain better", "Open the session", "Take back", the note or an option. N and Backspace do that out of the full window too, which closes (#123). It counts only with the focus in that frame and a fresh press. What is pressed on the page after it waits until no key was pressed for 1 s, the browser's own keys too, so somebody who types in a template chooses and presses nothing with the rest. Space doesn't press "Send" there at all, because it belongs to a picture in the frame. Only in the note a text goes on at once: the owner sees it there, and a template could put the same into its words.
- **A template keeps a key** with `preventDefault()`, wherever it listens. Text fields and lists keep all of them, and so does a closed shadow root, because nobody can tell what is in it (not if it stands in the markup, with a `tabindex` on its element); a slider, a player and what an author has given `tabindex="0"` keep their arrows, but not those with Alt.
- **The numbers:** `<kb-key option="a">` shows the number of an option. `kb-pick` and `table` have it, so `compare` and `gallery` do too. It is no text, so a script that reads its button's text doesn't find a number in it. In `try` they show as well.
- **Space plays a clip in our own templates** though nobody pressed anything in the frame: these get `allow="autoplay"`. An agent's code doesn't, because it could begin by itself. There the first Space may only bring the focus to the clip, and the next one plays it, if the owner pressed nothing else between them. A template can claim to have a clip and get the focus by that; a key pressed then counts as pressed in it, and it can mark for its own ask, but not send.
- **Not solved:** if an ask has pictures in its template and `files` beside them, these keys reach only the template. In the full window of `compare` no number chooses, because the options stand outside it.
- **A template saved before #68** is on interface 1 like any other, and gets these keys too. If it listens for a letter or a digit without `preventDefault()`, the key now also does what it does here: with a `kb-pick` or a table a digit chooses that option, as a click on it would; without them it leads to the option on the page. N, L, Alt with E or O, Enter and Backspace move the focus, A opens the archive, H leads home, and S, F, Space and ← → act on the pictures. One line in the template keeps the key.
- **A hostile template** that the owner types in can take the focus away and wait. If they go on after a second without looking, a number then chooses on the page, where they see it. If the template has put the focus on the button, one Enter after that second sends what is prepared. The owner took this rule as it is (#68): after a click in a template Enter leads to the button, and the next one sends.

### The options stand once

With the options in a table and again below it, a card on a phone was longer than two screens. Beside each other they would still be the same list twice, so this holds in the wide page too (owner, #67).

- **`ask.covers = ["a", "b"]`** says which options can be chosen in the template. If these are all, the page's own list folds to one line, "Chosen: The customer pays", with "Show all 3 options". `table` says it by itself, and covers only the options that have a row.
- **The page's list comes back** if the template is broken or stopped, when what is prepared has to be checked, and when the words were made for another option. It doesn't fold under the owner's hand.
- **While it is folded the template has to say what the list would:** the `detail` of each option and which one is `recommended`; both are in `ask`. What it leaves out is only under "Show all". The line itself shows the ask's own text, and is as high with any option as with none, so choosing moves nothing.
- **`ask.labels` has the board's own words for it,** in the language of the owner's page (0009): `recommended`, `before`, `after`, and `added(caption)`, `files(n)`, `all`, `enlarge(caption)` and `enlarged(caption, n, all)` for our own templates. `<html lang>` in the frame is that language too, unless the template has one of its own. The interface stays 1: a template that doesn't read them loses nothing, and an older board has none, so `ask.labels?.recommended ?? "Recommended"` is right in both.
- **Where several options can be chosen** (`several`, #149) that is done in the page's list only, which stays open. The template gets `ask.several` and an empty `ask.options`, so `table`, `compare` and `gallery` show their data without buttons, and an agent's own needs no change. `choice` from it is refused, `answer(null)` takes back its words and data and no box, and words go with any boxes. Boxes in the template too would need a second kind of `choice` in this interface, and in every template that was written for one.
- **A template that claims an option it doesn't show** costs the owner a press on "Show all".

### The answer: words and data

`ask.answer({choice, words, data})` prepares it. `words` are for the owner, `data` is an object for the agent, and the board never interprets it.

- **One call for both,** instead of `say` and a second call beside it: each call replaces words and data together, so they can't come from two different moments. `ask.current` holds the same three and `askVersion`, also after leaving the ask, a reload and a reopening. That is the template's memory.
- **In the format** an answer gains `words` and `data`; `data` is today's `project` of an answer under the name it has on an ask. `note` stays what the owner typed, so an agent can tell the owner's words from the template's.
- **Limits:** `words` 4,000 characters, `data` 16,384 bytes as JSON; the whole answer 64 KiB as today. **Nothing is cut.** Over a limit the card says by how much and "Too long" in place of "Ready", the answer isn't counted on the button, and the board refuses it too (`too_long`, `too_big`). `answer()` returns it, and the author sees it in `try`. Half an emoji, which JSON can't carry, becomes a replacement character.
- **The owner sees all that goes:** the words in the card, and the data as it is under "Data for the agent, 6.1 KB". Without words the data is open at once. A letter that can't be seen, or that turns the line around, stands there as its number; the agent gets it as it is.
- **Another name than these three is refused,** as is `data` that isn't an object or can't be JSON: `{word: "x"}` would otherwise be lost with an "ok". Nothing is prepared then, the owner sees a line, the agent gets a `problem`. So a name can be added later without breaking anything; the first may be `fits: ["b", "c"]`, words that go with several options.
- **`answer(null)` takes all three back,** the option too. Two fresh agents and the first client's template all took it for that.
- **Words belong to an option** when `choice` came with them. If another one is chosen on the page, or none, the card says so and the answer isn't counted, until the owner goes back to that option or removes the words. Words without `choice` go with any option.
- **Removed words are gone in the template too.** It hears of it in `onchange`. One that has no `onchange` is loaded anew by the page and reads `ask.current`. What is left to the author: to draw from `ask.current` in `onchange`. One that has it and doesn't draw shows old marks, but they don't go along. "Bring it back" undoes the removal.
- **Unsent work** is kept in the tab through a reload.

| | What an agent gets |
|---|---|
| beside `words` or `data`, everywhere | `askVersion`, the version of the ask the owner answered, and `template: {"name"}`, the one that made them; one that an agent has saved has its `version` there too. The session that reads is often not the one that wrote it. `madeFor` if the marks are from an older version and the owner kept them |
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
- **The page keeps the option, the note and what the template made, each with its version.** If one is older, the card says "The question has changed since you marked this" and names what is old, with the option's text of then: "option *Yes, but only in winter*, and then it was *Yes, except these*". It isn't counted on the button, which says "1 not counted: question changed" beside it. Two ways out: **"Checked, keep it"** and **"Remove all"**, which can be undone.
- **Another option chosen now is a new one.** The note and the template's part stay old until the owner has checked. One more press in the template doesn't make the rest checked.
- **The template can tell:** `ask.current.askVersion` is below `ask.version`. It gets the old marks and shows those whose items are still there. If it doesn't look, the card says it anyway.
- **After a sent, unsettled answer** the same, with "The question has changed since your answer. The agent sees that it is for an older one." Nothing has to be done. Checked and sent again, it is an answer to the corrected ask.
- **With "Later"** what is old isn't sent along and stays in the tab.
- **With nothing marked** the new text comes and nothing is asked.

### The version of the interface

Saved files live long. Without a number `ask` could only grow.

- **The board writes it, no author has to know it.** But into the file, not into a column beside it: a file that is read, edited and saved, or taken to another board, keeps the number it was written for. A column would give an old file today's number.
- **It goes up only when something a template may use changes or goes:** a name, its meaning, an element. Something new needs no new number.
- **An older template in a newer board** gets the interface of its number. The board keeps the older ones. To drop one takes a decision record, and `template list` shows each template's `interface`, so what would stop is known before.
- **A newer template in an older board** is refused at `save` (`newer_interface`). If it came by an import, the box for a broken template says so, and the agent gets it as a `problem`.
- **There is one number so far, 1,** so the board keeps no older interface yet.
- The same file with the number and without it is the same template, so sending it again changes nothing.

### A template that breaks

`inbox` has `problems` for its ask, with `askVersion` and `template`, and up to five in `seen`: `{"what": "TypeError: … (reading 'toFixed')", "line": 4, "when": "while loading"}`. It names the line of the author's own file. The same for a hang, a blocked address, and an answer that was refused. The same for an empty list or a missing file in the data of our own templates, and for a `kb-media` whose name is no file of the ask: the owner reads "The agent sent nothing to show here" there, and the rest of the ask goes on. The page sends it, 300 characters each at most, and to the agent it is data. A new version of the ask clears it. `inbox --wait` ends when one comes, and at once for one that no inbox has held yet: the page may tell it before the agent begins to wait. One that the agent has had doesn't end the next wait, as with a reopened ask. WebKit gives neither text nor line (`Script error.`): then it says that Chrome would name the error, and the owner reads to open the ask there.

### What the board stores and replies

- **Migration 6** renames `project` to `data` in every ask and answer and leaves the content as it is, the marks of old answers included. An answer from before that has more than 16 KiB of it keeps it. The migration also makes the table `problems`. An older build refuses such a board and its archives, as before (0008).
- **`data` without a `template` is allowed.** It is the free field that `project` was, and a client that keeps something there loses nothing. The page says that there is some.
- **An ask that names a template its project doesn't have is refused** (`unknown_template`), with the names it has. A push sent again and an ask that came in an archive aren't refused.
- **The board checks what comes with an answer,** although only the owner's page can send it: the two limits; that `wordsFor`, the option the words were made for, is the one chosen; that `madeFor` is a version the ask has had. "Later" goes with words for any option of the ask. `wordsFor` is stored, so the page still knows it after a reload; an agent doesn't get it, because it is always its `choice`.
- **`askVersion` is what #96 stores:** the version the ask had when the answer came. Settling and reopening raise it, so after a reopening it can be above the version that a push returned, and never below: an answer with `askVersion` 3 or more was given to the text that was pushed as version 3, or to a later one. `madeFor` is the version of a push.
- **An answer with a choice and with `words` or `data` is `choice_with_note`** for an agent, as with a note: whatever comes along can limit the choice.
- **`dataLacks` is worked out for each reply,** so a push that is sent again gets the same.
- **Problems are a table in `board.db`,** one row for an ask, and not kept in memory like who listens: an agent may come hours later, after a restart. The page tells them with `POST /api/asks/{id}/problem`. `when` is "while loading" or "in use". The log gets an `ask.problem` without the text. One that is told twice, a sixth one, and one for an older version, for an ask that has ended or for one without a template change nothing.
- **Migration 7** (#46) adds the table `templates` and changes no ask. Asks from before it name ours, which need no version. An older build refuses such a board and its archives.
- **Migration 11** (#175) puts the project into the key of `templates` and adds the table `proposals`: the ask, what it would bring or take out, the order of the owner's yes and what that has replaced, and the example. An older build refuses such a board and its archives.
- **The log has `template.proposed`,** with project, name, version and role, and `template.set` for what the owner's answer has changed; version 0 is ours, or none. `ask.pushed` names the saved template it took. `template.saved` and `template.removed` are from before #175. None of them wakes an agent or reaches the owner's page.
- **Files that only `data` names are listed in `downloads` too** if a browser wouldn't show them: a template can fetch such a file, but not put it into a picture.

### Ready parts, for a template to use or leave

| | Why not the agent |
|---|---|
| `<kb-media src caption>`: picture with full window and magnifier, video, sound, "no longer on the board" and "can't show this file". `player` is the video or the sound, for a script that follows its clock | long to write, and easy to get wrong for touch and for broken files |
| `<kb-compare caption>` around two or more `kb-media`: flip on the same spot by click or Space, side by side, one magnifier for all. One picture alone is just that picture; sounds and videos stand side by side as players | the same |
| `<kb-pick option>`: a button with an option's own label. Inside a `kb-media` it is in the full window too. "Recommended" in it is green text without a box, as on the page, also in templates that were saved before (#118) | must say what the answer block says |
| `<kb-key option>`: the number that chooses this option, inside a button of the author's own ([keys](#keys-68)) | only the page knows whether its keys are on |

A `kb-media` or `kb-compare` that ← → lead to gets the event `kb-go`, which bubbles, before it is scrolled to: a template that shows one of several on one spot brings that one out (#123). ← →, Space and F go by the one that shows. Our `gallery` marks the one that it has brought out beside others that are in sight (`data-out`, #268), and they start from that unless another one has the ring; the mark is no part of what a template may count on.

Plus the board's colours for light and dark as variables, and plain styles for bare HTML. No row, table, window or form: HTML has them.

A picture in the ask grows with the middle column: 0.7 of its width, from 380 to 620 px high (#67), and 320 px where the column is 560 px or less, as on a phone. The full window shows it large (owner, #66: large everywhere, over a small picture that opens). `gallery` has sizes of its own, by the room there is. On a phone "To the options", or what is chosen, stands in the zone at the bottom while they are below the screen.

### Our own templates

| | For |
|---|---|
| `compare` | "does the change go live?": before and after. Several pairs may be there. Without a `before` it shows the one picture as "New". `options` gets a button for each below the pictures |
| `gallery` | "which one?" among pictures, clips or sounds, each tied to an option if it names one; and sets of 25, with one stop for Tab and the arrow keys. From 760 px [one is large, and a row of the others stands with it](0009-default-page-and-api.md#the-place-of-the-pictures-123) (#123). With a picture for each option [the recommended one is large and all are in sight](0009-default-page-and-api.md#a-picture-for-each-option-268), on a phone too (#268). Where the page offers it no place, tiles: up to six pictures, and all that are tied to options, in tiles of one size, at most four in a row, with the captions and the options of a row at one height; a picture that stands is held small beside one that lies (#118). On a narrow touch screen a strip to swipe |
| `table` | a decision by numbers; a row can stand for an option. Too narrow for its columns, each row is a block |

They are files like any other: `read` one to start from it. A copy of `gallery` is an agent's template: it has the tiles, on the board as in `template try`, and on a phone what ours has. **The `files` of an ask** are shown by `gallery` in a frame of its own, with a template or without, open and in the archive. Nothing can be chosen there. So asks from before templates look right, and the page itself loads no picture, clip or sound; its policy allows none. A file of any other type stays a download on the page, and one that is no longer on the board a line that says so.

**Known limits:**

- In Safari and Firefox a picture in an agent's own template opens up to 5 s late, after a press on the page.
- There, with two templates in sight and a mouse, the one that wasn't pressed can take the focus and then the window for up to 5 s, as with an answer. By finger neither gets it.
- A clip or a sound that only `data` names has no download: the frame allows none. One in `files` has its link on the page.

### What changes where

| Record | |
|---|---|
| 0007 | Point 1 stays; its confirm step is the answer block. Point 3: asks stay data, and templates join project pages in holding code. Point 4: they come now. "HTML in asks" stays rejected for its reason, code in front of the owner in the page itself |
| 0008 | New: `template` and `data`, both optional. `data` is `project` under a name that says what it is for, by a migration; there aren't two such fields. An answer gains `words`, and its `project` becomes `data` too. `before` and `look` (#66) aren't built |
| 0001 | `unknown_template`, and the limits of what comes with an answer. The rules for saved templates (#46), and for a project's set (#175) |
| 0009 | What an answer takes, and the route for problems. The page reads `data` itself, in place of `hasProject`. `frame-src 'self'`, and the route that gives a frame its key, with `files` and `ours`. No pictures and media in the page's policy (#66) |
| 0010 | Point 1: the rich parts are in our templates. Point 5: no confirm step on a project page |
| 0004, 0011 | `Origin: null` on the frame's route. The key of a frame |
| 0005 | A second route serves files, by that key |
| 0014, 0015, 0016 | `path` inside `data`, `dataLacks`, and `words`, `data`, `dataBytes`, `askVersion`, `template`, `madeFor` and `problems` in the replies. With part 2 `template` in the texts of `push`. The sixth call and its refusals (#46) |

**From step 5 comes forward:** #44 (the frame, choosing without sending, hostile tests, export; "other websites" is settled here), #46 (saving through MCP), and the elements and JavaScript interface of #45. **Its windows and forms aren't needed.** #73, marks with an answer each, is a template now: a map with 12 marks and long notes arrives whole. **What stays:** a page of a project's own over all its asks, until somebody needs one.

### Order of building

| | PR | What the owner sees |
|---|---|---|
| 1 | Archive: ended asks in a table of their own, delete one or all, reopen; who listens (#70, done). An answer prepared before a correction (#96, done) | the old asks are off the page, and can be deleted |
| 2 | #44, first part (done): `template` and `data` in `push`, words and data in the answer route, `problems`, the replies, the migration | nothing new |
| 3 | One button that sends all prepared answers (#102, done) | that button |
| 4 | #44, second part (done): the frame, its route and key, `ask`, the answer on the card, our `table` | a decision by numbers, on today's page |
| 5 | The parts, `compare` and `gallery`, `files` drawn by `gallery` (#66, done) | before and after, sets, clips |
| 6 | `template` with its six actions, the guide, the interface's version, MCP (#46, done) | what agents make |
| 7 | The wide page: list, frame, answer column, strip ([#67](0009-default-page-and-api.md#the-list-the-question-and-the-answer-67), done) | the page of the prototype |
| 8 | [Keys](#keys-68) for the whole page (#68, done) | the page without a mouse |

7 touches other files than 6 and can run beside it. #56 (ranges, `mp4`) came before 5, for clips on an iPhone.

## Rejected

- **A view of its own for proposals,** or a list of the set on the page (#175). An ask does all of it, and the owner knows how to answer one.
- **Only a warning for a template outside the set** (#175). An agent goes on after a warning.
- **The template comes into the set when the agent settles** (#175). An agent that is gone would leave the owner's yes without effect.
- **`remove` without asking** (#175). An agent could take away what the owner has accepted.
- **Templates from before only in the set of the project that saved them** (#175). Two projects may have saved versions of one name, and one of them would lose it.
- **A closed list of elements,** with a markup of our own that the board parses and rebuilds. It was built as a prototype and is safer: no code at all. The owner turned it down: it gives an agent too little freedom, and with agents they have checked its safety buys little. Its parser and `show` go; its elements live on as the parts.
- **Templates in the page itself.** See the table.
- **The files inside the document, as base64** (#147). It would need no message, but a clip of 100 MB becomes a text of 133 MB, in the board and in the frame.
- **To mend each picture after its error** (#147). `new Image()`, CSS and `fetch` in a template would still fail.
- **To hand the files over in every browser** (#147). One way in place of two, but then each clip loads whole before anything shows.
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
- A concurrent or repeated call: the same file again gives the same ask until the owner has answered, and so does a removal sent again. Two different ones for one name both stand before the owner, each with a number of its own; the last yes counts, and a no to one takes nothing from the other. An ask pushed while its template goes either has it or is refused. The yes and what it changes in the set are one write.
- A hostile proposal: it runs in the same frame as any template and can show false text there. It can't mark the yes, also not by claiming that it shows the numbers of the options, and the page's own words say what is asked. An agent that proposes again and again fills the owner's list, as one that pushes asks can.
- A hostile or malformed input: a template can show false text and pictures, in its frame, with the page's own answer below it. It can stop the owner's browser for seconds. In a browser without processes for frames it can freeze the tab until it is closed. Without `Connection-Allowlist` it can send out what it shows, by the four ways above. It can hold up the sending by itself. With a press in it a template can put a text on the owner's clipboard, and no header forbids that: look at what you paste. Chromium up to 157, Playwright's WebKit and its Firefox let a frame take the focus by itself. In such a Chromium a hostile template can wait until the owner has paused for 1 s in a note, in WebKit for 0.1 s. Firefox doesn't tell the page that the focus has gone, so nothing holds the template there. What the owner types then lands in it and counts as a key pressed there. They see that the note has stopped, and what it chose stands on the card. No browser tells the page when the focus goes straight from one frame to another, such as from the `files` of the ask. In every browser: keys that the owner pressed in a frame that hung then, and that it gets only after they have left, count as pressed in it; and with two templates in sight a busy one that was pressed can use a press in the other. On a very busy computer one that calls `focus()` without end can keep the whole browser from answering for half a minute: Chrome refuses it, which costs the browser about 1 ms each time, and the page hears nothing of it (#132). Messages count by number and not by size, so few but very large ones hold the page up (#143). What comes from a frame inside a template that is gone again counts only if no second agent's template has run beside it, because nobody says whose it was. Texts in `data` are data to the template too, and the guide says so. A hostile template can choose something else than what was pressed in it, and with "auto" on that goes by itself later; the owner sees it on the card before.
- A resource exhausted: 16 KiB of data and 4,000 characters of words per answer, five problems of 300 characters per ask. 1 MiB per template, and versions go with their asks. A role that proposes without end fills the disk until `disk_full`, like one that pushes asks; what the owner didn't accept goes with its ask. The upgrade writes each saved template once for each project. A loop costs a processor for up to 6 s.

## Compliance

Part 1: `tests/contract.rs` has the refusals, both limits to the character and the byte, `madeFor`, what forgets a problem, and the migration of a board that the last build before it wrote (`tests/fixtures/schema-5.sql`), also one that fails halfway. `tests/archive.rs` takes a board with all of it through an export and an import. `tests/agent.rs` drives the replies and the wait that a problem ends, `tests/api.rs` and `tests/door.rs` the page's two routes, `tests/cli.rs` and `tests/mcp.rs` the paths in `data`.

Part 2, in Chrome (`tests/page/templates.mjs`):

- A hostile template reads neither the sign-in nor the page, reaches neither `/api`, `/_blob/` nor another ask's file, can't choose, answer or send without the owner, and gets nothing out by over 20 ways. The same file without the headers does get out, so the test can fail. Without `Connection-Allowlist` alone it shows a call, a `preconnect` and the connection of a refused address; that a name is looked up was seen by hand.
- Of two hostile ones neither gets the owner's press or the focus from the other or from the page: by mouse, finger and Tab, also in a browser that doesn't say which frame was pressed. One that was pressed can't go on once the owner is at the note or has tabbed on, nor choose or take the window when it kept itself too busy to hear of that. Tab leads into a template while the page stands still.
- In a second Chrome with that refusal switched off, so as up to 157: the owner has the focus back, one that goes on is stopped, and a press, a Tab and a screen reader's way get in.
- One that throws, one that hangs, one that never stops talking, also in a form that the page has no use for and from frames inside it, or has itself loaded anew without end, and another that starts after it; the agent reads which line.
- An ask corrected while something is marked, by a real push: with the page open, through a load, and while the answer is on its way; with a template that has `onchange` and with one that has none. An ask without a template is in `tests/page/check.mjs` (#96).
- `{word: "x"}` prepares nothing and is seen by the owner and the agent. Both limits to the character and the byte. Words for another option. Removed words. Marks after leaving, a reload, a reopening and in the archive. `covers` that is incomplete or false. `table` by keyboard, mouse and finger, wide and at 375 px.

The parts, in Chrome (`tests/page/media.mjs`): the flip without a blank frame, sizes that differ, a file that is lost or can't be played, a set of 25 by keyboard, two fingers, `files` in the ask and in the archive, how high a picture gets, and a gallery in rows and as a strip. The full window: only by a press in the frame, also in a browser that doesn't say whose it was; a hostile template can't keep it or take it back; "Back"; and an ask corrected or taken back, another that arrives, and a sign-in that ends meanwhile. A press on the `files` counts for no template beside them.

The keys, in Chrome (`tests/page/keys.mjs`): a template that tells of keys nobody pressed, also in a browser that doesn't say whose press it was, and with the owner typing on; one that gives the focus away in the middle of a text; what a template and its controls keep; numbers in a frame and in the full window. Backspace told by a template, and N and Backspace out of the full window. The right click: on a picture, an enlarged one, a clip and both bars, with Shift, by a finger that rests, and with a hostile template that wants the window back (`tests/page/pictures.mjs`). By hand in the WebKit build of Playwright, before #123: to another ask, numbers, pictures, a clip, scrolling, and all of it out of a frame.

A frame that is refused every request, in Chrome (`tests/page/media.mjs`): a picture, a clip that goes to another place, a sound, a damaged file and one that is gone; an agent's template that reads its files by `fetch` and on a canvas, and names one in its answer; the lines of errors; a load that the board doesn't answer; that the page fetches only the files of that ask; and a template that lies about it.

`tests/frame.rs` has what a key opens, what ends it, whose template is `ours`, and the headers; `tests/door.rs` the new route with every kind of key.

Saved templates:

- `tests/contract.rs`, for the set (#175): nothing but a yes from the page brings a template in, and what is no yes; a yes that is taken back, also after a reopening and under a later one; a yes whose change fails; one project's set beside another's; the same and a changed proposal; two that propose at once; and the migration of a board that the last build before it wrote (`tests/fixtures/schema-10.sql`). `tests/agent.rs` has every other way to that yes, over the sockets, and `tests/page/proposals.mjs` the example in Chrome.
- `tests/contract.rs`, for the rest: an open and an answered ask keep their version through a change and a removal; what sweeps a version; ours replaced and back; each refusal; and the migration of a board that the last build before it wrote (`tests/fixtures/schema-6.sql`). `tests/archive.rs`: an export carries every version, and an import refuses a table it can't read.
- `tests/agent.rs`, `tests/door.rs`, `tests/cli.rs` and `tests/mcp.rs` drive the calls, with every kind of key and in every way they can fail. The guide has at most 5 KB in both forms.
- `tests/try.rs` opens what `try` writes in Chrome, from the disk, wide and at 375 px: marking, choosing outside, opened again, a corrected ask with other options and data, words taken away, the full window, an error with its line, and that nothing leaves the file.
- A review refuses `allow-same-origin` on the frame, a message of the frame that sends an answer, and a second way to draw media on the page.
