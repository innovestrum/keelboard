// Where the list, the question and the answer stand, in a wide window and in one column (#67). `check.mjs` runs
// these with its own helpers.

import assert from "node:assert/strict";
import { until } from "./browser.mjs";
import { GALLERY, png } from "./media.mjs";
import { cardOf, part } from "./templates.mjs";

const TABLE = { template: "table", data: { head: ["", "Weeks"], rows: [["Keep", 1], ["Remove", 0]], options: ["a", "b"] } };
const PARAGRAPH = "A sentence that an agent wrote to explain it. ".repeat(12).trim();
/** So long that no window of these checks holds it. */
const LONG = {
  why: "The sale starts soon.",
  context: Array(4).fill(PARAGRAPH + "\n\n" + PARAGRAPH),
  options: "abcdef".split("").map((key) => ({ key, label: `Option ${key}`, detail: PARAGRAPH.slice(0, 180) })),
};

export function layoutChecks({ board, browser, push, openTab, fresh, show, size, settled, comeBack, visit, prepare, sendAll, sendAnswer, answerTo, seconds, press, SEND, NARROW }) {
  const at = (page, selector) => page.get(`(({ left, right, top, bottom, width }) => ({ left, right, top, bottom, width }))(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`);
  const OPEN = ".card:not([hidden])";
  const opened = `(opened?.ask.id ?? null)`;
  const go = (page, id) => page.get(`${part(id, "head")}.click()`);
  const way = `(({ offsetParent, innerText }) => (offsetParent ? innerText : ""))(document.getElementById("to-answer"))`;
  const wheel = (page, { left, top }) => page.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: left + 30, y: top + 60, deltaX: 0, deltaY: 90 });

  /** The tab of an owner on a board with these asks: `[id, more]` each. What needs a file on that board is a function. */
  async function boardOf(asks, options) {
    await fresh({ templates: { mine: GALLERY } });
    for (const [id, more] of asks) await push(id, typeof more === "function" ? await more() : more);
    const page = await openTab(options);
    await page.load();
    await page.until("the asks show", `document.querySelectorAll("#list button").length === ${asks.length}`);
    return page;
  }

  const picture = async (width, height) => board("blob", { type: "image/png", bytes: [...png(width, height, [30, 120, 60])] });
  const gallery = async (many, width, height, template = "gallery") => {
    const file = await picture(width, height);
    return { template, data: { items: Array.from({ length: many }, (_, n) => ({ file, caption: `Photo ${n + 1}` })) } };
  };

  /** In the tiles that an agent's template has: the place of our own gallery is the subject of pictures.mjs. */
  const tiles = (many, width, height) => gallery(many, width, height, "mine");

  /**
   * Until the page knows of the pictures of `id` what it lays out by: how high they are at the width they have now, and
   * which keys they take. They say each by itself, and the keys only after "ready".
   */
  async function laidOut(page, id) {
    const its = `${cardOf(id)}.stage`;
    await page.until("its pictures have their keys", `${its}?.can.includes("step")`);
    const frame = await browser.frameIn(page, id);
    await until("the page knows how high they are", async () => {
      const [width, height] = await page.get(`[${its}.frame.clientWidth, ${its}.frame.clientHeight]`);
      return frame.get(`innerWidth === ${width} && [...document.images].every((img) => img.complete) && Math.ceil(document.documentElement.getBoundingClientRect().height) === ${height}`);
    });
    return frame;
  }

  /**
   * Where things stand in the window: for each name the left or right edges that have to be one, the lines that have
   * to be one, and the sizes. `text`: where the letters begin, and not their box.
   */
  const EDGES = `(() => {
    const shown = (selector) => [...document.querySelectorAll(selector)].filter((node) => node.checkVisibility());
    const box = (selector) => shown(selector).map((node) => node.getBoundingClientRect());
    const text = (selector) => shown(selector).map((node) => {
      const range = document.createRange();
      const walk = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
      while (walk.nextNode() && !walk.currentNode.data.trim());
      range.selectNodeContents(walk.currentNode);
      return range.getBoundingClientRect().left;
    });
    const line = (selector) => shown(selector).slice(0, 1).map((node) => {
      const mark = document.createElement("span");
      mark.style.cssText = "display: inline-block; width: 0; height: 0";
      node.prepend(mark);
      const { bottom } = mark.getBoundingClientRect();
      mark.remove();
      return bottom;
    });
    const card = ".card:not([hidden])";
    const left = (selector) => box(selector).map(({ left }) => left);
    const right = (selector) => box(selector).map(({ right }) => right);
    const [thing, heading] = [...box(card + " .thing"), ...box(card + " .heading")];
    const inAnswer = [" .question", " .option", " textarea", " .tight", " #keys"].map((name) => card + " .answer" + name).join() + ", #send-both";
    return {
      "the first lines": [...line("#name"), ...line(card + " [data-part=meta]"), ...line(card + " .question")],
      "the lines above the ends": [...box("#session"), ...box("#sending")].map(({ top }) => top),
      "the texts of the list": text("#name, #count, .topic, .item .title, .item [data-part=from], #roles button:first-child, #archive-link, #signed-in, #add-device"),
      "the boxes of the list, left": left(".item, #roles button:first-child, #archive-link"),
      "the boxes of the list, right": right(".item, #archive-link"),
      "the question, left": [...left(card + " :is(.heading, .refs, .story)"), ...text(card + " :is([data-part=meta], .refs)")],
      "the question, right": [...right(card + " .stage"), thing.right - (heading.left - thing.left)],
      "the answer, left": left(inAnswer),
      "the answer, right": right(inAnswer),
      "the widths of the actions": box(card + " .tight button:not([data-part=explain])").map(({ width }) => width),
      "Recommended, from its box to its letters": [0, ...text(card + " .option .tag").map((at, n) => at - left(card + " .option .tag")[n])],
    };
  })()`;

  return {
    async "from 760 px the list, the question and the answer stand side by side, and each scrolls by itself"() {
      const many = Array.from({ length: 20 }, (_, n) => [`n${n}`, {}]);
      const page = await boardOf([["long", LONG], ...many]);
      const names = { list: "#list", question: `${OPEN} .thing`, answer: `${OPEN} .answer` };
      const seen = {};
      for (const width of [760, 1180, 1440, 2200]) {
        await size(page, width);
        const [list, question, answer, send] = [await at(page, "#rail"), await at(page, names.question), await at(page, names.answer), await at(page, "#sending")];
        const which = `${width} px: ${JSON.stringify({ list, question, answer, send })}`;
        assert(list.left === 0 && list.right === question.left && question.right === answer.left && answer.right === width, which);
        assert(question.bottom === 700 && send.bottom === 700 && answer.bottom === send.top && send.left === answer.left, which);
        assert(question.width >= answer.width && answer.width >= list.width, `the middle isn't the largest, ${which}`);
        for (const box of [list, question, answer]) assert.equal(box.width, Math.round(box.width), `half a pixel, ${which}`);
        assert.equal(await page.get("document.documentElement.scrollHeight === innerHeight && document.documentElement.scrollWidth === innerWidth"), true, `the page scrolls, ${which}`);
        seen[width] = [list.width, answer.width];
      }
      assert.deepEqual([seen[1440], seen[2200]], [[270, 360], [300, 420]]);
      for (const side of [0, 1]) assert(seen[760][side] < seen[1180][side] && seen[1180][side] < seen[1440][side], JSON.stringify(seen));

      await size(page, 1180);
      const scrolled = () => page.get(`JSON.stringify(${JSON.stringify(names)}, (name, value) => (name ? document.querySelector(value).scrollTop > 0 : value))`).then(JSON.parse);
      for (const [turn, name] of Object.keys(names).entries()) {
        await wheel(page, await at(page, names[name]));
        await page.until(`${name} scrolls`, `document.querySelector(${JSON.stringify(names[name])}).scrollTop > 0`);
        await seconds(0.2);
        assert.deepEqual(Object.values(await scrolled()), [0, 1, 2].map((n) => n <= turn), `${name} takes another one along`);
      }

      // The row of the open ask keeps its place when one before it is answered on another device and leaves the group.
      await go(page, "n12");
      await page.get(`document.getElementById("list").scrollTop -= 150`);
      const row = `Math.round(${part("n12", "head")}.getBoundingClientRect().top)`;
      const before = await page.get(row);
      await sendAnswer("n3", { choice: "a" });
      await page.until("it is with the answered ones", `Boolean(document.querySelector("#list-sent button"))`);
      assert.equal(await page.get(row), before, "the list has moved under the owner's hand");

      // Below that one under the other, and the page scrolls.
      await size(page, 759);
      const [list, question, answer] = [await at(page, "#rail"), await at(page, names.question), await at(page, names.answer)];
      const whole = await page.get("document.documentElement.clientWidth");
      assert(list.bottom <= question.top + 1 && question.bottom <= answer.top + 1 && [list, question, answer].every(({ width }) => width === whole), JSON.stringify({ list, question, answer }));
      assert.equal(await page.get("document.documentElement.scrollHeight > innerHeight && document.documentElement.scrollWidth === document.documentElement.clientWidth"), true);
      return page;
    },

    async "the three columns stand on one grid, whatever scrolls"() {
      const spring = { role: "design", refs: { topic: "Spring", issue: "7" } };
      await fresh({ refLinks: { issue: "https://tracker.example/{}" } });
      await push("long", { ...LONG, ...spring, ...(await gallery(3, 400, 300)) });
      await push("short", { ...spring, context: ["One line."] });
      await push("other");
      const page = await openTab();
      await page.load();
      await page.until("the asks show", `document.querySelectorAll("#list button").length === 3`);
      const scrolls = (selector) => page.get(`(({ scrollHeight, clientHeight }) => scrollHeight > clientHeight)(document.querySelector(${JSON.stringify(selector)}))`);
      const isOne = (all) => Math.max(...all) - Math.min(...all) < 0.6;
      for (const [width, height] of [[1440, 850], [2000, 995], [2560, 1300]]) {
        const places = [];
        // In a low window the list scrolls too.
        for (const [id, high] of [["short", height], ["long", height], ["short", 330]]) {
          await size(page, width, high);
          await go(page, id);
          if (id === "long") await laidOut(page, id);
          const which = `${width} × ${high}, ${id}`;
          assert.deepEqual([await scrolls(`${OPEN} .answer`), await scrolls("#list")], [id === "long" || high === 330, high === 330], `${which}: what scrolls`);
          const edges = await page.get(EDGES);
          for (const [name, all] of Object.entries(edges)) {
            assert(all.length > (id === "long" ? 1 : 0) && isOne(all), `${which}: ${name}: ${all.map((place) => place.toFixed(1)).join(", ")}`);
          }
          places.push(Object.entries(edges).filter(([name]) => !name.startsWith("the lines above")).map(([, all]) => Math.round(all[0])).join());
        }
        assert.equal(new Set(places).size, 1, `${width} px: something has moved with a scrollbar\n${places.join("\n")}`);
      }
      return page;
    },

    async "pictures stand beside a long text where both fit, and a short text stays in one column of a readable width"() {
      const withPictures = (more) => async () => ({ ...more, ...(await tiles(2, 400, 300)) });
      const page = await boardOf([["long", withPictures(LONG)], ["short", withPictures({ context: ["One sentence.", "And one more."] })], ["words", LONG], ["reason", { why: PARAGRAPH.repeat(5) }], ["few", { why: "One sentence.", context: ["And one more."] }]]);
      const texts = `[...document.querySelectorAll("${OPEN} .story p")].filter((p) => p.checkVisibility()).flatMap((p) => [...p.getClientRects()])`;
      const isBeside = `(([said, shown]) => shown.left > said.right && shown.top < 40 && shown.right <= innerWidth)([...document.querySelectorAll("${OPEN} .thing > *")].map((n) => n.getBoundingClientRect()))`;
      for (const [width, beside] of [[1440, []], [1719, []], [1720, ["long"]], [2000, ["long"]], [2199, ["long"]], [2200, ["long", "short"]], [2560, ["long", "short"]]]) {
        await size(page, width, 995);
        for (const id of ["long", "short", "words", "reason", "few"]) {
          await go(page, id);
          const which = `${id} at ${width} px`;
          if (["long", "short"].includes(id)) {
            await page.until("its pictures are there", `${cardOf(id)}.stage?.ready === true`);
            assert.equal(await page.get(isBeside), beside.includes(id), `${which}: beside the text`);
          }
          assert((await page.get(`Math.max(...${texts}.map(({ width }) => width))`)) <= 760, `${which}: too wide to read`);
          const columns = await page.get(`new Set(${texts}.map(({ left }) => Math.round(left))).size`);
          const alone = ["words", "reason"].includes(id) || (id === "long" && !beside.includes(id));
          assert.equal(columns, alone && width >= 1600 ? (width >= 2199 ? 3 : 2) : 1, `${which}: columns`);
        }
      }
      return page;
    },

    async "the arrows bring a picture into sight that stands beside a longer text"() {
      const page = await boardOf([["one", async () => ({ ...LONG, ...(await tiles(6, 300, 500)) })]]);
      await size(page, 2000, 500);
      const frame = await laidOut(page, "one");
      const [text, pictures] = [await at(page, `${OPEN} .story`), await at(page, `${OPEN} .stage`)];
      assert(pictures.left > text.right && pictures.bottom > 500 && text.bottom > pictures.bottom + 500, `they don't stand beside a longer text: ${JSON.stringify({ text, pictures })}`);
      await page.get(`${part("one", "heading")}.focus()`);
      const seen = [];
      // On a slow computer its word can come so late that it is no answer to the key any more.
      await page.get(`{ window.shows = 0; const { stage } = ${cardOf("one")}; stage.isKeyed = () => true; stage.scrollTo = function (...to) { Stage.prototype.scrollTo.apply(this, to); window.shows++; }; }`);
      for (const wanted of [0, 1, 2, 3, 4, 5, 4, 3, 2, 1, 0]) {
        // The text is read to its end, and the first row is far above.
        if (seen.length === 9) await page.get(`(column => (column.scrollTop = column.scrollHeight))(document.querySelector("${OPEN} .thing"))`);
        const [key, windowsVirtualKeyCode] = seen.length < 6 ? ["ArrowRight", 39] : ["ArrowLeft", 37];
        for (const type of ["rawKeyDown", "keyUp"]) await page.send("Input.dispatchKeyEvent", { type, code: key, key, windowsVirtualKeyCode });
        await frame.until("the next one is reached", `[...document.querySelectorAll("kb-media")].findIndex((one) => one.matches(".kb-at")) === ${wanted}`);
        await page.until("the page has heard of it", `window.shows === ${seen.length + 1}`);
        const at = await frame.get(`(({ top, bottom }) => [top, bottom])(document.querySelector(".kb-at").getBoundingClientRect())`);
        const top = await page.get(`${cardOf("one")}.stage.frame.getBoundingClientRect().top`);
        seen.push(at.map((y) => Math.round(y + top)));
      }
      assert(seen.every(([top, bottom]) => top >= 0 && bottom <= 500), `out of sight: ${JSON.stringify(seen)}`);
      assert(new Set(seen.map(String)).size > 1, "all of them were in sight from the start");
      return page;
    },

    async "what is shown never slides over the text, and beside a longer one its end comes into sight before that of the text"() {
      const withPictures = (many, more, some = tiles) => async () => ({ ...more, ...(await some(many, 300, 500)) });
      const page = await boardOf([
        ["long", withPictures(6, LONG)], ["short", withPictures(6, { why: "One sentence." })], ["few", withPictures(1, { context: Array(4).fill(Array(4).fill(PARAGRAPH).join("\n\n")) })],
        ["ours", withPictures(6, LONG, gallery)], ["brief", withPictures(6, { why: "One sentence." }, gallery)],
      ]);
      const sides = `[...document.querySelectorAll("${OPEN} .thing > *")].map((n) => (({ left, right, top, bottom }) => ({ left, right, top, bottom }))(n.getBoundingClientRect()))`;
      const column = `document.querySelector("${OPEN} .thing")`;
      for (const [id, width, height, beside] of [
        ["long", 1440, 850, false], ["long", 900, 700, false], ["short", 2000, 500, false], ["long", 2000, 500, true], ["few", 2000, 995, true],
        ["ours", 1440, 850, true], ["ours", 2000, 995, true], ["ours", 2000, 500, true], ["ours", 900, 700, false], ["brief", 1440, 300, false],
      ]) {
        await size(page, width, height);
        await go(page, id);
        await page.until("its pictures are there", `${cardOf(id)}.stage?.ready === true`);
        await seconds(0.3);
        const most = await page.get(`${column}.scrollHeight - ${column}.clientHeight`);
        assert(most > 100, `${id}, ${width} × ${height}: nothing to scroll`);
        for (const by of [0, 0.25, 0.5, 0.75, 1].map((part) => Math.round(part * most))) {
          await page.get(`${column}.scrollTop = ${by}`);
          const [said, shown] = await page.get(sides);
          const which = `${id}, ${width} × ${height}, scrolled by ${by} of ${most}: ${JSON.stringify({ said, shown })}`;
          assert.equal(shown.left >= said.right, beside, which);
          if (!beside) {
            assert(shown.top >= said.bottom - 1, which);
            continue;
          }
          // The window's height without the room above and below: 16 px each.
          const over = Math.max(0, shown.bottom - shown.top - (height - 32));
          assert(Math.abs(shown.top - (16 - Math.min(by, over))) < 2, which);
        }
      }
      return page;
    },

    async "a role as long as it may be has the lines it needs above the title"() {
      const page = await boardOf([["one", { role: "r".repeat(15) + "-" + "o".repeat(16) }]]);
      for (const width of [760, 900, 1440]) {
        await size(page, width);
        const [from, title] = [await at(page, `${OPEN} [data-part=meta]`), await at(page, `${OPEN} .heading`)];
        assert(from.bottom <= title.top + 0.5 && (await page.get(`(({ scrollHeight, clientHeight }) => scrollHeight <= clientHeight + 1)(${part("one", "meta")})`)), `${width} px: ${JSON.stringify({ from, title })}`);
      }
      return page;
    },

    async "the question before removing stands where its button was, whatever else can be done"() {
      let last;
      for (const language of ["en", "uk", "ru"]) {
        await fresh({ language });
        await push("one");
        // A note that went with "Later" can be made the answer, with one more button.
        await push("two");
        await sendAnswer("two", { choice: "later", note: "Some words" });
        await last?.close();
        const page = (last = await openTab());
        await page.load();
        await page.until("the asks show", `document.querySelectorAll(".card").length === 2`);
        const REMOVE = `document.querySelector("${OPEN} [data-part=remove]")`;
        const place = `(({ left, right, top, bottom }) => ({ left, right, top, bottom }))(${REMOVE}.getBoundingClientRect())`;
        for (const [id, choice] of [["one", null], ["one", "a"], ["two", null], ["two", "a"]]) {
          for (const width of [2000, 1440, 900, 375, 330, 320]) {
            await size(page, width, 995);
            await go(page, id);
            await page.get(`${cardOf(id)}.pick(${JSON.stringify(choice)})`);
            assert.equal(await page.get(`document.querySelector("${OPEN} [data-part=again]").checkVisibility()`), id === "two" && !choice, "one more button");
            await page.get(`${REMOVE}.scrollIntoView({ block: "center" })`);
            const button = await page.get(place);
            await page.get(`${REMOVE}.click()`);
            const armed = await page.get(place);
            const meets = await page.get(`document.elementFromPoint(${(button.left + button.right) / 2}, ${(button.top + button.bottom) / 2}) === ${REMOVE}`);
            const isWhole = await page.get(`(({ scrollWidth, clientWidth }) => scrollWidth <= clientWidth)(${REMOVE})`);
            const isAsHigh = Math.abs(armed.bottom - armed.top - (button.bottom - button.top)) < 1;
            assert(meets && isWhole && isAsHigh, `${language}, ${width} px, ${id}, ${choice}: ${JSON.stringify({ meets, isWhole, isAsHigh, button, armed })}`);
            await page.get(`${cardOf(id)}.arm(false)`);
          }
        }
      }
      return last;
    },

    async "the longest word of each language has room in its button"() {
      let last;
      const WORDS = { next: ["next"], later: ["later"], back: ["back", "putBack"], remove: ["remove"], dismiss: ["dismiss"], again: ["again", "mine"], armed: ["removeAnswered", "removeUnanswered"] };
      for (const language of ["en", "uk", "ru"]) {
        await fresh({ language });
        await push("one");
        const page = await openTab();
        await page.load();
        await page.until("the ask shows", `document.querySelectorAll(".card").length === 1`);
        for (const width of [2000, 1440, 900, 390, 320]) {
          await size(page, width, 995);
          const found = await page.get(`(() => {
            const buttons = Object.fromEntries([...document.querySelectorAll("${OPEN} .tight button")].map((b) => [b.dataset.part, b]));
            const only = (...names) => Object.entries(buttons).forEach(([name, b]) => (b.hidden = !names.includes(name)));
            only("next", "later", "back", "remove");
            const [first, ...rest] = [buttons.next, buttons.later, buttons.back, buttons.remove].map((b) => b.getBoundingClientRect());
            const row = { inFirst: rest.filter(({ top }) => top === first.top).length + 1, equal: rest.every(({ width }) => Math.abs(width - first.width) < 0.6) };
            const tight = [];
            for (const [name, words] of Object.entries(${JSON.stringify(WORDS)})) for (const word of words) {
              const button = buttons[name === "armed" ? "remove" : name];
              only("next", "later", name);
              button.hidden = false;
              button.classList.toggle("armed", name === "armed");
              button.textContent = t("answer." + word);
              const letters = document.createRange();
              letters.selectNodeContents(button);
              // The letter of its key stands behind the word.
              const key = parseFloat(getComputedStyle(button, "::after").width) || 0;
              const room = button.clientWidth - letters.getBoundingClientRect().width - (key && key + 4);
              if (room < 2 * parseFloat(getComputedStyle(button).paddingLeft) || button.offsetHeight !== buttons.next.offsetHeight) tight.push([button.textContent, Math.round(room), button.offsetHeight]);
              button.classList.remove("armed");
            }
            return { row, tight };
          })()`);
          assert.deepEqual(found, { row: { inFirst: width === 900 ? 2 : 3, equal: true }, tight: [] }, `${language}, ${width} px`);
        }
        await last?.close();
        last = page;
      }
      return last;
    },

    async "\"Clear choice\" comes up beside the label of the note, over nothing, and the note stays where it is"() {
      let last;
      const [LABEL, CLEAR, NOTE] = ["noteLabel", "clear", "note"].map((name) => `${OPEN} [data-part=${name}]`);
      const apart = (a, b) => a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
      const shown = (page, selector) => page.get(`document.querySelector("${selector}").checkVisibility()`);
      for (const language of ["en", "uk", "ru"]) {
        for (const [phone, widths] of [[false, [2250, 1806, 1440, 1180, 760, NARROW]], [true, [390, 320]]]) {
          await fresh({ language });
          await push("one");
          await last?.close();
          const page = (last = await openTab({ phone }));
          await page.load();
          await page.until("the ask shows", `document.querySelectorAll(".card").length === 1`);
          for (const width of widths) {
            await size(page, width, 1018);
            await page.get(`${cardOf("one")}.pick("a"); ${part("one", "note")}.focus()`);
            const before = await at(page, NOTE);
            assert.equal(await shown(page, CLEAR), false, "there is nothing that it could leave");
            await page.type("Some words");
            assert.equal(await shown(page, CLEAR), true);
            const [label, clear, note] = [await at(page, LABEL), await at(page, CLEAR), await at(page, NOTE)];
            const which = `${language}, ${width} px: ${JSON.stringify({ before, label, clear, note })}`;
            assert.deepEqual(note, before, `the note has moved, ${which}`);
            assert(apart(label, clear) && apart(clear, note) && apart(label, note), `one lies over another, ${which}`);
            // The key, which has no box to ask for, wraps below the label where it has no room.
            assert.equal(await page.get(`getComputedStyle(document.querySelector("${LABEL}")).overflowY`), "hidden", `the key lies over the note, ${which}`);
            assert(!phone || clear.bottom - clear.top >= 44, `too small for a thumb, ${which}`);
            const isCut = await page.get(`(({ scrollWidth, clientWidth }) => scrollWidth > clientWidth)(document.querySelector("${LABEL} span"))`);
            assert(width !== 2250 || !isCut, `the label is cut with room beside it, ${which}`);
            await page.get(`${part("one", "note")}.select()`);
            await page.press("Backspace");
          }
        }
      }
      return last;
    },

    async "one ask is open at a time, and its question, its answer and the button stand in one place whatever the ask"() {
      const page = await boardOf([["plain", {}], ["table", TABLE], ["long", LONG]]);
      const places = [];
      for (const id of ["plain", "table", "long"]) {
        await go(page, id);
        if (id === "table") await page.until("its template runs", `${cardOf(id)}.stage?.ready === true`);
        assert.equal(await page.get(`document.querySelectorAll("${OPEN}").length`), 1);
        assert.equal(await page.get(`[...document.querySelectorAll("#list [aria-current]")].map((row) => row.querySelector(".title").textContent).join()`), `Title ${id}`);
        const [answer, question, send] = [await at(page, `${OPEN} .answer`), await at(page, `${OPEN} .question`), await at(page, "#send-both")];
        places.push([answer.left, answer.top, question.left, question.top, send.left, send.top].join());
      }
      assert.equal(new Set(places).size, 1, places.join("\n"));
      // The template of the one before is stopped with it.
      assert.equal(await page.get(`stages.size === 0 && ${cardOf("table")}.stage === null`), true);
      return page;
    },

    async "Tab goes through the list, the question, the answer and the button, in that order, at every width"() {
      let last;
      for (const width of [1440, NARROW]) {
        await fresh();
        await push("one", { ...TABLE, files: [{ name: "a.csv", url: await board("blob", { type: "text/csv", bytes: [1] }) }] });
        await push("two");
        const page = await openTab();
        await page.load();
        await size(page, width);
        await page.until("its template runs", `document.querySelectorAll(".card").length === 2 && ${cardOf("one")}.stage?.ready === true`);
        await page.get(`document.getElementById("name").focus()`);
        const where = `["#list", ".thing", ".answer", "#sending", "#session"].find((place) => document.activeElement.closest(place)) ?? ""`;
        const order = [];
        for (let presses = 0; presses < 30 && order.at(-1) !== "#session"; presses++) {
          await page.press("Tab");
          // Into a frame and out of it the focus comes later than the key.
          await seconds(0.12);
          const place = await page.get(where);
          if (place && place !== order.at(-1)) order.push(place);
        }
        assert.deepEqual(order, ["#list", ".thing", ".answer", "#sending", "#session"], `${width} px`);
        const spoken = (await page.spoken()).map(({ role, name }) => `${role} ${name}`);
        const places = ["list 2 asks wait for you", "heading Title one", "heading Question one?", "button Send"].map((name) => spoken.indexOf(name));
        assert(places.every((place, n) => place >= 0 && place > (places[n - 1] ?? -1)), `${width} px: ${places}\n${spoken.join("\n")}`);
        // From the list the keyboard goes on to the question.
        await go(page, "two");
        assert.equal(await page.focused(), "Title two");
        await last?.close();
        last = page;
      }
      return last;
    },

    async "an ask that comes or is corrected moves nothing of what the owner reads and types"() {
      for (const width of [1180, 375]) {
        const page = await boardOf([["first", {}], ["long", LONG], ["sent", {}]], { phone: width === 375 });
        await size(page, width);
        await go(page, "first");
        await page.get(`${cardOf("first")}.pick("a")`);
        await go(page, "long");
        if (width === 375) await page.until("it is folded", `document.querySelector("${OPEN} .story").classList.contains("long")`);
        const places = `JSON.stringify([...document.querySelectorAll("${OPEN} :is(.heading, .story p, .question, .option, textarea)")].map((node) => Math.round(node.getBoundingClientRect().top)))`;
        const reading = `(wide.matches ? document.querySelector("${OPEN} .thing") : document.documentElement).scrollBy(0, 40)`;
        const still = async (what) => {
          const before = await page.get(places);
          await what();
          await seconds(0.2);
          assert.equal(await page.get(places), before, `${width} px`);
          assert.equal(await page.get(opened), "long");
        };
        await page.get(reading);
        await still(async () => {
          await push("new", { title: "Title new with a name so long that it takes every line that a row of the list has for it" });
          await page.until("it is there", `Boolean(${cardOf("new")})`);
        });
        await still(async () => {
          await push("first", { options: [{ key: "a", label: "Another meaning" }, { key: "b", label: "Remove" }] });
          await page.until("it has to be checked", `${cardOf("first")}.old.length > 0`);
        });

        // This one, while something is marked: the box stands above the options and pushes them down.
        await page.get(`${cardOf("long")}.pick("b")`);
        const corrected = (n) => push("long", { ...LONG, options: LONG.options.map((option) => ({ ...option, label: `${option.label}, ${n}` })) });
        await corrected(1);
        await page.until("the box is there", `!${part("long", "corrected")}.hidden`);
        assert.equal(await page.get(`${part("long", "question")}.getBoundingClientRect().bottom <= ${part("long", "corrected")}.getBoundingClientRect().top && ${part("long", "corrected")}.getBoundingClientRect().bottom <= ${part("long", "options")}.getBoundingClientRect().top`), true);
        await page.get(`${cardOf("long")}.keep()`);
        // While a note is written its place stays.
        await page.get(`${part("long", "note")}.focus(); ${part("long", "note")}.scrollIntoView({ block: "center" })`);
        await page.type("half a sent");
        await seconds(0.2);
        const field = `${part("long", "note")}.getBoundingClientRect().top`;
        const before = await page.get(field);
        await corrected(2);
        await page.until("the box is there", `!${part("long", "corrected")}.hidden`);
        await seconds(0.2);
        assert(Math.abs((await page.get(field)) - before) <= 1, `${width} px: the text has moved by ${(await page.get(field)) - before}`);
        await page.type("ence");
        assert.equal(await page.get(`${part("long", "note")}.value`), "half a sentence");
        if (width === 375) return page;
        await page.close();
      }
    },

    async "in one column a long text folds, and the question, the options and what they lead to never do"() {
      await fresh();
      await push("long", LONG);
      await push("short", { why: "The sale starts soon.", context: ["One line."] });
      await settled("ended", LONG);
      const page = await openTab({ phone: true });
      await page.load();
      await page.until("the asks show", `document.querySelectorAll("#list button").length === 2`);
      await go(page, "long");
      const more = (root) => `(({ offsetParent, innerText, ariaExpanded }) => (offsetParent ? [innerText, ariaExpanded].join() : ""))(document.querySelector("${root} .more"))`;
      const cut = (root) => page.get(`[...document.querySelectorAll("${root} :is(.story, .question, .options, .option, .option *)")].filter((node) => node.scrollHeight > node.clientHeight + 1 && node.clientHeight).map((node) => node.className)`);
      await page.until("it is folded", `${more(OPEN)} === "Show all of the text,false"`);
      assert.deepEqual(await cut(OPEN), ["story long"], "something else is cut");
      assert((await page.get(`document.querySelector("${OPEN} .story").offsetHeight`)) < 260);
      await page.get(`document.querySelector("${OPEN} .more").click()`);
      await page.until("all of it is there", `${more(OPEN)} === "Show less,true"`);
      assert.deepEqual(await cut(OPEN), []);
      // It doesn't fold again under the owner's eyes.
      await push("long", { ...LONG, why: "The sale has started." });
      await page.until("the correction shows", `${part("long", "why")}.innerText.includes("has started")`);
      await seconds(0.2);
      assert.deepEqual(await cut(OPEN), []);

      await go(page, "short");
      await seconds(0.2);
      assert.equal(await page.get(more(OPEN)), "", "there is nothing to unfold");
      await page.get(`location.hash = "#archive/ended"`);
      await page.until("it is folded in the archive too", `${more("#archive-entry")} === "Show all of the text,false"`);
      await size(page, 1180);
      await page.until("beside the answer nothing folds", `${more("#archive-entry")} === ""`);
      assert.deepEqual(await cut("#archive-entry"), []);
      return page;
    },

    async "the bar of a phone says what is chosen or why it can't go, and leads to the answer"() {
      const page = await boardOf([["one", { ...LONG, context: Array(3).fill(PARAGRAPH) }], ["two", {}]], { phone: true });
      await go(page, "one");
      const says = (words) => page.until(`it says ${words}`, `${way} === ${JSON.stringify(words)}`);
      const above = () => page.get(`document.activeElement.blur(); scrollTo(0, 0)`);
      await page.get(`${part("one", "more")}.click()`);
      await above();
      await says("To the options");
      await page.get(`${cardOf("one")}.pick("f")`);
      await says("Chosen: Option f");
      await press(page, "to-answer");
      await page.until("the answer is in sight", `document.activeElement.value === "f" && document.activeElement.closest(".option").getBoundingClientRect().bottom <= innerHeight - 57`);
      await says("");

      await page.get(`${cardOf("one")}.pick(null); ${cardOf("one")}.type("my own")`);
      await above();
      await says("Your own words");
      await page.get(`${cardOf("one")}.pick("b")`);
      await push("one", { ...LONG, options: LONG.options.slice(0, 1) });
      await says("Question changed: check it");
      await page.get(`${cardOf("one")}.removeAll(); ${cardOf("one")}.take({ choice: "a", extra: { words: "for a", data: null, wordsFor: "a", madeFor: 2, template: null } }, true)`);
      await above();
      await says("Chosen: Option a");
      await page.get(`${cardOf("one")}.pick(null)`);
      await says("Not for this option");
      await page.get(`${cardOf("one")}.take({ extra: { words: "x".repeat(4001), data: null, wordsFor: null, madeFor: 2, template: null } }, true)`);
      await says("Too long to send");
      await page.get(`${cardOf("one")}.take({ extra: { words: "short", data: null, wordsFor: null, madeFor: 2, template: null } }, true)`);
      await says("From the template");
      await page.intercept("*/api/answers", () => ({ status: 503, body: `{"code":"busy"}` }));
      await sendAll(page);
      await page.until("it is refused", "outcome !== null && !busy");
      await above();
      await says("Not sent: see why");

      // What is wrong in an ask that isn't open comes first, for the owner can't see that.
      await go(page, "two");
      await above();
      assert.equal(await page.get(`document.getElementById("send-trouble").innerText`), "1 not sent");
      assert.equal(await page.get(way), "");
      return page;
    },

    async "an ask that leaves the board while it is open stays until the owner goes on, and no other takes its place"() {
      const page = await show(["one", "two", "three"]);
      await board("withdraw", { id: "one" });
      await page.until("it has ended", `${cardOf("one")}.closed`);
      await board("delete", { id: "one" });
      await page.until("it says so", `document.querySelector("${OPEN}").innerText.includes("This ask is no longer on the board.")`);
      assert.equal(await page.get(opened), "one");
      assert.equal(await page.get(`document.querySelector("${OPEN} [data-part=form]").offsetParent === null`), true, "it can still be answered");
      await go(page, "two");
      await page.until("then it leaves", `!${cardOf("one")}`);

      await board("withdraw", { id: "two" });
      await board("delete", { id: "two" });
      await page.until("it says so", `document.querySelector("${OPEN}").innerText.includes("no longer on the board")`);
      await comeBack(page);
      await page.until("the owner who comes back finds the next one", `${opened} === "three" && cards.size === 1`);
      await board("withdraw", { id: "three" });
      await page.until("it has ended", `${cardOf("three")}.closed`);
      await comeBack(page);
      await page.until("then the place says that there is none", `document.getElementById("nothing").offsetParent !== null && ${opened} === null`);
      // The next one opens by itself: there is nothing that it could push away.
      await push("four");
      await page.until("it is open", `${opened} === "four" && document.getElementById("nothing").offsetParent === null`);
      return page;
    },

    async "an ask answered on another device meanwhile says so in the list, also while another one is open"() {
      const page = await show(["one", "two"]);
      await prepare(page, "one", "a");
      await go(page, "two");
      await sendAnswer("one", { choice: "b" });
      await page.until("its row says so", `${part("one", "head")}.innerText.includes("Answered elsewhere")`);
      assert.equal((await answerTo("one")).choice, "b");
      return page;
    },

    async "an ask that ends while the owner is in the archive opens there from the list"() {
      const page = await show(["one", "two", "three"]);
      await page.get(`location.hash = "#archive"`);
      await page.until("the archive shows", `document.getElementById("archive-view").offsetParent !== null`);
      for (const id of ["one", "two"]) {
        await board("withdraw", { id });
        await page.until(`${id} has ended`, `${cardOf(id)}.closed`);
      }
      await go(page, "two");
      await page.until("it shows", `location.hash === "#archive/two" && document.getElementById("archive-title").innerText === "Title two"`);
      await page.get(`document.getElementById("archive-back").click()`);
      await page.until("the list of the archive shows", `location.hash === "#archive"`);
      await go(page, "three");
      assert.deepEqual([await page.get(opened), await page.get("cards.size"), await page.focused()], ["three", 1, "Title three"]);
      // With the row that had the focus the keyboard goes on to the next one, and no ended ask opens by itself.
      await push("four");
      await page.until("it is there", `Boolean(${cardOf("four")})`);
      await board("withdraw", { id: "four" });
      await page.until("it has ended", `${cardOf("four")}.closed`);
      await page.get(`${part("four", "head")}.focus()`);
      await visit(page, true);
      await push("six");
      await visit(page, false);
      await page.until("it has gone, and another one has come", `!${cardOf("four")} && Boolean(${cardOf("six")})`);
      assert.equal(await page.get(`document.activeElement === ${part("six", "head")}`), true, "the keyboard is lost");
      await board("withdraw", { id: "six" });
      await push("five");
      await page.until("it is there", `Boolean(${cardOf("five")})`);
      await board("withdraw", { id: "five" });
      await page.until("it has ended", `${cardOf("five")}?.closed`);
      await page.get(`${cardOf("three")}.remove()`);
      await page.get(`${cardOf("three")}.remove()`);
      await page.until("the last one is removed", `!${cardOf("three")}`);
      await seconds(0.5);
      assert.equal(await page.get(opened), null, "an ended ask has opened");
      return page;
    },

    async "a double click on \"Later\" puts off one ask, and not the next one"() {
      const page = await show(["one", "two", "three"]);
      const twice = (detail) => `${part("two", "later")}.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: ${detail} }))`;
      await page.get(`${part("one", "later")}.focus(); ${part("one", "later")}.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 }))`);
      await page.until("the next one is open", `${opened} === "two"`);
      await page.get(twice(2));
      await seconds(0.3);
      assert.deepEqual([await page.get(opened), await answerTo("two")], ["two", null]);
      await page.get(twice(1));
      await page.until("the next one is open", `${opened} === "three"`);
      return page;
    },

    async "\"Send\" and \"Later\" go on to the next ask, and from the archive the owner stays there"() {
      const page = await show(["one", "two", "three", "four"]);
      await prepare(page, "one", "a");
      await sendAll(page);
      await page.until("the next one is open", `${opened} === "two" && ${SEND} === "1 answer sent"`);
      await page.get(`${part("two", "later")}.focus(); ${part("two", "later")}.click()`);
      await page.until("and the one after it", `${opened} === "three" && document.activeElement === ${part("three", "heading")}`);
      // An ask with nothing sent stays.
      await prepare(page, "three", "b");
      await go(page, "four");
      await sendAll(page);
      await page.until("it is sent", `${SEND} === "1 answer sent"`);
      assert.equal(await page.get(opened), "four");
      await prepare(page, "four", "a");
      await page.get(`location.hash = "#archive"`);
      await push("five");
      await page.until("the archive shows, and one more waits", `document.getElementById("archive-view").offsetParent !== null && Boolean(${cardOf("five")})`);
      await sendAll(page);
      await page.until("it is sent", `${SEND} === "1 answer sent"`);
      await seconds(0.3);
      assert.deepEqual([await page.get("location.hash"), await page.get(`document.getElementById("archive-view").offsetParent !== null`)], ["#archive", true], "it took the owner out of the archive");
      assert.equal((await answerTo("four")).choice, "a");
      // A row of the list leads out of it.
      await go(page, "five");
      assert.deepEqual([await page.get("place().archive"), await page.get(opened)], [false, "five"]);
      return page;
    },
  };
}
