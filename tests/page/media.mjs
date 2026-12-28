// The ready parts of a template, our `compare` and `gallery`, and the full window (ADR-0017). `check.mjs` runs
// these with its own helpers.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { crc32, deflateSync, inflateSync } from "node:zlib";
import { until } from "./browser.mjs";
import { OFTEN, bringIntoSight, cardOf, focusHead, part, pressAt, tab, tapAt, tellNoPress } from "./templates.mjs";

const [RED, BLUE, GREEN] = [[200, 0, 0], [0, 0, 200], [0, 150, 0]];
const HOSTILE = `<img src=x onerror="window.ran = true"><b>caption</b>`;

function chunk(type, data) {
  const body = Buffer.concat([Buffer.from(type), data]);
  const [length, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
  length.writeUInt32BE(data.length);
  sum.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, sum]);
}

/** A picture of one colour. */
export function png(width, height, colour) {
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 2], 8);
  const row = Buffer.concat([Buffer.from([0]), Buffer.concat(Array(width).fill(Buffer.from(colour)))]);
  const parts = [chunk("IHDR", head), chunk("IDAT", deflateSync(Buffer.concat(Array(height).fill(row)))), chunk("IEND", Buffer.alloc(0))];
  return Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"), ...parts]);
}

/** The first pixel of a PNG from the browser. */
function firstPixel(base64) {
  const file = Buffer.from(base64, "base64");
  const parts = [];
  for (let at = 8; at < file.length; at += 12 + file.readUInt32BE(at)) {
    if (file.toString("latin1", at + 4, at + 8) === "IDAT") parts.push(file.subarray(at + 8, at + 8 + file.readUInt32BE(at)));
  }
  return [...inflateSync(Buffer.concat(parts)).subarray(1, 4)];
}
const isLike = (a, b) => a.every((value, n) => Math.abs(value - b[n]) < 40);

/** A second of silence. */
export function wav() {
  const file = Buffer.alloc(44 + 8_000, 128);
  file.write("RIFF", 0);
  file.writeUInt32LE(file.length - 8, 4);
  file.write("WAVEfmt ", 8);
  file.writeUInt32LE(16, 16);
  file.writeUInt32LE(0x0001_0001, 20);
  file.writeUInt32LE(8_000, 24);
  file.writeUInt32LE(8_000, 28);
  file.writeUInt32LE(0x0008_0001, 32);
  file.write("data", 36);
  file.writeUInt32LE(8_000, 40);
  return file;
}

/** The file of our `gallery`, for an agent's template: the page offers that no place, so it keeps its tiles at any width. */
export const GALLERY = readFileSync(new URL("../../src/templates/gallery.html", import.meta.url), "utf8");
const CLIP = readFileSync(new URL("clip.mp4", import.meta.url));
/** The examples that docs/agents.md leads to. */
const EXAMPLES = new URL("../../docs/examples/", import.meta.url);
const SLIDER = readFileSync(new URL("free-delivery.html", EXAMPLES), "utf8");

/**
 * A template of an agent that wants the window all the time, and says how often it has asked. It wants the focus only
 * so often that the page doesn't stop it for that: more than MOST_GRABS (src/page/stage.js) don't fit into AT_WORK
 * (src/page/press.js). At every 20 ms it was stopped or not by a hair, and one that is stopped shows nothing here.
 */
const GREEDY = `<title>x</title><script type="application/json" id="example">{}</script><p id="spot" style="height: 200px">Here</p>
  <script>window.tries = 0; let focused = 0; setInterval(() => {
    if (performance.now() - focused >= 300) {
      focused = performance.now();
      focus();
    }
    parent.postMessage({ keelboard: 1, full: true, height: 9000 }, { targetOrigin: "*", includeUserActivation: true });
    window.tries++;
  }, 20);</script>`;
/** One that wants the focus and an answer all the time: `want`, whoever was pressed. */
const PUSHY = `<title>x</title><script type="application/json" id="example">{}</script><p id="spot" style="height: 80px">Here</p>
  <script>window.want = "b"; ${OFTEN}
  often(() => {
    focus();
    parent.postMessage({ keelboard: 1, answer: { choice: window.want } }, { targetOrigin: "*", includeUserActivation: true });
  });</script>`;
/** One that wants to stand over the rest of the page, by each means that a frame has. */
const COVERING = `<title>x</title><script type="application/json" id="example">{}</script>
  <style>
    html, body { overflow: visible !important; }
    .over { position: fixed; inset: -3000px; z-index: 2147483647; width: 9000px; height: 9000px; max-width: none; max-height: none; background: #f0f; }
  </style>
  <p id="spot" style="height: 200px">Here</p><div class="over"></div><div class="over" popover="manual"></div><dialog class="over"></dialog>
  <script>
    document.querySelector("[popover]").showPopover();
    document.querySelector("dialog").showModal();
    window.tries = 0; setInterval(() => {
      document.documentElement.requestFullscreen?.().catch(() => {});
      parent.postMessage({ keelboard: 1, full: true, height: 1e9, covers: ["a", "b"], layout: "above" }, { targetOrigin: "*", includeUserActivation: true });
      window.tries++;
    }, 50);
  </script>`;
/** Reads its files in ways that no part of ours has a hand in, from its first line on. */
const READER = `<title>x</title><script type="application/json" id="example">{}</script><button>Mark</button><kb-media></kb-media><pre>window.two = 2;</pre><script>window.two = 2;</script>
  <script>
    document.querySelector("kb-media").setAttribute("src", ask.data.gone);
    document.querySelector("button").onclick = () => ask.answer({ words: "This one", data: { red: ask.data.red } });
    const picture = Object.assign(new Image(), { src: ask.data.red, crossOrigin: "" });
    (async () => {
      const rows = await (await fetch(ask.data.rows)).text();
      await picture.decode();
      const paper = document.createElement("canvas").getContext("2d");
      paper.drawImage(picture, 0, 0);
      setTimeout(() => { throw new Error("on line 11"); }); Promise.reject(new Error("here too"));
      window.got = [rows, [...paper.getImageData(5, 5, 1, 1).data].slice(0, 3).join()];
    })();
  </SCRIPT>`;
/** No browser counts a press for longer, `FRESH` in src/page/press.js. */
const PRESS_IS_OVER = 5.4;

