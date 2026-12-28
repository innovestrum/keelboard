// The picture where no ask is open (#252). `check.mjs` runs these with its own helpers.

import assert from "node:assert/strict";
import { cardOf } from "./templates.mjs";

/** The words of the place, as the owner sees them once they are there. */
const WORDS = `["nothing-text", "nothing-more"].map((id) => byId(id).textContent)`;
const SHOWN = `["nothing-text", "nothing-more"].map((id) => getComputedStyle(byId(id)).opacity)`;
const ANSWERED = ["You have answered everything", "A new ask comes in here by itself"];
const EMPTY = ["There is no open ask", "A new one comes in here by itself"];
const PICTURE = `byId("nothing-picture").innerHTML`;
/** Which drawings were played, and how many frames there were, from the start of the page on. */
const COUNTED = `
  const counted = { begun: [], frames: 0 };
  document.addEventListener("DOMContentLoaded", () => {
    const { draw, play } = calm;
    calm.draw = function (t) { counted.frames++; counted.lastTime = t; return draw.call(this, t); };
    calm.play = function () { play.call(this); counted.begun.push(this.name); };
  });`;
const REDUCED = { features: [{ name: "prefers-reduced-motion", value: "reduce" }] };

export function calmChecks({ board, push, openTab, fresh, settled, sendAll, sendAnswer, seconds, size, comeBack }) {
  async function boardOf(ids, { tab, before = "", ...fields } = {}) {
    await fresh(fields);
    for (const id of ids) await push(id);
    const page = await openTab(tab);
    await page.before(COUNTED + before);
    await page.load();
    await page.until("the board is there", "started");
    return page;
  }
  const answer = async (page) => {
    await page.get(`opened.pick("a")`);
    await sendAll(page);
    await page.until("no ask is open", `opened === null && !byId("nothing").hidden`);
  };
  const atRest = (page) => page.until("it has come to its end", "calm.frame === null");
  /** It is the last frame of the drawing that was chosen, and the words are there. */
  async function isStill(page, why) {
    const before = await page.get(PICTURE);
    assert.deepEqual(await page.get(`[calm.frame, ${SHOWN}]`), [null, ["1", "1"]], why);
    await page.get("calm.draw(1)");
    assert.equal(await page.get(PICTURE), before, why);
  }

  return {
    async "calm: after the last answer a picture plays once, and an update of the board leaves it alone"() {
      const page = await boardOf(["one"]);
      assert.deepEqual(await page.get("[counted.frames, calm.name]"), [0, null], "it is drawn with an ask open");
      await answer(page);
      assert.deepEqual(await page.get(WORDS), ANSWERED);
      // A screen reader has the words before the owner sees them.
      const heard = (await page.spoken()).map(({ name }) => name);
      assert.ok(ANSWERED.every((words) => heard.includes(words)), "a screen reader doesn't get the words");
      await atRest(page);
      await isStill(page);
      const [begun, frames, last] = await page.get("[counted.begun.length, counted.frames, counted.lastTime]");
      assert.equal(begun, 1);
      assert.ok(frames > 10 && last === 1, `${frames} frames, the last at ${last}`);
      const picture = await page.get(PICTURE);
      assert.doesNotMatch(picture, /NaN|undefined|Infinity/);
      // The agent settles it, the board is read again, and the owner is away for a moment.
      await board("settle", { id: "one" });
      await comeBack(page);
      await page.get("readAgain()");
      await page.until("the board was read", "cursor !== null");
      // Into the archive and back.
      await page.get(`goTo(archiveHome()); goTo("")`);
      await page.until("the place shows again", `!byId("nothing").hidden`);
      await seconds(0.2);
      assert.deepEqual(await page.get(`[counted.begun.length, calm.frame, ${PICTURE}, ${WORDS}]`), [1, null, picture, ANSWERED]);
      return page;
    },

    async "calm: a page that is loaded with nothing open plays it too, and says that no ask is open"() {
      const page = await boardOf([]);
      assert.deepEqual(await page.get(WORDS), EMPTY);
      await atRest(page);
      assert.equal(await page.get("counted.begun.length"), 1);
      await isStill(page);
      await page.get("readAgain()");
      await seconds(0.3);
      assert.equal(await page.get("counted.begun.length"), 1);
      return page;
    },

    async "calm: never the same picture twice in a row, over a new load and without storage too"() {
      const page = await boardOf([]);
      const inTurn = (names, why) => {
        assert.ok(names.every((name, i) => name !== names[i - 1]), `${why}: ${names}`);
        assert.equal(new Set(names).size, 3, `${why}: ${names}`);
      };
      const names = [];
      for (let n = 0; n < 12; n++) {
        names.push(await page.get("calm.name"));
        await page.reload();
        await page.until("it plays", "calm.name !== null");
      }
      // With one of two others each time, not all three come in 12 loads once in 1024 runs.
      assert.ok(names.every((name, i) => name !== names[i - 1]), `over loads: ${names}`);
      inTurn(await page.get("Array.from({ length: 200 }, () => (calm.play(), calm.name))"), "in one tab");
      await page.get(`for (const name of ["getItem", "setItem"]) Storage.prototype[name] = () => { throw new Error("no storage"); }`);
      inTurn(await page.get("Array.from({ length: 200 }, () => (calm.play(), calm.name))"), "without storage");
      // What another build has left there is no reason to stop.
      await page.get(`Storage.prototype.getItem = () => "a drawing of old"`);
      inTurn(await page.get("Array.from({ length: 200 }, () => { calm.play(); return calm.name; }).filter((name, i, all) => name !== all[i - 1])"), "with a name it doesn't know");
      return page;
    },

    async "calm: with reduced motion the last picture and the words are there at once"() {
      const page = await boardOf(["one"]);
      await page.send("Emulation.setEmulatedMedia", REDUCED);
      await answer(page);
      assert.deepEqual(await page.get("[counted.frames, counted.lastTime]"), [1, 1]);
      await isStill(page);
      return page;
    },

    async "calm: it ends at once when an ask comes in, and in a tab that goes to the background it ends for good"() {
      // Frames come only when the check gives one, as in a tab that is hidden.
      const HELD = `
        const held = new Map(); let asked = 0;
        window.requestAnimationFrame = (then) => (held.set(++asked, then), asked);
        window.cancelAnimationFrame = (id) => held.delete(id);
        const give = (now) => { const all = [...held.values()]; held.clear(); all.forEach((then) => then(now)); };`;
      const page = await boardOf(["one"], { before: HELD });
      await answer(page);
      await page.get("give(1_000); give(2_300)");
      const half = await page.get(`[calm.frame !== null, held.size, ${SHOWN}]`);
      assert.deepEqual(half, [true, 1, ["0", "0"]]);
      const PLACES = `["rail", "sending"].map((id) => byId(id).getBoundingClientRect()).map(({ x, y, width }) => [x, y, width])`;
      const places = await page.get(PLACES);
      await push("two");
      await page.until("the new one opens", `opened?.ask.id === "two"`);
      assert.deepEqual(await page.get(`[calm.frame, held.size, byId("nothing").hidden]`), [null, 0, true], "it goes on where nobody sees it");
      assert.deepEqual(await page.get(PLACES), places);

      // The tab goes to the background on the way, and comes back after a minute.
      await answer(page);
      await page.get("give(10_000); give(10_500); give(70_000)");
      assert.equal(await page.get("held.size"), 0, "it asks for frames after its end");
      await isStill(page, "after a minute");
      assert.equal(await page.get("counted.begun.length"), 2);

      // Into the archive on the way: it stands when the owner is back.
      await push("three");
      await page.until("the third one opens", `opened?.ask.id === "three"`);
      await answer(page);
      await page.get(`give(100_000); give(100_400); goTo(archiveHome())`);
      await page.until("the archive shows", `byId("nothing").hidden`);
      assert.equal(await page.get("held.size"), 0);
      await page.get(`goTo("")`);
      await page.until("the place shows again", `!byId("nothing").hidden`);
      await isStill(page, "back from the archive");
      return page;
    },

    async "calm: it plays too when only what was put off is left, and the way to that stands below the words"() {
      const page = await boardOf(["one"]);
      const AS_IT_IS = `[counted.begun.length, ${WORDS}, byId("nothing-later").innerText]`;
      const shows = () => page.until("no ask is open", `opened === null && !byId("nothing").hidden`);
      // "Later" on the last one, and an update of the board after it.
      await page.get("opened.part.later.click()");
      await shows();
      assert.deepEqual(await page.get(AS_IT_IS), [1, EMPTY, "1 for later"]);
      await atRest(page);
      await isStill(page);
      await comeBack(page);
      assert.deepEqual(await page.get(AS_IT_IS), [1, EMPTY, "1 for later"]);
      // An answer to the last of the others.
      await push("two");
      await page.until("it opens", `opened?.ask.id === "two"`);
      await answer(page);
      assert.deepEqual(await page.get(AS_IT_IS), [2, EMPTY, "1 for later"]);
      // A new load.
      await page.reload();
      await shows();
      assert.deepEqual(await page.get(AS_IT_IS), [1, EMPTY, "1 for later"]);
      // It leads there while the picture still plays, and an answer to that one is the last.
      assert.equal(await page.get(`byId("nothing-later").click(); calm.frame`), null);
      assert.equal(await page.get("opened?.ask.id"), "one");
      await answer(page);
      assert.deepEqual(await page.get(AS_IT_IS), [2, ANSWERED, ""]);
      // Put off and then withdrawn: that was no answer.
      await push("three");
      await page.until("it opens", `opened?.ask.id === "three"`);
      await page.get("opened.part.later.click()");
      await shows();
      await board("withdraw", { id: "three" });
      await page.until("nothing is put off", `byId("nothing-later").hidden`);
      assert.deepEqual(await page.get(WORDS), EMPTY);
      return page;
    },

    async "calm: the words say what is true: of all projects, of one, of a role, and after a question sent back"() {
      const page = await boardOf(["one", "cafe:one"]);
      await page.get("goProject('')");
      await answer(page);
      const IN_PROJECT = ["Nothing waits for you in this project right now", "A new ask comes in here by itself"];
      assert.deepEqual(await page.get(WORDS), IN_PROJECT, "something waits in another project");
      await page.get(`byId("nothing-next").click()`);
      await answer(page);
      assert.deepEqual(await page.get(WORDS), ANSWERED);
      // Nor is it true any more once something waits in the other project, also when that is withdrawn.
      await push("two");
      await page.until("the way there shows", `!byId("nothing-next").hidden`);
      assert.deepEqual(await page.get(WORDS), IN_PROJECT);
      await board("withdraw", { id: "two" });
      await page.until("nothing waits there", `byId("nothing-next").hidden`);
      assert.deepEqual(await page.get(WORDS), IN_PROJECT, "one that was withdrawn counts as answered");

      const back = await boardOf(["one"]);
      await back.get(`opened.part.explain.click()`);
      await back.until("no ask is open", `opened === null && !byId("nothing").hidden`);
      assert.deepEqual(await back.get(WORDS), EMPTY, "a question that was sent back isn't answered");
      await board("settle", { id: "one" });
      await back.until("it has ended", `${cardOf("one")}?.closed ?? true`);
      assert.deepEqual(await back.get(WORDS), EMPTY, "nor once its agent has settled it");
      assert.equal(await back.get("counted.begun.length"), 1);
      // Neither is one that the owner removes, and it isn't played for that.
      await push("two");
      await back.until("the new one opens", `opened?.ask.id === "two"`);
      for (let n = 0; n < 2; n++) await back.get(`${cardOf("two")}.part.remove.click()`);
      await back.until("no ask is open", `opened === null && !byId("nothing").hidden`);
      assert.deepEqual(await back.get(`[counted.begun.length, calm.frame, ${WORDS}]`), [1, null, EMPTY]);
      // Nor one that ends by itself while it is open.
      await push("three");
      await back.until("it opens", `opened?.ask.id === "three"`);
      await board("withdraw", { id: "three" });
      await back.until("no ask is open", `opened === null && !byId("nothing").hidden`);
      assert.deepEqual(await back.get(`[counted.begun.length, calm.frame, ${WORDS}]`), [1, null, EMPTY]);
      // With one that was sent back, the owner hasn't answered everything when they answer the last.
      await push("four");
      await back.until("it opens", `opened?.ask.id === "four"`);
      await back.get("opened.part.explain.click()");
      await back.until("no ask is open", `opened === null && !byId("nothing").hidden`);
      await push("five");
      await back.until("it opens", `opened?.ask.id === "five"`);
      await answer(back);
      assert.deepEqual(await back.get(`[counted.begun.length, ${WORDS}]`), [3, EMPTY]);
      await page.close();
      // Another sign-in begins anew.
      const again = await boardOf(["one"]);
      await answer(again);
      assert.deepEqual(await again.get(WORDS), ANSWERED);
      await again.get("clearBoard(); readAgain()");
      await again.until("the board is there again", `started && !byId("nothing").hidden`);
      assert.deepEqual(await again.get(WORDS), EMPTY);
      await back.close();
      return again;
    },

    async "calm: the picture and the words are in the middle, in each language and at each width"() {
      let last;
      for (const language of ["en", "uk", "ru"]) {
        for (const phone of [false, true]) {
          await last?.close();
          const page = (last = await boardOf(["one", "two", "cafe:one"], { language, tab: { phone } }));
          // With all that can stand there: whose it is, the next project, and what was put off.
          await sendAnswer("two", { choice: "later" });
          await page.until("it is put off", `${cardOf("two")}.postponed`);
          await page.get("goProject('')");
          await answer(page);
          await page.get("calm.stop()");
          for (const [width, height] of phone ? [[390, 844], [320, 568]] : [[1806, 1018], [1440, 900], [760, 600]]) {
            await size(page, width, height);
            for (const name of ["horizon", "boat", "garden"]) {
              await page.get(`calm.name = "${name}"; calm.draw(1)`);
              const which = `${name}, ${language}, ${width} px`;
              const { off, room, meets, wide } = await page.get(`(() => {
                const box = (node) => node.getBoundingClientRect();
                const place = box(byId("nothing")), middle = place.x + byId("nothing").clientWidth / 2;
                const all = [...byId("nothing-picture").children].map(box).filter(({ width }) => width);
                const picture = { left: Math.min(...all.map((b) => b.left)), right: Math.max(...all.map((b) => b.right)) };
                const text = box(byId("nothing-more")), next = box(byId("nothing-next")), later = box(byId("nothing-later")), end = box(byId("sending"));
                return { off: [(picture.left + picture.right) / 2 - middle, text.x + text.width / 2 - middle, next.x + next.width / 2 - middle, later.x + later.width / 2 - middle].map((by) => Math.round(Math.abs(by))),
                  room: picture.left >= place.left && picture.right <= place.right, meets: [text, next, later].some((b) => !b.width || (byId("nothing").scrollHeight <= byId("nothing").clientHeight && wide.matches && b.bottom > end.top && b.right > end.left)),
                  wide: document.documentElement.scrollWidth > innerWidth }; })()`);
              assert.ok(off.every((by) => by <= 1), `it is ${off} px beside the middle, ${which}`);
              assert.deepEqual([room, meets, wide], [true, false, false], which);
            }
          }
        }
      }
      return last;
    },
  };
}
