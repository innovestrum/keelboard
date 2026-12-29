// The lower part of the list (#312): the sessions that wait in their chats, and what was put off. `check.mjs` runs this
// with its own helpers.

import assert from "node:assert/strict";
import { cardOf, part } from "./templates.mjs";

const NAMES = ["p1", "p2", "p3", "p4", "p5", "p6"];
/** The rows of "For later" that the owner sees. */
const SEEN = `[...document.querySelectorAll("#list-later li")].filter((row) => row.checkVisibility()).map((row) => row.querySelector(".title").textContent.slice(6)).join()`;
const HEAD = `document.getElementById("title-later").innerText`;
const REST = `(laterRest.checkVisibility() ? laterRest.innerText : null)`;
const top = (id) => `Math.round(${part(id, "head")}.getBoundingClientRect().top)`;
/** How much of the part is folded: 0 is nothing, 1 "For later", 2 the sessions too. */
const FOLDS = `["folds", "folds-all"].filter((name) => list.classList.contains(name)).length`;

export function lowerChecks({ board, push, openTab, fresh, seconds, size, pointAt, tapAt }) {
  /** `waits` ask, and all of `later` were put off, the last one last. */
  async function boardOf(waits, later = NAMES, { chats = 0, ...options } = {}) {
    await fresh({ language: options.language });
    for (const id of [...waits, ...later]) await push(id);
    for (const id of later) {
      await board("relay", { id, given: { later: true, quote: "next week" } });
      // They go by the time, in thousandths.
      await seconds(0.005);
    }
    for (let n = 0; n < chats; n++) await push(`claude-0123456789abcde${n}-1`, { title: `Wait ${n}`, question: `Is number ${n} done, and what comes after it?`, refs: { session: "s", folder: "shop" }, options: undefined, recommended: undefined });
    const page = await openTab(options);
    await page.load();
    await page.until("the asks show", `document.querySelectorAll(".item").length === ${waits.length + later.length}`);
    if (later.length) await page.until("they are for later", `document.querySelectorAll("#list-later li").length === ${later.length}`);
    return page;
  }

  return {
    async "lower: what was put off has one line each, the last first and four at the most, and a button for the rest"() {
      const page = await boardOf(["one"]);
      assert.deepEqual(await page.get(`[${SEEN}, ${HEAD}, ${REST}]`), ["p6,p5,p4,p3", "For later · 6", "Show 2 more"]);
      // No tag, no name, and the whole title for a pointer and a screen reader.
      const row = `${part("p6", "head")}`;
      assert.deepEqual(await page.get(`[${row}.offsetHeight, ${row}.querySelector(".tag").checkVisibility(), ${part("p6", "title")}.title]`), [28, false, "Title p6"]);
      assert((await page.spoken()).some(({ role, name }) => role === "button" && name.startsWith("Title p6")));

      await page.get("laterRest.click()");
      assert.deepEqual(await page.get(`[${SEEN}, ${REST}, laterRest.ariaExpanded]`), ["p6,p5,p4,p3,p2,p1", "Show fewer", "true"]);
      await page.get("laterRest.click()");
      assert.equal(await page.get(SEEN), "p6,p5,p4,p3");

      // At the bottom of a short list, and nothing above it moves while the owner goes through it.
      const height = await page.get("laterPart.offsetHeight");
      assert.equal(await page.get("Math.round(list.getBoundingClientRect().bottom - laterPart.getBoundingClientRect().bottom) <= 1"), true);
      const tops = await page.get(`[${top("p6")}, ${top("p5")}, ${top("p4")}]`);
      await page.get(`goToCard(laterOnes()[0])`);
      const seen = [];
      for (const _ of NAMES) {
        seen.push(await page.get(`[opened.ask.id, ${SEEN}].join(" ")`));
        assert.deepEqual(await page.get(`[laterPart.offsetHeight, [${top("p6")}, ${top("p5")}, ${top("p4")}]]`), [height, tops], seen.at(-1));
        await page.get("goAlong(1)");
      }
      assert.deepEqual(seen, ["p6 p6,p5,p4,p3", "p5 p6,p5,p4,p3", "p4 p6,p5,p4,p3", "p3 p6,p5,p4,p3", "p2 p6,p5,p4,p2", "p1 p6,p5,p4,p1"]);
      return page;
    },

    async "lower: a line has the mark and the title, whoever asks, and the button for the rest is counted in for the room"() {
      const page = await boardOf(["one"], NAMES.slice(0, 4));
      // With two roles each row above says whose it is.
      await push("two", { role: "design" });
      await page.until("it is there", `document.body.classList.contains("roles") && ${part("two", "from")}.textContent && ${part("p4", "from")}.textContent === "engineering"`);
      assert.deepEqual(await page.get(`[${part("two", "from")}, ${part("p4", "from")}].map((node) => node.offsetWidth > 1)`), [true, false]);
      await push("cafe:three");
      await page.until("it has several projects", `document.body.classList.contains("all")`);
      assert.deepEqual(await page.get(`[${part("p4", "from")}.offsetWidth, ${cardOf("p4")}.mark.checkVisibility(), ${part("p4", "head")}.offsetHeight]`), [1, true, 28]);

      // Four fit to the pixel. A fifth brings the button, for which there is no room.
      await size(page, 1440, await page.get(`innerHeight - Math.floor(laterPart.getBoundingClientRect().top - byId("list-waiting").getBoundingClientRect().bottom)`));
      await page.until("it is whole", `${FOLDS} === 0 && list.scrollHeight <= list.clientHeight`);
      await push("p5");
      await board("relay", { id: "p5", given: { later: true, quote: "next week" } });
      await page.until("it is folded at once", `${HEAD} === "For later · 5"`);
      assert.deepEqual(await page.get(`[${FOLDS}, list.scrollHeight > list.clientHeight]`), [1, false]);
      return page;
    },

    async "lower: what the owner has to see is not among those that are folded away"() {
      const page = await boardOf(["one"]);
      // Changed by its agent.
      await push("p2", { question: "Question two, said better?" });
      await page.until("it shows", `${SEEN} === "p6,p5,p4,p2"`);
      // A note that is begun, also after the owner has gone on.
      await page.get(`goToCard(${cardOf("p1")}); ${part("p1", "note")}.value = "not yet"; ${part("p1", "note")}.dispatchEvent(new Event("input")); goToCard(${cardOf("one")})`);
      assert.equal(await page.get(SEEN), "p6,p5,p2,p1");
      assert.equal(await page.get(`${part("p1", "tag")}.checkVisibility()`), true, "it doesn't say that something is ready");
      // Nor where only the heading is left.
      await size(page, 1440, 330);
      await page.until("it is folded", `${FOLDS} > 0`);
      assert.deepEqual(await page.get(`[${SEEN}, ${HEAD}]`), ["p2,p1", "For later · 6"]);
      await page.get("laterFold.click()");
      assert.deepEqual(await page.get(`[${SEEN}, laterFold.ariaExpanded]`), ["p6,p5,p4,p3,p2,p1", "true"]);
      await page.get("laterFold.click()");
      assert.equal(await page.get(SEEN), "p2,p1");
      // The keyboard on it stays there when the number changes.
      await page.get(`window.left = 0; laterFold.focus(); laterFold.addEventListener("blur", () => left++); 0`);
      await push("p7");
      await board("relay", { id: "p7", given: { later: true, quote: "next week" } });
      await page.until("it is counted", `${HEAD} === "For later · 7"`);
      assert.deepEqual(await page.get("[document.activeElement === laterFold, left]"), [true, 0]);
      return page;
    },

    async "lower: it gives way before an ask that waits is out of sight, step by step, and comes back"() {
      const page = await boardOf(["one", "two", "three"], NAMES, { chats: 2 });
      const isWhole = `cardsIn("waiting").every(({ item }) => item.getBoundingClientRect().bottom <= list.getBoundingClientRect().bottom)`;
      const seen = new Map();
      for (let height = 900; height >= 260; height -= 20) {
        await size(page, 1440, height);
        await seconds(0.05);
        const [folds, scrolls, whole] = await page.get(`[${FOLDS}, list.scrollHeight > list.clientHeight, ${isWhole}]`);
        assert(!scrolls || folds === 2, `${height} px: it scrolls before all is folded`);
        assert(whole || folds === 2, `${height} px: an ask is out of sight`);
        assert(!seen.size || folds >= [...seen.keys()].at(-1), `${height} px: with less room more shows`);
        if (!seen.has(folds)) seen.set(folds, await page.get(`[${SEEN}, document.querySelector(".wait").offsetHeight, ${HEAD}]`));
      }
      assert.deepEqual([...seen], [[0, ["p6,p5,p4,p3", 48, "For later · 6"]], [1, ["", 48, "For later · 6"]], [2, ["", 28, "For later · 6"]]]);
      // One line each, and what the owner does with it is still at hand.
      assert.deepEqual(await page.get(`[...document.querySelectorAll(".wait .off")].map((off) => off.checkVisibility())`), [true, true]);
      await size(page, 1440, 900);
      await page.until("it is back", `${FOLDS} === 0`);
      return page;
    },

    async "lower: nothing in it moves while the owner writes, is at the list or has just pressed a key"() {
      const page = await boardOf(["one"], NAMES, { chats: 1 });
      // So that three more asks don't fit beside all of it.
      await size(page, 1440, await page.get(`innerHeight - Math.round(waits.getBoundingClientRect().top - ${cardOf("one")}.item.getBoundingClientRect().bottom) + 60`));
      await page.until("it is whole", `${FOLDS} === 0`);
      const hands = {
        "the pointer": [async () => pointAt(page, await page.get(`(({ x, y }) => ({ x: x + 20, y: y + 10 }))(${part("one", "head")}.getBoundingClientRect())`)), () => pointAt(page, { x: 700, y: 20 })],
        "the note": [() => page.get(`${part("one", "note")}.focus()`), () => page.get("document.activeElement.blur()")],
        "a key": [() => page.get("actedAt = performance.now() + 600_000; 0"), () => page.get("actedAt = -Infinity; 0")],
      };
      for (const [what, [comes, leaves]] of Object.entries(hands)) {
        await comes();
        const ids = [1, 2, 3].map((n) => `${what.slice(-3)}${n}`);
        for (const id of ids) await push(id);
        await page.until("they are there", `cardsIn("waiting").length === 4`);
        assert.equal(await page.get(FOLDS), 0, `${what}: it is folded under it`);
        await leaves();
        await page.until(`${what}: it is folded`, `${FOLDS} > 0`);
        for (const id of ids) await board("withdraw", { id });
        await page.until("they are gone, and it is back", `cardsIn("waiting").length === 1 && ${FOLDS} === 0`, 25_000);
      }
      return page;
    },

    async "lower: with no ask that waits the sessions go up to the top, and what has ended stands above the line"() {
      const page = await boardOf(["one"], ["p1"], { chats: 1 });
      const ORDER = `["list-waiting", "list-sent", "list-ended", "waits", "later"].map((id) => byId(id)).filter((node) => node.offsetHeight).sort((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top).map(({ id }) => id).join()`;
      const isLow = (id) => `byId("${id}").getBoundingClientRect().top > list.getBoundingClientRect().top + list.clientHeight / 2`;
      assert.deepEqual(await page.get(`[${ORDER}, ${isLow("waits")}, ${isLow("later")}]`), ["list-waiting,waits,later", true, true]);
      await board("withdraw", { id: "one" });
      await page.until("it has ended", `${ORDER} === "list-ended,waits,later"`);
      await page.until("it has left", `${ORDER} === "waits,later"`);
      assert.deepEqual(await page.get(`[${isLow("waits")}, ${isLow("later")}]`), [false, true]);
      return page;
    },

    async "lower: on a phone the strip has the asks that wait, and the rest stands below the open one"() {
      const page = await boardOf(["one", "two"], NAMES, { chats: 1, phone: true });
      assert.equal(await page.get(`[...document.querySelectorAll("#list .item")].length`), 2);
      assert.equal(await page.get(SEEN), "p6,p5,p4,p3");
      const places = `(() => {
        const [open, waiting, later] = [byId("open"), waits, laterPart].map((node) => node.getBoundingClientRect());
        const low = [...document.querySelectorAll("#list-later li"), laterRest].filter((node) => node.checkVisibility() && node.offsetHeight < 44).length;
        return [waiting.top >= open.bottom, later.top >= waiting.bottom, low, document.documentElement.scrollWidth <= innerWidth];
      })()`;
      assert.deepEqual(await page.get(places), [true, true, 0, true]);
      const middle = `(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(${part("p5", "head")}.getBoundingClientRect())`;
      await page.get(`${part("p5", "head")}.scrollIntoView({ block: "center" })`);
      await tapAt(page, await page.get(middle));
      await page.until("it is open, and in sight", `opened.ask.id === "p5" && Math.abs(opened.root.getBoundingClientRect().top) < innerHeight / 2`);
      // One that ends under a finger keeps its place, as in the strip.
      await page.get(`${part("p5", "head")}.scrollIntoView({ block: "center" })`);
      await page.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [await page.get(`(({ x, y, height }) => ({ x: x + 60, y: y + height / 2 }))(${part("p5", "head")}.getBoundingClientRect())`)] });
      // Not only because the tap before was a moment ago.
      await page.get("holdsEnded = false");
      await board("withdraw", { id: "p6" });
      await page.until("it has ended", `${cardOf("p6")}.closed`);
      assert.equal(await page.get(SEEN), "p6,p5,p4,p3", "the rows move under the finger");
      await page.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      await page.get(`goTo("#archive")`);
      assert.deepEqual(await page.get(`[waits.checkVisibility(), laterPart.checkVisibility()]`), [false, false], "the archive hasn't the page for itself");
      return page;
    },
  };
}
