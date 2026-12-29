// A sitting of several asks (#244): the way on after a choice, and the place after the last answer. `check.mjs` runs these
// with its own helpers. The keys of it are in keys.mjs.

import assert from "node:assert/strict";
import { png } from "./media.mjs";
import { cardOf, part, pressAt, tapAt } from "./templates.mjs";

const OPENED = "(opened?.ask.id ?? null)";
/** What the place without an open ask says, or nothing while it doesn't show. */
const NOTHING = `(byId("nothing").offsetParent ? byId("nothing").innerText.replace(/\\s+/g, " ") : "")`;
const EMPTY = "There is no open ask A new one comes in here by itself";
const ANSWERED = "You have answered everything A new ask comes in here by itself";
const BUSY = { status: 503, body: `{"code":"busy"}` };

export function sittingChecks({ board, browser, push, openTab, fresh, prepare, sendAll, sendAnswer, answerTo, seconds, away, press, size, comeBack, visit, SEND }) {
  const go = (page, id) => page.get(`goToCard(${cardOf(id)})`);
  const ATTENDED = `[${NOTHING}, ${OPENED}, document.activeElement.id, location.hash]`;
  const isEnd = [ANSWERED, null, "nothing", ""];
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

        // It is at the bottom of the list, opens there, and goes once more.
        await click("QUIET.sent.fold");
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

      // One that still needs the owner keeps the page there, and by itself it doesn't go to it.
      await sendAnswer("two", { choice: "later" }, { byProgram: true });
      await page.until("the page knows it", `${cardOf("two")}.isByProgram`);
      await page.get(`opened.pick("b")`);
      await leave();
      await sent("files", "b");
      assert.deepEqual(await page.get(`[${OPENED}, ${NOTHING}]`), ["files", ""]);
      return page;
    },

    async "a refused or lost answer keeps the owner at what still needs them, and what they have put off doesn't"() {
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

      // What was put off waits for the owner, who finds the way to it.
      await page.get("opened.dismiss()");
      const LATER = `(byId("nothing-later").offsetParent ? byId("nothing-later").innerText : "")`;
      await go(page, "three");
      await page.get(`opened.pick("b")`);
      await sendAll(page);
      await atEnd(page);
      assert.deepEqual(await page.get(`[${LATER}, document.activeElement.id, byId("nothing-text").innerText]`), ["1 for later", "nothing", "There is no open ask"]);
      await page.load();
      await atEnd(page);
      assert.equal(await page.get(LATER), "1 for later");
      await page.get(`byId("nothing-later").focus(); byId("nothing-later").click()`);
      assert.deepEqual(await page.get(`[${OPENED}, document.activeElement === opened.part.heading]`), ["two", true]);
      // Loaded again there it stays, and put off once more it lets go, also once its text has changed.
      await page.reload();
      await page.until("its address names it", `${OPENED} === "two"`);
      await page.get(`${part("two", "note")}.focus()`);
      await page.type("In spring");
      await page.get(`${part("two", "later")}.focus(); ${part("two", "later")}.click()`);
      await atEnd(page);
      await push("two", { question: "Another question?" });
      await page.until("it has changed", `${cardOf("two")}.ask.question === "Another question?"`);
      assert.deepEqual(await page.get(`[${OPENED}, ${LATER}]`), [null, "1 for later"]);
      // On another device: with a line, as for an answer from there.
      await push("four");
      await page.until("it is open", `${OPENED} === "four"`);
      await sendAnswer("four", { choice: "later" });
      await atEnd(page);
      assert.deepEqual(await page.get(`[${LATER}, byId("led").innerText]`), ["2 for later", "Title four: Put off until later."]);
      // One that the owner has opened again, and answers elsewhere.
      await go(page, "four");
      await sendAnswer("four", { choice: "b" });
      await atEnd(page);
      assert.equal(await page.get(`byId("led").innerText`), "Title four: Answered elsewhere");
      await sendAnswer("four", { choice: "later" });
      await page.until("it is put off again", `${cardOf("four")}.postponed`);
      // Something begun in one of them still needs the owner.
      await push("five");
      await page.until("it is open", `${OPENED} === "five"`);
      await page.get(`${cardOf("four")}.pick("a")`);
      await page.get(`${part("five", "later")}.focus(); ${part("five", "later")}.click()`);
      await page.until("it is put off", `${cardOf("five")}.postponed`);
      await seconds(0.2);
      assert.equal(await page.get(OPENED), "five", "it leaves what is prepared");
      for (const id of ["two", "five"]) await page.get(`${cardOf(id)}.pick("a")`);
      await page.get(`${cardOf("two")}.keep()`);
      await sendAll(page);
      await atEnd(page);
      assert.equal(await page.get(LATER), "");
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
      assert.deepEqual(await page.get(ATTENDED), [EMPTY, null, "nothing", ""]);
      return page;
    },

    async "what the owner does while an answer is on its way, and a request that failed on an answered ask, end no sitting"() {
      const page = await boardOf([["one"], ["two"]]);
      /** The reply to these calls comes once this is called. */
      const holdUp = async (calls) => {
        let release;
        const held = new Promise((done) => (release = done));
        await page.intercept(calls, () => held.then(() => null));
        return release;
      };
      await page.get(`${cardOf("two")}.pick("a")`);
      await go(page, "two");
      await sendAll(page);
      await page.until("the other one is open", `${OPENED} === "one"`);
      let release = await holdUp("*/api/answers");
      await page.get(`opened.pick("a")`);
      await sendAll(page);
      await page.until("it is on its way", `busy === "sending"`);
      await go(page, "two");
      release();
      await page.until("it is sent", `${SEND} === "1 answer sent"`);
      await seconds(0.2);
      assert.deepEqual(await page.get(`[${OPENED}, document.activeElement === ${part("two", "heading")}]`), ["two", true], "the ask closes under the owner's hands");

      // The same after a question that was sent back as the last one.
      release = await holdUp("*/answer");
      await page.get(`${part("two", "explain")}.click()`);
      await page.until("it is on its way", `${cardOf("two")}.sending === "answer"`);
      await go(page, "one");
      await page.get("document.activeElement.blur()");
      release();
      await page.until("it is sent back", `${cardOf("two")}.isSentBack`);
      await seconds(0.2);
      assert.equal(await page.get(OPENED), "one");

      // And while another one waits: the owner looks at what is on its way too.
      await push("four");
      await page.until("it is there", `Boolean(${cardOf("four")})`);
      release = await holdUp("*/api/answers");
      await page.get(`${cardOf("one")}.pick("b"); ${cardOf("two")}.pick("b")`);
      await sendAll(page);
      await page.until("both are on their way", `busy === "sending"`);
      await go(page, "two");
      release();
      await page.until("they are sent", `${SEND} === "2 answers sent"`);
      await seconds(0.2);
      assert.equal(await page.get(OPENED), "two", "it leads on from where the owner has just gone");
      await board("withdraw", { id: "four" });
      await page.until("it has ended", `!${cardOf("four")} || ${cardOf("four")}.closed`);

      // Nothing is prepared in it, and still the question didn't go back.
      await page.intercept("*/answer", () => BUSY);
      await page.get(`${part("two", "explain")}.click()`);
      await page.until("it is refused", `${cardOf("two")}.told === "answer"`);
      await page.get(`${cardOf("one")}.pick("a")`);
      await sendAll(page);
      await page.until("the other one went", `${cardOf("one")}.answer.choice === "a"`);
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

    async "an ask that ends by itself while it is open gives way to the next one, and a line says what happened"() {
      const page = await boardOf([["one"], ["two"], ["three"], ["four"]]);
      const LED = `(byId("led").offsetParent ? byId("led").innerText : "")`;
      const HEADED = `document.activeElement === opened?.part.heading`;
      await board("withdraw", { id: "one" });
      await page.until("the next one is open", `${OPENED} === "two"`);
      assert.deepEqual(await page.get(`[${LED}, ${HEADED}, location.hash]`), ["Title one: Withdrawn by the agent just now", true, "#two"]);
      assert.match(await page.get(`document.getElementById("announcer").textContent`), /^Title one: Withdrawn by the agent/);
      // A press on its way was for the ask before.
      await page.get("ledAt = performance.now() + 60_000; 0");
      await pressAt(page, await middleOf(page, `opened.root.querySelector(".option")`));
      assert.equal(await page.get("opened.held.choice"), null, "it marks an ask that nobody has read");
      await page.get("ledAt = -Infinity; 0");
      // With the keyboard on its row the list keeps it, and the row stays under it.
      const rows = `[...document.querySelectorAll("#list .item")].map((row) => row.getBoundingClientRect().top)`;
      await push("row");
      await page.until("it is there", `Boolean(${cardOf("row")})`);
      await go(page, "row");
      await page.get(`${part("row", "head")}.focus()`);
      const before = await page.get(rows);
      await board("withdraw", { id: "row" });
      await page.until("the next one is open", `${OPENED} === "two"`);
      assert.deepEqual(await page.get(`[document.activeElement === ${part("row", "head")}, ${rows}.length]`), [true, before.length], "the list loses the keyboard");
      await page.get("opened.part.heading.focus()");
      // The newer one, and not the next in the list.
      await push("newer", { replaces: "two" });
      await page.until("the newer one is open", `${OPENED} === "newer"`);
      assert.equal(await page.get(LED), "Title two: Replaced by the agent just now");
      // Answered on another device, and by the way it goes there.
      await sendAnswer("newer", { choice: "a" });
      await page.until("the next one is open", `${OPENED} === "three"`);
      assert.equal(await page.get(LED), "Title newer: Answered elsewhere");
      await page.get(`document.querySelector("#led a").click()`);
      await page.until("it is open", `${OPENED} === "newer"`);
      assert.equal(await page.get(LED), "", "it stays though the owner has gone on");

      // The owner has opened an answered one, and it is settled then.
      await board("settle", { id: "newer" });
      await page.until("the next one is open", `${OPENED} === "three"`);
      await page.get(`document.querySelector("#led a").click()`);
      await page.until("the archive has it", `place().id === "newer"`);
      assert.equal(await page.get(LED), "");
      await page.get("history.back()");
      await page.until("it is back", "!place().archive");
      await go(page, "three");

      // Something chosen and not sent stays.
      await page.get(`opened.pick("a")`);
      await board("withdraw", { id: "three" });
      await page.until("it has ended", `${cardOf("three")}.closed`);
      await readAnew(page);
      assert.deepEqual(await page.get(`[${OPENED}, opened.part.unsent.textContent, ${LED}]`), ["three", "Keep", "Title newer: Taken on by the agent just now"]);
      await page.get("opened.dismiss()");
      await page.until("the next one is open", `${OPENED} === "four"`);
      await board("withdraw", { id: "four" });
      await atEnd(page);
      assert.deepEqual(await page.get(`[${LED}, document.activeElement.id]`), ["Title four: Withdrawn by the agent just now", "nothing"]);

      // By its link an ask that has ended shows itself.
      await push("five");
      const link = await openTab({ beside: page });
      link.url = `${await page.get("location.origin")}/#four`;
      await link.load();
      await link.until("the archive has it", `place().id === "four" && document.getElementById("archive-title").textContent.includes("Title four")`);
      await readAnew(link);
      assert.equal(await link.get("place().id"), "four");
      return page;
    },

    async "an ask that ends waits for the owner who is in its note, a template, a picture or the archive, but not for one who is away"() {
      const page = await boardOf([["one"], ["two"], ["three"]]);
      await push("shown", { files: [{ name: "a.png", url: await board("blob", { type: "image/png", bytes: [...png(300, 200, [0, 0, 200])] }) }] });
      await page.until("it is there", `Boolean(${cardOf("shown")})`);
      const ended = (id) => page.until("it has ended", `${cardOf(id)}?.closed`);
      await page.get("opened.part.note.focus()");
      assert.equal(await page.get("document.hasFocus()"), true);
      await board("withdraw", { id: "one" });
      await ended("one");
      assert.equal(await page.get(OPENED), "one");
      await readAnew(page);
      await page.until("then it leads on", `${OPENED} === "two"`);
      await page.get(`location.hash = "#archive"`);
      await page.until("the archive shows", "place().archive");
      await board("withdraw", { id: "two" });
      await ended("two");
      assert.equal(await page.get("place().archive"), true);
      await page.get(`location.hash = ""`);
      await page.until("the next one is open", `${OPENED} === "three"`);

      await go(page, "shown");
      await page.until("its picture shows", `opened.gallery?.can.includes("full")`);
      await page.get(`opened.gallery.press("KeyF")`);
      await page.until("it is full", "Boolean(fullStage())");
      await board("withdraw", { id: "shown" });
      await ended("shown");
      assert.deepEqual(await page.get("[opened.ask.id, Boolean(fullStage())]"), ["shown", true]);
      await page.press("Escape");
      await page.until("it is closed", "!fullStage() && !history.state?.full");
      await readAnew(page);
      await page.until("then it leads on", `${OPENED} === "three"`);

      await push("table", { template: "table", data: { head: ["", "Weeks"], rows: [["Keep", 1], ["Remove", 0]], options: ["a", "b"] } });
      await page.until("it is there", `Boolean(${cardOf("table")})`);
      await go(page, "table");
      await page.until("the template runs", "opened.stage?.ready === true");
      await page.get("opened.stage.frame.focus()");
      await board("withdraw", { id: "table" });
      await ended("table");
      assert.equal(await page.get(OPENED), "table");
      await page.get("opened.part.heading.focus()");
      await readAnew(page);
      await page.until("then it leads on", `${OPENED} === "three"`);

      // An answer from here whose reply was lost, and which the board has: no news for the owner.
      await push("four");
      await page.until("it is there", `Boolean(${cardOf("four")})`);
      await go(page, "four");
      await page.get(`opened.pick("a")`);
      await page.intercept("*/api/answers", async () => {
        await sendAnswer("four", { choice: "a" });
        return "lost";
      });
      await sendAll(page);
      await page.until("it leads on", `${OPENED} === "three"`);
      assert.equal(await page.get(`byId("led").hidden`), true);

      // Away, a caret in the note holds nothing up.
      await page.get(`document.hasFocus = () => false; opened.part.note.focus()`);
      await board("withdraw", { id: "three" });
      await atEnd(page);
      return page;
    },

    async "an ask that has ended: what the owner does at that moment counts for no other, and nothing of it stays behind"() {
      const TABLE = { template: "table", data: { head: ["", "Weeks"], rows: [["Keep", 1], ["Remove", 0]], options: ["a", "b"] } };
      const page = await boardOf([["one"], ["table", TABLE], ["three"], ["four", TABLE], ["five"]]);
      const ended = (id) => page.until("it has ended", `${cardOf(id)}?.closed`);
      const key = async (code, number) => {
        for (const type of ["rawKeyDown", "keyUp"]) await page.send("Input.dispatchKeyEvent", { type, code, key: code, windowsVirtualKeyCode: number });
        await seconds(0.1);
      };
      // What was only taken back holds no ask that is closed: it can't be put back there.
      await page.get(`opened.pick("a"); opened.takeBack()`);
      await board("withdraw", { id: "one" });
      await page.until("the next one is open", `${OPENED} === "table" && opened.stage?.ready === true`);
      const held = `${cardOf("table")}.held.choice`;
      const soon = () => page.get("ledAt = performance.now() + 60_000; 0");
      const press = async () => {
        const [frame, spot] = [await page.get(`(({ x, y }) => ({ x, y }))(opened.stage.frame.getBoundingClientRect())`), await (await browser.frameIn(page, "table")).get(`(({ x, y }) => ({ x: x + 9, y: y + 9 }))(document.querySelector("table button").getBoundingClientRect())`)];
        await pressAt(page, { x: frame.x + spot.x, y: frame.y + spot.y });
        await seconds(0.3);
      };
      await soon();
      await key("Digit2", 50);
      await press();
      assert.equal(await page.get(held), null, "a key or a press in the template marks an ask that nobody has read");
      await page.get("ledAt = -Infinity; 0");
      await press();
      assert.equal(await page.get(held), "a");
      await soon();
      await page.get("opened.part.heading.focus()");
      await key("Backspace", 8);
      assert.equal(await page.get(held), "a", "a Backspace takes back what was marked there");

      // The time in the line goes on, and the keyboard stays at its link.
      await page.get(`document.querySelector("#led a").focus(); ledFrom.ask.withdrawnAt = new Date(Date.now() + clockAhead - 180_000).toISOString(); showLed()`);
      assert.deepEqual(await page.get(`[byId("led").innerText, document.activeElement.parentElement.id]`), ["Title one: Withdrawn by the agent 3 min ago", "led"]);

      // Of two looks between two readings the second is the owner's own.
      await go(page, "three");
      await page.get("opened.part.note.focus()");
      await board("withdraw", { id: "three" });
      await ended("three");
      await go(page, "four");
      await go(page, "three");
      await readAnew(page);
      assert.equal(await page.get(OPENED), "three", "it leads away from an ended ask that the owner has opened");

      // Answered elsewhere while the caret is in its note, and then from here, before the board is read again.
      await push("six");
      await page.until("it is there", `Boolean(${cardOf("six")})`);
      await go(page, "six");
      await page.get("opened.part.note.focus()");
      await sendAnswer("six", { choice: "b" });
      await page.until("the page waits", "over === opened");
      await page.type("From here");
      await page.intercept("*/api/answers", () => BUSY);
      await sendAll(page);
      await page.until("it is refused", `!busy && ${cardOf("six")}.told === "answer"`);
      assert.deepEqual(await page.get(`[${OPENED}, byId("led").hidden]`), ["six", true], "it leads away from an answer that didn't go");
      await page.intercept("*/api/answers", () => null);
      await page.get("opened.takeBack(); opened.tell('')");

      // Back from another tab, with the focus where it was, in the template.
      await go(page, "four");
      await page.until("the template runs", "opened.stage?.ready === true");
      await page.get("opened.stage.frame.focus()");
      await visit(page, true);
      await board("withdraw", { id: "four" });
      await visit(page, false);
      await page.until("the next one is open", `${OPENED} === "five"`);
      assert.match(await page.get(`byId("led").innerText`), /^Title four: Withdrawn/);

      // The other one is on its way: the page doesn't go there.
      let release;
      const reply = new Promise((done) => (release = done));
      await page.intercept("*/api/answers", () => reply.then(() => null));
      await page.get("document.activeElement.blur()");
      await sendAll(page);
      await page.until("it is on its way", `busy === "sending"`);
      await board("withdraw", { id: "five" });
      await atEnd(page);
      release();
      await page.until("it is sent", `${cardOf("table")}.answered`);
      await seconds(0.2);
      assert.equal(await page.get(OPENED), null);

      await page.get(`byId("sign-out").click()`);
      await page.until("the form shows", `byId("door").offsetParent !== null`);
      assert.deepEqual(await page.get(`[byId("led").textContent, ledFrom]`), ["", null], "the title stays on the page after the sign-out");
      return page;
    },

    async "what was put off opens only when the owner goes to it, not with a role, a project or an ask that ends"() {
      const page = await boardOf([["one"], ["two", { role: "design" }], ["three", { role: "design" }]]);
      const LATER = `(byId("nothing-later").offsetParent ? byId("nothing-later").innerText : "")`;
      for (const id of ["two", "three"]) await sendAnswer(id, { choice: "later" });
      await page.until("they are put off", `${cardOf("two")}.postponed && ${cardOf("three")}.postponed`);
      await page.get(`document.querySelector('#roles [data-role="design"]').click()`);
      assert.deepEqual(await page.get(`[${OPENED}, ${LATER}]`), [null, "2 for later"], "a role opens one that was put off");
      await page.get(`document.querySelector('#roles [data-role="design"]').click()`);
      assert.equal(await page.get(OPENED), "one");
      // What is chosen in another role stays in the list, and the page doesn't go back to it by itself.
      await page.get(`opened.pick("a")`);
      await page.get(`document.querySelector('#roles [data-role="design"]').click()`);
      await readAnew(page);
      assert.deepEqual(await page.get(`[${OPENED}, ${SEND}, ${part("one", "head")}.checkVisibility()]`), [null, "Send 1 answer", true]);
      await page.get(`document.querySelector('#roles [data-role="design"]').click()`);
      await page.get("opened.takeBack()");
      // One of them is open, and ends.
      await go(page, "two");
      await board("withdraw", { id: "two" });
      await page.until("the one that waits is open", `${OPENED} === "one"`);
      await board("withdraw", { id: "one" });
      await atEnd(page);
      assert.equal(await page.get(LATER), "1 for later");

      // The owner has left a project at one of them.
      await push("cafe:six");
      await page.until("a second project is there", `isShared && ${OPENED} === "cafe:six"`);
      await go(page, "three");
      for (const [key, there] of [["cafe", "cafe:six"], ["", null]]) {
        await page.get(`goProject(${JSON.stringify(key)})`);
        assert.equal(await page.get(OPENED), there, `project "${key}"`);
      }
      assert.equal(await page.get(LATER), "1 for later");
      return page;
    },

    async "an ask that ends while the keyboard is in a long list moves nothing there"() {
      const page = await boardOf(Array.from({ length: 30 }, (_, i) => [`n${i}`]));
      assert.equal(await page.get("list.scrollHeight > list.clientHeight"), true, "the list doesn't scroll");
      // To one that comes in at the end, and from there to one at the start, each out of sight.
      for (const [id, end, there] of [["n0", () => push("newer", { replaces: "n0" }), "newer"], ["newer", () => board("withdraw", { id: "newer" }), "n1"]]) {
        const place = `[document.activeElement === ${part(id, "head")}, list.scrollTop, Math.round(${part(id, "head")}.getBoundingClientRect().top)]`;
        await page.get(`${part(id, "head")}.focus()`);
        const before = await page.get(place);
        await end();
        await page.until("the next one is open", `${OPENED} === "${there}"`);
        await seconds(0.2);
        assert.deepEqual(await page.get(place), before, id);
      }
      return page;
    },

    async "a new ask opens by itself where none was, however the owner got there, and only within the filter"() {
      const page = await boardOf([["one"]]);
      await page.get(`opened.pick("a")`);
      await sendAll(page);
      await atEnd(page);
      // Of two at once the first in the list, also when the page was in the background.
      await visit(page, true);
      await push("two");
      await push("three");
      await visit(page, false);
      await page.until("the first one is open", `${OPENED} === "two"`);
      for (const id of ["three", "two"]) await board("withdraw", { id });
      await atEnd(page);
      await push("four");
      await page.until("it is open", `${OPENED} === "four"`);
      assert.match(await page.get(`byId("led").innerText`), /^Title two: /, "what has ended before is said no more");
      await page.get(`opened.pick("a")`);
      await sendAll(page);
      await atEnd(page);
      // Also one that comes back out of the archive.
      await board("settle", { id: "one" });
      await page.until("it has ended", `!${cardOf("one")} || ${cardOf("one")}.closed`);
      await page.get(`goTo(archiveAddress("one")); document.getElementById("archive-reopen").click(); document.getElementById("question-yes").click()`);
      await page.until("it is open", `${OPENED} === "one" && !place().archive`);
      await page.get(`${part("one", "again")}.click()`);
      await sendAll(page);
      await atEnd(page);

      // One of another project doesn't pull the owner there.
      await push("cafe:one");
      await page.until("it is open", `${OPENED} === "cafe:one"`);
      await page.get(`goProject("")`);
      await atEnd(page);
      await push("cafe:two");
      await page.until("the button counts it", `byId("nothing-next").innerText.includes("2")`);
      assert.equal(await page.get(OPENED), null);
      await push("five");
      await page.until("one of its own opens", `${OPENED} === "five"`);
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
      assert.equal(await page.get(NOTHING), ANSWERED);

      const roles = await boardOf([["one"], ["two", { role: "design" }]]);
      await roles.get(`showOnly("design"); opened.pick("a")`);
      await sendAll(roles);
      await atEnd(roles);
      assert.equal(await roles.get(NOTHING), "There is no open ask from design A new one comes in here by itself");
      await roles.get(`showOnly("")`);
      assert.equal(await roles.get(OPENED), "one");
      await page.close();
      return roles;
    },
  };
}
