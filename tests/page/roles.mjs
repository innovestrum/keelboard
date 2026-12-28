// Whose asks the list shows, asks about one topic, their addresses, and where their refs lead (#69). `check.mjs`
// runs these with its own helpers.

import assert from "node:assert/strict";
import { cardOf, part } from "./templates.mjs";

/** The rows of each group in the list, as the owner sees them. */
export const LIST = `Object.fromEntries([...document.querySelectorAll("#list ul")].filter((ul) => ul.offsetParent).map((ul) => [ul.id.replace("list-", ""), [...ul.querySelectorAll(".title")].map((title) => title.textContent.replace("Title ", "")).join()]))`;
/** The buttons of the filter, with the number of asks that wait. The pressed one stands in brackets. */
const FILTER = `(document.getElementById("roles").offsetParent ? [...document.querySelectorAll("#roles button")].map((b) => (b.ariaPressed === "true" ? "[" + b.innerText + "]" : b.innerText).replace(/\\s+/g, " ")).join(" ") : "none")`;
/** Also before the page's scripts have run. */
const OPENED = `(typeof opened === "undefined" ? null : (opened?.ask.id ?? null))`;
const HASH = "location.hash";
const ARCHIVED = `(document.getElementById("archive-view").offsetParent ? document.getElementById("archive-title").innerText : null)`;
const HEARD = `document.getElementById("announcer").textContent`;
const NOTHING = `(document.getElementById("nothing").offsetParent ? document.getElementById("nothing").innerText.replace(/\\s+/g, " ") : "")`;
/** To the next and the previous ask, by the only keys that lead there. */
const [PREVIOUS, NEXT] = [["ArrowUp", 38], ["ArrowDown", 40]];

const design = { role: "design" };
const product = { role: "product" };

