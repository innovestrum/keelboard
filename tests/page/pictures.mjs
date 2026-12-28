// One large picture and a row of the others, the place that they and the text take (#123), a picture for each option
// (#268), and the right button in the full window. `check.mjs` runs these with its own helpers.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { until } from "./browser.mjs";
import { GALLERY, png, wav } from "./media.mjs";
import { bringIntoSight, cardOf, focusHead, pressAt, tab, tapAt, tellNoPress } from "./templates.mjs";

const COLOURS = [[200, 0, 0], [0, 0, 200], [0, 150, 0], [150, 0, 150], [0, 140, 140], [160, 120, 0]];
const PARAGRAPH = "A sentence that an agent wrote to explain it. ".repeat(12).trim();
const LONG = { why: PARAGRAPH, context: Array(4).fill(`${PARAGRAPH}\n\n${PARAGRAPH}`) };
const SHORT = { why: "A short reason.", context: ["One sentence about it.", "And one more."] };
const OPTIONS = "abcdef".split("").map((key) => ({ key, label: `Option ${key}`, detail: "What it leads to." }));
const WINDOWS = [[1806, 1018], [2000, 995], [2250, 1115], [2560, 1300]];

/** What stands where, from inside the frame. The large one is the one that shows, or in one line all of them. */
const PLACES = `(() => {
  const box = (node) => { const { left, top, right, bottom, width, height } = node.getBoundingClientRect(); return { left, top, right, bottom, width, height }; };
  const seen = (selector) => [...document.querySelectorAll(selector)].filter((node) => node.checkVisibility({ visibilityProperty: true }));
  return { large: seen("main > kb-media > .kb-stage :is(img, video)").map(box), stages: seen("main > kb-media > .kb-stage").map(box), small: seen(".thumb").map(box), options: seen("kb-pick button").map(box), row: seen(".row").map(box)[0] ?? null };
})()`;
/** Notes on each frame that is drawn where the title, the text and the pictures stand, or that they are hidden, once that has changed. */
const WATCH = `(() => {
  window.places = [];
  const box = (node) => { const { left, top, width, height } = node.getBoundingClientRect(); return [left, top, width, height].map(Math.round).join(" "); };
  const look = () => {
    requestAnimationFrame(look);
    const stage = opened?.stage ?? opened?.gallery;
    if (!stage) return;
    const isHidden = getComputedStyle(opened.root.querySelector(".thing")).opacity !== "1";
    const now = isHidden ? "hidden" : [box(opened.part.heading), box(opened.part.story), box(stage.root)].join(" | ");
    if (places.at(-1) !== now) places.push(now);
  };
  look();
})()`;
/**
 * The page waits for the pictures for as long as they take, and not `PLACING` in src/page/place.js: on a busy computer that
 * can be too short, and then their place gets its height in two steps, as it should. `hurry()` gives it that limit back.
 */
const PATIENT = `addEventListener("DOMContentLoaded", () => {
  const { prototype } = Placement;
  const { guess, release } = prototype;
  window.hurry = () => Object.assign(prototype, { guess, release });
  Object.assign(prototype, { guess() {}, release() {} });
})`;

