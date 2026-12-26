// One large picture and a row of the others, the place that they and the text take (#123), and the right button in the
// full window. `check.mjs` runs these with its own helpers.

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

  async function boardOf(asks, { width = 1806, height = 1018, before = async () => {}, ...options } = {}) {
    await fresh();
    for (const [id, more] of asks) await push(id, typeof more === "function" ? await more() : more);
    const page = await openTab(options);
    await before(page);
    await size(page, options.phone ? 375 : width, options.phone ? 700 : height);
    await page.load();
    await page.until("the asks show", `document.querySelectorAll("#list button").length === ${asks.length}`);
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
        ["title", async () => askWith(wide(5))], ["three", async () => askWith(wide(3), { tied: 3, ...SHORT })], ["six", async () => askWith(wide(6), { tied: 3, ...SHORT })],
        ["long", async () => askWith(wide(3), { tied: 3, ...LONG })], ["files", async () => ({ files: await Promise.all([0, 1, 2].map(async (n) => ({ name: `n${n}`, url: await picture(1920, 1080, n) }))) })],
      ]);
      // The least width of the large one in each of these windows. Another font may take a few pixels more.
      const LEAST = { title: [1070, 1140, 1400, 1700], three: [1070, 1140, 1370, 1650], six: [1070, 1060, 1260, 1690], long: [700, 800, 980, 1190], files: [1050, 1140, 1370, 1650] };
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
          assert.equal(options.length, id === "title" || id === "files" ? 0 : 3, told);
          for (const box of [large, ...small, ...options]) {
            assert(box.left >= -1 && box.right <= at.right - at.left + 1 && at.top + box.top >= 0 && at.top + box.bottom <= height, `out of sight, ${told}: ${JSON.stringify(box)}`);
          }
          // In one row, or beside each other's options, all of them start at one height.
          for (const boxes of [small, options]) assert(new Set(boxes.map(({ top, height }) => [top, height].map(Math.round).join())).size <= 1, `uneven, ${told}: ${JSON.stringify(boxes)}`);
          assert(Math.abs(large.width / large.height - 16 / 9) < 0.02 && large.width <= 1920, `out of shape, ${told}`);
        }
      }
      return page;
    },

    async "pictures: nothing jumps while an ask is open, is gone through, chosen in and corrected, or when its pictures are late"() {
      const page = await boardOf([
        ["title", async () => askWith(wide(5))], ["short", async () => askWith([[1920, 1080], [400, 900], [900, 900]], { tied: 3, ...SHORT })], ["long", async () => askWith(wide(3), { tied: 3, ...LONG })],
        ["phones", async () => askWith(Array(3).fill([400, 860]), { tied: 3 })],
      ], { before: (page) => page.before(PATIENT) });
      const last = async () => (await page.get("places")).at(-1);
      const ROW = `JSON.stringify(((all) => [all.stages[0], all.small, all.options])(${PLACES}), (key, value) => (typeof value === "number" ? Math.round(value) : value))`;
      const asks = {};
      for (const [width, height] of [[1806, 1018], [1440, 850]]) {
        await size(page, width, height);
        // In the smaller one those that change most.
        for (const id of width > 1500 ? ["title", "short", "long", "phones"] : ["short", "long"]) {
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
          await key(page, "Digit1", "Digit2");
          assert.equal(await page.get(choice), "b");
          assert.deepEqual([await page.get("places"), await frame.get(ROW)], [[place], row], `${which}: gone through and chosen in`);
          // Its agent corrects it: another name of the same length. Then its text gets longer, in one step.
          const ask = await page.get(`(({ title, question, options, why, context, template, data, recommended }) => ({ question, options, why, context, template, data, recommended }))(opened.ask)`);
          // The last time the frame hears late of its places: until then it is as high as its tiles.
          for (const [what, more] of [["an option", { options: ask.options.map((one) => ({ ...one, detail: "What it leads up." })) }], ["another question", { question: "Which one then?" }]]) {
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
        await page.until("the asks show", `document.querySelectorAll("#list button").length === 4`);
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
        phones: await askWith(Array(3).fill([390, 844]), { tied: 3 }),
        small: await askWith(Array(3).fill([240, 160])),
        mixed: await askWith([[1920, 1080], [390, 844], [1920, 1080]]),
        many: await askWith(wide(25)),
        sound: await askWith(wide(2), SHORT),
        tied: await askWith(wide(6), { tied: 6, ...LONG }),
        copy: { ...(await askWith(wide(3), SHORT)), template: "mine" },
        flip: { template: "compare", data: { pairs: [{ before: await picture(1920, 1080), after: await picture(1920, 1080, 1) }] } },
        table: { template: "table", data: { head: ["", "Weeks"], rows: [["Keep", 1], ["Remove", 0]], options: ["a", "b"] } },
      };
      asks.sound.data.items.push({ file: await store("audio/wav", wav()), caption: "A sound" });
      for (const [id, ask] of Object.entries(asks)) await push(id, ask);
      const page = await openTab();
      await size(page, 1806, 1018);
      await page.load();
      await page.until("the asks show", `document.querySelectorAll("#list button").length === ${Object.keys(asks).length}`);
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
      const names = await (await open(page, "tied")).get(`[document.querySelector(".row").matches(".brief"), [...document.querySelectorAll(".row small")].some((one) => one.checkVisibility())]`);
      assert.deepEqual([names, await page.get("opened.part.options.checkVisibility() && opened.part.options.innerText.includes('What it leads to.')")], [[true, false], true], "what an option leads to is nowhere");
      const which = {};
      for (const [width, id] of [[1440, "mixed"], [900, "mixed"], [900, "phones"], [740, "mixed"]]) {
        await size(page, width, 850);
        const { large: [large], small } = await (await open(page, id)).get(PLACES);
        which[`${width} ${id}`] = [await page.get(`opened.stage.root.placed?.layout ?? ""`), Math.round(large.width), small.length];
      }
      assert.deepEqual([which["900 phones"][0].split(" ").slice(0, 2), which["740 mixed"][0]], [["above", "aside"], ""], JSON.stringify(which));
      assert(which["1440 mixed"][1] > 700 && which["900 mixed"][1] > 400 && which["740 mixed"][2] === 0, JSON.stringify(which));
      await page.close();

      // An agent's own under our name is offered none either, whatever it says that it takes.
      await fresh({ templates: { gallery: GALLERY.replace("<script>\n", "<script>\n  setInterval(() => parent.postMessage({ keelboard: 1, layout: 'above below under' }, '*'), 50);\n") } });
      await push("one", await askWith(wide(3), SHORT));
      const other = await openTab();
      await size(other, 1806, 1018);
      await other.load();
      await other.until("the ask shows", `document.querySelectorAll("#list button").length === 1`);
      const its = await open(other, "one");
      await seconds(0.3);
      assert.deepEqual([await other.get("opened.stage.ours"), await placeOf(other), (await its.get(PLACES)).small.length], [false, "", 0], "under the name of ours");
      return other;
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