export function roleChecks({ board, browser, push, openTab, fresh, settled, comeBack, prepare, sendAll, sendAnswer, answerTo, signIn, size, seconds, pointAt, SEND }) {
  /** The tab of an owner on a board with these asks: `[id, more]` each. */
  async function boardOf(asks, { refLinks, language, name, ...options } = {}) {
    const base = await fresh({ refLinks, language, name });
    for (const [id, more] of asks) await push(id, more);
    const page = await openTab(options);
    await page.load();
    await page.until("the asks show", `document.querySelectorAll("#list .item").length === ${asks.length}`);
    return Object.assign(page, { base });
  }
  const choose = (page, role) => page.get(`(({ button }) => { button.focus(); button.click(); })({ button: [...document.querySelectorAll("#roles button")].find((b) => b.innerText.startsWith(${JSON.stringify(role)})) })`);
  const go = (page, id) => page.get(`${part(id, "head")}.click()`);
  const press = (page, id, name) => page.get(`${part(id, name)}.click()`);
  const add = async (page, id, more) => {
    await push(id, more);
    await page.until(`${id} is there`, `Boolean(${cardOf(id)})`);
  };
  async function alt(page, [code, windowsVirtualKeyCode]) {
    const event = { code, key: code, windowsVirtualKeyCode, modifiers: 1 };
    for (const type of ["rawKeyDown", "keyUp"]) await page.send("Input.dispatchKeyEvent", { type, ...event });
    await seconds(0.06);
  }
  /** Another tab of the same browser, at this address. */
  async function tabAt(address, beside) {
    const page = await openTab({ beside });
    page.url = address;
    await page.load();
    return page;
  }
  const MIXED = [["d1", design], ["e1", {}], ["d2", design], ["e2", {}], ["p1", product]];

  return {
    async "roles: the filter hides neither the open ask nor an answer that isn't sent"() {
      const page = await boardOf(MIXED);
      assert.equal(await page.get(FILTER), "[All 5] design 2 engineering 2 product 1");
      assert.deepEqual(await page.get(LIST), { waiting: "d1,e1,d2,e2,p1" });
      await prepare(page, "e1", "b");
      await prepare(page, "p1", null, "only a note");
      await choose(page, "design");
      const others = { waiting: "d1,d2", others: "e1,p1" };
      assert.deepEqual(await page.get(LIST), others);
      assert.equal(await page.get(`document.getElementById("title-others").innerText`), "From other roles");
      assert.equal(await page.get(SEND), "Send 2 answers", "the button counts something else than the list");
      assert.equal(await page.get(`document.getElementById("count").innerText`), "2 asks wait for you · 3 from other roles");
      assert.equal(await page.get(`document.activeElement.innerText.replace(/\\s+/g, " ")`), "design 2", "the filter has lost the focus");

      // An ask that only a link leads to has a row while it is open, and no longer.
      await page.get(`location.hash = "#e2"`);
      await page.until("it is open", `${OPENED} === "e2"`);
      assert.deepEqual(await page.get(LIST), { waiting: "d1,d2", others: "e1,e2,p1" });
      assert.equal(await page.get(`${part("e2", "head")}.ariaCurrent`), "true");
      assert.equal(await page.get(`${part("e2", "next")}.innerText`), "Next ask");
      await go(page, "d2");
      assert.deepEqual(await page.get(LIST), others);

      // What the board refuses stays in sight too, and what it has taken goes.
      await push("p1", { ...product, question: "Another question?" });
      await page.until("it has to be checked", `${cardOf("p1")}.old.length > 0`);
      assert.deepEqual(await page.get(LIST), others);
      assert.equal(await page.get(SEND), "Send 1 answer");
      await sendAll(page);
      await page.until("it has gone", `${SEND} === "1 answer sent"`);
      assert.equal((await answerTo("e1")).choice, "b");
      assert.deepEqual(await page.get(LIST), { waiting: "d1,d2", others: "p1" });
      assert.equal(await answerTo("p1"), null);

      // By itself it sends what is in the list, whatever the role.
      await go(page, "p1");
      await press(page, "p1", "keep");
      assert.equal(await page.get(SEND), "Send 1 answer");
      return page;
    },

    async "roles: Next, Later and the keys go only through the list"() {
      const page = await boardOf(MIXED);
      await choose(page, "design");
      assert.equal(await page.get(OPENED), "d1");
      const went = [];
      for (const key of [NEXT, NEXT, PREVIOUS]) {
        await alt(page, key);
        went.push(await page.get(OPENED));
      }
      assert.deepEqual(went, ["d2", "d1", "d2"]);
      await go(page, "d1");
      await press(page, "d1", "next");
      assert.equal(await page.get(OPENED), "d2");
      // With one that a link has opened the list is longer, and once that is left it isn't.
      await prepare(page, "d2", "a");
      await page.get(`location.hash = "#e2"`);
      await page.until("it is open", `${OPENED} === "e2"`);
      await push("p1", { ...product, title: "Title p1 again" });
      await page.until("the board was read", `${cardOf("p1")}.ask.version === 2`);
      assert.equal(await page.get(`${part("d1", "next")}.innerText`), "Next ask");
      await go(page, "d1");
      assert.equal(await page.get(`${part("d1", "next")}.hidden`), true, "the ask that it counts has left the list");
      await press(page, "d2", "back");
      await prepare(page, "d1", "a");
      await press(page, "d1", "next");
      assert.equal(await page.get(OPENED), "d2");
      // Three wait from other roles, and it doesn't lead there.
      assert.equal(await page.get(`${part("d2", "next")}.hidden`), true);
      await press(page, "d2", "later");
      await page.until("it is put off", `${cardOf("d2")}.postponed`);
      await sendAll(page);
      await page.until("the other one has gone", `${SEND} === "1 answer sent"`);
      assert.deepEqual(await page.get(LIST), { later: "d2", sent: "d1" });
      assert.deepEqual(await page.get(`[${OPENED}, byId("nothing-later").innerText]`), [null, "1 for later"], "it leads to another role");
      return page;
    },

    async "roles: a new ask from a hidden role is counted and said, and opens nothing"() {
      const page = await boardOf([["d1", design], ["e1", {}]]);
      await choose(page, "design");
      await add(page, "e2", {});
      assert.equal(await page.get(FILTER), "All 3 [design 1] engineering 2");
      assert.deepEqual(await page.get(`[${OPENED}, ${LIST}]`), ["d1", { waiting: "d1" }]);
      assert.equal(await page.get(HEARD), "New ask: Title e2 (from engineering, not in the list now)");
      await add(page, "d2", design);
      assert.deepEqual(await page.get(`[${LIST}, ${HEARD}]`), [{ waiting: "d1,d2" }, "New ask: Title d2"]);
      // The first ask of a role brings a button, and takes the keyboard from none.
      await choose(page, "design");
      await choose(page, "design");
      await add(page, "a1", { role: "art" });
      assert.equal(await page.get(`[${FILTER}, document.activeElement.dataset.role].join(": ")`), "All 5 art 1 [design 2] engineering 2: design");

      // Not even where nothing is open. The page doesn't say then that there is no ask at all.
      for (const id of ["d1", "d2"]) {
        await press(page, id, "remove");
        await press(page, id, "remove");
        await page.until(`${id} is removed`, `!${cardOf(id)}`);
      }
      assert.equal(await page.get(NOTHING), "There is no open ask from design A new one comes in here by itself");
      await add(page, "p1", product);
      assert.deepEqual(await page.get(`[${OPENED}, ${LIST}, ${FILTER}]`), [null, {}, "All 4 art 1 [design] engineering 2 product 1"]);
      await choose(page, "All");
      assert.deepEqual(await page.get(`[${OPENED}, ${NOTHING}]`), ["e1", ""]);
      return page;
    },

    async "roles: a role opens its first ask that waits, and a second press shows all of them again"() {
      const page = await boardOf([["e1", {}], ["d1", design], ["d2", design], ["d3", design]]);
      await sendAnswer("d1", { choice: "a" });
      await page.until("the answer is there", `${cardOf("d1")}.answered`);
      await prepare(page, "d2", "a");
      await go(page, "e1");
      await choose(page, "design");
      assert.equal(await page.get(OPENED), "d3", "not the one that waits");
      await go(page, "d2");
      await choose(page, "design");
      assert.deepEqual(await page.get(`[${OPENED}, ${FILTER}]`), ["d2", "[All 3] design 2 engineering 1"], "it has opened another ask");
      await choose(page, "design");
      assert.equal(await page.get(OPENED), "d2", "the open one is of this role already");
      return page;
    },

    async "roles: the filter lasts for the tab, and the archive shows every role"() {
      const page = await boardOf([["d1", design], ["e1", {}]]);
      await settled("gone-e", { record: "docs/1.md" });
      await settled("gone-d", design);
      await comeBack(page);
      await page.until("both have ended", `document.getElementById("archive-count").textContent === "2"`);
      await choose(page, "design");
      await page.get(`location.hash = "#archive"`);
      const rows = `[...document.querySelectorAll("#archive-rows tr")].map((tr) => [tr.querySelector(".title").textContent, tr.querySelector(".from").innerText].join()).sort()`;
      assert.deepEqual(await page.get(rows), ["Title gone-d,design", "Title gone-e,engineering"]);
      await page.get(`document.getElementById("archive-all").click()`);
      assert.equal(await page.get("picked.size"), 2, "the filter picks for the owner");

      await page.load();
      await page.until("the filter is back", `${FILTER} === "All 2 [design 1] engineering 1"`);
      const other = await tabAt(page.base, page);
      await other.until("another tab shows all", `${FILTER} === "[All 2] design 1 engineering 1"`);
      return page;
    },

    async "roles: a role that has nothing left keeps the filter until the owner comes back"() {
      const page = await boardOf([["d1", design], ["e1", {}]]);
      await choose(page, "design");
      await sendAnswer("d1", { choice: "a" });
      await board("settle", { id: "d1" });
      await page.until("it has ended", `${cardOf("d1")}.closed`);
      assert.deepEqual(await page.get(`[${FILTER}, ${OPENED}]`), ["All 1 [design] engineering 1", null], "it goes under the owner's eyes");
      await comeBack(page);
      await page.until("all show", `${OPENED} === "e1"`);
      // One role is left, so there is nothing to choose.
      assert.deepEqual(await page.get(`[${FILTER}, ${LIST}, sessionStorage.getItem(ONLY_ROLE)]`), ["none", { waiting: "e1" }, ""]);
      return page;
    },

    async "roles: with one role there is no filter, and its name makes room for what became of the ask"() {
      const page = await boardOf([["e1", {}], ["e2", {}]]);
      const role = (id) => `Boolean(${part(id, "from")}.offsetParent)`;
      await prepare(page, "e1", "a");
      assert.deepEqual(await page.get(`[${FILTER}, ${role("e1")}, ${role("e2")}]`), ["none", false, true]);
      await add(page, "d1", design);
      assert.deepEqual(await page.get(`[${FILTER}, ${role("e1")}, ${role("e2")}, ${role("d1")}]`), ["[All 3] design 1 engineering 2", true, true, true]);
      return page;
    },

    async "roles: in a narrow list the role gives way to what became of the ask, and nothing moves"() {
      /** The second line of a row: where it stands, and what of it can be read. */
      const line = (id) => `(({ item, part: { from, tag } }) => {
        const box = (node) => node.getBoundingClientRect();
        const at = (node) => { const { x, y, width } = box(node); return [x, y, width].map(Math.round).join(); };
        const style = getComputedStyle(tag);
        const pen = document.createElement("canvas").getContext("2d");
        pen.font = style.font;
        const word = document.createRange();
        const words = document.createTreeWalker(tag, NodeFilter.SHOW_TEXT).nextNode();
        word.setStart(words, 0);
        word.setEnd(words, /^[^:]+/.exec(words.data)[0].length);
        const dots = tag.scrollWidth > tag.clientWidth ? pen.measureText("…").width : 0;
        const bin = item.querySelector(".bin");
        const isIn = box(from).top < box(tag).bottom - 2;
        return {
          says: tag.textContent,
          whole: box(word).width > 0 && box(word).right + dots <= box(tag).right - parseFloat(style.paddingRight) + 0.5,
          clear: !bin.checkVisibility() || box(tag).right <= box(bin).left,
          // All of three letters of the role at least, or nothing.
          role: isIn ? box(from).width >= Math.min(from.scrollWidth, 38) && box(from).right < box(tag).left : box(from).top >= box(from.parentNode).bottom,
          at: [item, item.querySelector(".title"), tag, from].map(at).join(" "),
        };
      })(${cardOf(id)})`;
      const rows = `JSON.stringify([...document.querySelectorAll("#list li, #list .title")].map((n) => { const { x, y, width, height } = n.getBoundingClientRect(); return [x, y, width, height].map(Math.round); }))`;
      const fine = { whole: true, clear: true, role: true };
      let last;
      for (const [language, ready] of [["en", "Ready"], ["uk", "Готово"], ["ru", "Готово"]]) {
        const page = await boardOf([["one", product], ["two", design], ["three", {}], ["cafe:one", {}]], { language, name: "Guest shop" });
        await prepare(page, "two", "a");
        await go(page, "one");
        for (const width of [1440, 1199, 1100, 1000, 900, 760]) {
          await size(page, width);
          await pointAt(page, { x: width - 5, y: 690 });
          const what = `${language}, ${width} px`;
          const before = await page.get(rows);
          await page.get(`opened.pick("a")`);
          const { says, at, ...open } = await page.get(line("one"));
          assert.deepEqual([says, open], [ready, fine], `${what}: ${at}`);
          assert.equal(await page.get(rows), before, `${what}: "${ready}" has moved the rows`);

          const { says: closedSays, at: rest, ...closed } = await page.get(line("two"));
          assert.deepEqual([closedSays.startsWith(`${ready}: `), closed], [true, fine], `${what}, not open: ${rest}`);
          await pointAt(page, await page.get(`(({ x, y }) => ({ x: x + 60, y: y + 12 }))(${part("two", "head")}.getBoundingClientRect())`));
          await page.until("its bin shows", `${part("two", "remove")}.checkVisibility()`);
          const { says: _, at: under, ...pointed } = await page.get(line("two"));
          assert.deepEqual(pointed, fine, `${what}, under the pointer: ${under}`);
          if (width < 1200) assert.equal(under, rest, `${what}: it moves under the pointer`);

          await press(page, "one", "back");
          assert.equal(await page.get(rows), before, `${what}: "Take back" has moved the rows`);
        }
        // At 760 px, where the list has no room for it.
        await page.get(`opened.pick("a")`);
        assert.equal(await page.get(`((from) => from.getBoundingClientRect().top >= from.parentNode.getBoundingClientRect().bottom)(${part("one", "from")})`), true, "the role is in the line");
        const names = (await page.spoken()).filter(({ role }) => role === "button").map(({ name }) => name);
        assert(names.some((name) => /Title one.*product.*(Ready|Готово)/.test(name)), `a screen reader has lost the role: ${names}`);
        assert.match(await page.get(`${part("one", "meta")}.innerText`), /product/, "the ask itself doesn't say the role");
        await last?.close();
        last = page;
      }
      return last;
    },

    async "roles: many of them and long names leave room for the asks, and a thumb can press each"() {
      const names = Array.from({ length: 9 }, (_, n) => `role-${n}-${"x".repeat(25)}`.slice(0, 32));
      const page = await boardOf(names.map((role, n) => [`n${n}`, { role }]));
      const wrong = `(() => {
        const box = (node) => node.getBoundingClientRect();
        const [roles, list] = ["roles", "list"].map((id) => box(document.getElementById(id)));
        return Object.entries({
          "over the list": roles.bottom > list.top + 1,
          "too high": roles.height > 160,
          "no room for the asks": innerWidth >= 760 && list.height < 120,
          "outside": roles.right > (innerWidth >= 760 ? box(document.getElementById("rail")).right : innerWidth),
          "the page scrolls sideways": document.documentElement.scrollWidth > innerWidth,
        }).filter(([, is]) => is).map(([what]) => what);
      })()`;
      for (const width of [760, 900, 1440]) {
        await size(page, width);
        assert.deepEqual(await page.get(wrong), [], `${width} px`);
      }
      const phone = await openTab({ phone: true, beside: page });
      await phone.load();
      await phone.until("the asks show", `${FILTER} !== "none"`);
      assert.deepEqual(await phone.get(wrong), [], "phone");
      const touched = `(({ x, y, height, button }) => [y - (44 - height) / 2 + 1, y + height + (44 - height) / 2 - 1].map((at) => document.elementFromPoint(x + 20, at) === button))((([button]) => ({ button, ...button.getBoundingClientRect().toJSON() }))(document.querySelectorAll("#roles button")))`;
      assert.deepEqual(await phone.get(touched), [true, true], "less than 44 px");
      return page;
    },

    async "asks about one topic stand together, with the topic above them"() {
      const about = (topic, more) => ({ refs: { topic }, ...more });
      const hostile = `<b id="own">Spring</b>`;
      const page = await boardOf([["a1", about("Checkout")], ["b1", {}], ["c1", about(hostile, design)], ["a2", about("Checkout", design)], ["c2", about(hostile)], ["d1", about("alone")]]);
      assert.deepEqual(await page.get(LIST), { waiting: "a1,a2,b1,c1,c2,d1" });
      const topics = `[...document.querySelectorAll("#list li")].map((li) => li.querySelector(".topic").offsetParent ? li.querySelector(".topic").innerText : "").join("|")`;
      assert.equal(await page.get(topics), `Checkout|||${hostile}||`);
      assert.equal(await page.get(`document.getElementById("own")`), null, "a topic is HTML");
      // "Next" goes by the list, not by when each came.
      await go(page, "a1");
      await press(page, "a1", "next");
      assert.equal(await page.get(OPENED), "a2");
      // Answered it is in another group, and a topic of one ask needs no title.
      await sendAnswer("a2", { choice: "a" });
      await page.until("it is with the answered ones", `Boolean(document.querySelector("#list-sent button"))`);
      assert.deepEqual(await page.get(`[${LIST}, ${topics}]`), [{ waiting: "a1,b1,c1,c2,d1", sent: "a2" }, `||${hostile}|||`]);
      return page;
    },

    async "a ref opens where it is said to lead, and the host shows whole"() {
      const refLinks = { issue: "https://tracker.example/issues/{}", wiki: "http://intra.example:3000/?page={}#top" };
      const long = "a-very-long-name-of-a-host-that-no-row-has-room-for.tracker.example.org";
      const refs = { issue: "118", wiki: "a b&c#d", pr: `https://${long}/shop/pull/${"7".repeat(100)}?x=1`, resume: "agent-7", topic: "Checkout" };
      const page = await boardOf([["one", { refs }], ["none", { refs: { resume: "agent-7" } }]], { refLinks });
      const links = (id) => `[...${part(id, "refs")}.querySelectorAll("a")].map((a) => ({ href: a.href, text: a.innerText.replace(/\\s+/g, " ").trim(), title: a.title, target: a.target, rel: a.rel }))`;
      const shown = await page.get(links("one"));
      // The board keeps the fields of an object by name.
      assert.deepEqual(shown.map(({ href }) => href).sort(), ["http://intra.example:3000/?page=a%20b%26c%23d#top", "https://tracker.example/issues/118", refs.pr].sort());
      for (const { href, text, ...rest } of shown) {
        assert(text.includes(new URL(href).host), `${text} doesn't say that it leads to ${href}`);
        assert.deepEqual(rest, { title: href, target: "_blank", rel: "noopener noreferrer" });
      }
      assert(shown.some(({ text }) => text === "issue 118 tracker.example"), JSON.stringify(shown));
      const cut = `[...${part("one", "refs")}.querySelectorAll("a")].filter((a) => {
        const range = document.createRange();
        const [host] = a.querySelector(".muted").childNodes;
        range.selectNodeContents(host);
        return [...range.getClientRects()].some(({ right }) => right > a.parentNode.getBoundingClientRect().right + 1);
      }).length`;
      const wide = `(({ scrollWidth, clientWidth }) => scrollWidth > clientWidth)(${part("one", "refs")}.closest(".column"))`;
      for (const width of [375, 760, 1440]) {
        await size(page, width);
        assert.deepEqual(await page.get(`[${cut}, document.documentElement.scrollWidth > innerWidth, ${wide}]`), [0, false, false], `${width} px`);
      }
      // What leads nowhere is the agent's own.
      await go(page, "none");
      assert.equal(await page.get(`${part("none", "refs")}.offsetParent`), null);

      await settled("done", { refs: { issue: "7" } });
      await page.get(`location.hash = "#archive/done"`);
      await page.until("the archive has it too", `document.querySelector("#archive-entry .refs a")?.href === "https://tracker.example/issues/7"`);

      // A tab that stays open while the board starts with another setting.
      await board("stop");
      await board("start", { refLinks: { issue: "https://moved.example/{}" } });
      await page.until("the archive leads to the new place", `document.querySelector("#archive-entry .refs a")?.href === "https://moved.example/7"`);
      await page.until("and so does the open ask", `${links("one")}.some(({ href }) => href === "https://moved.example/118")`);
      return page;
    },

    async "no ref breaks out of its address, runs anything or leads to this board"() {
      const inside = { up: "../../settings", query: "1?admin=1#x", host: "@evil.example/", quote: `"><img src=x onerror=alert(1)>`, dollar: "$&$'", encoded: "%2e%2e/x", turned: "1\u202e811" };
      const names = Object.keys(inside);
      const outside = {
        script: "javascript:alert(1)", upper: "JaVaScRiPt:alert(1)", data: "data:text/html,<script>alert(1)</script>", file: "file:///etc/passwd",
        user: "https://tracker.example@evil.example/", spaced: "https://evil.example/ x", bare: "//evil.example/x", constructor: "1", dots: "..", dot: ".",
      };
      const known = Object.fromEntries([...names, "dots", "dot"].map((name) => [name, "https://tracker.example/issues/{}"]));
      const page = await boardOf([["in", { refs: inside }], ["out", { refs: outside }]], { refLinks: known });
      const hrefs = (id) => `[...${part(id, "refs")}.querySelectorAll("a")].map(({ href }) => href)`;
      const got = await page.get(hrefs("in"));
      assert.deepEqual(got.map((href) => decodeURIComponent(href.replace("https://tracker.example/issues/", ""))).sort(), Object.values(inside).sort(), "it leads out of its place");
      for (const href of got) assert.match(href, /^https:\/\/tracker\.example\/issues\/[^/?#]+$/);
      assert.equal(await page.get(`${part("in", "refs")}.querySelector("img")`), null);
      assert.deepEqual(await page.get(hrefs("out")), []);
      // A link to this board does something here: with a device's code it asks to sign in.
      const { port } = new URL(page.base);
      const own = { here: `${page.base}/#kbd_abc`, alias: `http://localhost:${port}/#kbd_abc`, six: `http://[::1]:${port}/#kbd_abc` };
      await push("in", { refs: { ...own, there: "https://own.example/7" } });
      await page.until("only the other one shows", `${hrefs("in")}.join() === "https://own.example/7"`);
      return page;
    },

    async "every ask has an address, which opens it and keeps it open over a reload"() {
      const page = await boardOf([["e1", {}], ["d1", design], ["d2", design], ["archive", {}]]);
      assert.equal(await page.get(HASH), "", "an address that nobody asked for");
      await go(page, "d1");
      assert.equal(await page.get(HASH), "#d1");
      await alt(page, NEXT);
      assert.equal(await page.get(HASH), "#d2");
      const entries = await page.get("history.length");
      await page.reload();
      await page.until("it is still open", `${OPENED} === "d2"`);
      assert.equal(await page.get("history.length"), entries, "each ask takes a press on Back");
      await page.get(`location.hash = "#archive"`);
      await page.until("the archive shows", `${ARCHIVED} === "Archive"`);
      await page.get(`document.getElementById("archive-back").click()`);
      await page.until("the ask is back, with its address", `${ARCHIVED} === null && ${HASH} === "#d2"`);

      // Loaded again while a picture had the full window: the address goes on with the owner all the same.
      await page.get(`history.pushState({ full: true }, "")`);
      await page.reload();
      await page.until("the ask is there", `${OPENED} === "d2"`);
      await go(page, "e1");
      assert.equal(await page.get(HASH), "#e1");

      const other = await tabAt(`${page.base}/#d1`, page);
      await other.until("the link opens it", `${OPENED} === "d1" && document.activeElement === opened.part.heading`);
      // Into a tab that shows the board already, and through the archive and back.
      await other.get(`location.hash = "#e1"`);
      await other.until("the other one is open", `${OPENED} === "e1"`);
      await other.get(`location.hash = "#archive"`);
      await other.until("the archive shows", `${ARCHIVED} === "Archive"`);
      await other.get("history.back()");
      await other.until("it is back", `${ARCHIVED} === null && ${OPENED} === "e1" && ${HASH} === "#e1"`);
      // Its address is the archive's.
      await go(other, "archive");
      assert.deepEqual(await other.get(`[${OPENED}, ${HASH}, ${ARCHIVED}]`), ["archive", "", null]);
      return page;
    },

    async "the address of an ask that isn't open leads to the archive, which says what became of it"() {
      const page = await boardOf([["e1", {}], ["e2", {}]]);
      await settled("done", {});
      const at = async (id, title, says) => {
        const other = await tabAt(`${page.base}/#${id}`, page);
        await other.until(`${id} is explained`, `${ARCHIVED} === ${JSON.stringify(title)} && ${HASH} === "#archive/${id}"`);
        assert((await other.get("document.body.innerText")).includes(says), says);
      };
      await at("done", "Title done", "The agent has taken your answer on");
      await at("never", "Not in the archive", "This ask is not on the board.");

      // The address that only followed the owner is no link: once its ask has gone, what waits comes first.
      await go(page, "e2");
      await sendAnswer("e2", { choice: "a" });
      await board("settle", { id: "e2" });
      await page.until("it has ended", `${cardOf("e2")}.closed && ${OPENED} === "e1"`);
      await go(page, "e2");
      assert.equal(await page.get(HASH), "#e2");
      await page.reload();
      await page.until("the one that waits is open", `${OPENED} === "e1"`);
      assert.deepEqual(await page.get(`[${ARCHIVED}, ${HASH}]`), [null, ""]);
      return page;
    },

    async "a link to an ask waits for the sign-in"() {
      const first = await boardOf([["e1", {}], ["e2", {}]]);
      // And for the first reading of the board, also in a tab that stood at the archive.
      const slow = await openTab();
      let isRead = false;
      await slow.intercept("*/api/board*", async () => {
        while (!isRead) await seconds(0.05);
        return null;
      });
      slow.url = `${first.base}/#archive`;
      await slow.load();
      await slow.get(`location.hash = "#e2"`);
      await seconds(0.2);
      isRead = true;
      await slow.until("the ask is open", `${OPENED} === "e2" && ${ARCHIVED} === null`);
      await slow.close();
      await first.close();
      const page = await browser.open(`${await board("address")}/#e2`);
      await page.load();
      await signIn(page, await board("key"));
      await page.until("the ask of the link is open", `${OPENED} === "e2"`);
      assert.equal(await page.get(HASH), "#e2");
      return page;
    },
  };
}
