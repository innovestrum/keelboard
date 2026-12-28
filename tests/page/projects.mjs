// Several projects on one board (ADR-0025): their marks, the list behind the name, moving from one to another, what
// is sent, and the archive of each; with a single project nothing of that. `check.mjs` runs these with its helpers.

import assert from "node:assert/strict";
import { LIST } from "./roles.mjs";
import { cardOf, part } from "./templates.mjs";

const NAME = `document.getElementById("name").innerText`;
const COUNT = `document.getElementById("count").innerText`;
const OPENED = `(typeof opened === "undefined" ? null : (opened?.ask.id ?? null))`;
/** The marks in the row at the top. The pressed one stands in brackets, and one with news has a star. */
const MARKS = `(document.getElementById("marks").offsetParent ? [...document.querySelectorAll("#marks button")].map((b) => (b.ariaPressed === "true" ? "[" + b.innerText + "]" : b.innerText) + (b.classList.contains("new") ? "*" : "")).join(" ") : "none")`;
/** What a row says beside its title: the mark of its project, and what is written there. */
const ROWS = `Object.fromEntries([...document.querySelectorAll("#list li")].filter((li) => li.offsetParent).map((li) => [li.querySelector(".title").textContent.replace("Title ", ""), [li.querySelector(".at-ask")?.checkVisibility() ? li.querySelector(".at-ask").firstElementChild.innerText : "", ...[...li.querySelectorAll(".sub > .muted, .sub > .tag")].filter((n) => n.checkVisibility() && n.innerText).map((n) => n.innerText)].filter(Boolean).join(" ")]))`;
const META = (id) => `${part(id, "meta")}.innerText`;
const NOTHING = `(document.getElementById("nothing").offsetParent ? document.getElementById("nothing").innerText.replace(/\\s+/g, " ") : "")`;
/** The heading of the archive, its rows, and the button that leads into it or out of it. */
const ARCHIVE = `(document.getElementById("archive-view").offsetParent ? [document.getElementById("archive-title").innerText.replace(/\\s+/g, " "), [...document.querySelectorAll("#archive-rows tr")].filter((row) => row.offsetParent).map((row) => row.querySelector(".title").innerText.replace("Title ", "")).join()] : null)`;
const WAY = `document.getElementById("archive-link").innerText.replace(/\\s+/g, " ")`;
/** The list of all projects: name, what stands beside it and the number of the archive. */
const CHOOSER = `(document.getElementById("chooser").open ? [...document.querySelectorAll("#chooser .row, #chooser .cap")].map((row) => row.innerText.replace(/\\s+/g, " ").trim()) : null)`;
const ELSEWHERE = `(document.getElementById("send-elsewhere").offsetParent ? document.getElementById("send-elsewhere").innerText : "")`;
const AT = `(document.activeElement.closest(".row")?.querySelector(".names").innerText ?? document.activeElement.id)`;

