// A sitting of several asks (#244): the way on after a choice, and the place after the last answer. `check.mjs` runs these
// with its own helpers. The keys of it are in keys.mjs.

import assert from "node:assert/strict";
import { png } from "./media.mjs";
import { cardOf, part, pressAt, tapAt } from "./templates.mjs";

const OPENED = "(opened?.ask.id ?? null)";
/** What the place without an open ask says, or nothing while it doesn't show. */
const NOTHING = `(byId("nothing").offsetParent ? byId("nothing").innerText.replace(/\\s+/g, " ") : "")`;
const EMPTY = "There is no open ask. A new one comes in here by itself.";
const BUSY = { status: 503, body: `{"code":"busy"}` };

export function sittingChecks({ board, push, openTab, fresh, prepare, sendAll, sendAnswer, answerTo, seconds, away, press, size, comeBack, SEND }) {
  const go = (page, id) => page.get(`goToCard(${cardOf(id)})`);
  const ATTENDED = `[${NOTHING}, ${OPENED}, document.activeElement.id, location.hash]`;
  const isEnd = [EMPTY, null, "nothing", ""];
  const atEnd = (page) => page.until("the place says that no ask is open", `${NOTHING} !== ""`);

  async function boardOf(asks, { tab, ...fields } = {}) {
    await fresh(fields);
    for (const [id, more] of asks) await push(id, more);
    const page = await openTab(tab);
    await page.load();
    await page.until("the asks show", `document.querySelectorAll("#list .item").length === ${asks.length}`);
    return page;
  }
  /** Once the board has been read again, also what changed on it. */
  async function readAnew(page) {
    await page.get("readAgain()");
    await page.until("the board was read", "cursor !== null");
    await seconds(0.1);
  }
  const middleOf = (page, node) => page.get(`((node) => { node.scrollIntoView({ block: "center" }); const { x, y, width, height } = node.getBoundingClientRect(); return { x: x + width / 2, y: y + height / 2 }; })(${node})`);

  return {
    async "\"Next ask\" stands out once an answer is prepared and another ask waits, and nothing in its row moves"() {
      let last;
      const LOOK = `(({ borderTopColor, backgroundColor, color, fontWeight }) => [borderTopColor, backgroundColor, color, fontWeight])(getComputedStyle(opened.part.next))`;
      /** Each button of the row, and the room of the words in this one. */
      const PLACES = `[...opened.root.querySelectorAll(".tight button"), opened.part.next.firstElementChild].filter((n) => n.checkVisibility()).map((n) => n.getBoundingClientRect()).map(({ x, y, width, height }) => [x, y - opened.part.next.getBoundingClientRect().y, width, height].join())`;
      const colour = (page, name) => page.get(`((n) => { n.style.color = "var(${name})"; document.body.append(n); const { color } = getComputedStyle(n); n.remove(); return color; })(document.createElement("i"))`);
      for (const [language, phone] of [["en", false], ["uk", false], ["ru", false], ["ru", true]]) {
        await last?.close();
        const page = (last = await boardOf([["one"], ["two"]], { language, tab: { phone } }));
        const accent = await colour(page, "--accent");
        const outstanding = [accent, await colour(page, "--accent-soft"), accent, "600"];
        for (const width of phone ? [390, 320] : [1806, 1440, 1000, 760, "1440 in a wide font"]) {
          await size(page, parseInt(width), 1018);
          // The letters of Linux: the longest word is then as wide as it gets.
          if (typeof width === "string") await page.get(`((word) => { const { width } = word.getBoundingClientRect(); word.style.letterSpacing = Math.max(0, 99.2 - width) / word.textContent.length + "px"; })(opened.part.next.firstElementChild)`);
          const which = `${language}, ${width} px`;
          const [plain, places] = [await page.get(LOOK), await page.get(PLACES)];
          assert.notDeepEqual(plain, outstanding, `without a choice, ${which}`);
          const words = { note: "Words", choice: null }, option = { note: "", choice: "a" };
          const extra = { words: "", data: { x: 1 }, wordsFor: null, madeFor: 1, template: null };
          for (const [what, held] of Object.entries({ option, words, data: { ...words, note: "", extra } })) {
            await page.get(`opened.edited(${JSON.stringify(held)}, madeNow(opened.ask, ${JSON.stringify(held)})); opened.fill(opened.held)`);
            assert.deepEqual(await page.get(LOOK), outstanding, `${what}, ${which}`);
            assert.deepEqual(await page.get(PLACES), places, `the row has moved, ${what}, ${which}`);
            assert.equal(await page.get(`((next) => next.firstElementChild.offsetWidth <= next.clientWidth && next.scrollWidth <= next.clientWidth)(opened.part.next)`), true, `the heavier words have no room, ${which}`);
            await page.get("opened.takeBack(); opened.undo = null; opened.render()");
            assert.deepEqual(await page.get(LOOK), plain, `${what} is taken back, ${which}`);
          }
        }
        await page.get(`opened.part.next.firstElementChild.style.letterSpacing = ""`);
        // It isn't filled, as "Send" is, and what can't go as it is doesn't lead on.
        await size(page, phone ? 390 : 1440, 900);
        await page.get(`opened.pick("a")`);
        assert.notEqual(await page.get("getComputedStyle(opened.part.next).backgroundColor"), await page.get(`getComputedStyle(byId("send-both")).backgroundColor`));
        await push("one", { options: [{ key: "a", label: "Another" }, { key: "b", label: "Meaning" }] });
        await page.until("it has to be checked", "opened.old.length > 0");
        assert.notDeepEqual(await page.get(LOOK), outstanding);
        // With nothing left the button isn't there.
        await go(page, "two");
        await page.get(`${cardOf("one")}.keep(); opened.pick("a")`);
        assert.equal(await page.get("opened.part.next.checkVisibility({ visibilityProperty: true })"), false);
        if (language !== "en") continue;
        // The key stands behind the words, which it would leave without a trace: 18 px, and 4 px before it.
        await go(page, "one");
        assert.equal(await page.get(`((next) => next.firstElementChild.offsetWidth + 22 <= next.clientWidth - 2)(opened.part.next)`), true, "the key has no room");
      }
      return last;
    },

    async "after the last answer the page says that no ask is open, with a mouse and with a finger, and what was sent can be changed"() {
      let last;
      for (const phone of [false, true]) {
        await last?.close();
        const page = (last = await boardOf([["one"], ["two"], ["three"]], { tab: { phone } }));
        const click = async (node) => (phone ? tapAt : pressAt)(page, await middleOf(page, node));
        for (const id of ["one", "two", "three"]) {
          await page.until(`${id} is open`, `${OPENED} === "${id}"`);
          await click(`${part(id, "options")}.querySelector("input").closest(".option")`);
          await page.until("it is prepared", `${cardOf(id)}.prepared`);
          if (id !== "three") await click(part(id, "next"));
        }
        await click(`byId("send-all")`);
        await atEnd(page);
        assert.deepEqual(await page.get(ATTENDED), isEnd, `phone: ${phone}`);
        assert.equal(await page.get(SEND), "3 answers sent");
        assert.equal(await page.get(`(({ top, bottom }) => top >= 0 && bottom <= innerHeight)(byId("nothing").getBoundingClientRect())`), true, "it is out of sight");
        for (const id of ["one", "two", "three"]) assert.equal((await answerTo(id)).choice, "a");
        // Neither the next reading of the board nor a new load opens one that was answered.
        await sendAnswer("one", { choice: "b" });
        await page.until("the page knows it", `${cardOf("one")}.answer.choice === "b"`);
        assert.deepEqual(await page.get(ATTENDED), isEnd);
        await comeBack(page);
        assert.equal(await page.get(OPENED), null);
        await page.load();
        await atEnd(page);

        // It is in the list, opens there, and goes once more.
        await click(part("two", "head"));
        await page.until("it is open", `${OPENED} === "two"`);
        assert.deepEqual(await page.get(`[${NOTHING}, ${cardOf("two")}.held.choice]`), ["", "a"]);
        await readAnew(page);
        assert.equal(await page.get(OPENED), "two", "it doesn't stay open");
        await click(`${part("two", "options")}.querySelectorAll("input")[1].closest(".option")`);
        await click(`byId("send-all")`);
        await atEnd(page);
        assert.equal((await answerTo("two")).choice, "b");
        // The archive and back, and one that comes in.
        await page.get(`location.hash = "#archive"`);
        await page.until("the archive shows", "place().archive");
        await page.get("history.back()");
        await atEnd(page);
        assert.equal(await page.get(OPENED), null);
        await push("four");
        await page.until("the new one is open", `${OPENED} === "four"`);
      }
      return last;
    },

    async "sending by itself ends at the same place, but not under the owner's hands, in the archive or over a picture"() {
      const page = await boardOf([["one"], ["two"]], { autoSend: 60 });
      await press(page, "by-itself");
      const sent = async (id, choice) => page.until(`${id} went`, `${cardOf(id)}.answer?.choice === "${choice}" && !busy`);
      const leave = () => away(page, 90);
      // The owner has written last, so the caret is still in it.
      await prepare(page, "one", "a", "Some words");
      await leave();
      await sent("one", "a");
      assert.equal(await page.get(OPENED), "one", "it leads to another ask, by itself");
      await prepare(page, "two", "a", "Some more");
      await leave();
      await atEnd(page);
      assert.deepEqual(await page.get(ATTENDED), isEnd);

      // The caret is in another ask's note.
      await page.get(`${cardOf("one")}.pick("b")`);
      await go(page, "two");
      await page.get(`${part("two", "note")}.focus()`);
      await leave();
      await sent("one", "b");
      assert.equal(await page.get(`document.activeElement === ${part("two", "note")}`), true, "the owner was about to write there");

      await page.get(`${cardOf("one")}.pick("a"); location.hash = "#archive"`);
      await page.until("the archive shows", "place().archive");
      await leave();
      await sent("one", "a");
      assert.deepEqual(await page.get("[place().archive, opened.ask.id]"), [true, "two"]);

      await push("files", { files: [{ name: "a.png", url: await board("blob", { type: "image/png", bytes: [...png(300, 200, [0, 0, 200])] }) }] });
      await page.until("it is there", `Boolean(${cardOf("files")})`);
      await go(page, "files");
      await page.get(`opened.pick("a")`);
      await sendAll(page);
      await atEnd(page);
      await go(page, "files");
      await page.until("its picture shows", `opened.gallery?.can.includes("full")`);
      await page.get(`opened.gallery.press("KeyF")`);
      await page.until("it is full", "Boolean(fullStage())");
      await page.get(`${cardOf("one")}.pick("b")`);
      await leave();
      await sent("one", "b");
      assert.deepEqual(await page.get("[opened?.ask.id, Boolean(fullStage())]"), ["files", true]);
      await page.press("Escape");
      await page.until("it is closed", "!fullStage() && !history.state?.full");

      // One that was put off still needs the owner, and by itself the page doesn't go there.
      await sendAnswer("two", { choice: "later" });
      await page.until("the page knows it", `${cardOf("two")}.postponed`);
      await page.get(`opened.pick("b")`);
      await leave();
      await sent("files", "b");
      assert.deepEqual(await page.get(`[${OPENED}, ${NOTHING}]`), ["files", ""]);
      return page;
    },

    async "a refused or lost answer and an ask that was put off keep the owner at what still needs them"() {
      const page = await boardOf([["one"], ["two"], ["three"]]);
      const all = ["one", "two", "three"];
      for (const id of all) await page.get(`${cardOf(id)}.pick("a")`);
      await go(page, "three");
      // The connection is cut: nobody knows, and the open one stays.
      await page.intercept("*/api/answers", () => "lost");
      await sendAll(page);
      await page.until("no reply came", `outcome !== null && !busy`);
      assert.deepEqual(await page.get(`[${OPENED}, ${NOTHING}]`), ["three", ""]);
      await page.intercept("*/api/answers", () => BUSY);
      await page.until("the button is there again", `${SEND} === "Send 3 answers"`);
      await sendAll(page);
      await page.until("it is refused", `!busy && ${cardOf("three")}.told === "answer"`);
      assert.deepEqual(await page.get(`[${OPENED}, ${NOTHING}]`), ["three", ""]);

      // One of them is refused, and it isn't the open one: "Send" leads to it.
      await page.intercept("*/api/answers", () => null);
      await board("withdraw", { id: "one" });
      await page.get(`${cardOf("two")}.takeBack()`);
      await sendAnswer("two", { choice: "later" });
      await page.until("the page knows both", `${cardOf("one")}.closed && ${cardOf("two")}.postponed`);
      await sendAll(page);
      await page.until("the refused one is open", `${OPENED} === "one"`);
      assert.match(await page.get("opened.part.unsent.textContent"), /Keep/);
      assert.equal((await answerTo("three")).choice, "a");

      // What was put off comes after that.
      await page.get("opened.dismiss()");
      await go(page, "three");
      await page.get(`opened.pick("b")`);
      await sendAll(page);
      await page.until("the one that was put off is open", `${OPENED} === "two"`);
      assert.equal(await page.get(NOTHING), "");
      // Put off once more it stays: nothing else is left.
      await page.get(`${part("two", "later")}.click()`);
      await seconds(0.4);
      assert.equal(await page.get(OPENED), "two");
      await page.get(`opened.pick("a")`);
      await sendAll(page);
      await atEnd(page);
      return page;
    },

    async "a question that was sent back as the last one ends the sitting too, unless something is still to be sent"() {
      const page = await boardOf([["one"], ["two"]]);
      await page.get(`${cardOf("one")}.pick("a")`);
      await go(page, "two");
      await page.get(`${part("two", "explain")}.click()`);
      await page.until("it is sent back", `${cardOf("two")}.isSentBack`);
      assert.deepEqual(await page.get(`[${OPENED}, ${NOTHING}]`), ["two", ""], "it leaves what is prepared");
      await sendAll(page);
      await atEnd(page);
      await go(page, "one");
      await page.get(`${part("one", "explain")}.click()`);
      await page.until("it is sent back", `${cardOf("one")}.isSentBack`);
      await atEnd(page);
      assert.deepEqual(await page.get(ATTENDED), isEnd);
      return page;
    },

    async "what the owner does while an answer is on its way, and a request that failed on an answered ask, end no sitting"() {
      const page = await boardOf([["one"], ["two"]]);
      await page.get(`${cardOf("two")}.pick("a")`);
      await go(page, "two");
      await sendAll(page);
      await page.until("the other one is open", `${OPENED} === "one"`);
      let release;
      const held = new Promise((done) => (release = done));
      await page.intercept("*/api/answers", () => held.then(() => null));
      await page.get(`opened.pick("a")`);
      await sendAll(page);
      await page.until("it is on its way", `busy === "sending"`);
      await go(page, "two");
      release();
      await page.until("it is sent", `${SEND} === "1 answer sent"`);
      await seconds(0.2);
      assert.deepEqual(await page.get(`[${OPENED}, document.activeElement === ${part("two", "heading")}]`), ["two", true], "the ask closes under the owner's hands");

      // Nothing is prepared in it, and still the question didn't go back.
      await page.intercept("*/answer", () => BUSY);
      await page.get(`${part("two", "explain")}.click()`);
      await page.until("it is refused", `${cardOf("two")}.told === "answer"`);
      await page.get(`${cardOf("one")}.pick("b")`);
      await sendAll(page);
      await page.until("the other one went", `${cardOf("one")}.answer.choice === "b"`);
      await seconds(0.2);
      assert.deepEqual(await page.get(`[${OPENED}, ${NOTHING}, opened.part.problem.textContent !== ""]`), ["two", "", true]);

      // Once the last that waits is removed, no answered one takes its place.
      await push("three");
      await page.until("it is there", `Boolean(${cardOf("three")})`);
      await page.get(`${cardOf("two")}.tell("")`);
      await go(page, "three");
      for (let n = 0; n < 2; n++) await page.get(`${part("three", "remove")}.click()`);
      await atEnd(page);
      return page;
    },

    async "in one project the place after the last answer leads on to the next one, and in a role it names that"() {
      const page = await boardOf([["one"], ["cafe:one"], ["cafe:two"]]);
      await page.get("goProject('')");
      await page.get(`opened.pick("a")`);
      await sendAll(page);
      await atEnd(page);
      assert.match(await page.get(NOTHING), /Nothing waits for you in this project right now/);
      await page.get(`byId("nothing-next").click()`);
      assert.equal(await page.get(OPENED), "cafe:one");
      for (const id of ["cafe:one", "cafe:two"]) await page.get(`${cardOf(id)}.pick("a")`);
      await sendAll(page);
      await atEnd(page);
      assert.equal(await page.get(`byId("nothing-next").hidden`), true, "it leads to a project where nothing waits");
      // Neither the archive nor all projects together open one that was answered.
      await page.get(`goTo(archiveHome()); goTo("")`);
      assert.equal(await page.get(OPENED), null);
      await page.get("goProject(null)");
      assert.equal(await page.get(NOTHING), EMPTY);

      const roles = await boardOf([["one"], ["two", { role: "design" }]]);
      await roles.get(`showOnly("design"); opened.pick("a")`);
      await sendAll(roles);
      await atEnd(roles);
      assert.equal(await roles.get(NOTHING), "There is no open ask from design.");
      await roles.get(`showOnly("")`);
      assert.equal(await roles.get(OPENED), "one");
      await page.close();
      return roles;
    },
  };
}