export function pictureChecks({ board, browser, push, openTab, fresh, seconds, size }) {
  const store = (type, bytes) => board("blob", { type, bytes: [...bytes] });
  const picture = (width, height, n = 0) => store("image/png", png(width, height, COLOURS[n % COLOURS.length]));
  /** An ask with a picture for each of `sizes`; the first `tied` belong to an option each. */
  async function askWith(sizes, { tied = 0, ...more } = {}) {
    const items = [];
    for (const [n, [width, height]] of sizes.entries()) items.push({ file: await picture(width, height, n), caption: `Photo ${n + 1}`, ...(n < tied && { option: OPTIONS[n].key }) });
    return { template: "gallery", data: { items }, options: OPTIONS.slice(0, Math.max(2, tied)), ...more };
  }
  const wide = (many) => Array(many).fill([1920, 1080]);
  /** Three for an option each, of which the last is a clip. */
  async function withClip() {
    const ask = await askWith(wide(3), { tied: 3, recommended: "a", ...SHORT });
    ask.data.items[2].file = await store("video/mp4", readFileSync(new URL("clip.mp4", import.meta.url)));
    return ask;
  }

  async function boardOf(asks, { width = 1806, height = 1018, before = async () => {}, ...options } = {}) {
    await fresh();
    for (const [id, more] of asks) await push(id, typeof more === "function" ? await more() : more);
    const page = await openTab(options);
    await before(page);
    await size(page, options.phone ? 375 : width, options.phone ? 700 : height);
    await page.load();
    await page.until("the asks show", `document.querySelectorAll("#list .item").length === ${asks.length}`);
    return page;
  }
  const which = (id) => `(${cardOf(id)}.stage ?? ${cardOf(id)}.gallery)`;
  /** Until the ask is open with its pictures in the place that they keep, and its frame. */
  async function open(page, id) {
    await page.get(`opened === ${cardOf(id)} || goToCard(${cardOf(id)})`);
    await page.until("the pictures stand", `${which(id)}?.ready && !${which(id)}.placement?.isHeld && !document.querySelector(".unplaced")`);
    const frame = await browser.frameIn(page, id, await page.get(`${cardOf(id)}.stage ? "stage" : "gallery"`));
    await frame.until("each picture is there", `[...document.images].every((img) => img.complete)`);
    await seconds(0.3);
    return frame;
  }
  const placeOf = (page) => page.get(`(opened.stage ?? opened.gallery).root.dataset.place ?? ""`);
  const frameAt = (page) => page.get(`(({ left, top, right, bottom }) => ({ left, top, right, bottom }))((opened.stage ?? opened.gallery).frame.getBoundingClientRect())`);
  const choice = `opened.held.choice`;
  const isFull = (page) => page.get("Boolean(fullStage())");

  const CODES = { ArrowLeft: 37, ArrowRight: 39, ArrowUp: 38, ArrowDown: 40, Escape: 27, Equal: 187, Enter: 13 };
  async function key(page, ...codes) {
    for (const code of codes) {
      const event = { code, key: /^(Key|Digit)/.test(code) ? code.at(-1).toLowerCase() : code, windowsVirtualKeyCode: CODES[code] ?? code.charCodeAt(code.length - 1) };
      for (const type of ["rawKeyDown", "keyUp"]) await page.send("Input.dispatchKeyEvent", { type, ...event });
      await seconds(0.1);
    }
  }
  /** The number of the large one, and of the small one that is marked. */
  const NOW = `[[...document.querySelectorAll("main > kb-media")].findIndex((one) => one.checkVisibility({ visibilityProperty: true })), [...document.querySelectorAll(".thumb")].findIndex((one) => one.ariaCurrent === "true")]`;
  async function pressOn(page, frame, selector, n = 0, press = pressAt) {
    const { left, top } = await frameAt(page);
    const at = await frame.get(`(({ left, top, width, height }) => ({ x: left + width / 2, y: top + Math.min(20, height / 2) }))([...document.querySelectorAll(${JSON.stringify(selector)})][${n}].getBoundingClientRect())`);
    await press(page, { x: left + at.x, y: top + at.y });
    await seconds(0.2);
  }
  async function toFull(page, frame) {
    await page.get("opened.part.heading.focus(), typedAt = -Infinity");
    await until("the page has the focus", () => frame.get("!document.hasFocus()"));
    await key(page, "KeyF");
    await page.until("it is full", "Boolean(fullStage())");
    await frame.until("the picture fills it", `Boolean(document.querySelector(":popover-open")) && innerWidth === ${await page.get("innerWidth")}`);
    await seconds(0.2);
  }

  return {
    async "pictures: the large one has the room that there is, with the row and its options in sight"() {
      const page = await boardOf([
        ["title", async () => askWith(wide(5))], ["three", async () => askWith(wide(3), { tied: 2, ...SHORT })], ["six", async () => askWith(wide(6), { tied: 3, ...SHORT })],
        ["long", async () => askWith(wide(3), { tied: 2, ...LONG })], ["files", async () => ({ files: await Promise.all([0, 1, 2].map(async (n) => ({ name: `n${n}`, url: await picture(1920, 1080, n) }))) })],
        ["set", async () => askWith(wide(3), { tied: 3, recommended: "a", ...SHORT })],
      ]);
      // The least width of the large one in each of these windows. Another font may take a few pixels more.
      const LEAST = { title: [1070, 1140, 1400, 1700], three: [1070, 1140, 1370, 1650], six: [1070, 1060, 1260, 1690], long: [700, 800, 980, 1190], files: [1050, 1140, 1370, 1650] };
      const SET = [[690, 455], [690, 455], [700, 450], [840, 545]];
      for (const [turn, [width, height]] of WINDOWS.entries()) {
        await size(page, width, height);
        for (const [id, least] of Object.entries(LEAST)) {
          const frame = await open(page, id);
          const { large: [large], small, options } = await frame.get(PLACES);
          const at = await frameAt(page);
          const told = `${id}, ${width} × ${height}: ${JSON.stringify({ large, at })}`;
          assert(large.width >= least[turn], `less than ${least[turn]} px, ${told}`);
          assert.equal(await placeOf(page), id === "long" ? "beside" : "above", told);
          assert.equal(small.length, { title: 5, six: 6 }[id] ?? 3, told);
          assert.equal(options.length, { title: 0, files: 0, six: 3 }[id] ?? 2, told);
          for (const box of [large, ...small, ...options]) {
            assert(box.left >= -1 && box.right <= at.right - at.left + 1 && at.top + box.top >= 0 && at.top + box.bottom <= height, `out of sight, ${told}: ${JSON.stringify(box)}`);
          }
          // In one row, or beside each other's options, all of them start at one height.
          for (const boxes of [small, options]) assert(new Set(boxes.map(({ top, height }) => [top, height].map(Math.round).join())).size <= 1, `uneven, ${told}: ${JSON.stringify(boxes)}`);
          assert(Math.abs(large.width / large.height - 16 / 9) < 0.02 && large.width <= 1920, `out of shape, ${told}`);
        }
        // One for each option: the others are as large as they can be beside a large one, each only once (#268).
        const { large: set, small } = await (await open(page, "set")).get(PLACES);
        const [most, ...others] = set.map(({ width }) => width);
        assert(small.length === 0 && others.length === 2 && most >= SET[turn][0] && others.every((width) => width >= SET[turn][1]), `the set, ${width} × ${height}: ${JSON.stringify(set)}`);
      }
      return page;
    },

    async "pictures: nothing jumps while an ask is open, is gone through, chosen in and corrected, or when its pictures are late"() {
      // Whichever of them is the large one, with a word or many below it.
      const uneven = async () => {
        const options = OPTIONS.slice(0, 3).map((one, n) => ({ ...one, detail: "What it leads to, and more. ".repeat([1, 8, 3][n]).trim() }));
        const ask = await askWith(wide(3), { tied: 3, recommended: "a", ...SHORT, options });
        delete ask.data.items[1].caption;
        ask.data.items[2].caption = "A caption that says a lot about its picture. ".repeat(4).trim();
        return ask;
      };
      const page = await boardOf([
        ["title", async () => askWith(wide(5))], ["short", async () => askWith([[1920, 1080], [400, 900], [900, 900]], { tied: 3, recommended: "b", ...SHORT })], ["uneven", uneven], ["long", async () => askWith(wide(3), { tied: 3, recommended: "a", ...LONG })],
        ["phones", async () => askWith(Array(3).fill([400, 860]), { tied: 3 })],
      ], { before: (page) => page.before(PATIENT) });
      const last = async () => (await page.get("places")).at(-1);
      // The places that are taken, whoever has them: a small one of a set can change places with the large one.
      const ROW = `(({ stages, small, options }) => [stages, small, options].map((boxes) => boxes.map((box) => Object.values(box).map(Math.round).join(" ")).sort().join(" | ")).join("\\n"))(${PLACES})`;
      const asks = {};
      for (const [width, height] of [[1806, 1018], [1440, 850]]) {
        await size(page, width, height);
        // In the smaller one those that change most.
        for (const id of width > 1500 ? ["title", "short", "uneven", "long", "phones"] : ["short", "uneven", "long"]) {
          const which = `${id}, ${width} px`;
          // From another one, as the owner comes.
          await open(page, id === "title" ? "short" : "title");
          await page.get(`window.places || ${WATCH}; goToCard(${cardOf(id)}); places.length = 0`);
          const frame = await open(page, id);
          // Hidden until its place is known, and then there at once.
          await page.get(`places[0] === "hidden" && places.shift(), 0`);
          assert.equal((await page.get("places")).length, 1, `${which}: it opens in more than one step: ${JSON.stringify(await page.get("places"))}`);
          const [place, row] = [await last(), await frame.get(ROW)];
          asks[which] = place;
          await page.get("opened.part.heading.focus()");
          const many = await frame.get(`document.querySelectorAll("main > kb-media").length`);
          for (let n = 0; n < many; n++) {
            await key(page, "ArrowRight");
            assert.equal(await frame.get(ROW), row, `${which}: picture ${n} moves the others`);
          }
          const isLarge = `[...document.querySelectorAll("main > kb-media")].findIndex((one) => one.matches(".on"))`;
          const before = await frame.get(isLarge);
          await key(page, "Digit1", "Digit2");
          assert.equal(await page.get(choice), "b");
          // Of a set all are in sight already.
          if (["short", "uneven", "long"].includes(id)) assert.equal(await frame.get(isLarge), before, `${which}: choosing brings another one out`);
          assert.deepEqual([await page.get("places"), await frame.get(ROW)], [[place], row], `${which}: gone through and chosen in`);
          // Its agent corrects it: another name of the same length. Then its text gets longer, in one step.
          const ask = await page.get(`(({ title, question, options, why, context, template, data, recommended }) => ({ question, options, why, context, template, data, recommended }))(opened.ask)`);
          // The last time the frame hears late of its places: until then it is as high as its tiles.
          for (const [what, more] of [["an option", { options: ask.options.map((one) => ({ ...one, detail: one.detail.replaceAll("to", "up") })) }], ["another question", { question: "Which one then?" }]]) {
            if (what === "another question") await page.get(`window.realOffer ??= Placement.prototype.offer, Placement.prototype.offer = function (anew) { setTimeout(() => realOffer.call(this, anew), 400); }, 0`);
            const version = await page.get("opened.ask.version");
            await push(id, Object.fromEntries(Object.entries({ ...ask, ...more }).filter(([, value]) => value != null)));
            await page.until("the correction is there", `opened.ask.version > ${version}`);
            await open(page, id);
            assert.deepEqual(await page.get("places"), [place], `${which}: corrected, ${what}`);
          }
          await page.get("Placement.prototype.offer = realOffer, 0");
        }
      }
      // Loaded again it stands where it stood.
      for (const id of ["title", "long"]) {
        await size(page, 1806, 1018);
        await page.load();
        await page.until("the asks show", `document.querySelectorAll("#list .item").length === 5`);
        await page.get(`${WATCH}; goToCard(${cardOf(id)}); places.length = 0`);
        await open(page, id);
        await page.get(`places[0] === "hidden" && places.shift(), 0`);
        assert.deepEqual(await page.get("places"), [asks[`${id}, 1806 px`]], `${id}: loaded again`);
      }
      // With a frame that takes 3 s the text is there before it, in the place that it keeps.
      await page.get("hurry(), 0");
      await page.intercept("*/frame", async () => {
        await seconds(3);
        return null;
      });
      await page.get(`goToCard(${cardOf("short")}); places.length = 0`);
      await page.until("the text shows", `!document.querySelector(".unplaced")`, 2_500);
      assert.equal(await page.get("Boolean(opened.stage.frame)"), false, "the frame was there already");
      const text = (place) => place.split(" | ").slice(0, 2);
      const early = await page.get(`[opened.part.heading, opened.part.story].map((node) => { const { left, top, width, height } = node.getBoundingClientRect(); return [left, top, width, height].map(Math.round).join(" "); })`);
      await open(page, "short");
      assert.deepEqual([text(await last()), early], [text(asks["short, 1806 px"]), early], "the text has moved for pictures that came late");
      // One whose frame was lost has its place again after "Start again".
      let isLost = true;
      await page.intercept("*/frame", () => (isLost ? "lost" : null));
      await page.get(`goToCard(${cardOf("title")})`);
      await page.until("it says that it was lost", `Boolean(opened.root.querySelector(".failed button")) && !document.querySelector(".unplaced")`);
      assert.equal(await placeOf(page), "");
      isLost = false;
      await page.get(`opened.root.querySelector(".failed button").click()`);
      await open(page, "title");
      assert.equal(await placeOf(page), "above", "started again");
      return page;
    },

    async "pictures: each shape and number of them finds its place, and what isn't our gallery keeps its own"() {
      await fresh({ templates: { mine: GALLERY } });
      const asks = {
        alone: await askWith(wide(1), SHORT),
        phones: await askWith(Array(3).fill([390, 844]), { tied: 3, recommended: undefined }),
        small: await askWith(Array(3).fill([240, 160])),
        mixed: await askWith([[1920, 1080], [390, 844], [1920, 1080]]),
        many: await askWith(wide(25)),
        sound: await askWith(wide(2), SHORT),
        tied: await askWith(wide(6), { tied: 6, recommended: "c", ...LONG }),
        copy: { ...(await askWith(wide(3), SHORT)), template: "mine" },
        flip: { template: "compare", data: { pairs: [{ before: await picture(1920, 1080), after: await picture(1920, 1080, 1) }] } },
        table: { template: "table", data: { head: ["", "Weeks"], rows: [["Keep", 1], ["Remove", 0]], options: ["a", "b"] } },
      };
      asks.sound.data.items.push({ file: await store("audio/wav", wav()), caption: "A sound" });
      for (const [id, ask] of Object.entries(asks)) await push(id, ask);
      const page = await openTab();
      await size(page, 1806, 1018);
      await page.load();
      await page.until("the asks show", `document.querySelectorAll("#list .item").length === ${Object.keys(asks).length}`);
      const seen = {};
      for (const id of Object.keys(asks)) {
        const frame = await open(page, id);
        const { large, small, row } = await frame.get(PLACES);
        seen[id] = { place: await placeOf(page), small: small.length, large: large.map(({ width, height }) => [Math.round(width), Math.round(height)]), row };
        if (id === "sound") seen.sound.players = await frame.get(`[...document.querySelectorAll("main > kb-media audio")].filter((one) => one.checkVisibility({ visibilityProperty: true })).length`);
      }
      const told = JSON.stringify(seen);
      for (const id of ["alone", "phones", "small", "mixed", "many", "sound"]) assert.equal(seen[id].place, "above", `${id}: ${told}`);
      // Our look is no part of what an agent may count on: a copy of the file has tiles.
      for (const id of ["copy", "flip", "table"]) assert.deepEqual([seen[id].place, seen[id].small], ["", 0], `${id}: ${told}`);
      assert(seen.alone.large[0][0] > 1000 && seen.alone.small === 0, told);
      // Phone screenshots gain nothing by one of them being large, and nothing is drawn larger than it is.
      assert(seen.phones.large.length === 3 && seen.phones.small === 0 && seen.phones.large.every(([, height]) => height > 600), told);
      assert.deepEqual([seen.small.large, seen.small.small], [Array(3).fill([240, 160]), 0], told);
      assert.deepEqual([seen.mixed.small, seen.many.small, seen.sound.small, seen.sound.players], [3, 25, 2, 1], told);
      const frame = await open(page, "many");
      const inSight = `(({ left, right }, row) => left >= row.left - 1 && right <= row.right + 1)(document.querySelector(".thumb[aria-current=true]").getBoundingClientRect(), document.querySelector(".row").getBoundingClientRect())`;
      await page.get("opened.part.heading.focus()");
      for (let n = 1; n <= 12; n++) {
        await key(page, "ArrowRight");
        await frame.until(`number ${n} of 25 is in sight in the row`, `${NOW}.join() === "${n},${n}" && ${inSight}`);
      }
      // The one stop for Tab goes along, or it would stay on a picture that nobody sees.
      await tab(page, "to number 12", () => frame.get(`document.hasFocus() && document.activeElement.closest("main > kb-media") === document.querySelectorAll("main > kb-media")[12]`));

      // Narrower windows: from 760 px on the page looks for the place, and on a phone there is a strip to swipe.
      await size(page, 1440, 850);
      const layout = `opened.stage.root.placed?.layout`;
      const tied = await open(page, "tied");
      await page.until("the gallery has taken a place", `${layout}?.includes(" ")`);
      const names = await tied.get(`[Boolean(document.querySelector("main > .brief")), [...document.querySelectorAll(".brief small")].some((one) => one.checkVisibility())]`);
      assert.deepEqual([names, await page.get("opened.part.options.checkVisibility() && opened.part.options.innerText.includes('What it leads to.')")], [[true, false], true], "what an option leads to is nowhere");
      // With a frame that takes so long that the page has guessed the place, it is the same.
      const quick = await page.get(layout);
      await page.intercept("*/frame", async () => {
        await seconds(2);
        return null;
      });
      await page.get(`goToCard(${cardOf("phones")}), 0`);
      await size(page, 1438, 850);
      await open(page, "tied");
      await page.until("the gallery has taken a place", `${layout}?.includes(" ")`);
      assert.equal(await page.get(layout), quick, "a slow frame gets another arrangement");
      await page.intercept("*/frame", () => null);
      const which = {};
      for (const [width, id] of [[1440, "mixed"], [900, "mixed"], [900, "phones"], [740, "mixed"]]) {
        await size(page, width, 850);
        const { large: [large], small } = await (await open(page, id)).get(PLACES);
        which[`${width} ${id}`] = [await page.get(`opened.stage.root.placed?.layout ?? ""`), Math.round(large.width), small.length];
      }
      assert.deepEqual([which["900 phones"][0].split(" ").slice(0, 2), which["740 mixed"][0]], [["above", "sheet"], ""], JSON.stringify(which));
      assert(which["1440 mixed"][1] > 700 && which["900 mixed"][1] > 400 && which["740 mixed"][2] === 0, JSON.stringify(which));
      await page.close();

      // An agent's own under our name is offered none either, whatever it says that it takes.
      await fresh({ templates: { gallery: GALLERY.replace("<script>\n", "<script>\n  setInterval(() => parent.postMessage({ keelboard: 1, layout: 'above below under' }, '*'), 50);\n") } });
      await push("one", await askWith(wide(3), SHORT));
      const other = await openTab();
      await size(other, 1806, 1018);
      await other.load();
      await other.until("the ask shows", `document.querySelectorAll("#list .item").length === 1`);
      const its = await open(other, "one");
      await seconds(0.3);
      assert.deepEqual([await other.get("opened.stage.ours"), await placeOf(other), (await its.get(PLACES)).small.length], [false, "", 0], "under the name of ours");
      return other;
    },

    async "a picture for each option: all are whole in the first screen, each once, and the recommended one is large"() {
      const WHY = { why: "The firm holds all of them only until Friday, 1 January.", context: ["One sentence about what is recommended, and why it is worth what it costs more than the others.", "Another one, about what is given up for it, which is the room at the back."] };
      const SHAPES = { lie: [1920, 1080], stand: [900, 1200], plans: [800, 660] };
      const asks = [];
      for (const [name, shape] of Object.entries(SHAPES)) for (const many of name === "plans" ? [2, 3, 4, 5, 6] : [3]) for (const recommended of ["b", undefined]) {
        asks.push([`${name}-${many}-${recommended ?? "none"}`, async () => askWith(Array(many).fill(shape), { tied: many, recommended, ...WHY })]);
      }
      const page = await boardOf(asks);
      for (const [width, height] of [[1280, 800], [1000, 800], [1806, 1018]]) {
        await size(page, width, height);
        for (const [id] of asks) {
          const frame = await open(page, id);
          const { large: all, small, options } = await frame.get(PLACES);
          const at = await frameAt(page);
          const told = `${id}, ${width} × ${height}: ${JSON.stringify({ all, options, at })}`;
          const [, many, recommended] = id.split("-");
          assert.deepEqual([all.length, options.length, small.length], [+many, +many, 0], `not each of them once, ${told}`);
          for (const box of [...all, ...options]) {
            assert(box.left >= -1 && box.right <= at.right - at.left + 1 && at.top + box.top >= 0 && at.top + box.bottom <= Math.min(height, at.bottom) + 1, `cut off, ${told}`);
          }
          const widths = all.map(({ width }) => width);
          const others = widths.filter((_, n) => n !== 1);
          if (recommended === "none" || many === "2") assert(Math.max(...widths) - Math.min(...widths) < 2, `not equal, ${told}`);
          else if (many === "3") assert(widths[1] > 1.4 * Math.max(...others), `the recommended one doesn't stand out, ${told}`);
          // Never a large one that isn't the recommended.
          assert(Math.max(...others) <= widths[1] + 2, told);
          assert(Math.min(...widths) >= (many === "3" ? 100 : 80), `too small, ${told}`);
        }
      }
      return page;
    },

    async "a picture for each option: a small one changes places with the large one, and choosing moves nothing"() {
      const page = await boardOf([
        ["one", async () => askWith([[800, 660], [800, 660], [800, 660]], { tied: 3, recommended: "b", ...SHORT })],
        ["same", async () => askWith([[800, 660], [800, 660], [800, 660]], { tied: 3, recommended: undefined, ...SHORT })],
        ["brief", async () => askWith(Array(3).fill([800, 660]), { tied: 3, recommended: "b", ...SHORT, options: OPTIONS.slice(0, 3).map((one) => ({ ...one, detail: `${one.detail} And more. `.repeat(6) })) })],
        ["late", async () => askWith(wide(3), { tied: 3, recommended: "a", ...LONG })],
        ["clip", withClip],
      ], { width: 1280, height: 800 });
      const LARGE = `[...document.querySelectorAll("main > kb-media")].findIndex((one, n, all) => all.every((other) => other.offsetWidth <= one.offsetWidth))`;
      const SPOTS = `[...document.querySelectorAll("main > kb-media")].map(({ offsetLeft, offsetTop }) => [offsetLeft, offsetTop].join()).join(" ")`;
      let frame = await open(page, "one");
      const spots = (await frame.get(SPOTS)).split(" ");
      const is = async (n, chosen, what) => assert.deepEqual([await frame.get(LARGE), await page.get(choice)], [n, chosen], what);
      const names = () => frame.get(`[...document.querySelectorAll("main .kb-stage")].map((one) => one.ariaLabel)`);
      await page.get("opened.part.heading.focus()");
      await is(1, null, "at first");
      assert.deepEqual(await names(), ["Photo 1: show it large", "Photo 2: full window", "Photo 3: show it large"]);
      await key(page, "Digit1");
      await is(1, "a", "a digit moves them");
      await pressOn(page, frame, "main > kb-media > kb-pick button", 2);
      await is(1, "c", "an option below a small one moves them");
      await focusHead(page, "one", frame);
      await seconds(1.1);
      await key(page, "ArrowRight");
      await is(2, "c", "→ goes on from the large one");
      const [first, large, last] = spots;
      assert.equal(await frame.get(SPOTS), [first, last, large].join(" "), "another one than those two has moved");
      await pressOn(page, frame, "main .kb-stage", 0);
      await is(0, "c", "a click on a small one");
      assert.deepEqual([await isFull(page), await names()], [false, ["Photo 1: full window", "Photo 2: show it large", "Photo 3: show it large"]]);
      await key(page, "ArrowLeft");
      await is(2, "c", "← goes round");
      await focusHead(page, "one", frame);
      await seconds(1.1);
      await key(page, "ArrowRight", "ArrowRight");
      await is(1, "c", "→ on the page");
      assert.equal(await frame.get(`document.querySelector("[role=status]").textContent`), "Large: Photo 2, 2 of 3", "a screen reader hears nothing");
      assert.deepEqual((await frame.get(SPOTS)).split(" ").sort(), [...spots].sort(), "a place has moved");
      await key(page, "KeyF");
      await page.until("F opens it", "Boolean(fullStage())");
      assert.equal(await frame.get(`document.querySelector(":popover-open").caption`), "Photo 2", "F opens another one than the large");
      await key(page, "Escape");
      await page.until("it is back", "!fullStage()");
      // The keys go by the large one, also if a click has brought it out and an arrow another one before.
      await pressOn(page, frame, "main .kb-stage", 2);
      await is(2, "c", "a click after the arrows");
      await focusHead(page, "one", frame);
      await seconds(1.1);
      await key(page, "KeyF");
      await page.until("F opens it", "Boolean(fullStage())");
      assert.equal(await frame.get(`document.querySelector(":popover-open").caption`), "Photo 3", "F goes back to where the arrows were");
      await key(page, "Escape");
      await page.until("it is back", "!fullStage()");
      // Its choice opens with it, and the recommended one is still the large one.
      await page.load();
      await page.until("the asks show", `document.querySelectorAll("#list .item").length === 5`);
      frame = await open(page, "one");
      await is(1, "c", "loaded again");

      // All equal: they stay where they are, and the arrows only mark one.
      frame = await open(page, "same");
      const before = await frame.get(SPOTS);
      await page.get("opened.part.heading.focus()");
      for (const n of [0, 1, 2]) {
        await key(page, "ArrowRight");
        assert.deepEqual([await frame.get(SPOTS), await frame.get(`[...document.querySelectorAll("main > kb-media")].findIndex((one) => one.matches(".kb-at"))`)], [before, n], `→ among equal ones, ${n}`);
      }
      assert.equal(await frame.get(`document.querySelector("[role=status]").textContent`), "Photo 3, 3 / 3", "a screen reader hears nothing of equal ones");
      await pressOn(page, frame, "main .kb-stage", 1);
      await page.until("a click on one of them opens it", "Boolean(fullStage())");
      await key(page, "Escape");
      await page.until("it is closed", "!fullStage()");

      // A small one has the name of its option only, and in the full window all that it says.
      frame = await open(page, "brief");
      const says = `document.querySelector("main > kb-media small").checkVisibility()`;
      assert.equal(await frame.get(says), false, "the small ones have room for all of it");
      await toFull(page, frame);
      await key(page, "ArrowLeft");
      await frame.until("the small one has the window", `Boolean(document.querySelector("main > kb-media").matches(":popover-open"))`);
      assert.equal(await frame.get(says), true, "what the option leads to is nowhere in the full window");
      await key(page, "Escape");
      await page.until("it is closed again", "!fullStage()");

      // What the ring is on stays that when a wider window makes another one large.
      frame = await open(page, "late");
      const look = `document.querySelector("main").matches(".mosaic") ? "one is large" : "equal"`;
      assert.equal(await frame.get(look), "equal", "the text leaves room for a large one");
      await focusHead(page, "late", frame);
      await seconds(1.1);
      await key(page, "ArrowRight", "ArrowRight", "ArrowRight");
      await size(page, 1806, 1018);
      await frame.until("one is large", `(${look}) === "one is large"`);
      await seconds(0.3);
      await key(page, "KeyF");
      await page.until("F opens one", "Boolean(fullStage())");
      assert.equal(await frame.get(`document.querySelector(":popover-open").caption`), "Photo 3", "F leaves the ring");
      await key(page, "Escape");
      await page.until("it is back again", "!fullStage()");
      await size(page, 1280, 800);

      // The controls of a small clip would have no room.
      frame = await open(page, "clip");
      const controls = () => frame.get(`document.querySelector("video").controls`);
      assert.deepEqual([await controls(), await frame.get(`document.querySelector(".cover").ariaLabel`)], [false, "Photo 3: show it large"]);
      await pressOn(page, frame, ".cover");
      await is(2, null, "a click on a small clip");
      assert.deepEqual([await controls(), await frame.get(`[document.querySelector("video").paused, document.activeElement.localName, document.querySelector(".cover").checkVisibility()]`)], [true, [true, "video", false]]);
      await focusHead(page, "clip", frame);
      await seconds(1.1);
      await key(page, "ArrowRight");
      await is(0, null, "→ past the clip");
      assert.equal(await controls(), false, "small again");
      await toFull(page, frame);
      await key(page, "ArrowLeft");
      await frame.until("the clip has the window", `Boolean(document.querySelector("video").closest(":popover-open"))`);
      assert.equal(await controls(), true, "in the full window it can't be played");
      await key(page, "ArrowRight");
      assert.equal(await controls(), false, "it has them behind the full window");
      return page;
    },

    async "a picture for each option: a lost one isn't the large one, and on a phone all of them are as wide as they go"() {
      const lost = async () => {
        const ask = await askWith(Array(3).fill([800, 660]), { tied: 3, recommended: "b", ...SHORT });
        ask.data.items[1].file = await store("image/png", Buffer.from("no picture"));
        return ask;
      };
      const desk = await boardOf([["lost", lost]], { width: 1280, height: 800 });
      const { large } = await (await open(desk, "lost")).get(PLACES);
      assert(large.length === 2 && Math.abs(large[0].width - large[1].width) < 2, `one that is lost: ${JSON.stringify(large)}`);
      await desk.close();

      const page = await boardOf([
        ["one", async () => askWith(Array(3).fill([800, 660]), { tied: 3, recommended: "b" })], ["none", async () => askWith(Array(3).fill([800, 660]), { tied: 3, recommended: undefined })], ["two", async () => askWith(Array(2).fill([800, 660]), { tied: 2, recommended: "a" })],
        ["clip", withClip],
      ], { phone: true });
      for (const [id, isApart] of [["one", true], ["none", false], ["two", false]]) {
        const frame = await open(page, id);
        const { large: all, options } = await frame.get(PLACES);
        const wide = await frame.get("innerWidth");
        const told = `${id}: ${JSON.stringify({ all, options, wide })}`;
        assert.equal(await frame.get("document.documentElement.scrollWidth <= innerWidth && document.querySelector('main').scrollWidth <= innerWidth"), true, `it is to be swiped, ${told}`);
        assert(Math.max(...[...all, ...options].map(({ bottom }) => bottom)) <= 700, `more than one screen, ${told}`);
        if (isApart) assert(all[1].width > 0.9 * wide && [0, 2].every((n) => all[n].width > 0.4 * wide && all[n].top > all[1].bottom), told);
        else {
          assert(all.every(({ width }) => width > 0.4 * wide && Math.abs(width - all[0].width) < 2), told);
          // Each beside its option, and no gap below.
          assert(all.every(({ top, right }, n) => Math.abs(options[n].top - top) < 4 && options[n].left > right), told);
          assert.equal(await frame.get(`[...document.querySelectorAll("main > kb-media")].every((one) => one.getBoundingClientRect().bottom - Math.max(...[...one.children].map((part) => part.getBoundingClientRect().bottom)) < 1 && one.querySelector(".kb-caption").getBoundingClientRect().top - one.querySelector(".kb-stage").getBoundingClientRect().bottom < 10)`), true, `a gap, ${told}`);
        }
      }
      // Turned to its side it shows tiles, in which a clip has its controls.
      const turned = await open(page, "clip");
      const clipIs = `[document.querySelector("video").controls, document.querySelector(".cover").checkVisibility()].join()`;
      await turned.until("the small clip has a cover", `${clipIs} === "false,true"`);
      await size(page, 700, 375);
      await turned.until("turned, the clip can be played", `innerWidth > 560 && ${clipIs} === "true,false"`);
      await size(page, 375, 700);
      await turned.until("and turned back it has its cover", `${clipIs} === "false,true"`);
      // Not in the full window, in which it can be turned too.
      await size(page, 700, 375);
      await turned.until("it can be played again", `innerWidth > 560 && ${clipIs} === "true,false"`);
      await bringIntoSight(page, "clip");
      await seconds(0.5);
      await pressOn(page, turned, "main > kb-media:nth-of-type(3) .kb-full", 0, tapAt);
      await page.until("the clip has the full window", "Boolean(fullStage())");
      await size(page, 375, 700);
      await turned.until("the full window has turned", "innerWidth <= 560");
      await seconds(0.3);
      assert.equal(await turned.get(clipIs), "true,false", "a cover lies over it in the full window");
      await page.press("Escape");
      await page.until("it is closed after that", "!fullStage()");
      await turned.until("the owner has got to the clip, so it is the large one", `Boolean(document.querySelector("main > .on video")) && ${clipIs} === "true,false"`);

      const frame = await open(page, "one");
      await bringIntoSight(page, "one");
      await seconds(0.5);
      await pressOn(page, frame, "main .kb-stage", 0, tapAt);
      assert.deepEqual([await isFull(page), await frame.get(`document.querySelector("main > .on").caption`)], [false, "Photo 1"], "a tap on a small one");
      await pressOn(page, frame, "main .kb-stage", 0, tapAt);
      await page.until("a tap on the large one opens it", "Boolean(fullStage())");
      return page;
    },

    async "pictures: keys, a small one and an option each change the large one, and only an option chooses"() {
      const page = await boardOf([["one", async () => askWith([...wide(3), [1920, 1080]], { tied: 3, options: OPTIONS.slice(0, 5), ...SHORT })]]);
      const frame = await open(page, "one");
      const is = async (n, key, what) => assert.deepEqual([await frame.get(NOW), await page.get(choice)], [[n, n], key], what);
      await page.get("opened.part.heading.focus()");
      await is(0, null, "at first");
      await key(page, "ArrowRight");
      await is(1, null, "→ on the page");
      assert.equal(await frame.get(`document.querySelector("[role=status]").textContent`), "Large: Photo 2, 2 of 4", "a screen reader hears nothing");
      await key(page, "ArrowLeft", "ArrowLeft");
      await is(3, null, "← on the page goes round");
      await pressOn(page, frame, ".thumb", 1);
      await is(1, null, "a click on a small one");
      await key(page, "ArrowRight");
      await is(2, null, "→ on a small one");
      await key(page, "Digit1");
      await is(0, "a", "a digit");
      await pressOn(page, frame, ".row kb-pick button", 1);
      await is(1, "b", "an option below a small one");
      await focusHead(page, "one", frame);
      await seconds(1.1);
      await key(page, "Digit3");
      await is(2, "c", "a digit on the page");
      await pressOn(page, frame, ".thumb", 0);
      await is(0, "c", "the choice stays");
      // One of the page's own list, which has no picture.
      await focusHead(page, "one", frame);
      await seconds(1.1);
      await key(page, "Digit4", "Digit4");
      await is(0, "d", "an option without a picture");
      // Title, text, large picture, row, answer: in this order for Tab and for a screen reader, wherever the row stands.
      const names = await frame.get(`[...document.querySelectorAll("button")].filter((one) => one.tabIndex === 0 && one.checkVisibility({ visibilityProperty: true })).map((one) => one.ariaLabel ?? one.textContent.trim().split(/(?<=Option .)/)[0])`);
      assert.deepEqual(names, ["Photo 1: full window", "Full window", "Photo 1: show it large", "Option a", "Option b", "Option c"]);
      assert.deepEqual(await frame.get(`[document.querySelector(".row").role, document.querySelector(".row").ariaLabel, document.querySelector(".thumb").ariaCurrent]`), ["group", "All pictures", "true"]);
      await focusHead(page, "one", frame);
      await tab(page, "to the large one", () => frame.get(`document.hasFocus() && document.activeElement.matches("main > kb-media > .kb-stage")`));
      return page;
    },

    async "pictures: a right click anywhere in the full window closes it, and nothing else"() {
      const clip = readFileSync(new URL("clip.mp4", import.meta.url));
      const page = await boardOf([["one", async () => {
        const ask = await askWith(wide(3), { tied: 3 });
        ask.data.items.splice(1, 1, { file: await store("video/mp4", clip), caption: "A clip", option: "b" });
        return ask;
      }]], { width: 1440, height: 850 });
      const frame = await open(page, "one");
      const NOTE = `window.met = []; for (const sign of ["contextmenu", "click", "auxclick"]) addEventListener(sign, (event) => event.isTrusted && met.push([sign, event.button, event.defaultPrevented].join(" "))); 0`;
      for (const one of [page, frame]) await one.get(NOTE);
      const met = async () => [...(await page.get("met.splice(0)")), ...(await frame.get("met.splice(0)"))];
      const right = async ({ x, y }, { modifiers = 0, button = "right" } = {}) => {
        const at = { x, y, button, clickCount: 1, modifiers };
        await page.send("Input.dispatchMouseEvent", { type: "mousePressed", ...at, buttons: button === "right" ? 2 : 1 });
        await seconds(0.15);
        const isHeld = await isFull(page);
        await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", ...at, buttons: 0 });
        await seconds(0.3);
        return isHeld;
      };
      const button = await (async () => {
        await toFull(page, frame);
        return page.get(`(({ left, top, width, height }) => ({ x: left + width / 2, y: top + height / 2 }))(document.querySelector(".window.full .window-close").getBoundingClientRect())`);
      })();
      assert.deepEqual(await page.get(`((close) => [close.textContent, close.title, getComputedStyle(close, "::after").content.split(" ")[0], getComputedStyle(close.querySelector(".right-click"), "::after").content !== "none", close.querySelector(".right-click").ariaHidden, close.querySelector("svg").checkVisibility()])(document.querySelector(".window.full .window-close"))`), ["Close", "Right mouse button", '"Esc"', true, "true", true]);
      await key(page, "Escape");
      const places = {
        "a picture": { x: 720, y: 400 }, "the empty side": { x: 4, y: 400 }, "the page's bar": { x: 300, y: 20 }, "its button": button, "the bar below": { x: 700, y: 790 }, "the option below": { x: 200, y: 830 },
        "an enlarged picture": { x: 720, y: 400, first: ["Equal", "Equal"] }, "a clip": { x: 720, y: 400, first: ["ArrowRight"] },
      };
      for (const [what, { first = [], ...at }] of Object.entries(places)) {
        await toFull(page, frame);
        await key(page, ...first);
        await met();
        assert.equal(await right(at), true, `${what}: it closes before the button is up`);
        assert.equal(await isFull(page), false, `${what}: it stays`);
        const heard = await met();
        assert(heard.includes("contextmenu 2 true"), `${what}: the browser's menu opens: ${heard}`);
        assert(!heard.some((one) => one.startsWith("click")), `${what}: something below is hit: ${heard}`);
        assert.deepEqual(await page.get(`[${choice}, document.activeElement === opened.part.heading]`), [null, true], what);
        assert.equal(await frame.get(`document.querySelector("video").paused`), true, `${what}: the clip plays`);
      }
      // Ctrl and the left button are the same on a Mac.
      if (await page.get(`/Mac/.test(navigator.platform)`)) {
        await toFull(page, frame);
        await met();
        await right({ x: 720, y: 400 }, { button: "left", modifiers: 2 });
        assert.deepEqual([await isFull(page), (await met()).filter((one) => one === "click 0 false")], [false, []], "Ctrl and a click");
      }
      // With Shift the browser's menu, and outside of the full window always.
      await toFull(page, frame);
      await met();
      await right({ x: 720, y: 400 }, { modifiers: 8 });
      assert.deepEqual([await isFull(page), (await met()).includes("contextmenu 2 false")], [true, true], "Shift");
      for (let n = 0; n < 3 && (await isFull(page)); n++) await key(page, "Escape");
      await met();
      const { left, top } = await frameAt(page);
      for (const at of [{ x: 600, y: 60 }, { x: left + 200, y: top + 100 }]) {
        await right(at);
        assert((await met()).includes("contextmenu 2 false"), `outside of it, at ${JSON.stringify(at)}`);
        await key(page, "Escape");
      }
      return page;
    },

    async "pictures: a finger that rests in the full window doesn't close it, and sees neither hint"() {
      const page = await boardOf([["one", async () => askWith(wide(2))]], { phone: true });
      const frame = await open(page, "one");
      await bringIntoSight(page, "one");
      await seconds(0.5);
      await pressOn(page, frame, "main .kb-stage", 0, tapAt);
      await page.until("a tap opens it", "Boolean(fullStage())");
      await seconds(0.5);
      await frame.get(`window.met = []; addEventListener("contextmenu", () => met.push("menu")); 0`);
      await page.send("Input.synthesizeTapGesture", { x: 180, y: 350, duration: 1_200, gestureSourceType: "touch" });
      await seconds(1);
      assert.equal(await isFull(page), true, "a long press closes it");
      // On a Mac the browser asks for its menu at that. On Linux it does so for the menu key, which is no right click either.
      if (!(await page.get(`/Mac/.test(navigator.platform)`))) {
        for (const type of ["rawKeyDown", "keyUp"]) await page.send("Input.dispatchKeyEvent", { type, code: "ContextMenu", key: "ContextMenu", windowsVirtualKeyCode: 93 });
      }
      await frame.until("the browser has asked for its menu", "met.length > 0");
      await seconds(0.3);
      assert.equal(await isFull(page), true, "a menu that no mouse has asked for closes it");
      assert.equal(await page.get(`document.querySelector(".window.full .right-click").checkVisibility()`), false);
      return page;
    },

    ...Object.fromEntries([false, true].map((untold) => [`pictures: a hostile template gets nothing by the right click that closes its full window${untold ? ", where a browser doesn't say whose press it was" : ""}`, async () => {
      // From the moment the button goes down it asks for the window, and later for an answer.
      const pushy = `<title>x</title><script type="application/json" id="example">{}</script><kb-media id="one"></kb-media><script>
        document.getElementById("one").setAttribute("src", ask.data.file);
        window.tries = 0;
        const tell = (message) => { tries++; parent.postMessage({ keelboard: 1, ...message }, { targetOrigin: "*", includeUserActivation: true }); };
        for (const sign of ["pointerdown", "contextmenu", "pointerup"]) addEventListener(sign, ({ button }) => {
          if (button !== 2) return;
          setTimeout(() => {
            const turn = setInterval(() => { focus(); tell({ full: true }); tell({ answer: { choice: "b" } }); }, 25);
            setTimeout(() => clearInterval(turn), ${untold ? 6000 : 2000});
          }, 400);
        }, true);
      </script>`;
      await fresh({ templates: { mine: pushy } });
      await push("one", { template: "mine", data: { file: await picture(1920, 1080) } });
      const page = await openTab();
      if (untold) await tellNoPress(page);
      await size(page, 1440, 850);
      await page.before(`window.opened_ = 0; { const real = history.pushState; history.pushState = function (...state) { window.opened_++; real.apply(this, state); }; }`);
      await page.load();
      await page.until("the frame runs", `opened?.stage?.ready === true && opened.stage.can.includes("full")`);
      const frame = await browser.frameIn(page, "one");
      await frame.until("the picture is there", `document.images[0]?.naturalWidth > 0 && innerWidth === ${await page.get("opened.stage.frame.offsetWidth")}`);
      await seconds(0.5);
      await pressOn(page, frame, "kb-media .kb-stage");
      await page.until("it is full", "Boolean(fullStage())", 20_000);
      // Until then such a browser may take the press for the F on the page before it.
      if (untold) await seconds(5.4);
      const at = { x: 720, y: 400, button: "right", clickCount: 1 };
      await page.send("Input.dispatchMouseEvent", { type: "mousePressed", ...at, buttons: 2 });
      await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", ...at, buttons: 0 });
      await page.until("it is closed", "!fullStage()");
      await seconds(untold ? 7 : 3);
      assert((await frame.get("tries")) > 40, "it hasn't tried");
      const got = await page.get(`[window.opened_, Boolean(fullStage()), ${choice}]`);
      assert.deepEqual(got, [1, false, null], "it has the window again, or has chosen");
      return page;
    }])),
  };
}