export function projectChecks({ board, push, openTab, fresh, settled, prepare, sendAll, answerTo, seconds, pointAt, tapAt, comeBack, size, SEND, NOTE, away }) {
  const named = (id, name, refLinks) => board("project", { id, name, refLinks });
  const middle = (page, selector) => page.get(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`);
  async function click(page, selector) {
    const at = await middle(page, selector);
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, ...at, button: "left", clickCount: 1 });
  }
  /** The mark of a project, by its letters. */
  const mark = (page, letters) => page.get(`[...document.querySelectorAll("#marks button")].find((b) => b.innerText === "${letters}").click()`);
  const go = (page, id) => page.get(`${part(id, "head")}.click()`);
  const VIRTUAL = { ArrowUp: 38, ArrowDown: 40, Enter: 13, Escape: 27 };
  /** A key by its place, `Shift+Alt+ArrowDown` say. */
  async function key(page, ...named) {
    for (const name of named) {
      const code = name.split("+").pop();
      const letter = /^Key(.)$/.exec(code)?.[1].toLowerCase();
      const modifiers = (name.includes("Alt+") ? 1 : 0) + (name.includes("Shift+") ? 8 : 0);
      const text = letter ?? (code === "Enter" ? "\r" : undefined);
      const event = { code, key: letter ?? code, windowsVirtualKeyCode: VIRTUAL[code] ?? code.charCodeAt(3), modifiers };
      await page.send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", text, ...event });
      await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...event });
      await seconds(0.06);
    }
  }
  /** The tab of an owner on a board with these asks: `[id, more]` each. */
  async function boardOf(asks, { ended = [], autoSend, ...options } = {}) {
    const base = await fresh({ name: "Guest shop", autoSend });
    await named("cafe", "Café Linden");
    for (const [id, more] of ended) await settled(id, more);
    for (const [id, more] of asks) await push(id, more);
    const page = await openTab(options);
    await page.load();
    await page.until("the asks show", `document.querySelectorAll("#open > .card").length === ${asks.length} && started`);
    return Object.assign(page, { base });
  }
  /** Another tab of the same browser, at this address. */
  async function tabAt(page, address, options) {
    const tab = await openTab({ beside: page, ...options });
    tab.url = `${page.base}/${address}`;
    await tab.load();
    return tab;
  }
  const add = async (page, id, more) => {
    await push(id, more);
    await page.until(`${id} is there`, `Boolean(${cardOf(id)})`);
  };
  const design = { role: "design" };

  return {
    async "projects: with one nothing of them shows, and with a second one each ask has its mark"() {
      const page = await boardOf([["q1"]]);
      // One that has said its name and asks nothing is none that the owner has to know of.
      const alone = [NAME, MARKS, ROWS, META("q1"), `document.querySelectorAll(".chip, #switch").length`, `document.querySelector("#keys [data-for=asks] dd").textContent`];
      const before = await page.get(`[${alone}]`);
      assert.deepEqual(before.map((one, at) => (at === 3 ? one.split(",")[0] : one)), ["Guest shop", "none", { q1: "engineering" }, "From engineering", 0, "previous, next"]);
      await key(page, "KeyP", "Shift+Alt+ArrowDown");
      assert.equal(await page.get(`document.getElementById("chooser").open`), false, "there is nothing to choose from");
      const places = `[document.getElementById("list").getBoundingClientRect().top, ${part("q1", "heading")}.getBoundingClientRect().top]`;
      const at = await page.get(places);
      await prepare(page, "q1", "a");
      await add(page, "cafe:q1");
      assert.deepEqual(await page.get(`[${NAME}, ${MARKS}, ${COUNT}]`), ["All projects", "[All] GS CL*", "2 asks wait"]);
      assert.deepEqual(await page.get(ROWS), { q1: "GS Ready", "cafe:q1": "CL New" });
      assert.match(await page.get(META("q1")), /^GS\s*Project Guest shop · /);
      assert.deepEqual(await page.get(places), at, "the marks have moved what stands below them");

      // A role shows where a project has several. Beside the one that is named after its project it is the other.
      await add(page, "cafe:q2", design);
      await add(page, "bar:q1", { role: "bar" });
      await add(page, "bar:q2");
      await comeBack(page);
      const rows = { q1: "GS Ready", "cafe:q1": "CL engineering New", "cafe:q2": "CL design New", "bar:q1": "BA New", "bar:q2": "BA engineering New" };
      assert.deepEqual(await page.get(ROWS), rows);
      assert.match(await page.get(META("cafe:q2")), /^CL\s*Project Café Linden · design · /);

      // The same id twice, and an answer reaches the one that it was given to.
      await sendAll(page);
      await page.until("it is sent", `Boolean(${cardOf("q1")}?.answer)`);
      assert.equal((await answerTo("q1")).choice, "a");
      assert.equal(await answerTo("cafe:q1"), null);
      await go(page, "cafe:q1");
      assert.equal(await page.get("location.hash"), "#cafe:q1");
      await prepare(page, "cafe:q1", "b");
      await sendAll(page);
      await page.until("it is sent", `Boolean(${cardOf("cafe:q1")}?.answer)`);
      assert.equal((await answerTo("cafe:q1")).choice, "b");
      return page;
    },

    async "projects: who asks stands beside its project, as the agent has said it or by the title of its session"() {
      const said = (role, name) => ({ role, from: { session: role, name } });
      const untitled = (session, name) => ({ role: "cafe", from: { session, name, noRole: true } });
      const asks = [["q1"], ["cafe:e1", said("engineering", "Engineering")], ["cafe:p1", said("role-358fd5f7", "Розробка меню")], ["cafe:t1", untitled("t", "Ранкова <b>зміна</b>")], ["cafe:n1", untitled("n")]];
      const page = await boardOf(asks, { ended: [["cafe:old", said("engineering", "Engineering")]] });
      const rows = { q1: "GS", "cafe:e1": "CL Engineering", "cafe:p1": "CL Розробка меню", "cafe:t1": "CL Ранкова <b>зміна</b>", "cafe:n1": "CL" };
      assert.deepEqual(await page.get(ROWS), rows);
      const meta = async (id) => (await page.get(META(id))).replace(/\s+/g, " ").split(" · ").slice(1, -1);
      assert.deepEqual(await meta("cafe:p1"), ["Розробка меню"]);
      assert.deepEqual(await meta("cafe:n1"), [], "it is called after its project once more");
      // An agent that waits, in another session of the same role, isn't told of this one's answer.
      assert.equal(await page.get(`${part("cafe:e1", "hint")}.dataset.heard`), "no");

      // The same role without a word of its own, such as one that was set, goes by the same name.
      await add(page, "cafe:e2", { role: "engineering" });
      assert.deepEqual(await meta("cafe:e2"), ["Engineering"]);
      await board("relay", { id: "cafe:e2", given: { choice: "a", quote: "Yes" } });
      const tab = await tabAt(page, "#archive/cafe:e2");
      await tab.until("the trace shows", `document.querySelector("#archive-entry [data-part=traceText]")?.innerText`);
      assert.match(await tab.get(`document.querySelector("#archive-entry [data-part=traceText]").innerText`), /relayed by the agent Engineering$/);
      assert.match(await tab.get(`document.getElementById("archive-about").innerText`), /Café Linden · Engineering/);
      return page;
    },

    async "projects: in one alone the roles are to choose from, in the agents' own words"() {
      const said = (role, name) => ({ role, from: { session: role, name } });
      const page = await boardOf([["q1", said("engineering", "Engineering")], ["q2", said("qa", "QA")], ["q3", said("engineering", "Engineering")]]);
      const buttons = `[...document.querySelectorAll("#roles button")].map((b) => b.innerText.replace(/\\s+/g, " "))`;
      assert.deepEqual(await page.get(buttons), ["All 3", "Engineering 2", "QA 1"]);
      assert.match(await page.get(META("q2")), /^From QA, /);
      await page.get(`[...document.querySelectorAll("#roles button")][2].click()`);
      assert.deepEqual(await page.get(LIST), { waiting: "q2" });
      return page;
    },

    async "projects: a mark leads into its project, and each opens again where the owner has left it"() {
      const page = await boardOf([["q1"], ["cafe:q1"], ["q2"], ["cafe:q2"], ["bar:q1"]]);
      // Beside each other, however they came.
      assert.deepEqual(await page.get(LIST), { waiting: "q1,q2,cafe:q1,cafe:q2,bar:q1" });
      await go(page, "q2");
      await prepare(page, "q2", null, "half a note");
      await page.get(`${cardOf("cafe:q1")}.mark.click()`);
      assert.deepEqual(await page.get(`[${NAME}, ${MARKS}, ${COUNT}, ${LIST}, ${OPENED}]`), ["Café Linden", "All GS [CL] BA", "2 asks wait · 3 elsewhere", { waiting: "cafe:q1,cafe:q2" }, "cafe:q1"]);
      assert.deepEqual(await page.get(ROWS), { "cafe:q1": "", "cafe:q2": "" }, "a row says what the title says");
      assert.equal(await page.get(`document.activeElement === ${part("cafe:q1", "heading")}`), true);
      await go(page, "cafe:q2");
      await mark(page, "GS");
      assert.deepEqual(await page.get(`[${OPENED}, ${part("q2", "note")}.value]`), ["q2", "half a note"]);
      await mark(page, "CL");
      assert.equal(await page.get(OPENED), "cafe:q2");
      await mark(page, "All");
      assert.deepEqual(await page.get(`[${OPENED}, ${NAME}]`), ["cafe:q2", "All projects"]);

      // The keys lead to the next one, and past the last to all of them. In a text they are the owner's.
      await key(page, "Shift+Alt+ArrowDown");
      assert.deepEqual(await page.get(`[${NAME}, ${OPENED}]`), ["Guest shop", "q2"]);
      await key(page, "KeyN", "Shift+Alt+ArrowDown", "KeyP");
      assert.deepEqual(await page.get(`[${NAME}, ${CHOOSER}, ${part("q2", "note")}.value]`), ["Guest shop", null, "half a notep"]);
      await key(page, "Escape", "Shift+Alt+ArrowUp", "Shift+Alt+ArrowUp");
      assert.deepEqual(await page.get(`[${NAME}, ${OPENED}]`), ["bar", "bar:q1"]);

      // An ask of another project takes the page there, and a new load of the page stays there.
      await page.get(`location.hash = "#q1"`);
      await page.until("it is open", `${OPENED} === "q1"`);
      assert.equal(await page.get(NAME), "Guest shop");
      await page.reload();
      await page.until("the asks show", `${OPENED} === "q1"`);
      assert.deepEqual(await page.get(`[${NAME}, ${LIST}]`), ["Guest shop", { waiting: "q1,q2" }]);
      return page;
    },

    async "projects: the list behind the name has all of them, and finds one of many"() {
      const page = await boardOf([["q1"], ["cafe:q1"], ["cafe:q2"]], { ended: [["old"], ["bar:old"], ["mug:old"]] });
      await prepare(page, "cafe:q2", "a");
      await page.get(`${part("q1", "head")}.focus()`);
      await key(page, "KeyP");
      const rows = ["All projects together 3", "GS Guest shop 1 Archive 1", "CL Café Linden Ready 1 2 Archive 0", "No open asks now", "BA bar Archive 1", "MU mug Archive 1"];
      assert.deepEqual(await page.get(CHOOSER), rows);
      assert.equal(await page.get(AT), "Guest shop", "Enter leads to the project of another ask");
      await key(page, "ArrowDown", "Enter");
      assert.deepEqual(await page.get(`[${CHOOSER}, ${NAME}, ${OPENED}]`), [null, "Café Linden", "cafe:q2"]);
      // Closed, it leaves the focus where it was. A press beside it closes it too.
      await key(page, "KeyP", "Escape");
      assert.equal(await page.get(`document.activeElement === ${part("cafe:q2", "heading")}`), true);
      await click(page, "#switch");
      assert.equal(await page.get(`switcher.ariaExpanded`), "true");
      await page.get(`chooser.click()`);
      await page.until("it is closed", `${CHOOSER} === null && switcher.ariaExpanded === "false"`);

      // One with nothing open says so, and leads on.
      await key(page, "KeyP");
      await page.get(`[...document.querySelectorAll("#chooser .go")].at(-1).click()`);
      // From one empty one to another its words go along.
      assert.match(await page.get(NOTHING), /Project mug /);
      await key(page, "KeyP");
      await page.get(`[...document.querySelectorAll("#chooser .go")].at(-2).click()`);
      assert.deepEqual(await page.get(`[${NAME}, ${COUNT}, ${NOTHING}]`), ["bar", "Nothing waits", "BAProject bar Nothing waits for you in this project right now A new ask comes in here by itself Next: Guest shop, 1 ask"]);
      assert.equal(await page.get(MARKS), "All GS CL [BA] +1");
      await click(page, "#nothing-next");
      assert.deepEqual(await page.get(`[${NAME}, ${OPENED}]`), ["Guest shop", "q1"]);

      // With many of them the row ends in a number, and what the owner writes finds one.
      for (const id of ["mill", "oven", "park", "quay", "rink", "tent"]) await push(`${id}:q1`);
      await page.until("all are there", `cards.size === 9`);
      assert.equal(await page.get(`document.querySelector("#marks > :last-child").innerText`), "+4");
      assert.ok(await page.get(`document.getElementById("marks").scrollWidth <= document.getElementById("marks").clientWidth`), "the row is too wide");
      await key(page, "KeyP", "KeyR", "KeyI");
      assert.deepEqual(await page.get(CHOOSER), ["RI rink New 1 Archive 0"]);
      await key(page, "Enter");
      // In a narrower window fewer have room, at once.
      await size(page, 800);
      await page.until("the row is shorter", `(({ scrollWidth, clientWidth, children }) => scrollWidth <= clientWidth && children.length < 6)(document.getElementById("marks"))`);
      // The one that is chosen has its mark in the row, whatever its place.
      assert.deepEqual(await page.get(`[${NAME}, document.querySelector("#marks [aria-pressed=true]").innerText]`), ["rink", "RI"]);
      await key(page, "KeyP", "KeyZ", "KeyZ");
      assert.deepEqual(await page.get(CHOOSER), ["There is no such project."]);
      return page;
    },

    async "projects: only what the list shows is sent, also by itself, and a line leads to the rest"() {
      const page = await boardOf([["q1"], ["q2"], ["cafe:q1"], ["cafe:q2"]], { autoSend: 60 });
      await prepare(page, "q1", "a");
      await prepare(page, "cafe:q1", "b");
      await prepare(page, "cafe:q2", "b");
      assert.deepEqual(await page.get(`[${SEND}, ${ELSEWHERE}]`), ["Send 3 answers", ""]);
      await mark(page, "GS");
      assert.deepEqual(await page.get(`[${SEND}, ${ELSEWHERE}]`), ["Send 1 answer", "2 ready stay, in another project"]);
      await sendAll(page);
      await page.until("it is sent", `Boolean(${cardOf("q1")}.answer)`);
      assert.deepEqual([(await answerTo("q1")).choice, await answerTo("cafe:q1")], ["a", null]);
      await click(page, "#send-elsewhere");
      assert.deepEqual(await page.get(`[${NAME}, ${OPENED}, ${SEND}]`), ["Café Linden", "cafe:q1", "Send 2 answers"]);

      // Out of the archive of another project too, where the ask that is ready is the one that was open before.
      await go(page, "cafe:q1");
      await key(page, "KeyA");
      await mark(page, "GS");
      assert.deepEqual(await page.get(`[${NAME}, ${ELSEWHERE}]`), ["Guest shop", "2 ready stay, in another project"]);
      await click(page, "#send-elsewhere");
      assert.deepEqual(await page.get(`[${NAME}, ${OPENED}, ${SEND}, ${LIST}]`), ["Café Linden", "cafe:q1", "Send 2 answers", { waiting: "cafe:q1,cafe:q2" }]);

      // By itself: the time is that of the list, and begins again when the owner goes to another.
      await page.get(`document.getElementById("by-itself").click()`);
      await away(page, 40);
      assert.match(await page.get(NOTE), /^Sends in 20 s/);
      await mark(page, "GS");
      await away(page, 70);
      await seconds(1.2);
      assert.deepEqual([await page.get(NOTE), await answerTo("cafe:q1")], ["Nothing is prepared yet.", null], "it sends what isn't shown");
      await click(page, "#marks > :nth-child(3) button");
      assert.ok(await page.get(`Date.now() - quietSince < 20_000 && isCounting()`), "the time of the list before goes on");
      // The list has changed and the owner had no hand in it: they haven't seen what would go.
      await page.get(`keepProject(null); count()`);
      await away(page, 70);
      await seconds(1.2);
      // A tab that is hidden, or a template that says the owner is at work, is no look at it.
      await page.get(`isHere(); Object.defineProperty(document, "hidden", { value: true, configurable: true }); document.dispatchEvent(new Event("visibilitychange")); delete document.hidden; 0`);
      assert.deepEqual([await page.get(`goingByItself().length`), await answerTo("cafe:q1")], [0, null]);
      await pointAt(page, { x: 640, y: 640 });
      await pointAt(page, { x: 641, y: 644 });
      assert.match(await page.get(NOTE), /^Sends in/);
      await away(page, 70);
      await page.until("they go", `Boolean(${cardOf("cafe:q2")}?.answer)`);
      assert.equal((await answerTo("cafe:q1")).choice, "b");
      return page;
    },

    async "projects: what is new in another one has a dot, and the page stays where it is"() {
      const page = await boardOf([["q1"], ["cafe:q1"]]);
      await mark(page, "GS");
      await add(page, "cafe:q2");
      assert.deepEqual(await page.get(`[${NAME}, ${OPENED}, ${MARKS}, ${COUNT}]`), ["Guest shop", "q1", "All [GS] CL*", "1 waits · new: Café Linden"]);
      assert.equal(await page.get(`[...document.querySelectorAll("#marks button")].at(-1).ariaLabel`), "Café Linden: 2 asks wait, with a new one");
      assert.equal(await page.get(`document.getElementById("announcer").textContent`), "New ask: Title cafe:q2 (project Café Linden, not in the list now)");
      await click(page, "#elsewhere");
      assert.deepEqual(await page.get(`[${NAME}, ${OPENED}, ${MARKS}, ${COUNT}]`), ["Café Linden", "cafe:q2", "All GS [CL]", "2 asks wait · 1 elsewhere"]);
      return page;
    },

    async "projects: each has an archive of its own, with an address, and it says that it is one"() {
      const page = await boardOf([["q1"], ["cafe:q1"]], { ended: [["old"], ["cafe:old", design], ["cafe:older"], ["bar:old"]] });
      assert.equal(await page.get(WAY), "Archive Guest shop 1");
      await go(page, "cafe:q1");
      assert.equal(await page.get(WAY), "Archive Café Linden 2", "it is that of the open ask");
      await key(page, "KeyA");
      assert.deepEqual(await page.get(`[${ARCHIVE}, location.hash, ${NAME}, ${WAY}, ${COUNT}]`), [["Archive: CL Café Linden", "cafe:older,cafe:old"], "#archive/cafe:", "Café Linden", "Open asks 2", "Still open: 1 ask"]);
      assert.deepEqual(await page.get(LIST), { waiting: "cafe:q1" }, "beside it stands what is open in the same project");
      assert.equal(await page.get("document.title"), "Archive · Café Linden");
      await page.get(`document.getElementById("archive-all").click()`);
      assert.equal(await page.get(`picked.size`), 2, "it selects what is out of sight");
      await key(page, "Shift+Alt+ArrowDown");
      assert.deepEqual(await page.get(`[${ARCHIVE}, picked.size]`), [["Archive: BA bar", "bar:old"], 0]);
      await mark(page, "GS");
      assert.deepEqual(await page.get(ARCHIVE), ["Archive: GS Guest shop", "old"]);
      // Out of it to the open asks of the same project, although another one was open before.
      await key(page, "KeyA");
      assert.deepEqual(await page.get(`[${ARCHIVE}, ${OPENED}, ${NAME}]`), [null, "q1", "All projects"]);
      await mark(page, "GS");
      await key(page, "KeyP");
      await page.get(`document.querySelectorAll("#chooser .arch")[2].click()`);
      assert.deepEqual(await page.get(`[${ARCHIVE}[0], ${CHOOSER}]`), ["Archive: CL Café Linden", null]);
      await key(page, "KeyA");
      assert.deepEqual(await page.get(`[${NAME}, ${OPENED}]`), ["Café Linden", "cafe:q1"]);

      // An address leads to the ask of its project, and one from before still does.
      const leadsTo = async (address, what, isThere) => {
        const tab = await tabAt(page, address);
        await tab.until(what, isThere);
        await tab.close();
      };
      for (const [address, id] of [["#cafe:q1", "cafe:q1"], ["#q1", "q1"]]) {
        await leadsTo(address, "it is open", `${OPENED} === "${id}"`);
      }
      const ended = [["#cafe:old", "Title cafe:old", ""], ["#archive/old", "Title old", ""], ["#archive/bar:", "Archive: BA bar", "bar:old"], ["#archive", "Archive: GS Guest shop", "old"]];
      for (const [address, title, rows] of ended) {
        await leadsTo(address, `${address} has it`, `JSON.stringify(${ARCHIVE}) === '${JSON.stringify([title, rows])}'`);
      }
      return page;
    },

    async "projects: a lost connection shows at the top, and nothing moves for it"() {
      const page = await boardOf([["q1"], ["cafe:q1"]]);
      const PLACES = `JSON.stringify([...document.querySelectorAll("#rail > *, #list li, #marks button")].filter((n) => n.offsetParent).map((n) => { const { x, y, width, height } = n.getBoundingClientRect(); return [x, y, width, height]; }))`;
      const before = await page.get(PLACES);
      await board("stop");
      await page.until("it says so", `${COUNT} === "No connection. Trying again…"`);
      assert.equal(await page.get(PLACES), before);
      assert.equal(await page.get(`document.getElementById("link-text").textContent`), "No connection. Trying again…", "a screen reader isn't told");
      await board("start");
      await page.until("it is back", `${COUNT} === "2 asks wait"`);
      // As after a new sign-in: all of it is drawn again.
      await page.get("clearBoard(); readAgain()");
      await page.until("it is there again", `${COUNT} === "2 asks wait" && ${MARKS} === "[All] GS CL"`);
      return page;
    },

    async "projects: a name unfolds at its mark, over the row and moving nothing"() {
      const long = "Community library with a catalogue, tickets and reminders";
      const page = await boardOf([["cafe:q1", design], ["cafe:q2"], ["q1"]]);
      await named("bar", long);
      await add(page, "bar:q1");
      const PLACES = `JSON.stringify([...document.querySelectorAll("#rail > *, #list li, .item, #list .title, #marks button")].map((n) => { const { x, y, width, height } = n.getBoundingClientRect(); return [x, y, width, height]; }))`;
      const width = (selector) => page.get(`document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect().width`);
      const before = await page.get(PLACES);
      for (const [selector, id] of [["#list-waiting li:nth-child(2) .at-ask", "cafe:q1"], ["#list-waiting li:nth-child(4) .at-ask", "bar:q1"]]) {
        assert.equal(await page.get(`document.querySelector(${JSON.stringify(selector)}) === ${cardOf(id)}.mark`), true);
        assert.equal(await width(selector), 22);
        await pointAt(page, await middle(page, selector));
        await page.until("it unfolds", `document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect().width > 90`);
        await seconds(0.3);
        assert.equal(await page.get(PLACES), before, "the list has moved");
        assert.equal(await page.get(`(({ right, bottom }, row) => right <= row.right && bottom <= row.bottom)(${cardOf(id)}.mark.getBoundingClientRect(), ${cardOf(id)}.item.getBoundingClientRect())`), true, "it hangs out of its row");
        await pointAt(page, { x: 700, y: 600 });
        await page.until("it folds", `document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect().width === 22`);
      }
      assert.equal(await page.get(`${cardOf("bar:q1")}.mark.classList.contains("long")`), true);
      await pointAt(page, await middle(page, "#marks > :nth-child(3) button"));
      await page.until("the name hangs below", `getComputedStyle(document.querySelector("#marks > :nth-child(3) .hang")).opacity === "1"`);
      assert.equal(await page.get(PLACES), before, "the row has moved");

      // The keyboard goes from ask to ask, and the mark of the one with the focus unfolds. A screen reader has the name.
      await pointAt(page, { x: 700, y: 600 });
      await page.get(`${part("q1", "head")}.focus()`);
      // The open ask has one more stop, the button that removes it.
      await page.press("Tab", "Tab");
      assert.equal(await page.get(`document.activeElement === ${part("cafe:q1", "head")}`), true);
      await page.until("it unfolds", `${cardOf("cafe:q1")}.mark.getBoundingClientRect().width > 90`);
      const spoken = (await page.spoken()).filter(({ role }) => role === "button").map(({ name }) => name);
      assert.ok(spoken.some((name) => /^Title cafe:q1\s*Project Café Linden\s*design/.test(name)), spoken.join("; "));

      // White on each of the eight colours, and none of them says anything alone.
      const contrasts = await page.get(`(() => {
        const context = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
        const light = (at) => {
          context.fillStyle = getComputedStyle(document.documentElement).getPropertyValue("--project-" + at);
          context.fillRect(0, 0, 1, 1);
          const [r, g, b] = [...context.getImageData(0, 0, 1, 1).data].map((v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
          return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        return [...Array(8).keys()].map((at) => 1.05 / (light(at) + 0.05));
      })()`);
      assert.ok(contrasts.every((contrast) => contrast >= 4.5), contrasts.join());
      return page;
    },

    async "projects: on a phone the list comes up from below, and the archive has the page for itself"() {
      const page = await boardOf([["q1"], ["cafe:q1", design], ["cafe:q2"]], { phone: true, ended: [["cafe:old"]] });
      const fits = async () => assert.ok(await page.get("document.documentElement.scrollWidth <= innerWidth"), "it scrolls sideways");
      assert.deepEqual(await page.get(`[${NAME}, ${COUNT}, ${MARKS}, ${WAY}]`), ["All projects", "3 wait", "none", "Archive Guest shop 0"]);
      await fits();
      await tapAt(page, await middle(page, "#switch"));
      await page.until("it is open", `document.getElementById("chooser").open`);
      const { bottom, small } = await page.get(`({ bottom: chooser.getBoundingClientRect().bottom === innerHeight, small: [...chooser.querySelectorAll("button")].filter((b) => b.offsetHeight < 44).length })`);
      assert.deepEqual([bottom, small], [true, 0]);
      await page.get(`document.querySelectorAll("#chooser .go")[2].click()`);
      assert.deepEqual(await page.get(`[${NAME}, ${COUNT}, ${WAY}, ${OPENED}]`), ["CL\nCafé Linden", "2 wait · 1 elsewhere", "Archive 1", "cafe:q1"]);
      // A thumb gets into the project from the corner of a card.
      await page.get(`goProject(null)`);
      await page.get(`${part("cafe:q2", "head")}.scrollIntoView({ inline: "center" })`);
      const corner = await page.get(`(({ x, y }) => ({ x: x + 30, y: y - 5 }))(${cardOf("cafe:q2")}.mark.getBoundingClientRect())`);
      await tapAt(page, corner);
      await page.until("it leads there", `${NAME}.endsWith("Café Linden")`);

      await prepare(page, "cafe:q1", "a");
      await page.get(`document.getElementById("archive-link").click()`);
      await page.until("the archive shows", `${ARCHIVE}?.[0] === "Archive: CL Café Linden"`);
      assert.deepEqual(await page.get(`[${COUNT}, ${WAY}, ${LIST}]`), ["Archive · 1 ask", "Open 2", {}]);
      assert.equal(await page.get(`document.getElementById("sending").offsetParent`), null, "it sends what isn't shown");
      assert.equal(await page.get(`preparedCards().length`), 0);
      await fits();
      await page.get(`document.getElementById("archive-link").click()`);
      await page.until("it is back", `${SEND} === "Send 1 answer"`);
      return page;
    },

    async "projects: a name is only text, a topic is its project's, and a board that gives no marks still works"() {
      const base = await fresh({ name: "Guest shop", refLinks: { issue: "https://shop.example/{}" } });
      const hostile = `<img src=x onerror="document.title='owned'">`;
      await named("cafe", hostile, { issue: "https://cafe.example/{}" });
      const refs = { topic: "Checkout", issue: "7" };
      for (const id of ["q1", "cafe:q1", "bar:q1"]) await push(id, { refs });
      const page = await openTab();
      await page.load();
      await page.until("the asks show", `cards.size === 3`);
      const links = `Object.fromEntries([...cards.values()].map((card) => [card.ask.id, card.part.refs.querySelector("a")?.href ?? null]))`;
      assert.deepEqual(await page.get(links), { q1: "https://shop.example/7", "cafe:q1": "https://cafe.example/7", "bar:q1": null });
      assert.equal(await page.get(`document.querySelectorAll("#list .topic:not([hidden])").length`), 0, "two projects are one thing");
      await mark(page, "IS");
      await key(page, "KeyP");
      assert.equal(await page.get(`document.querySelectorAll("#rail img, #open img, #chooser img").length`), 0);
      assert.equal(await page.get(NAME), hostile);
      await key(page, "Escape");

      // Two of one name are told apart, and a third one isn't touched. The marks stay.
      const names = `projectKeys.map((key) => [lettersOf(key), projectName(key)].join(" "))`;
      for (const id of ["cafe", "bar"]) await named(id, "Corner");
      await page.until("both names are there", `["(bar)", "(cafe)"].every((key) => ${names}.join().includes(key))`);
      assert.deepEqual(await page.get(names), ["GS Guest shop", "IS Corner (cafe)", "BA Corner (bar)"]);

      await page.get(`round.abort(); readBoard(AbortSignal.timeout(5_000), true).then((board) => {
        for (const project of Object.values(board.projects)) for (const name of ["letters", "seen"]) delete project[name];
        delete board.projects.bar;
        showBoard(board);
        window.isWithout = true;
      }); 0`);
      await page.until("it is there without marks", "window.isWithout");
      await mark(page, "All");
      assert.deepEqual(await page.get(`[${MARKS}, Object.keys(${ROWS}).length]`), ["[All] BA CO GU", 3]);
      return Object.assign(page, { base });
    },
  };
}
