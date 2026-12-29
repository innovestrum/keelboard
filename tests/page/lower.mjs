// What stands below the asks that wait (#312, #316): the sessions that wait in their chats, what was put off, and what was
// sent. `check.mjs` runs this with its own helpers.

import assert from "node:assert/strict";
import { cardOf, part } from "./templates.mjs";

const NAMES = ["p1", "p2", "p3", "p4", "p5", "p6"];
/** The rows of "For later" that the owner sees. */
const SEEN = `[...document.querySelectorAll("#list-later li")].filter((row) => row.checkVisibility()).map((row) => row.querySelector(".title").textContent.slice(6)).join()`;
/** The same of "Answers sent". */
const SENT = SEEN.replace("list-later", "list-sent");
const HEAD = `document.getElementById("title-later").innerText`;
const HEAD_SENT = HEAD.replace("title-later", "title-sent");
const REST = `(laterRest.checkVisibility() ? laterRest.innerText : null)`;
const top = (id) => `Math.round(${part(id, "head")}.getBoundingClientRect().top)`;
/** How much of the part is folded: 0 is nothing, 1 "For later", 2 the sessions too. */
const FOLDS = `["folds", "folds-all"].filter((name) => list.classList.contains(name)).length`;

export function lowerChecks({ board, push, openTab, fresh, sendAnswer, seconds, size, pointAt, tapAt }) {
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

  const sendAll = (page) => page.get(`byId("send-all").click()`);
  async function send(page, id, choice = "a") {
    await page.get(`${cardOf(id)}.pick("${choice}")`);
    await sendAll(page);
    await page.until(`${id} is sent`, `${cardOf(id)}.group === "sent"`);
    await seconds(0.005);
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
      const height = await page.get("QUIET.later.part.offsetHeight");
      assert.equal(await page.get("Math.round(list.getBoundingClientRect().bottom - QUIET.later.part.getBoundingClientRect().bottom) <= 1"), true);
      const tops = await page.get(`[${top("p6")}, ${top("p5")}, ${top("p4")}]`);
      await page.get(`goToCard(laterOnes()[0])`);
      const seen = [];
      for (const _ of NAMES) {
        seen.push(await page.get(`[opened.ask.id, ${SEEN}].join(" ")`));
        assert.deepEqual(await page.get(`[QUIET.later.part.offsetHeight, [${top("p6")}, ${top("p5")}, ${top("p4")}]]`), [height, tops], seen.at(-1));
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
      await size(page, 1440, await page.get(`innerHeight - Math.floor(QUIET.later.part.getBoundingClientRect().top - byId("list-waiting").getBoundingClientRect().bottom)`));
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
      await page.get("QUIET.later.fold.click()");
      assert.deepEqual(await page.get(`[${SEEN}, QUIET.later.fold.ariaExpanded]`), ["p6,p5,p4,p3,p2,p1", "true"]);
      await page.get("QUIET.later.fold.click()");
      assert.equal(await page.get(SEEN), "p2,p1");
      // The keyboard on it stays there when the number changes.
      await page.get(`window.left = 0; QUIET.later.fold.focus(); QUIET.later.fold.addEventListener("blur", () => left++); 0`);
      await push("p7");
      await board("relay", { id: "p7", given: { later: true, quote: "next week" } });
      await page.until("it is counted", `${HEAD} === "For later · 7"`);
      assert.deepEqual(await page.get("[document.activeElement === QUIET.later.fold, left]"), [true, 0]);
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
      assert.deepEqual([...seen], [[0, ["p6,p5,p4,p3", 40, "For later · 6"]], [1, ["", 40, "For later · 6"]], [2, ["", 24, "For later · 6"]]]);
      // One line each, and what the owner does with it is still at hand.
      assert.deepEqual(await page.get(`[...document.querySelectorAll(".wait .off")].map((off) => off.checkVisibility())`), [true, true]);
      await size(page, 1440, 900);
      await page.until("it is back", `${FOLDS} === 0`);
      return page;
    },

    async "lower: nothing in it moves while the owner writes, is at the list or has just pressed a key"() {
      const page = await boardOf(["one"], NAMES, { chats: 1 });
      // So that three more asks don't fit beside all of it.
      await size(page, 1440, await page.get(`innerHeight - Math.round(QUIET.later.part.getBoundingClientRect().top - byId("waits").getBoundingClientRect().bottom) + 60`));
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

    async "lower: the sessions stand straight below the asks, and the first group at the bottom has the line"() {
      const page = await boardOf(["one", "two"], ["p1"], { chats: 1 });
      await send(page, "two");
      const look = `(() => {
        const box = (id) => byId(id).getBoundingClientRect();
        const there = ["list-waiting", "list-ended", "waits", "later", "answered"].filter((id) => byId(id).offsetHeight);
        const lined = ["waits", "later", "answered"].filter((id) => byId(id).offsetHeight && getComputedStyle(byId(id), "::before").display === "block");
        const isInOrder = there.every((id, at) => at === 0 || box(id).top >= box(there[at - 1]).bottom);
        const low = there.filter((id) => box(id).top > box("list").top + list.clientHeight / 2);
        const top = there.findLast((id) => !low.includes(id));
        const above = there[there.indexOf("waits") - 1];
        const room = there.includes("waits") ? Math.round(box("waits").top - (above ? box(above).bottom : box("list").top)) : null;
        const isAtBottom = !low.length || Math.abs(box("list").bottom - box(low.at(-1)).bottom) <= 1;
        return [there.join(), lined.join(), low.join(), isInOrder, isAtBottom, room > 40 ? "far" : room > 8 || room === null ? "near" : "close"];
      })()`;
      const show = (those) => page.get(`(() => {
        for (const part of LOWER) part.hidden = !${JSON.stringify(those)}.includes(part.id);
        return ${look};
      })()`);
      // Each of the three can be there or not, and the asks above them too.
      for (const waiting of [["list-waiting"], []]) {
        if (!waiting.length) {
          await board("withdraw", { id: "one" });
          await page.until("it stands with the asks for as long as it is there", `byId("list-ended").offsetHeight > 0`);
          assert.deepEqual(await page.get(look), ["list-ended,waits,later,answered", "later", "later,answered", true, true, "near"]);
          await page.until("it has left", `!byId("list-ended").offsetHeight`);
        }
        for (const those of [["waits", "later", "answered"], ["waits", "later"], ["waits", "answered"], ["later", "answered"], ["waits"], ["later"], ["answered"], []]) {
          const low = those.filter((id) => id !== "waits");
          assert.deepEqual(await show(those), [[...waiting, ...those].join(), low[0] ?? "", low.join(), true, true, "near"], `${waiting} ${those}`);
        }
      }
      return page;
    },

    async "lower: what was sent folds into its heading, and has one line each with the answer for a pointer and a screen reader"() {
      const page = await boardOf(["one", "two", "three", "cafe:four"], ["p1"]);
      for (const id of ["one", "two", "three"]) await push(id, { refs: { topic: "Shelves" } });
      // Or the page sends what was chosen for the text before.
      await page.until("the page has read them", `["one", "two", "three"].every((id) => [...cards.values()].some(({ ask }) => ask.id === id && ask.refs?.topic))`);
      for (const id of ["one", "three", "two"]) await send(page, id, id === "three" ? "b" : "a");
      const FOLD = `QUIET.sent.fold`;
      assert.deepEqual(await page.get(`[${SENT}, ${HEAD_SENT}, ${FOLD}.ariaExpanded]`), ["", "Answers sent · 3", "false"]);
      // The last group, straight above the archive.
      assert.equal(await page.get(`byId("answered").getBoundingClientRect().top >= byId("later").getBoundingClientRect().bottom`), true);
      const isSaid = async (state) => (await page.spoken()).some(({ role, name, expanded }) => role === "button" && name === "Answers sent · 3" && expanded === state);
      assert.equal(await isSaid(false), true);

      // By pointer, and by keyboard.
      const at = `(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(${FOLD}.getBoundingClientRect())`;
      const press = async () => {
        const point = await page.get(at);
        for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, ...point, button: "left", clickCount: 1 });
      };
      await press();
      await page.until("it is open", `${SENT} === "two,three,one" && ${FOLD}.ariaExpanded === "true"`);
      const row = part("three", "head");
      const isOfPage = `${part("three", "tag")}.offsetWidth`;
      assert.deepEqual(await page.get(`[${row}.offsetHeight, ${isOfPage}, ${cardOf("three")}.mark.checkVisibility(), ${part("three", "title")}.title, document.querySelectorAll("#list-sent :is(.tied, .topic:not([hidden]))").length]`), [28, 1, true, "Title three · Answered: Remove", 0]);
      assert((await page.spoken()).some(({ role, name }) => role === "button" && name.startsWith("Title three") && name.includes("Answered: Remove")));
      await press();
      await page.until("it is folded", `${SENT} === ""`);
      await page.get(`${FOLD}.focus()`);
      await page.press("Enter");
      await page.until("it is open again", `${SENT} === "two,three,one"`);
      assert.equal(await page.get(`document.activeElement === ${FOLD}`), true);
      await page.press("Enter");
      await page.until("it is folded again", `${SENT} === ""`);
      return page;
    },

    async "lower: an answer that has to be seen isn't folded away, and one to an older question waits again"() {
      const page = await boardOf(["one", "two", "three", "four", "five"], []);
      for (const id of ["one", "two", "three"]) await send(page, id);
      assert.deepEqual(await page.get(`[${SENT}, ${HEAD_SENT}]`), ["", "Answers sent · 3"]);
      // Open, it can be changed.
      await page.get(`goToCard(${cardOf("one")})`);
      assert.equal(await page.get(SENT), "one");
      await page.get(`${cardOf("one")}.pick("b"); goToCard(${cardOf("four")})`);
      assert.deepEqual(await page.get(`[${SENT}, ${part("one", "tag")}.checkVisibility()]`), ["one", true]);
      // Refused.
      await page.intercept("*/api/answers", () => ({ status: 503, body: `{"code":"busy"}` }));
      await sendAll(page);
      await page.until("it says so", `byId("sent-text").innerText.length > 0`);
      page.problems = [];
      assert.equal(await page.get(SENT), "one");
      await page.intercept("*/api/answers", () => null);
      await sendAll(page);
      await page.until("it has gone", `!${cardOf("one")}.draft && ${SENT} === ""`);
      // A change of it can be taken back, and put back while it is open.
      await page.get(`goToCard(${cardOf("one")}); ${cardOf("one")}.pick("a"); ${part("one", "back")}.click()`);
      assert.deepEqual(await page.get(`[${SENT}, ${cardOf("one")}.isTakenBack]`), ["one", true]);
      await page.get(`goToCard(${cardOf("four")})`);
      assert.equal(await page.get(SENT), "");

      // Answered on another device, a row keeps the keyboard that is on it, and goes with that.
      await page.get(`goToCard(${cardOf("four")}); ${part("five", "head")}.focus()`);
      await sendAnswer("five", { choice: "a" });
      await page.until("the answer is there", `${HEAD_SENT} === "Answers sent · 4"`);
      assert.deepEqual(await page.get(`[${SENT}, document.activeElement === ${part("five", "head")}]`), ["five", true]);
      await page.get(`${part("four", "note")}.focus()`);
      await page.until("it is folded away", `${SENT} === ""`, 15_000);

      // Its agent changes what was asked: the answer was to something else.
      await push("two", { question: "Question two, said better?" });
      await page.until("it waits again", `cardsIn("waiting").map(({ ask }) => ask.id).join() === "two,four" && ${HEAD_SENT} === "Answers sent · 3"`);
      assert.deepEqual(await page.get(`[byId("count").innerText, ${part("two", "tag")}.innerText]`), ["2 asks wait for you", "Answered before the question changed"]);
      await page.get(`goToCard(${cardOf("two")}); ${part("two", "keep")}.click()`);
      await sendAll(page);
      await page.until("it is sent once more", `${HEAD_SENT} === "Answers sent · 4"`);
      return page;
    },

    async "lower: the keys go through what was sent as well, and a press on another row moves no line under the pointer"() {
      const page = await boardOf(["one", "two", "three"], ["p1", "p2"]);
      for (const id of ["one", "two"]) await send(page, id);
      const seen = [];
      for (let n = 0; n < 4; n++) {
        seen.push(await page.get(`[opened.ask.id, ${SENT}].join(" ")`));
        await page.get("goAlong(1)");
      }
      assert.deepEqual(seen, ["three ", "two two", "one one", "three "]);

      await page.get(`goToCard(${cardOf("one")})`);
      const tops = `[${top("p1")}, ${top("p2")}, Math.round(byId("title-sent").getBoundingClientRect().top)]`;
      const before = await page.get(tops);
      const point = await page.get(`(({ x, y, height }) => ({ x: x + 60, y: y + height / 2 }))(${part("p2", "head")}.getBoundingClientRect())`);
      await pointAt(page, point);
      for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, ...point, button: "left", clickCount: 1 });
      await page.until("it is open", `opened.ask.id === "p2"`);
      assert.deepEqual(await page.get(tops), before);
      // One that its agent takes on meanwhile stays folded away.
      await board("settle", { id: "two" });
      await page.until("it has ended", `${cardOf("two")}.closed`);
      assert.deepEqual([await page.get(tops), await page.get(SENT)], [before, "one"]);
      await pointAt(page, { x: 700, y: 20 });
      await page.until("the list has rested", `${SENT} === ""`, 15_000);
      return page;
    },

    async "lower: on a phone the strip has the asks that wait, and the rest stands below the open one"() {
      const page = await boardOf(["one", "two", "three"], NAMES, { chats: 1, phone: true });
      await send(page, "three");
      assert.equal(await page.get(`[...document.querySelectorAll("#list .item")].length`), 2);
      assert.equal(await page.get(SEEN), "p6,p5,p4,p3");
      const places = `(() => {
        const [open, waiting, later, sent] = [byId("open"), ...LOWER].map((node) => node.getBoundingClientRect());
        const low = [...document.querySelectorAll(":is(#list-later, #list-sent) li"), laterRest, QUIET.sent.fold].filter((node) => node.checkVisibility() && node.offsetHeight < 44).length;
        return [waiting.top >= open.bottom, later.top >= waiting.bottom, sent.top >= later.bottom, low, document.documentElement.scrollWidth <= innerWidth];
      })()`;
      assert.deepEqual(await page.get(places), [true, true, true, 0, true]);
      await page.get(`QUIET.sent.fold.scrollIntoView({ block: "center" })`);
      await tapAt(page, await page.get(`(({ x, y, height }) => ({ x: x + 20, y: y + height / 2 }))(QUIET.sent.fold.getBoundingClientRect())`));
      await page.until("it is open", `${SENT} === "three"`);
      assert.deepEqual(await page.get(places), [true, true, true, 0, true]);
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
      assert.deepEqual(await page.get(`LOWER.map((part) => part.checkVisibility())`), [false, false, false], "the archive hasn't the page for itself");
      return page;
    },
  };
}
