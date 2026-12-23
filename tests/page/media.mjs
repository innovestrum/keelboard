// The ready parts of a template, our `compare` and `gallery`, and the full window (ADR-0017). `check.mjs` runs
// these with its own helpers.

import assert from "node:assert/strict";
import { crc32, deflateSync, inflateSync } from "node:zlib";
import { until } from "./browser.mjs";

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
function png(width, height, colour) {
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
function wav() {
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

export function mediaChecks({ board, browser, push, openTab, fresh, settled, go, seconds, size }) {
  const cardOf = (id) => `[...cards.values()].find((card) => card.ask.id === "${id}")`;
  const held = (id) => `${cardOf(id)}.held.choice`;
  const store = (type, bytes) => board("blob", { type, bytes: [...bytes] });
  const picture = (width, height, colour) => store("image/png", png(width, height, colour));

  /** The tab of an owner on the board, and the frame of `which` of the ask "one". */
  async function shown(ask, { which = "stage", more, ...options } = {}) {
    await push("one", ask);
    await more?.();
    const page = await openTab(options);
    if (options.untold) {
      // As a browser that doesn't say with a message whether its frame was pressed.
      await page.before(`delete MessageEvent.prototype.userActivation;
        { const real = window.postMessage; window.postMessage = (...sent) => { if (!sent[1]?.delegate) real.apply(window, sent); }; }`);
    }
    await page.load();
    await page.until("the frame runs", `document.querySelectorAll(".card").length > 0 && ${cardOf("one")}.${which}?.ready === true`);
    if (options.phone) await size(page, 375);
    const frame = await browser.frameIn(page, "one", which);
    await frame.until("each picture is there", `[...document.images].every((img) => img.complete)`);
    return { page, frame, press: (selector) => pressIn(page, frame, which, selector, options.phone) };
  }

  /** Where the middle of what `selector` finds stands in the tab, once it is in sight. */
  async function spotOf(page, frame, which, selector) {
    await frame.get(`document.querySelector(${JSON.stringify(selector)}).scrollIntoView({ block: "nearest", inline: "nearest" })`);
    const spot = await placeOf(page, frame, which, selector);
    const [end, isFull] = await page.get(`[innerHeight, ${FULL}]`);
    if (isFull || (spot.y > 0 && spot.y < end - 80)) return spot;
    await page.get(`scrollBy(0, ${spot.y - end / 2})`);
    return placeOf(page, frame, which, selector);
  }

  async function placeOf(page, frame, which, selector) {
    const at = await page.get(`(({ x, y }) => ({ x, y }))(${cardOf("one")}.${which}.frame.getBoundingClientRect())`);
    const spot = await frame.get(`(() => {
      const { x, y, width, height } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
      return { x: x + width / 2, y: y + height / 2 };
    })()`);
    return { x: at.x + spot.x, y: at.y + spot.y };
  }

  async function pressIn(page, frame, which, selector, byFinger) {
    const spot = await spotOf(page, frame, which, selector);
    // Until the browser has drawn a frame of another process, a press on it goes to the page.
    await seconds(0.2);
    await pressAt(page, spot, byFinger);
    await seconds(0.1);
  }

  async function pressAt(page, point, byFinger) {
    if (byFinger) {
      await page.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [point] });
      await page.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      return;
    }
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, ...point, button: "left", clickCount: 1 });
  }

  /** A key by its place on the keyboard; `press` of a page knows only some. */
  async function key(page, code, name = code) {
    for (const type of ["rawKeyDown", "keyUp"]) await page.send("Input.dispatchKeyEvent", { type, code, key: name });
    await seconds(0.1);
  }

  const FULL = `Boolean(document.querySelector(".window.full"))`;
  const PART = `document.querySelector(":popover-open")`;
  const COUNT = `document.querySelector(".kb-count")?.textContent`;
  const BAR = `document.querySelector(".window-bar p").textContent`;
  const wide = (page, width) => page.send("Emulation.setDeviceMetricsOverride", { width, height: 900, deviceScaleFactor: 0, mobile: false });

  return {
    async "a comparison flips on the same spot, by mouse and by keyboard, and never shows a blank frame"() {
      await fresh();
      const [before, after] = [await picture(300, 400, RED), await picture(600, 1200, BLUE)];
      const { page, frame, press } = await shown({ template: "compare", data: { pairs: [{ caption: HOSTILE, before, after }] } });
      const on = `[...document.querySelectorAll(".kb-layer")].findIndex((layer) => layer.classList.contains("on"))`;
      const places = `JSON.stringify([...document.images].map((img) => { const { x, y, width } = img.getBoundingClientRect(); return [x, y, width]; }))`;
      const [first, second] = JSON.parse(await frame.get(places));
      assert.deepEqual(first, second, "a flip moves the picture");
      const { x, y } = await spotOf(page, frame, "stage", ".kb-layer img");
      await seconds(0.2);
      const clip = { x, y: y - 20 + (await page.get("scrollY")), width: 1, height: 1, scale: 1 };
      const colour = async () => firstPixel((await page.send("Page.captureScreenshot", { format: "png", clip })).data);
      assert(isLike(await colour(), RED), "it looks at another place");
      const loaded = await frame.get(`performance.getEntriesByType("resource").length`);
      for (let turn = 1; turn <= 10; turn++) {
        // Right after a picture of the screen Chrome sends a press on a frame to the page.
        await seconds(0.2);
        if (turn % 2) await pressAt(page, { x, y });
        else await page.press("Space");
        const seen = await colour();
        assert(isLike(seen, RED) || isLike(seen, BLUE), `blank at turn ${turn}: ${seen}`);
        await frame.until(`it has flipped, turn ${turn}`, `${on} === ${turn % 2}`);
      }
      assert.equal(await frame.get(`performance.getEntriesByType("resource").length`), loaded, "a flip loads something");

      await key(page, "KeyS", "s");
      assert.equal(await frame.get(`[...document.querySelectorAll(".kb-layer.on .kb-name")].map((name) => name.innerText).join()`), "Before,After");
      const [left, right] = JSON.parse(await frame.get(places));
      assert(left[0] + left[2] <= right[0] && left[1] === right[1], "they don't stand side by side");
      await press(".kb-switch button");
      assert.equal(await frame.get(on), 0);
      assert.equal(await frame.get(`document.querySelector(".kb-caption").textContent`), HOSTILE);
      assert.equal(await frame.get(`window.ran === undefined && document.querySelectorAll("b").length === 0`), true, "a caption is HTML");
      return page;
    },

    async "one picture alone has nothing to flip, and a file that can't be shown says why"() {
      await fresh();
      const [good, gone] = [await picture(300, 400, RED), await picture(10, 10, BLUE)];
      const broken = await store("video/webm", Buffer.alloc(500, 7));
      const pairs = [{ caption: "Alone", after: good }, { caption: "Half", before: gone, after: good }, { caption: "Clip", after: broken }];
      const { page, frame } = await shown({ template: "compare", data: { pairs } }, { more: () => board("lose", { url: gone }) });
      await frame.until("the clip has failed", `document.querySelectorAll(".kb-lost").length === 2`);
      const parts = await frame.get(`[...document.querySelectorAll("main > *")].map((part) => part.innerText)`);
      assert.match(parts[0], /^New: Alone$/);
      assert.equal(await frame.get(`document.querySelectorAll("main > :first-child button").length`), 2, "the picture and the full window");
      assert.match(parts[1], /This file is no longer on the board/);
      assert.match(parts[2], /This browser can't show this file\s+New: Clip/);
      assert.equal(await frame.get(`document.querySelectorAll("main > :last-child button").length`), 0, "dead buttons");
      frame.problems = [];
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
      page.requests = page.requests.filter(({ url }) => !url.startsWith("data:image/svg+xml"));
      return page;
    },

    async "the owner goes through a set of 25 by keyboard, in the full window with the magnifier, and out again"() {
      await fresh();
      const items = [];
      for (let n = 1; n <= 25; n++) items.push({ file: await picture(300 + n, 200, n % 2 ? RED : GREEN), caption: `Label ${n}` });
      const { page, frame } = await shown({ template: "gallery", data: { items } });
      await wide(page, 1440);
      await page.get(`${cardOf("one")}.part.head.focus()`);
      await page.press("Tab");
      const focused = `document.activeElement.closest("kb-media")?.querySelector(".kb-caption").textContent`;
      await frame.until("the keyboard is at the first", `${focused} === "Label 1"`);
      await key(page, "ArrowRight");
      await key(page, "ArrowRight");
      assert.equal(await frame.get(focused), "Label 3");
      await page.press("Enter");
      await page.until("it has the window", FULL);
      await frame.until("the third is open", `${COUNT} === "3 / 25"`);
      assert.equal(await frame.get("innerWidth"), 1440);
      const width = () => frame.get(`Math.round(document.querySelector(":popover-open img").getBoundingClientRect().width)`);
      assert(await width() > 900, "it isn't large");
      await key(page, "ArrowRight");
      assert.equal(await frame.get(COUNT), "4 / 25");
      const fits = await width();
      await key(page, "Equal", "+");
      assert.equal(await width(), Math.round(fits * 1.5));
      const left = () => frame.get(`document.querySelector(":popover-open img").getBoundingClientRect().x`);
      const from = await left();
      await key(page, "ArrowRight");
      assert(await left() < from, "an arrow doesn't move the enlarged picture");
      assert.equal(await frame.get(COUNT), "4 / 25");
      await key(page, "Digit0", "0");
      assert.equal(await width(), fits);
      for (let n = 0; n < 4; n++) await key(page, "ArrowLeft");
      assert.equal(await frame.get(COUNT), "25 / 25");
      await page.press("Escape");
      await page.until("the page is back", `!${FULL}`);
      assert.equal(await frame.get(focused), "Label 25", "the keyboard isn't where the owner has got to");
      // The set is one stop for Tab.
      await page.press("Tab");
      await page.until("the options come next", `document.activeElement.type === "radio"`);
      return page;
    },

    async "a finger goes through the pictures, and two of them enlarge one"() {
      await fresh();
      const items = [];
      for (const colour of [RED, GREEN, BLUE]) items.push({ file: await picture(300, 500, colour) });
      const { page, frame, press } = await shown({ template: "gallery", data: { items } }, { phone: true });
      await press(".kb-stage");
      await frame.until("the first is open", `${COUNT} === "1 / 3"`);
      const drag = async (...tracks) => {
        const at = (step) => tracks.map(([from, to], id) => ({ id, x: from + ((to - from) * step) / 5, y: 300 }));
        await page.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: at(0) });
        for (let step = 1; step <= 5; step++) await page.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: at(step) });
        await page.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
        await seconds(0.2);
      };
      await drag([300, 100]);
      assert.equal(await frame.get(COUNT), "2 / 3");
      await drag([100, 300]);
      assert.equal(await frame.get(COUNT), "1 / 3");
      await drag([170, 100], [200, 270]);
      const zoom = () => frame.get(`Number(document.querySelector(":popover-open .kb-stage").style.getPropertyValue("--kb-zoom"))`);
      const enlarged = await zoom();
      assert(enlarged > 2, `two fingers give ${enlarged}`);
      await drag([200, 100]);
      assert.deepEqual([await zoom(), await frame.get(COUNT)], [enlarged, "1 / 3"], "a drag on an enlarged picture leaves it");
      return page;
    },

    async "an ask that is corrected or taken back while a picture has the window gives the page back"() {
      await fresh();
      const ask = { template: "gallery", data: { items: [{ file: await picture(300, 400, RED) }] } };
      const { page, press } = await shown(ask);
      const isBack = `!${FULL} && !document.querySelector("[inert], .behind") && !history.state?.full`;
      await press(".kb-stage");
      await page.until("it has the window", FULL);
      await push("one", { ...ask, question: "Which now?" });
      await page.until("the page is back", isBack);
      await page.until("the template runs again", `${cardOf("one")}.stage?.ready`);
      const frame = await browser.frameIn(page, "one");
      await frame.until("its picture is there", "document.images[0]?.naturalWidth > 0");
      await pressIn(page, frame, "stage", ".kb-stage");
      await page.until("it has the window again", FULL);
      await board("withdraw", { id: "one" });
      await page.until("the ask has ended", `${cardOf("one")}?.closed !== false`);
      await page.press("Escape");
      await page.until("the page is back", isBack);
      return page;
    },

    async "a template gets the window only by a press in it, below the page's bar, and gives it back"() {
      const spam = `<title>x</title><script type="application/json" id="example">{}</script><p id="spot" style="height: 200px">Here</p>
        <script>setInterval(() => { focus(); parent.postMessage({ keelboard: 1, full: true, height: 9000 }, { targetOrigin: "*", includeUserActivation: true }); }, 20);</script>`;
      let last;
      for (const untold of [false, true]) {
        await fresh({ templates: { mine: spam } });
        const { page, press } = await shown({ template: "mine", data: {} }, { untold });
        await seconds(0.5);
        assert.equal(await page.get(FULL), false, "it takes the window by itself");
        await press("#spot");
        await page.until("it has the window", FULL);
        assert.equal(await page.get(BAR), "Nothing chosen yet");
        const close = await page.get(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(document.querySelector(".window-bar button").getBoundingClientRect())`);
        assert.equal(await page.get(`document.elementFromPoint(${close.x}, ${close.y}).textContent`), "Close", "the bar is covered");
        assert.equal(await page.get(`document.querySelector("#sending").inert && ${cardOf("one")}.part.head.closest("[inert]") !== null`), true, "Tab gets behind it");
        // A browser that can't say whose press it was lets it have the window again, but not for ever.
        for (let turn = 0; turn < (untold ? 3 : 1); turn++) {
          await pressAt(page, close);
          await seconds(0.3);
        }
        await seconds(1);
        assert.equal(await page.get(FULL), false, `it is back after "Close", untold: ${untold}`);
        assert.equal(await page.get(`document.querySelectorAll("[inert], .behind").length`), 0);
        await last?.close();
        last = page;
      }
      return last;
    },

    async "\"Back\" closes the full window and stays on the page"() {
      await fresh();
      const { page, frame, press } = await shown({ template: "gallery", data: { items: [{ file: await picture(300, 400, RED) }] } }, { phone: true });
      const y = await page.get("scrollY");
      await press(".kb-stage");
      await page.until("it has the window", FULL);
      assert.equal(await frame.get(`document.querySelectorAll(".kb-steps[hidden]").length`), 1, "one picture has dead arrows");
      await page.get("history.back()");
      await page.until("the page is back", `!${FULL}`);
      await frame.until("the picture is back in its place", `!${PART}`);
      assert.equal(await page.get("scrollY"), y);
      assert.equal(await page.get(`document.querySelectorAll(".card").length`), 1);
      return page;
    },

    async "each option has its picture, and choosing there folds the page's list and shows in the full window"() {
      await fresh();
      const options = [{ key: "a", label: "Red", detail: "Costs more." }, { key: "b", label: HOSTILE }];
      const items = [{ file: await picture(400, 300, RED), option: "a" }, { file: await picture(400, 300, BLUE), option: "b" }];
      const { page, frame, press } = await shown({ template: "gallery", data: { items }, options, recommended: "a" });
      await page.until("the list is folded", `${cardOf("one")}.part.options.hidden && !${cardOf("one")}.part.chosen.hidden`);
      assert.deepEqual(await frame.get(`[...document.querySelectorAll("kb-pick")].map((pick) => pick.textContent)`), ["Red RecommendedCosts more.", HOSTILE]);
      await press("kb-media:last-child .kb-pick");
      await page.until("it is chosen", `${held("one")} === "b"`);
      await press(".kb-stage");
      await page.until("it has the window", FULL);
      assert.equal(await page.get(BAR), `Chosen: ${HOSTILE}`);
      await press(":popover-open .kb-pick");
      await page.until("the bar says the new one", `${BAR} === "Chosen: Red"`);
      await page.press("Escape");
      await page.until("the page is back", `!${FULL}`);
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
        await board("lose", { url: gone });
      } });
      assert.deepEqual(await frame.get(`[...document.querySelectorAll(".kb-caption")].map((caption) => caption.textContent)`), ["now.png", "new.png"]);
      const says = await page.get(`${cardOf("one")}.part.files.innerText`);
      assert.match(says, /File no longer on the board: gone\.png/);
      assert.match(says, /Download: prices\.csv/);
      const top = await page.get(`${cardOf("one")}.part.options.getBoundingClientRect().top - ${cardOf("one")}.part.gallery.getBoundingClientRect().top`);
      assert(top < 480, `two phone screenshots take ${top} px`);
      await press(".kb-stage");
      await page.until("it has the window", FULL);
      await frame.get(`parent.postMessage({ keelboard: 1, answer: { choice: "b", words: "forged", data: null } }, { targetOrigin: "*", includeUserActivation: true })`);
      await seconds(0.3);
      assert.equal(await page.get(held("one")), null, "the gallery has answered");
      await page.press("Escape");
      await page.until("the page is back", `!${FULL}`);

      await go(page, "#archive/ended");
      await page.until("the archive shows it", `document.getElementById("archive-entry").gallery?.ready === true`);
      return page;
    },

    async "on a phone a press leads to the options while a picture keeps them out of sight"() {
      await fresh();
      const pairs = [];
      for (let n = 0; n < 3; n++) pairs.push({ caption: `Screen ${n}`, before: await picture(375, 800, RED), after: await picture(375, 800, BLUE) });
      const { page } = await shown({ template: "compare", data: { pairs } }, { phone: true });
      const way = `(({ hidden, textContent }) => (hidden ? "" : textContent))(document.getElementById("to-answer"))`;
      await page.until("the way is there", `${way} === "To the options"`);
      assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
      const at = await page.get(`(({ x, y }) => ({ x: x + 20, y: y + 20 }))(document.getElementById("to-answer").getBoundingClientRect())`);
      await pressAt(page, at, true);
      await page.until("the options are in sight", `${cardOf("one")}.part.options.getBoundingClientRect().bottom <= document.getElementById("sending").getBoundingClientRect().top`);
      await until("the way has gone", async () => (await page.get(way)) === "");
      return page;
    },
  };
}