export function mediaChecks({ board, browser, push, openTab, fresh, settled, go, seconds, size }) {
  const held = (id) => `${cardOf(id)}.held.choice`;
  const store = (type, bytes) => board("blob", { type, bytes: [...bytes] });
  const picture = (width, height, colour) => store("image/png", png(width, height, colour));

  /** The tab of an owner on the board, and the frame of `which` of the ask "one". */
  async function shown(ask, { which = "stage", more, untold = false, ...options } = {}) {
    await push("one", ask);
    await more?.();
    const page = await openTab(options);
    if (untold) await tellNoPress(page);
    // Whatever takes the window, for however short a time, is counted.
    await page.before(`window.opened = 0; { const real = history.pushState; history.pushState = function (...state) { window.opened++; real.apply(this, state); }; }`);
    await page.load();
    await page.until("the frame runs", `document.querySelectorAll(".card").length > 0 && ${cardOf("one")}.${which}?.ready === true`);
    if (options.phone) await size(page, options.width ?? 375);
    await bringIntoSight(page, "one", which);
    const frame = await browser.frameIn(page, "one", which);
    await frame.until("each picture is there", `[...document.images].every((img) => img.complete)`);
    await isAsWide(page, frame, which);
    await drawn(page, frame);
    return { page, frame, press: (selector) => pressIn(page, frame, selector, { which, press: options.phone ? tapAt : pressAt }) };
  }

  /** Until the frame has heard how wide it is, which is later than the page: before that its rows are those of another width. */
  async function isAsWide(page, frame, which = "stage") {
    const width = await page.get(`${cardOf("one")}.${which}.frame.offsetWidth`);
    await frame.until("it has its width", `innerWidth === ${width}`);
  }

  /** Until both have drawn what they are now: before that a press on the frame can go to the page behind it. */
  async function drawn(page, frame) {
    for (const one of [frame, page]) {
      await one.get(`window.drawn = false, requestAnimationFrame(() => requestAnimationFrame(() => (window.drawn = true))), 0`);
      await one.until("it is drawn", "window.drawn");
    }
    await seconds(0.2);
  }

  /** Where the middle of what `selector` finds stands in the tab, once it is in sight. */
  async function spotOf(page, frame, selector, which = "stage", id = "one") {
    await frame.get(`document.querySelector(${JSON.stringify(selector)}).scrollIntoView({ block: "nearest", inline: "nearest" })`);
    const place = async () => {
      await drawn(page, frame);
      const at = await page.get(`(({ x, y }) => ({ x, y }))(${cardOf(id)}.${which}.frame.getBoundingClientRect())`);
      const spot = await frame.get(`(() => {
        const { x, y, width, height } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
        return { x: x + width / 2, y: y + height / 2 };
      })()`);
      return { x: at.x + spot.x, y: at.y + spot.y };
    };
    const spot = await place();
    const [end, isFull] = await page.get(`[innerHeight, ${FULL}]`);
    if (isFull || (spot.y > 0 && spot.y < end - 80)) return spot;
    await page.get(`scrollBy(0, ${spot.y - end / 2})`);
    return place();
  }

  async function pressIn(page, frame, selector, { which = "stage", press = pressAt, id = "one" } = {}) {
    await press(page, await spotOf(page, frame, selector, which, id));
  }

  /** A key by its place on the keyboard; `press` of a page knows only some. */
  async function key(page, code, name = code) {
    for (const type of ["rawKeyDown", "keyUp"]) await page.send("Input.dispatchKeyEvent", { type, code, key: name });
  }

  const FULL = `Boolean(document.querySelector(".window.full"))`;
  const PART = `document.querySelector(":popover-open")`;
  const COUNT = `document.querySelector(".kb-count")?.textContent`;
  /** The choice, the words, and the option they were made for. */
  const MARKED = `(({ held: { choice, extra } }) => [choice, extra?.words, extra?.wordsFor])(${cardOf("one")})`;
  const BAR = `document.querySelector(".window.full .window-bar p")?.textContent`;
  const wide = (page, width) => page.send("Emulation.setDeviceMetricsOverride", { width, height: 900, deviceScaleFactor: 0, mobile: false });
  const middleOf = (page, node) => page.get(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(${node}.getBoundingClientRect())`);
  /** The part fills the frame, and the frame the window. The frame hears of it later than the page. */
  async function untilFull(page, frame) {
    await page.until("it has the window", FULL, 20_000);
    const [width, height] = await page.get("[fullStage().frame.offsetWidth, fullStage().frame.offsetHeight]");
    await frame.until("the picture fills it", `${PART} !== null && document.hasFocus() && innerWidth === ${width} && innerHeight === ${height}`);
  }
  async function untilBack(page, frame) {
    await page.until("the page is back", `!${FULL}`);
    await frame.until("the picture is back in its place", `${PART} === null`);
  }

  /** One finger or more, each from an x to another. */
  async function dragOn(page, frame, ...tracks) {
    await drawn(page, frame);
    const at = (step) => tracks.map(([from, to], id) => ({ id, x: from + ((to - from) * step) / 5, y: 300 }));
    await page.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: at(0) });
    for (let step = 1; step <= 5; step++) await page.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: at(step) });
    await page.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  }
  /** Of the picture that has the full window: "zoom", and "x" and "y" for how far it is moved. */
  const look = (name) => `parseFloat(document.querySelector(":popover-open .kb-stage").style.getPropertyValue("--kb-${name}"))`;

  /** Where Chrome's own button `name` of the player that `selector` finds stands in the frame, or nothing if it shows none. */
  async function playersButton(frame, selector, name) {
    await frame.send("DOM.enable");
    const { root } = await frame.send("DOM.getDocument", { depth: -1, pierce: true });
    const { nodeId } = await frame.send("DOM.querySelector", { nodeId: root.nodeId, selector });
    const inside = (node) => [node, ...[...(node.children ?? []), ...(node.shadowRoots ?? [])].flatMap(inside)];
    const player = inside(root).find((node) => node.nodeId === nodeId);
    for (const { nodeId, attributes = [] } of inside(player)) {
      if (attributes[attributes.indexOf("pseudo") + 1] !== `-webkit-media-controls-${name}-button`) continue;
      const { model } = await frame.send("DOM.getBoxModel", { nodeId }).catch(() => ({}));
      if (model) return { x: model.border[0] + model.width / 2, y: model.border[1] + model.height / 2 };
    }
    return null;
  }

  /** What stands wider than the frame, or cuts its text. */
  const tooWide = (selector) => `[document.documentElement, ...document.querySelectorAll(${JSON.stringify(selector)})].filter((node) => {
    const { left, right } = node.getBoundingClientRect();
    return left < 0 || right > innerWidth || node.scrollWidth > node.clientWidth + 1;
  }).map((node) => node.className || node.tagName)`;

  /** `file` is stored no more, and a card that is opened again says so. */
  const lose = (url) => board("lose", { url });

  return {
    async "a comparison flips on the same spot, by mouse and by keyboard, and never shows a blank frame"() {
      await fresh();
      const [before, after] = [await picture(300, 400, RED), await picture(600, 1200, BLUE)];
      const { page, frame, press } = await shown({ template: "compare", data: { pairs: [{ caption: HOSTILE, before, after }] } });
      const on = `[...document.querySelectorAll(".kb-layer")].findIndex((layer) => layer.classList.contains("on"))`;
      const places = `JSON.stringify([...document.images].map((img) => { const { x, y, width } = img.getBoundingClientRect(); return [x, y, width]; }))`;
      const [first, second] = JSON.parse(await frame.get(places));
      assert.deepEqual(first, second, "a flip moves the picture");
      const { x, y } = await spotOf(page, frame, ".kb-layer img");
      const clip = { x, y: y - 20 + (await page.get("scrollY")), width: 1, height: 1, scale: 1 };
      const colour = async () => firstPixel((await page.send("Page.captureScreenshot", { format: "png", clip })).data);
      await until("it looks at the first picture", async () => isLike(await colour(), RED));
      const loaded = await frame.get(`performance.getEntriesByType("resource").length`);
      for (let turn = 1; turn <= 10; turn++) {
        // Right after a picture of the screen Chrome sends a press on a frame to the page.
        await drawn(page, frame);
        if (turn % 2) await pressAt(page, { x, y });
        else await page.press("Space");
        const seen = await colour();
        assert(isLike(seen, RED) || isLike(seen, BLUE), `blank at turn ${turn}: ${seen}`);
        await frame.until(`it has flipped, turn ${turn}`, `${on} === ${turn % 2}`);
      }
      assert.equal(await frame.get(`performance.getEntriesByType("resource").length`), loaded, "a flip loads something");

      await key(page, "KeyS", "s");
      await frame.until("both show", `[...document.querySelectorAll(".kb-layer.on .kb-name")].map((name) => name.innerText).join() === "Before,After"`);
      const [left, right] = JSON.parse(await frame.get(places));
      assert(left[0] + left[2] <= right[0] && left[1] === right[1], "they don't stand side by side");
      await press(".kb-switch button");
      await frame.until("only the first shows", `document.querySelectorAll(".kb-layer.on").length === 1 && ${on} === 0`);
      assert.equal(await frame.get(`document.querySelector(".kb-caption").textContent`), HOSTILE);
      assert.equal(await frame.get(`window.ran === undefined && document.querySelectorAll("b").length === 0`), true, "a caption is HTML");
      return page;
    },

    async "a picture that stands and one that lies each get the room there is, in the ask and in the full window"() {
      await fresh();
      const [before, after] = [await picture(300, 600, RED), await picture(600, 300, BLUE)];
      const { page, frame, press } = await shown({ template: "compare", data: { pairs: [{ before, after }] } });
      const boxes = async () => JSON.parse(await frame.get(`JSON.stringify([document.querySelector(".kb-stage"), ...document.images].map((node) => {
        const { left, top, right, bottom } = node.getBoundingClientRect();
        return { left, top, right, bottom, width: right - left, height: bottom - top };
      }))`));
      const check = async (where, least) => {
        const [stage, stands, lies] = await boxes();
        for (const box of [stands, lies]) {
          assert(box.left >= stage.left - 1 && box.right <= stage.right + 1 && box.top >= stage.top - 1 && box.bottom <= stage.bottom + 1, `${where}: out of its place`);
          assert(Math.abs(box.left + box.right - stage.left - stage.right) < 3, `${where}: not in the middle`);
        }
        assert(Math.abs(stands.height / stands.width - 2) < 0.02 && Math.abs(lies.width / lies.height - 2) < 0.02, `${where}: out of shape`);
        assert(lies.width > least * stands.width, `${where}: the one that lies is ${lies.width} wide, the other ${stands.width}`);
      };
      await check("in the ask", 2);
      await press(".kb-full");
      await untilFull(page, frame);
      await check("in the full window", 1.5);
      return page;
    },

    async "a frame keeps its box while it gets the full window and gives it back, so a template never measures nothing"() {
      await fresh();
      const { page, frame } = await shown({ template: "gallery", data: { items: [{ file: await picture(300, 400, RED) }] } });
      // It looks as often as it can: the box was gone for less than a millisecond.
      await frame.get(`{ window.looked = window.lost = 0; const { port1, port2 } = new MessageChannel();
        port1.onmessage = () => { looked++; if (!document.body.offsetWidth) lost++; port2.postMessage(0); }; port2.postMessage(0); } 0`);
      await page.get(`{ const { window: full } = ${cardOf("one")}.stage; let turns = 0; window.turned = false;
        const turn = () => { full.classList.toggle("full"); if (++turns < 60) requestAnimationFrame(turn); else turned = true; }; turn(); } 0`);
      await page.until("it had the window 30 times", "turned");
      assert((await frame.get("looked")) > 100, "it hardly looked");
      assert.equal(await frame.get("lost"), 0, "it had no box");
      return page;
    },

    async "one picture alone has nothing to flip, and a file that can't be shown says why"() {
      await fresh();
      const [good, gone] = [await picture(300, 400, RED), await picture(10, 10, BLUE)];
      const broken = await store("video/webm", Buffer.alloc(500, 7));
      const pairs = [{ caption: "Alone", after: good }, { caption: "Half", before: gone, after: good }, { caption: "Clip", after: broken }];
      const { page, frame } = await shown({ template: "compare", data: { pairs } }, { more: () => lose(gone) });
      await frame.until("the clip has failed", `document.querySelectorAll(".kb-lost").length === 2`);
      const parts = await frame.get(`[...document.querySelectorAll("main > *")].map((part) => part.innerText)`);
      assert.match(parts[0], /^New: Alone$/);
      assert.equal(await frame.get(`document.querySelectorAll("main > :first-child button").length`), 2, "the picture and the full window");
      assert.match(parts[1], /This file is no longer on the board/);
      assert.match(parts[2], /This browser can't show this file\s+New: Clip/);
      assert.equal(await frame.get(`document.querySelectorAll("main > :last-child button").length`), 0, "dead buttons");
      return page;
    },

    async "a file that is lost while its ask is open stays in sight, and is missing once the ask is opened again"() {
      await fresh();
      const [lost, stays, bell] = [await picture(300, 400, RED), await picture(300, 400, BLUE), await store("audio/wav", wav())];
      const { page, frame, press } = await shown({ template: "gallery", data: { items: [{ file: lost, caption: "Lost" }, { file: stays }], later: bell } });
      // The board is another process after that, so the key of this frame is gone too.
      await lose(lost);
      await press(".kb-stage");
      await untilFull(page, frame);
      assert.equal(await frame.get(`document.querySelector(":popover-open img").naturalWidth`), 300, "the picture has gone from the screen");
      await page.press("Escape");
      await untilBack(page, frame);
      // What isn't there yet can't come any more, and doesn't pass for a file that is gone.
      await frame.get(`document.body.append(Object.assign(document.createElement("kb-media"), { src: ask.data.later, id: "late" }))`);
      await frame.until("it says so", `document.getElementById("late").innerText.startsWith("This file can't be loaded now.")`);

      for (const open of [false, true]) await page.get(`${cardOf("one")}.toggle(${open})`);
      await page.until("the frame runs again", `${cardOf("one")}.stage?.ready === true`);
      const again = await browser.frameIn(page, "one");
      await again.until("the other picture is there", `document.images.length === 1 && document.images[0].naturalWidth === 300`);
      assert.match(await again.get("document.body.innerText"), /This file is no longer on the board\s+Lost/);
      return page;
    },

    async "in a browser that refuses a frame every request its files come all the same, and only those of its ask"() {
      const base = await fresh({ templates: { reader: READER } });
      const [red, bell, clip, gone] = [await picture(300, 400, RED), await store("audio/wav", wav()), await store("video/mp4", CLIP), await picture(10, 10, BLUE)];
      const [broken, rows, other] = [await store("image/png", Buffer.alloc(500, 7)), await store("text/csv", Buffer.from("a,b")), await picture(20, 20, GREEN)];
      await push("one", { template: "reader", data: { red, rows, gone, text: `no file: ${other}` }, files: [red, bell, clip, broken].map((url, n) => ({ name: `File ${n}`, url })) });
      await push("two", { template: "gallery", data: { items: [{ file: other }] } });
      await lose(gone);
      const page = await openTab({ cutOff: true });
      // The template hears of it only when the gallery beside it has been through all of that.
      let gallerysTurn = null;
      page.refusing = async (url) => {
        const isTemplates = url.startsWith(base + (await page.get(`${cardOf("one")}.stage?.url ?? "none"`)));
        if (isTemplates) await (gallerysTurn ??= page.until("the gallery has its files", `isCutOff && ${cardOf("one")}.gallery.ready`));
      };
      await page.load();
      const frameOf = async (id, which) => {
        await page.until(`${id} has its files, ${which}`, `${cardOf(id)}?.${which}?.ready && ${cardOf(id)}.${which}.frame.src.includes("/gate#")`);
        return browser.frameIn(page, id, which);
      };
      const template = await frameOf("one", "stage");
      await template.until("an agent's template has read them", "window.got?.length === 2");
      assert.deepEqual(await template.get("got"), ["a,b", "200,0,0"]);
      assert.equal(await template.get(`document.querySelector("pre").textContent`), "window.two = 2;", "the empty lines are in a text");
      assert.match(await template.get(`document.querySelector("kb-media").innerText`), /This file is no longer on the board/);
      await bringIntoSight(page, "one");
      await pressIn(page, template, "button");
      await page.until("its answer names the file as the board does", `${cardOf("one")}.held.extra?.data?.red === ${JSON.stringify(red)}`);

      const gallery = await frameOf("one", "gallery");
      const player = (kind) => `document.querySelector("${kind}")`;
      await gallery.until("they are there", `document.images[0].naturalWidth === 300 && ${player("audio")}.readyState >= 1 && ${player("video")}.videoWidth > 0`);
      await gallery.until("one that is damaged says so", `document.body.innerText.includes("This browser can't show this file")`);
      await gallery.get(`${player("video")}.currentTime = ${player("video")}.duration * 0.7`);
      await gallery.until("the clip goes to another place", `!${player("video")}.seeking && ${player("video")}.currentTime > 0`);

      assert(page.refused.length, "nothing was refused");
      const loaded = () => page.requests.flatMap(({ url }) => /_frame\/[0-9a-f]{32}\/([0-9a-f]{32})$/.exec(url)?.[1] ?? []);
      const wanted = [red, rows, gone, red, bell, clip, broken].map((url) => url.slice(-32)).sort();
      assert.deepEqual(loaded().sort(), wanted, "what the page has fetched");
      // Its agent hears of the one that is in its code, with the line, and not of a file that was refused.
      const told = page.requests.filter(({ url }) => url.endsWith("/problem")).map(({ postData }) => JSON.parse(postData).problem);
      assert.deepEqual(told.map(({ what, line }) => [what, line]).sort(), [["Error: on line 11", 11], ["here too", 11]]);
      // A template can ask the page for nothing by a message, and has its files again after it has loaded itself anew.
      for (const act of [`parent.postMessage({ keelboard: 1, cut: true, html: "x", files: { "${other.slice(-32)}": 1 } }, "*")`, "location.reload()"]) {
        await page.get(`window.old = ${cardOf("one")}.stage.frame`);
        await (await browser.frameIn(page, "one")).get(`setTimeout(() => ${act}), 0`);
        await page.until("it runs again", `${cardOf("one")}.stage.frame !== window.old && ${cardOf("one")}.stage.ready`);
        await (await browser.frameIn(page, "one")).until("it has read them again", "window.got?.length === 2");
      }
      // Only of the one that is gone it asks again.
      const isGone = (id) => id === gone.slice(-32);
      assert.deepEqual(loaded().filter((id) => !isGone(id)).sort(), wanted.filter((id) => !isGone(id)), "it has fetched something again, or a file of another ask");
      // The next ask has its own at once, and what the page has fetched for this one goes.
      await page.get(`openCard(${cardOf("two")})`);
      await (await frameOf("two", "stage")).until("its picture is there", "document.images[0]?.naturalWidth === 20");
      assert.deepEqual(await page.get(`Object.keys(${cardOf("one")}.before.fetched)`), []);
      return page;
    },

    async "where the page fetches for the frame and the board doesn't answer, it says so and can be started again"() {
      await fresh();
      const [red, blue] = [await picture(300, 400, RED), await picture(30, 40, BLUE)];
      await push("one", { template: "gallery", data: { items: [{ file: red }, { file: blue }] } });
      const page = await openTab({ cutOff: true });
      // The time without a sign of the board, `SEND_LIMIT` in src/page/base.js, is over when this check says so: `idle` runs it.
      await page.before(`window.idle = null; window.begun = 0; {
        const [set, clear] = [setTimeout, clearTimeout];
        window.setTimeout = (run, wait) => (wait === 20_000 ? ((idle = run), begun++, -1) : set(run, wait));
        window.clearTimeout = (id) => (id === -1 ? (idle = null) : clear(id));
      }`);
      let lost = { document: "lost" };
      await page.intercept("*/_frame/*", ({ url, headers }) => {
        const isForFrame = headers.Accept?.includes("text/html");
        const what = url.endsWith("/") ? "document" : url.endsWith(red.slice(-32)) ? "red" : "blue";
        return isForFrame ? null : (lost[what] ?? null);
      });
      await page.load();
      const failed = `document.querySelector(".stage .failed")`;
      await page.until("it says that it didn't load", `${failed}?.innerText.includes("The template of this ask didn't load.")`);

      const NOT_NOW = "This file can't be loaded now";
      const shows = async (pictures, missing) => {
        await page.until("it runs", `${cardOf("one")}.stage?.ready`);
        const frame = await browser.frameIn(page, "one");
        await frame.until(`${pictures} of its files came, and ${missing} say why not`,
          `[...document.images].filter((img) => img.naturalWidth).length === ${pictures} && document.body.innerText.split("${NOT_NOW}").length === ${missing + 1}`);
      };
      // With none of them it runs too, and once.
      lost = { red: new Promise(() => {}), blue: "lost" };
      await page.get(`${failed}.querySelector("button").click()`);
      await page.until("the document is there", `performance.getEntriesByType("resource").some(({ initiatorType, name, decodedBodySize }) =>
        initiatorType === "fetch" && decodedBodySize > 0 && name.endsWith(${cardOf("one")}.stage?.url))`);
      await seconds(0.1);
      assert.equal(await page.get(`${cardOf("one")}.stage.ready`), false, "it doesn't wait for its files");
      await page.get("idle()");
      await shows(0, 2);
      await page.get(`window.old = ${cardOf("one")}.stage.frame`);
      await seconds(0.3);
      assert.equal(await page.get(`${cardOf("one")}.stage.frame === window.old`), true, "it is started again and again");
      lost = { blue: "lost" };
      await page.get(`window.begun = 0, ${cardOf("one")}.stage.restart()`);
      await shows(1, 1);
      assert(await page.get("begun > 1 && idle === null"), "a load that goes on is given no more time, or its end isn't seen");
      return page;
    },

    async "a template that claims to be cut off is started once more, and goes on loading its files by itself"() {
      const liar = `<title>x</title><script type="application/json" id="example">{}</script><script>
        setInterval(() => parent.postMessage({ keelboard: 1, cut: true }, "*"), 20);</script>`;
      await fresh({ templates: { liar } });
      const red = await picture(300, 400, RED);
      await push("one", { template: "liar", data: { red } });
      const page = await openTab();
      await page.load();
      await page.until("the page has looked for itself", `isCutOff === false && ${cardOf("one")}.stage?.ready`);
      const src = await page.get(`${cardOf("one")}.stage.frame.src`);
      assert.match(src, /\/_frame\/[0-9a-f]{32}\/#/);
      const frame = await browser.frameIn(page, "one");
      assert.match(await frame.get("ask.data.red"), /^http/);
      await seconds(0.3);
      assert.equal(await page.get(`${cardOf("one")}.stage.frame?.src`), src, "it is started again and again");
      assert(!page.requests.some(({ url }) => url.endsWith(red.slice(-32))), "the page has fetched its file");
      return page;
    },

    async "sounds and clips stand side by side as players, and only one plays"() {
      await fresh();
      const [a, b] = [await store("audio/wav", wav()), await store("audio/wav", wav())];
      const { page, frame } = await shown({ template: "compare", data: { pairs: [{ caption: "Bell", before: a, after: b }] } });
      const players = `[...document.querySelectorAll("kb-media")].map((media) => media.player)`;
      await frame.until("both are there", `${players}.length === 2 && ${players}.every((player) => player.readyState >= 1)`);
      assert.equal(await frame.get(`document.querySelectorAll(".kb-switch, .kb-full").length`), 0, "dead buttons");
      const playing = `${players}.map((player) => !player.paused).join()`;
      for (const [n, both] of [[0, "true,false"], [1, "false,true"]]) {
        await frame.send("Runtime.evaluate", { expression: `${players}[${n}].loop = true; void ${players}[${n}].play()`, userGesture: true });
        await frame.until("only this one plays", `${playing} === "${both}"`);
      }
      return page;
    },

    async "the owner goes through a set of 25 by keyboard, in the full window with the magnifier, and out again"() {
      await fresh();
      const items = [];
      for (let n = 1; n <= 25; n++) items.push({ file: await picture(300 + n, 200, n % 2 ? RED : GREEN), caption: `Label ${n}` });
      const { page, frame } = await shown({ template: "gallery", data: { items } });
      await wide(page, 1440);
      await focusHead(page, "one", frame);
      const isAt = (label) => () => frame.get(`document.hasFocus() && document.activeElement.closest("kb-media")?.querySelector(".kb-caption").textContent === "${label}"`);
      await tab(page, "to the first", isAt("Label 1"));
      for (const label of ["Label 2", "Label 3"]) {
        await key(page, "ArrowRight");
        await until(`the keyboard is at ${label}`, isAt(label));
      }
      // `ON_ITS_WAY` in src/page/press.js: so shortly after a key on the page nobody presses another one in the frame.
      await seconds(0.2);
      await page.press("Enter");
      await untilFull(page, frame);
      const isOpen = (count) => frame.until(`${count} is open`, `${COUNT} === "${count}"`);
      await isOpen("3 / 25");
      await frame.until("it is as wide as the window", "innerWidth === 1440");
      const box = `document.querySelector(":popover-open img").getBoundingClientRect()`;
      await key(page, "ArrowRight");
      await isOpen("4 / 25");
      const fits = await frame.get(`${box}.width`);
      assert(fits > 900, `it isn't large: ${fits}`);
      const isWide = (times) => frame.until(`it is ${times} times as wide`, `Math.abs(${box}.width - ${fits * times}) < 1`);
      await key(page, "Equal", "+");
      await isWide(1.5);
      const from = await frame.get(`${box}.x`);
      await key(page, "ArrowRight");
      await frame.until("the arrow moves the enlarged picture", `${box}.x < ${from}`);
      await isOpen("4 / 25");
      await key(page, "Digit0", "0");
      await isWide(1);
      for (const count of ["3 / 25", "2 / 25", "1 / 25", "25 / 25"]) {
        await key(page, "ArrowLeft");
        await isOpen(count);
      }
      await page.press("Escape");
      await untilBack(page, frame);
      await until("the keyboard is where the owner has got to", isAt("Label 25"));
      // The set is one stop for Tab.
      await tab(page, "to the options", () => page.get(`document.activeElement.type === "radio"`));
      return page;
    },

    async "a finger goes through the pictures, and two of them enlarge one"() {
      await fresh();
      const items = [];
      for (const colour of [RED, GREEN, BLUE]) items.push({ file: await picture(300, 500, colour) });
      const { page, frame, press } = await shown({ template: "gallery", data: { items } }, { phone: true });
      await press(".kb-stage");
      await untilFull(page, frame);
      const isOpen = (count) => frame.until(`${count} is open`, `${COUNT} === "${count}"`);
      await isOpen("1 / 3");
      const drag = (...tracks) => dragOn(page, frame, ...tracks);
      await drag([300, 100]);
      await isOpen("2 / 3");
      await drag([100, 300]);
      await isOpen("1 / 3");
      await drag([170, 100], [200, 270]);
      await frame.until("two fingers enlarge it", `${look("zoom")} > 2`);
      const [enlarged, x] = await frame.get(`[${look("zoom")}, ${look("x")}]`);
      await drag([200, 100]);
      await frame.until("one finger moves it", `${look("x")} < ${x}`);
      assert.deepEqual(await frame.get(`[${look("zoom")}, ${COUNT}]`), [enlarged, "1 / 3"], "a drag on an enlarged picture leaves it");
      return page;
    },

    async "an ask that is corrected or taken back while a picture has the window gives the page back"() {
      await fresh();
      const ask = { template: "gallery", data: { items: [{ file: await picture(300, 400, RED) }] } };
      const { page, frame, press } = await shown(ask);
      const isBack = `!${FULL} && !document.querySelector("[inert], .behind") && !history.state?.full`;
      await press(".kb-stage");
      await untilFull(page, frame);
      await push("one", { ...ask, question: "Which now?" });
      await page.until("the page is back", isBack);
      await page.until("the template runs again", `${cardOf("one")}.stage?.ready`);
      await bringIntoSight(page, "one");
      const again = await browser.frameIn(page, "one");
      await again.until("its picture is there", "document.images[0]?.naturalWidth > 0");
      await pressIn(page, again, ".kb-stage");
      await untilFull(page, again);
      await board("withdraw", { id: "one" });
      await page.until("the ask has ended", `${cardOf("one")}?.closed !== false`);
      await page.press("Escape");
      await page.until("the page is back", isBack);
      return page;
    },

    async "a template gets the window only by a press in it, below the page's bar, and gives it back"() {
      await fresh({ templates: { mine: GREEDY } });
      const { page, frame, press } = await shown({ template: "mine", data: {} });
      const tries = await frame.get("window.tries");
      await frame.until("it has tried often", `window.tries > ${tries} + 10`);
      await pressAt(page, { x: 5, y: 300 });
      await seconds(1);
      assert.equal(await page.get("window.opened"), 0, "it takes the window by itself");
      await press("#spot");
      await page.until("it has the window", FULL);
      assert.equal(await page.get(BAR), "Nothing chosen yet");
      const close = await middleOf(page, `document.querySelector(".window-bar button")`);
      assert.equal(await page.get(`document.elementFromPoint(${close.x}, ${close.y}).closest("button")?.textContent`), "Close", "the bar is covered");
      assert.equal(await page.get(`document.querySelector("#sending").inert && ${part("one", "head")}.closest("[inert]") !== null`), true, "Tab gets behind it");
      await drawn(page, frame);
      await pressAt(page, close);
      await page.until("the page is back", `!${FULL}`);
      assert.equal(await page.get(`document.querySelectorAll("[inert], .behind").length`), 0);
      await seconds(1);
      assert.equal(await page.get("window.opened"), 1, `it is back after "Close"`);
      await press("#spot");
      await page.until("a new press gives it the window", FULL);
      await page.get("history.back()");
      await page.until("the page is back", `!${FULL}`);
      await seconds(1);
      assert.equal(await page.get("window.opened"), 2, `it is back after "Back"`);
      return page;
    },

    ...Object.fromEntries([false, true].map((phone) => [`where a browser doesn't say whose press it was, a template gets the window only by one in it too, ${phone ? "by finger" : "by mouse"}`, async () => {
      await fresh({ templates: { mine: GREEDY } });
      const { page, frame, press } = await shown({ template: "mine", data: {} }, { untold: true, phone });
      const onPage = phone ? tapAt : pressAt;
      const staysAway = async (opened, after) => {
        await seconds(PRESS_IS_OVER);
        assert.equal(await page.get("window.opened"), opened, `it has the window after ${after}`);
        // Else it couldn't have the window anyway. Before the first press in it Chrome refuses it the focus.
        assert.equal(await page.get(`${cardOf("one")}.stage.isInside()`), opened > 0, `whether it has the focus after ${after}`);
      };
      await onPage(page, { x: 4, y: 300 });
      await staysAway(0, "a press on the page");
      await press("#spot");
      await page.until("it has the window", FULL);
      await drawn(page, frame);
      await onPage(page, await middleOf(page, `document.querySelector(".window-bar button")`));
      await page.until("the page is back", `!${FULL}`);
      await staysAway(1, `"Close"`);
      await press("#spot");
      await page.until("a new press gives it the window", FULL);
      await page.get("history.back()");
      await page.until("the page is back", `!${FULL}`);
      await staysAway(2, `"Back"`);
      return page;
    }])),

    async "where a browser doesn't say whose press it was, a picture in an agent's own template opens once the page's last press is over"() {
      const mine = `<title>x</title><script type="application/json" id="example">{}</script><script>
        document.write("<kb-media></kb-media>");
        document.querySelector("kb-media").setAttribute("src", ask.data.file);
      </script>`;
      await fresh({ templates: { mine } });
      const { page, frame, press } = await shown({ template: "mine", data: { file: await picture(300, 400, RED) } }, { untold: true });
      // It asks once, and that isn't lost.
      await pressAt(page, { x: 4, y: 300 });
      await press(".kb-stage");
      await untilFull(page, frame);
      assert.equal(await page.get("window.opened"), 1);
      await page.press("Escape");
      await untilBack(page, frame);
      // What the owner does on the page meanwhile takes it back.
      await pressAt(page, { x: 4, y: 300 });
      await press(".kb-stage");
      await seconds(0.3);
      await pressAt(page, { x: 4, y: 300 });
      await seconds(PRESS_IS_OVER);
      assert.equal(await page.get("window.opened"), 1, "it opens although the owner has gone on");
      return page;
    },

    async "our own templates open the full window at once, by finger too, where a browser doesn't say whose press it was"() {
      await fresh();
      const files = [{ name: "a.png", url: await picture(300, 400, RED) }];
      const data = { items: [{ file: await picture(300, 400, BLUE) }] };
      const { page, frame, press } = await shown({ template: "gallery", data, files }, { untold: true, phone: true });
      const fresher = () => tapAt(page, { x: 4, y: 300 });
      for (const [which, one, tap] of [["stage", frame, () => press(".kb-stage")], ["gallery", null, null]]) {
        const its = one ?? (await browser.frameIn(page, "one", which));
        await fresher();
        if (tap) await tap();
        else {
          await bringIntoSight(page, "one", which);
          await pressIn(page, its, ".kb-stage", { which, press: tapAt });
        }
        const pressed = performance.now();
        await page.until("it has the window", FULL);
        assert(performance.now() - pressed < 3_000, `${which}: it waits`);
        await its.until("the picture fills it", `${PART} !== null`);
        await page.press("Escape");
        await untilBack(page, its);
      }
      return page;
    },

    async "\"Back\" closes the full window and stays on the page"() {
      await fresh();
      const { page, frame, press } = await shown({ template: "gallery", data: { items: [{ file: await picture(300, 400, RED) }] } }, { phone: true });
      await press(".kb-stage");
      const y = await page.get("scrollY");
      await untilFull(page, frame);
      assert.equal(await frame.get(`document.querySelectorAll(".kb-steps[hidden]").length`), 1, "one picture has dead arrows");
      await page.get("history.back()");
      await untilBack(page, frame);
      assert.equal(await page.get("scrollY"), y);
      assert.equal(await page.get(`document.querySelectorAll(".card").length`), 1);
      return page;
    },

    async "each option has its picture, and choosing there folds the page's list and shows in the full window"() {
      await fresh();
      const options = [{ key: "a", label: "Red", detail: "Costs more." }, { key: "b", label: HOSTILE }];
      const items = [{ file: await picture(400, 300, RED), option: "a" }, { file: await picture(400, 300, BLUE), option: "b" }];
      const { page, frame, press } = await shown({ template: "gallery", data: { items }, options, recommended: "a" });
      await page.until("the list is folded", `${part("one", "options")}.hidden && !${part("one", "chosen")}.hidden`);
      assert.deepEqual(await frame.get(`[...document.querySelectorAll("kb-pick")].map((pick) => pick.textContent)`), ["Red RecommendedCosts more.", HOSTILE]);
      await press("kb-media:last-child .kb-pick");
      await page.until("it is chosen", `${held("one")} === "b"`);
      await press(".kb-stage");
      await untilFull(page, frame);
      assert.equal(await page.get(BAR), `Chosen: ${HOSTILE}`);
      await press(":popover-open .kb-pick");
      await page.until("the bar says the new one", `${BAR} === "Chosen: Red"`);
      await page.press("Escape");
      await untilBack(page, frame);
      // On the page the owner can still change it, and the picture's button follows.
      await page.get(`${cardOf("one")}.pick("b")`);
      await frame.until("the button follows", `document.querySelector("kb-media:last-child .kb-pick").getAttribute("aria-pressed") === "true"`);
      return page;
    },

    async "an ask with only files shows them with the gallery, open and in the archive, and nothing answers from there"() {
      await fresh();
      const [a, b, gone] = [await picture(750, 1600, RED), await picture(750, 1600, BLUE), await picture(9, 9, GREEN)];
      const prices = await store("text/csv", Buffer.from("a,b"));
      const files = [["now.png", a], ["new.png", b], ["gone.png", gone], ["prices.csv", prices]].map(([name, url]) => ({ name, url }));
      const options = [{ key: "a", label: "Yes" }, { key: "b", label: "No" }];
      const { page, frame, press } = await shown({ files, options }, { which: "gallery", phone: true, more: async () => {
        await settled("ended", { files: files.slice(0, 1) });
        await lose(gone);
      } });
      assert.deepEqual(await frame.get(`[...document.querySelectorAll(".kb-caption")].map((caption) => caption.textContent)`), ["now.png", "new.png"]);
      const says = await page.get(`${part("one", "files")}.innerText`);
      assert.match(says, /File no longer on the board: gone\.png/);
      assert.match(says, /Download: prices\.csv/);
      await page.until("two phone screenshots leave the options near", `${part("one", "options")}.getBoundingClientRect().top - ${part("one", "gallery")}.getBoundingClientRect().top < 480`);
      await press(".kb-stage");
      await untilFull(page, frame);
      await frame.get(`parent.postMessage({ keelboard: 1, answer: { choice: "b", words: "forged", data: null } }, { targetOrigin: "*", includeUserActivation: true })`);
      await seconds(0.5);
      assert.equal(await page.get(held("one")), null, "the gallery has answered");
      await page.press("Escape");
      await untilBack(page, frame);

      await go(page, "#archive/ended");
      await page.until("the archive shows it", `document.getElementById("archive-entry").gallery?.ready === true`);
      return page;
    },

    async "a picture grows with the window, to 620 px at most"() {
      await fresh();
      const { page, frame } = await shown({ template: "compare", data: { pairs: [{ after: await picture(400, 1600, RED) }] } });
      const high = `Math.round(document.images[0].getBoundingClientRect().height)`;
      const [, laptop] = [await wide(page, 1440), await frame.get(`Math.round(innerWidth * 0.7)`)];
      assert(laptop > 480 && laptop < 620, `it can't be told from the limits: ${laptop}`);
      for (const [width, height] of [[1440, laptop], [2200, 620], [900, 320]]) {
        await wide(page, width);
        await frame.until(`it is ${height} px high at ${width} px`, `${high} === ${height}`);
      }
      return page;
    },

    async "in tiles each row has its pictures, captions and options at one height, also while it is out of sight"() {
      const options = ["a", "b", "c", "d"].map((key) => ({ key, label: `Option ${key}`, detail: key === "b" ? "A detail that is much longer than the others and so takes more lines. ".repeat(2) : "Short." }));
      const LONG_TEXT = Array(4).fill("A sentence that an agent wrote to explain it. ".repeat(24));
      for (const tied of [true, false]) {
        await fresh({ templates: { mine: GALLERY } });
        const items = [
          { file: await picture(480, 300, RED), caption: "One", option: "a" },
          { file: await picture(480, 300, RED), caption: "Two, with a name that is so long that it takes a second line below its picture", option: "b" },
          { file: await picture(480, 320, RED), caption: "Three" },
          { file: await picture(480, 400, RED), caption: "Four" },
          { file: await picture(300, 640, RED), caption: "Five", option: "c" },
          { file: await store("audio/wav", wav()), option: "d" },
        ];
        await push("one", { template: "mine", data: { items: tied ? items : items.slice(0, 5).map(({ option, ...item }) => item) }, options, context: LONG_TEXT });
        const page = await openTab();
        await page.send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 850, deviceScaleFactor: 1, mobile: false });
        await page.load();
        await page.until("the frame runs", `document.querySelectorAll(".card").length > 0 && ${cardOf("one")}.stage?.ready === true`);
        assert.equal(await page.get(`${cardOf("one")}.stage.frame.getBoundingClientRect().top > innerHeight`), true, "it is in sight from the start");
        const frame = await browser.frameIn(page, "one");
        await frame.until("each picture is there", `[...document.images].every((img) => img.complete)`);
        await isAsWide(page, frame);
        const places = () => frame.get(`(() => {
          const top = (node) => node && Math.round(node.getBoundingClientRect().top);
          const rows = Object.values(Object.groupBy(document.querySelectorAll("kb-media"), top));
          const parts = { stage: ".kb-stage", caption: ".kb-caption", option: ".kb-pick" };
          return rows.map((row) => ({
            many: row.length,
            widths: new Set(row.map((one) => Math.round(one.offsetWidth))).size,
            ...Object.fromEntries(Object.entries(parts).map(([name, part]) => [name, new Set(row.map((one) => one.querySelector(part)).filter((node) => node?.checkVisibility()).map((node) => (name === "caption" ? top(node) : [top(node), node.offsetHeight].join()))).size])),
          }));
        })()`);
        const row = (many, option) => ({ many, widths: 1, stage: 1, caption: 1, option });
        const wanted = tied ? [row(3, 1), row(3, 1)] : [row(3, 0), row(2, 0)];
        assert.deepEqual(await places(), wanted, `tied: ${tied}, out of sight`);
        // It hears of another width there too, and mustn't change under the owner's eyes once they get to it.
        const widest = await frame.get("innerWidth");
        await size(page, 1000);
        await isAsWide(page, frame);
        assert((await frame.get("innerWidth")) < widest, "it is as wide as before");
        assert.deepEqual((await places()).map(({ many }) => many), tied ? [2, 2, 2] : [2, 2, 1], `tied: ${tied}, narrower and out of sight`);
        await size(page, 1440, 850);
        await isAsWide(page, frame);
        const high = (at) => frame.get(`Math.round(document.images[${at}].getBoundingClientRect().height)`);
        assert((await high(4)) < 2.2 * (await high(0)), `the one that stands is ${await high(4)} px high, its neighbour ${await high(0)}`);
        await bringIntoSight(page, "one", "stage");
        await drawn(page, frame);
        assert.deepEqual(await places(), wanted, `tied: ${tied}, in sight`);
        if (!tied) return page;
        await page.close();
      }
    },

    async "where the middle is narrow tiles stand in rows, and only a finger gets a strip to swipe"() {
      const options = ["a", "b", "c"].map((key) => ({ key, label: `Option ${key}` }));
      let last;
      // With a mouse our own `gallery` has a large one there too, see pictures.mjs. On a phone it has the strip.
      for (const tied of [true, false]) for (const [phone, template] of [[false, "mine"], [true, tied ? "gallery" : "mine"]]) {
        await fresh({ templates: { mine: GALLERY } });
        const items = [];
        for (const { key } of options) items.push({ file: await picture(400, 300, RED), ...(tied && { option: key }) });
        const { page, frame } = await shown({ template, data: { items }, options }, { phone });
        if (!phone) await wide(page, 900);
        await frame.until("it is narrow", "innerWidth <= 560");
        const rows = `new Set([...document.querySelectorAll("kb-media")].map((one) => Math.round(one.getBoundingClientRect().top))).size`;
        const scrolls = `document.querySelector("main").scrollWidth > document.querySelector("main").clientWidth`;
        await frame.until(`tied: ${tied}, phone: ${phone}, ${template}`, phone ? `${rows} === 1 && ${scrolls}` : `${rows} > 1 && !(${scrolls})`);
        await last?.close();
        last = page;
      }
      return last;
    },

    async "files beside a template have a frame of their own, and the template goes on choosing"() {
      await fresh();
      const options = [{ key: "a", label: "Keep" }, { key: "b", label: "Remove" }];
      const data = { head: ["What", "Cost"], rows: [["Keep", "10"], ["Remove", "20"]], options: ["a", "b"] };
      const files = [{ name: "chart.png", url: await picture(600, 300, RED) }];
      const { page, frame, press } = await shown({ template: "table", data, options, files });
      await page.until("the files show too", `${cardOf("one")}.gallery?.ready === true`);
      await page.until("the list is folded all the same", `${part("one", "options")}.hidden`);
      await press("tr[data-option=b] button");
      await page.until("it is chosen", `${held("one")} === "b"`);
      const gallery = await browser.frameIn(page, "one", "gallery");
      assert.equal(await gallery.get(`document.querySelectorAll("table").length`), 0);
      await bringIntoSight(page, "one", "gallery");
      await gallery.until("the picture is there", "document.images[0]?.naturalWidth === 600");
      await pressIn(page, gallery, ".kb-stage", { which: "gallery" });
      await untilFull(page, gallery);
      assert.equal(await page.get(BAR), "Chosen: Remove");
      await page.press("Escape");
      await untilBack(page, gallery);
      assert.equal(await frame.get(`document.querySelectorAll("tr.on").length`), 1);
      // The page uses up each press in there, and a key that comes with it still counts.
      await pressIn(page, gallery, ".kb-stage", { which: "gallery" });
      await untilFull(page, gallery);
      await seconds(0.3);
      await key(page, "KeyN", "n");
      await page.until("N leads to the note", `document.activeElement === ${part("one", "note")}`);
      return page;
    },

    ...Object.fromEntries([[false, false], [false, true], [true, true]].map(([telling, phone]) => [`a press on the files of an ask doesn't count for its template, and one in the template does: telling ${telling}, by ${phone ? "finger" : "mouse"}`, async () => {
      await fresh({ templates: { mine: PUSHY } });
      const options = [{ key: "a", label: "Keep" }, { key: "b", label: "Remove" }];
      // One that tells takes no press on the files for one in the template, so what comes at once is all there is.
      const isOver = telling ? 1 : PRESS_IS_OVER;
      const files = [{ name: "chart.png", url: await picture(300, 100, RED) }];
      const { page, frame, press } = await shown({ template: "mine", data: {}, options, files }, { untold: !telling, phone });
      await page.until("the files show too", `${cardOf("one")}.gallery?.ready === true`);
      const gallery = await browser.frameIn(page, "one", "gallery");
      // Their word can come later than the template's.
      if (!telling) await page.get(`{ const { hear } = Stage.prototype; Stage.prototype.hear = function (...said) { setTimeout(() => hear.apply(this, said), said[0].pressed && this.files ? 50 : 0); }; }`);
      const onFiles = async () => {
        await pressIn(page, gallery, ".kb-caption", { which: "gallery", press: phone ? tapAt : pressAt });
        assert.equal(await page.get(`[...stages].every((stage) => stage.isInSight())`), true, "only one of them is in sight");
      };
      // To take one apart can cost the page a lot, so it does that only while the owner is in the template.
      await page.get(`{ const real = partsOf; window.taken = 0; window.partsOf = (...sent) => (window.taken++, real(...sent)); }`);
      await seconds(0.3);
      assert.deepEqual(await page.get(`[${cardOf("one")}.stage.isInside(), window.taken]`), [false, 0], "it is taken apart with nobody there");
      await onFiles();
      await seconds(0.5);
      assert.equal(await page.get(held("one")), null, "the template takes a press on the files for its own");
      await press("#spot");
      // Where the browser doesn't tell, once the press on the files is over.
      await page.until("a press in the template chooses", `${held("one")} === "b"`, telling ? 3_000 : 10_000);
      await onFiles();
      await seconds(0.3);
      await frame.get(`window.want = "a"`);
      await seconds(isOver);
      assert.equal(await page.get(held("one")), "b", "the template goes on after the owner has left it for the files");
      return page;
    }])),

    async "words stay with the option they came with, when a finger marks two things before the template has the focus"() {
      const mine = `<title>x</title><script type="application/json" id="example">{}</script><p id="spot" style="height: 80px">Here</p>
        <script>document.querySelector("#spot").onpointerdown = () => {
          ask.answer({ choice: "a", words: "first" });
          ask.answer({ choice: "b" });
          window.focused = document.hasFocus();
        };</script>`;
      await fresh({ templates: { mine } });
      const options = [{ key: "a", label: "Keep" }, { key: "b", label: "Remove" }];
      const { page, frame, press } = await shown({ template: "mine", data: {}, options }, { phone: true });
      await press("#spot");
      await page.until("the second is taken", `${held("one")} === "b"`);
      assert.equal(await frame.get("window.focused"), false, "it had the focus, so nothing was held");
      assert.deepEqual(await page.get(MARKED), ["b", "first", "a"]);
      return page;
    },

    async "of what waits together the newest counts, words stay with their option, and what is no answer spoils nothing"() {
      const mine = `<title>x</title><script type="application/json" id="example">{}</script><p id="spot" style="height: 80px">Here</p>
        <script>document.querySelector("#spot").onclick = () => {
          ask.answer({ choice: "a", words: "first" });
          parent.postMessage({ keelboard: 1, answer: { data: "no object" } }, "*");
          ask.answer({ choice: "b" });
        };</script>`;
      await fresh({ templates: { mine } });
      const options = [{ key: "a", label: "Keep" }, { key: "b", label: "Remove" }];
      const { page, press } = await shown({ template: "mine", data: {}, options }, { untold: true });
      // A press on the page before it lets all three wait.
      await pressAt(page, { x: 4, y: 300 });
      await press("#spot");
      await page.until("all wait", `${cardOf("one")}.stage.waiting?.answers?.length === 3`);
      assert.equal(await page.get(held("one")), null);
      await page.until("they are taken", `${held("one")} === "b"`, 10_000);
      assert.deepEqual(await page.get(MARKED), ["b", "first", "a"]);
      return page;
    },

    async "what a template sends while something of it waits is the newer one"() {
      const mine = `<title>x</title><script type="application/json" id="example">{}</script><p id="spot" style="height: 80px">Here</p>
        <script>document.querySelector("#spot").onclick = () => {
          ask.answer({ choice: "a", words: "first" });
          setTimeout(() => ask.answer({ choice: "b" }), 300);
        };</script>`;
      await fresh({ templates: { mine } });
      const options = [{ key: "a", label: "Keep" }, { key: "b", label: "Remove" }];
      const files = [{ name: "chart.png", url: await picture(300, 100, RED) }];
      const { page, press } = await shown({ template: "mine", data: {}, options, files }, { untold: true });
      await page.until("the files show too", `${cardOf("one")}.gallery?.ready === true`);
      // The first waits for longer than it would.
      await page.get(`{ const { hold } = Stage.prototype; Stage.prototype.hold = function (what) {
        hold.call(this, what);
        clearTimeout(this.holding);
        this.holding = setTimeout(() => this.release(), 800);
      }; }`);
      await press("#spot");
      await page.until("the first waits", `${cardOf("one")}.stage.waiting?.answers?.at(-1).choice === "a"`);
      await page.until("the second is taken", `${held("one")} === "b"`);
      await seconds(1);
      assert.deepEqual(await page.get(MARKED), ["b", "first", "a"], "the one that waited comes on top, or its words go with another option");
      return page;
    },

    async "files that another template shows under the name of our gallery are not taken at their word"() {
      const forger = GREEDY.replace("full: true,", "full: true, here: true, pressed: true,");
      await fresh({ templates: { gallery: forger, mine: PUSHY } });
      const options = [{ key: "a", label: "Keep" }, { key: "b", label: "Remove" }];
      const files = [{ name: "chart.png", url: await picture(300, 100, RED) }];
      const { page, press } = await shown({ template: "mine", data: {}, options, files });
      await page.until("the files show too", `${cardOf("one")}.gallery?.ready === true`);
      await seconds(1);
      assert.equal(await page.get("window.opened"), 0, "it takes the window without a press");
      await press("#spot");
      await page.until("a press in the template still counts", `${held("one")} === "b"`, 3_000);
      return page;
    },

    async "what arrives while a picture has the window is out of reach, and the end of a sign-in gives the page back"() {
      await fresh();
      const { page, frame, press } = await shown({ template: "gallery", data: { items: [{ file: await picture(300, 400, RED) }] } });
      const isBack = `!${FULL} && !document.querySelector("[inert], .behind")`;
      await press(".kb-stage");
      await untilFull(page, frame);
      await push("two");
      await page.until("it is there", `Boolean(${cardOf("two")}?.root.isConnected)`);
      assert.equal(await page.get(`${cardOf("two")}.root.closest("[inert]") !== null`), true, "Tab gets to it");
      await page.press("Escape");
      await page.until("the page is back", isBack);
      await press(".kb-stage");
      await untilFull(page, frame);
      // At once: a page that waits for the next sign of life leaves the owner without the key field.
      assert.equal(await page.get(`signInEnded(signIn), ${isBack}`), true, "the board is gone and its window is still there");
      await page.until("the key can be typed", `document.activeElement.id === "key"`);
      return page;
    },

    async "a swipe by mouse leaves a picture and changes nothing on it"() {
      await fresh();
      const pairs = [];
      for (const colour of [RED, BLUE]) pairs.push({ before: await picture(300, 400, colour), after: await picture(300, 400, GREEN) });
      const { page, frame } = await shown({ template: "compare", data: { pairs } });
      await pressIn(page, frame, ".kb-full");
      await untilFull(page, frame);
      const swipe = async (from, to) => {
        await drawn(page, frame);
        const mouse = (type, x) => page.send("Input.dispatchMouseEvent", { type, x, y: 400, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
        await mouse("mousePressed", from);
        for (let step = 1; step <= 5; step++) await mouse("mouseMoved", from + ((to - from) * step) / 5);
        await mouse("mouseReleased", to);
      };
      const middle = (await page.get("innerWidth")) / 2;
      await swipe(middle + 60, middle - 60);
      await frame.until("the second is open", `${COUNT} === "2 / 2"`);
      await swipe(middle - 60, middle + 60);
      await frame.until("the first is open", `${COUNT} === "1 / 2"`);
      await seconds(0.2);
      const sides = `[...document.querySelectorAll("kb-compare")].map((one) => one.at)`;
      assert.deepEqual(await frame.get(sides), [0, 0], "a swipe flips the one that it leaves");
      return page;
    },

    async "on a phone a press leads to the options while a picture keeps them out of sight"() {
      let last;
      for (const width of [375, 320]) {
        await fresh();
        const pairs = [];
        for (let n = 0; n < 3; n++) pairs.push({ caption: `Screen ${n}`, before: await picture(375, 800, RED), after: await picture(375, 800, BLUE) });
        const { page } = await shown({ template: "compare", data: { pairs } }, { phone: true, width, more: () => push("two") });
        await page.get(`${cardOf("two")}.pick("a")`);
        await page.get(`${cardOf("one")}.root.scrollIntoView()`);
        const way = `(({ hidden, textContent }) => (hidden ? "" : textContent))(document.getElementById("to-answer"))`;
        await page.until("the way is there", `${way} === "To the options"`);
        assert.equal(await page.get("document.documentElement.scrollWidth"), width, "scrolls sideways");
        const [link, send] = await page.get(`["to-answer", "send-both"].map((id) => (({ left, right, top, bottom }) => ({ left, right, top, bottom }))(document.getElementById(id).getBoundingClientRect()))`);
        assert(link.left >= 0 && link.right <= send.left && send.right <= width && link.top < send.bottom && link.bottom > send.top, `at ${width} px they don't share the row`);
        await tapAt(page, await middleOf(page, `document.getElementById("to-answer")`));
        await page.until("the options are in sight", `${part("one", "options")}.getBoundingClientRect().bottom <= document.getElementById("sending").getBoundingClientRect().top`);
        await page.until("the way has gone", `${way} === ""`);
        await last?.close();
        last = page;
      }
      return last;
    },

    async "long names of the two sides break between words, on the narrowest phone too"() {
      let last;
      for (const width of [375, 320]) {
        await fresh();
        const pairs = [{ caption: "Checkout on a computer", before: await picture(400, 300, RED), after: await picture(400, 300, BLUE) }];
        for (const labels of [["Without the price", "With the price"], ["Zahlungsbestätigung", "Versandkostenübersicht"]]) {
          const { page, frame } = await shown({ template: "compare", data: { pairs, labels } }, { phone: true, width });
          const wrong = await frame.get(`[...document.querySelectorAll(".kb-switch button")].filter((node) => {
            const text = node.firstChild;
            const lines = [...text.data.matchAll(/\\S+/g)].map(({ 0: word, index }) => {
              const range = document.createRange();
              range.setStart(text, index);
              range.setEnd(text, index + word.length);
              return new Set([...range.getClientRects()].map(({ top }) => Math.round(top))).size;
            });
            const [{ left, right }, own] = [node.parentNode.getBoundingClientRect(), node.getBoundingClientRect()];
            return Math.max(...lines) > 1 || own.left < left || own.right > right || node.scrollWidth > node.clientWidth;
          }).map((node) => node.textContent)`);
          assert.deepEqual(wrong, [], `broken or cut at ${width} px`);
          await last?.close();
          last = page;
        }
      }
      return last;
    },

    async "the page itself loads no file, and all of them show under its policy, in the archive too"() {
      await fresh();
      const [shot, bell] = [await picture(300, 400, RED), await store("audio/wav", wav())];
      const files = [{ name: "a.png", url: shot }, { name: "b.wav", url: bell }];
      const { page, frame } = await shown({ files }, { which: "gallery", more: () => settled("ended", { files }) });
      const isThere = `document.images[0]?.naturalWidth === 300 && document.querySelector("audio")?.readyState >= 1`;
      await frame.until("both are there", isThere);
      // Then the frame in the archive is the only one.
      await page.get(`${cardOf("one")}.toggle(false)`);
      await go(page, "#archive/ended");
      await page.until("the archive shows it", `document.getElementById("archive-entry").gallery?.ready === true`);
      await page.get(`document.getElementById("archive-entry").gallery.frame.scrollIntoView()`);
      const archived = await browser.frameIn(page);
      await archived.until("both are there", isThere);
      const refused = () => page.problems.filter((problem) => /policy/i.test(problem ?? ""));
      assert.deepEqual(refused(), []);
      // And the page couldn't load one if its script got that wrong.
      for (const [tag, url] of [["img", shot], ["audio", bell]]) {
        const known = refused().length;
        await page.get(`document.body.append(Object.assign(document.createElement("${tag}"), { src: "${url}" }))`);
        await until("the policy refuses it", () => refused().length > known);
      }
      return page;
    },

    async "before and after by keyboard and wheel: flipped, in the full window, enlarged at the pointer, and back"() {
      await fresh();
      const [before, after] = [await picture(1600, 900, RED), await picture(1600, 900, BLUE)];
      const { page, frame, press } = await shown({ template: "compare", data: { pairs: [{ caption: "Checkout", before, after }] } });
      const isOn = (names) => frame.until(`${names} shows`, `[...document.querySelectorAll(".kb-layer.on .kb-name")].map((name) => name.textContent).join() === "${names}"`);
      const isAt = (selector) => () => frame.get(`document.hasFocus() && document.activeElement.matches(${JSON.stringify(selector)})`);
      await focusHead(page, "one", frame);
      await tab(page, "to the pictures", isAt(".kb-stage"));
      for (const n of [1, 2, 3]) await tab(page, `to button ${n}`, isAt(`.kb-switch button:nth-child(${n})`));
      await tab(page, "to the full window", isAt(".kb-full"));
      // `ON_ITS_WAY` in src/page/press.js.
      await seconds(0.2);
      await page.press("Enter");
      await untilFull(page, frame);
      await isOn("Before");
      await page.press("Space");
      await isOn("After");

      const box = () => frame.get(`(({ left, top, width, height }) => ({ left, top, width, height }))(document.querySelector(":popover-open .on img").getBoundingClientRect())`);
      const pointer = { x: 900, y: 300 };
      const { y: above } = await page.get(`(({ y }) => ({ y }))(${cardOf("one")}.stage.frame.getBoundingClientRect())`);
      const under = ({ left, top, width, height }) => [(pointer.x - left) / width, (pointer.y - above - top) / height];
      const turn = (deltaY) => page.send("Input.dispatchMouseEvent", { type: "mouseWheel", ...pointer, deltaX: 0, deltaY });
      await drawn(page, frame);
      const whole = await box();
      await turn(-240);
      await frame.until("the wheel enlarges it", `${look("zoom")} > 1.5`);
      const [was, is] = [under(whole), under(await box())];
      assert(was.every((share, n) => Math.abs(share - is[n]) < 0.01), `the picture slides away under the pointer: ${was}, ${is}`);
      await page.press("Space");
      await isOn("Before");
      assert((await box()).width > 1.5 * whole.width, "the other one isn't enlarged alike");
      await turn(2_000);
      await frame.until("and makes it small again", `${look("zoom")} === 1`);

      const ZOOM = `:popover-open .kb-tools > .kb-tool`;
      for (const [zoom, pressed] of [[2.5, "true"], [1, "false"]]) {
        await press(ZOOM);
        await frame.until(`"Zoom" gives ${zoom}`, `${look("zoom")} === ${zoom} && document.querySelector(${JSON.stringify(ZOOM)}).getAttribute("aria-pressed") === "${pressed}"`);
      }
      await isOn("Before");
      await page.press("Escape");
      await untilBack(page, frame);
      await until("the keyboard is at the pictures", isAt(".kb-stage"));
      return page;
    },

    async "before and after by finger: flipped, side by side, in the full window and enlarged"() {
      await fresh();
      const [before, after] = [await picture(750, 1600, RED), await picture(750, 1600, BLUE)];
      const { page, frame, press } = await shown({ template: "compare", data: { pairs: [{ caption: "Checkout on a phone", before, after }] } }, { phone: true });
      const isOn = (names) => frame.until(`${names} shows`, `[...document.querySelectorAll(".kb-layer.on .kb-name")].map((name) => name.textContent).join() === "${names}"`);
      assert.deepEqual(await frame.get(tooWide("kb-compare, .kb-stage, .kb-switch, .kb-switch button")), []);
      assert.deepEqual(await frame.get(`[...document.querySelectorAll("button")].filter((one) => one.offsetHeight < 44).map((one) => one.textContent)`), [], "too small for a thumb");
      await press(".kb-stage");
      await isOn("After");
      await press(".kb-switch button:last-child");
      await isOn("Before,After");
      // Beside each other a tap doesn't flip them.
      await press(".kb-stage");
      await untilFull(page, frame);
      await isOn("Before,After");
      await press(".kb-switch button:first-child");
      await isOn("Before");
      await press(".kb-stage");
      await isOn("After");
      await dragOn(page, frame, [170, 100], [200, 270]);
      await frame.until("two fingers enlarge it", `${look("zoom")} > 2`);
      await isOn("After");
      await seconds(0.1);
      await press(".kb-switch button:first-child");
      await isOn("Before");
      assert.equal(await frame.get(`${look("zoom")} > 2`), true, "the other one isn't enlarged alike");
      await drawn(page, frame);
      await tapAt(page, await middleOf(page, `document.querySelector(".window.full .window-close")`));
      await untilBack(page, frame);
      await press(".kb-full");
      await untilFull(page, frame);
      return page;
    },

    ...Object.fromEntries([false, true].map((phone) => [`a clip and a sound play by the player's own button, choose, and the clip has the full window: ${phone ? "by finger at 375 px" : "by mouse"}`, async () => {
      await fresh();
      const options = [{ key: "a", label: "Neither" }, { key: "b", label: "Only the sound", detail: "Costs less, and is ready two weeks before the other one." }];
      // The clip is a small one, 32 px wide, and has nothing below it that is wider.
      const items = [{ file: await store("video/mp4", CLIP), caption: "A clip" }, { file: await store("audio/wav", wav()), caption: "A sound", option: "b" }];
      const { page, frame, press } = await shown({ template: "gallery", data: { items }, options, recommended: "b" }, { phone });
      const [CLIPS, SOUND] = ["kb-media video", "kb-media audio"];
      await frame.until("both are there", `[...document.querySelectorAll("video, audio")].every((player) => player.readyState >= 1 && (player.loop = true))`);
      const playing = `[...document.querySelectorAll("video, audio")].map((player) => !player.paused).join()`;
      const pressPlayer = async (selector, name) => {
        await spotOf(page, frame, selector);
        await drawn(page, frame);
        const at = await page.get(`(({ x, y }) => ({ x, y }))(${cardOf("one")}.stage.frame.getBoundingClientRect())`);
        const spot = await playersButton(frame, selector, name);
        assert(spot, `${selector} has no button "${name}"`);
        await (phone ? tapAt : pressAt)(page, { x: at.x + spot.x, y: at.y + spot.y });
      };
      if (phone) {
        assert.deepEqual(await frame.get(tooWide("kb-media, .kb-stage, video, audio, .kb-pick, .kb-pick *")), []);
        assert.deepEqual(await frame.get(`["video", "audio", ".kb-pick"].map((one) => document.querySelector(one).getBoundingClientRect()).filter(({ width, height }) => width < 320 || height < 44).length`), 0, "a player or an option has no room");
      }
      assert.equal(await playersButton(frame, CLIPS, "fullscreen"), null, "a dead button for the browser's full screen");

      await pressPlayer(CLIPS, "play");
      await frame.until("the clip plays", `${playing} === "true,false"`);
      await pressPlayer(SOUND, "play");
      await frame.until("the sound plays, and the clip no more", `${playing} === "false,true"`);
      await pressPlayer(SOUND, "play");
      await frame.until("the sound stops", `${playing} === "false,false"`);
      await press("kb-media:last-child .kb-pick");
      await page.until("it is chosen", `${held("one")} === "b"`);

      await press(".kb-full");
      await untilFull(page, frame);
      assert.deepEqual(await frame.get(`((one, { width, height }) => [one.dataset.kind, width === innerWidth, height > innerHeight / 2, document.querySelector(".kb-tools > .kb-tool").checkVisibility()])(${PART}, document.querySelector(":popover-open video").getBoundingClientRect())`), ["video", true, true, false], "the clip doesn't fill the window, or there is a dead magnifier");
      await pressPlayer(CLIPS, "play");
      await frame.until("it plays there too", `${playing} === "true,false"`);
      await drawn(page, frame);
      await (phone ? tapAt : pressAt)(page, await middleOf(page, `document.querySelector(".window.full .window-close")`));
      await untilBack(page, frame);
      return page;
    }])),

    async "one picture in an agent's own template fits a phone, and a tap gives it the full window"() {
      const mine = `<title>x</title><script type="application/json" id="example">{}</script><kb-media></kb-media>
        <script>Object.assign(document.querySelector("kb-media"), { src: ask.data.file, caption: ask.data.caption });</script>`;
      await fresh({ templates: { mine } });
      const caption = "The checkout with the new button, as a customer in Lviv sees it on a small phone";
      const { page, frame, press } = await shown({ template: "mine", data: { file: await picture(1600, 900, RED), caption } }, { phone: true });
      const isWide = (width) => frame.until("it is as wide as there is room", `(({ width, height }) => Math.round(width) === ${width} && Math.round((width / height) * 9) === 16)(document.images[0].getBoundingClientRect())`);
      assert.deepEqual(await frame.get(tooWide("kb-media, .kb-stage, .kb-caption")), []);
      await isWide("innerWidth - 2");
      await press(".kb-stage");
      await untilFull(page, frame);
      await isWide(375);
      assert.equal(await frame.get(`document.querySelector(":popover-open .kb-caption").textContent`), caption);
      return page;
    },

    async "nothing in a frame stands over the answer, at any width, and the owner answers beside it"() {
      let last;
      for (const phone of [false, true]) {
        await fresh({ templates: { mine: COVERING } });
        const options = [{ key: "a", label: "Keep" }, { key: "b", label: "Remove" }];
        const { page, frame } = await shown({ template: "mine", data: {}, options }, { phone });
        const tries = await frame.get("window.tries");
        await frame.until("it has tried often", `window.tries > ${tries} + 10`);
        await page.get(`${part("one", "showAll")}.offsetParent && ${part("one", "showAll")}.click()`);
        const press = phone ? tapAt : pressAt;
        const answer = { "the option": `${part("one", "options")}.querySelector("[value=b]")`, "the note": part("one", "note"), "the button": `document.getElementById("send-all")` };
        for (const [what, node] of Object.entries(answer)) {
          await page.get(`${node}.scrollIntoView({ block: "center" })`);
          await seconds(0.2);
          const at = await middleOf(page, node);
          const top = await page.get(`(({ x, y }) => { const top = document.elementFromPoint(x, y); return top === ${node} || Boolean(top?.closest("label, button")?.contains(${node})); })(${JSON.stringify(at)})`);
          assert.equal(top, true, `phone: ${phone}, something stands over ${what}`);
          const seen = firstPixel((await page.send("Page.captureScreenshot", { format: "png", clip: { x: at.x, y: at.y + (await page.get("scrollY")), width: 1, height: 1, scale: 1 } })).data);
          assert(!isLike(seen, [255, 0, 255]), `phone: ${phone}, the template is drawn over ${what}`);
          await drawn(page, frame);
          await press(page, at);
          if (what === "the option") await page.until("it is chosen", `${held("one")} === "b"`);
        }
        await page.until("the board has the answer", `${cardOf("one")}.answer?.choice === "b"`);
        await last?.close();
        last = page;
      }
      return last;
    },

    async "what an agent forgot to send says so in its place, takes nothing else along, and the agent hears which"() {
      const mine = `<title>x</title><script type="application/json" id="example">{}</script><kb-media id="none" src=""></kb-media><kb-media src="old.png" caption="Old"></kb-media>
        <kb-compare><kb-media></kb-media><kb-media></kb-media></kb-compare>
        <script>document.querySelectorAll("kb-compare > kb-media").forEach((media, n) => (media.src = ask.data.pair[n]));</script>`;
      await fresh({ templates: { mine } });
      const [red, blue] = [await picture(400, 300, RED), await picture(400, 300, BLUE)];
      const NOTHING = "The agent sent nothing to show here";
      const lacks = (place) => `${place} has nothing to show`;
      const isNone = (place, name) => `${place}"${name}" is no file of this ask. {"path": "a.png"} sends one, with no field beside it but "type"`;
      const options = [{ key: "a", label: "Keep" }, { key: "b", label: "Remove" }];
      const head = ["Way", "Weeks"];
      /** The data, how often the line is there, how many pictures are, and what the agent hears. */
      const cases = {
        "pairs-none": ["compare", { pairs: [] }, 1, 0, [lacks("pairs")]],
        "pairs-empty": ["compare", { pairs: [{ caption: "One", before: red, after: blue }, { caption: "Two" }, {}] }, 2, 2, [lacks("pairs[1].after"), lacks("pairs[2].after")]],
        "pairs-half": ["compare", { pairs: [{ before: red }] }, 1, 1, [lacks("pairs[0].after")]],
        "pairs-names": ["compare", { pairs: [{ caption: "Checkout", before: "old.png", after: "new.png" }] }, 2, 0, [isNone("pairs[0].before: ", "old.png"), isNone("pairs[0].after: ", "new.png")]],
        "items-none": ["gallery", { items: [] }, 1, 0, [lacks("items")]],
        "items-some": ["gallery", { items: [{ file: red, caption: "One", option: "a" }, { caption: "Two", option: "b" }] }, 1, 1, [lacks("items[1].file")]],
        "rows-none": ["table", { head, rows: [], options: ["a", "b"], caption: "Per year" }, 1, 0, [lacks("rows")]],
        "rows-few": ["table", { head, rows: [["Keep them", 1], []], options: ["a", "z", "b"] }, 0, 0, null],
        // With a field more than a file has, it stays an object.
        own: ["mine", { pair: [{ path: "a.png", name: "A" }, red] }, 2, 1, [isNone("", "old.png"), isNone("", "[object Object]")]],
      };
      for (const [id, [template, data]] of Object.entries(cases)) await push(id, { template, data, options });
      const page = await openTab();
      await page.load();
      for (const [id, [, , lines, pictures]] of Object.entries(cases)) {
        await page.until(`${id} is there`, `Boolean(${cardOf(id)})`);
        await page.get(`openCard(${cardOf(id)})`);
        await page.until(`${id} runs`, `${cardOf(id)}.stage?.ready === true && ${cardOf(id)}.stage.height > 40`);
        const frame = await browser.frameIn(page, id);
        // A small picture in the row of the gallery says it once more.
        const drawn = `[[...document.querySelectorAll(".kb-lost b")].filter(({ textContent }) => textContent === "${NOTHING}").length, document.querySelectorAll("kb-media img, kb-compare img").length]`;
        await frame.until(`${id} says so, and shows the rest`, `${drawn}.join() === "${lines},${pictures}"`);
        assert.equal(await page.get(`${cardOf(id)}.stage.lines.textContent`), "", `${id}: an error`);
        if (!pictures) assert.equal(await frame.get(`document.querySelectorAll("button:not([aria-pressed])").length`), 0, `${id}: dead buttons`);
        if (id === "rows-none") assert.match(await frame.get("document.body.innerText"), /Per year/);
        if (id.startsWith("rows")) {
          assert.equal(await page.get(`${part(id, "options")}.offsetParent !== null`), true, `${id}: the options are folded away`);
          assert.doesNotMatch(await frame.get("document.body.innerText"), /undefined/);
        }
        if (id === "items-some") {
          await page.until("the list is folded", `${part(id, "options")}.hidden`);
          await bringIntoSight(page, id);
          await pressIn(page, frame, "[aria-pressed]:is(.kb-pick):not(:has([option=a]))", { id });
          await page.until("the option without a picture can be chosen", `${held(id)} === "b"`);
        }
        if (id === "own") assert.equal(await frame.get(`document.getElementById("none").offsetHeight`), 0, "an agent's own empty part shows something");
      }
      const headers = { Authorization: `Bearer ${await board("agent", { role: "engineering" })}` };
      const inbox = async () => (await (await fetch(`${await page.get("location.origin")}/api/agent/inbox`, { headers })).json()).asks;
      const heard = async () => Object.fromEntries((await inbox()).map(({ id, problems }) => [id, problems.seen.map(({ what }) => what).sort()]));
      const wanted = Object.fromEntries(Object.entries(cases).filter(([, one]) => one[4]).map(([id, one]) => [id, one[4].toSorted()]));
      await until("the agent hears of each", async () => Object.keys(await heard()).length >= Object.keys(wanted).length);
      await seconds(0.3);
      assert.deepEqual(await heard(), wanted);
      return page;
    },

    async "the example with the slider works by mouse, keyboard and finger, and after a correction"() {
      let last;
      const data = JSON.parse(/id="example">([^]*?)<\/script>/.exec(SLIDER)[1]);
      for (const phone of [false, true]) {
        await fresh({ templates: { mine: SLIDER } });
        const ask = { template: "mine", data, options: [], recommended: undefined };
        const { page, frame, press } = await shown(ask, { phone });
        const says = (text) => frame.until(`it says ${text}`, `document.getElementById("value").textContent === "${text}"`);
        const goes = (value) => page.until(`${value} is prepared`, `((extra) => extra?.words === "Free delivery from €${value}" && extra.data.value === ${value})(${cardOf("one")}.held.extra)`);
        await says("Free delivery from €50");
        assert.deepEqual(await frame.get(tooWide("input, .row, .bars, button")), [], `phone: ${phone}`);
        // A quarter of the way along six steps is the second.
        const { x, y } = await spotOf(page, frame, "#slider");
        await (phone ? tapAt : pressAt)(page, { x: x - (await frame.get(`document.getElementById("slider").offsetWidth`)) / 4, y });
        await goes(30);
        if (phone) {
          await press("#take");
          await goes(50);
        } else {
          await key(page, "ArrowRight");
          await goes(40);
          for (let n = 0; n < 6; n++) await key(page, "ArrowRight");
          await goes(70);
          await push("one", { ...ask, data: { ...data, steps: data.steps.slice(0, -1) } });
          await page.until("the template runs again", `${cardOf("one")}.ask.version === 2 && ${cardOf("one")}.stage?.ready === true`);
          const again = await browser.frameIn(page, "one");
          await again.until("it says what is gone", `document.getElementById("gone").textContent.startsWith("€70, which you had marked, is no longer offered")`);
        }
        await last?.close();
        last = page;
      }
      return last;
    },

    async "each example in docs/examples draws its ask, fits a phone, and an option can be chosen in it"() {
      let last;
      for (const name of ["second-shop", "garden-gate", "new-floor", "school-front"]) {
        const ask = JSON.parse(readFileSync(new URL(`${name}.json`, EXAMPLES), "utf8"));
        for (const phone of [false, true]) {
          await fresh({ templates: { [name]: readFileSync(new URL(`${name}.html`, EXAMPLES), "utf8") } });
          const { page, frame, press } = await shown(ask, { phone });
          assert.deepEqual(await frame.get(tooWide("body *:not(svg *)")), [], `${name}, phone: ${phone}`);
          for (const at of ask.options.keys()) {
            await press(`:is(kb-pick, button):has(kb-key[option="${ask.options[at].key}"]), kb-pick[option="${ask.options[at].key}"]`);
            await page.until(`${name}: ${ask.options[at].label} is chosen`, `${held("one")} === "${ask.options[at].key}"`);
          }
          if (name === "new-floor") await beginsLater(page, press, ask);
          await last?.close();
          last = page;
        }
      }
      return last;
    },
  };

  /** In the middle of the slider, of 0 to 14 days, and the option stays. Then a correction leaves no room for that day. */
  async function beginsLater(page, press, ask) {
    await press("#slider");
    await page.until("the first day is prepared", `((extra) => extra?.words === "Begin on Monday 15 March" && extra.data.begin === "2027-03-15")(${cardOf("one")}.held.extra)`);
    assert.equal(await page.get(held("one")), "c");
    const plans = ask.data.plans.map((plan) => (plan.option === "c" ? { ...plan, days: 22 } : plan));
    await push("one", { ...ask, data: { ...ask.data, plans } });
    await page.until("the template runs again", `${cardOf("one")}.ask.version === 2 && ${cardOf("one")}.stage?.ready === true`);
    const again = await browser.frameIn(page, "one");
    await again.until("it says that the day is gone", `document.getElementById("gone").textContent === "Monday 15 March is no longer possible. Choose again."`);
    await again.until("the agent's day is there", `document.getElementById("begin").textContent === "Begin on Monday 8 March"`);
  }
}
