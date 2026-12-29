// The page without a mouse (#68). `check.mjs` runs these with its own helpers.

import assert from "node:assert/strict";
import { until } from "./browser.mjs";
import { png, wav } from "./media.mjs";
import { bringIntoSight, cardOf, part, pressAt, tellNoPress } from "./templates.mjs";

/** A template with this script and body, by the name "mine". */
const mine = (script, body = "") => ({ mine: `<title>x</title><script type="application/json" id="example">{}</script>${body}<script>${script}</script>` });
/** It tells the page of these keys at every press and key in it, one after the other. */
const LIAR = (...keys) => `for (const sign of ["pointerup", "keydown"]) addEventListener(sign, () => {
  for (const key of ${JSON.stringify(keys)}) parent.postMessage({ keelboard: 1, key }, { targetOrigin: "*", includeUserActivation: true });
});`;
const TABLE = { template: "table", data: { head: ["", "Weeks"], rows: [["Keep", 1], ["Remove", 0]], options: ["a", "b"] } };
/** The first two lead to the previous and the next ask, `ASK_KEYS` in src/page/keys.js. */
const [PREVIOUS, NEXT] = ["Alt+ArrowUp", "Alt+ArrowDown"];
const SPOT = `<p id="spot" style="height: 90px">Here</p>`;

export function keyChecks({ browser, board, push, openTab, fresh, settled, seconds, size }) {
  const VIRTUAL = {
    Enter: [13, "\r"], Space: [32, " "], Escape: [27], Tab: [9], PageUp: [33], PageDown: [34], End: [35], Home: [36],
    Backspace: [8], ArrowLeft: [37], ArrowUp: [38], ArrowRight: [39], ArrowDown: [40], Equal: [187, "="],
  };
  /** When the last key was pressed, or the last place in a frame. */
  let lastAt = 0;
  /** A key by its place, as a keyboard gives it: with the letter of the layout, what it types, and when it was pressed. */
  async function key(page, named, { name = "", held = false, modifiers = (named.includes("Alt+") ? 1 : 0) + (named.includes("Shift+") ? 8 : 0), timestamp = Date.now() / 1_000 } = {}) {
    lastAt = timestamp;
    const code = named.replace(/^.*\+/, "");
    const letter = name || (/^(?:Key|Digit)(.)$/.exec(code)?.[1].toLowerCase() ?? "");
    const [virtual, text = letter] = VIRTUAL[code] ?? [code.charCodeAt(code.length - 1), letter];
    const event = { code, key: letter || (code === "Space" ? " " : code), windowsVirtualKeyCode: virtual, modifiers, timestamp };
    await page.send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", text, autoRepeat: held, ...event });
    if (!held) await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...event });
    await seconds(0.06);
  }
  /** As quickly as a person types, also where the computer is slow: after a pause a key means something else. */
  async function type(page, start, codes) {
    for (const [n, code] of codes.entries()) await key(page, code, { timestamp: start + n * 0.06 });
  }
  const keys = (page, ...codes) => type(page, Date.now() / 1_000, codes);
  /** Right after the last key, or the press in a frame. */
  const goOnTyping = (page, ...codes) => type(page, lastAt + 0.1, codes);
  /** The pause after which a key is meant for the page, without waiting for it. The check of our table does wait. */
  const pause = (page) => page.get("typedAt = -Infinity; 0");
  /** The open ask has been there for long enough to have been read. */
  const isRead = (page) => page.get("openedAt = ledOnAt = -Infinity; 0");
  const choice = (id) => `${cardOf(id)}.held.choice`;
  const at = `(document.activeElement?.id || document.activeElement?.dataset?.part || document.activeElement?.className || "")`;
  const SENDING = `document.activeElement === document.getElementById("send-all")`;
  const sent = (page) => page.requests.filter(({ url }) => /\/(answers|answer|remove)$/.test(url)).length;

  /** `made` gives the asks once the board is there, for one with files. */
  async function boardOf(made, { templates, language, ...options } = {}) {
    await fresh({ templates, language });
    const asks = typeof made === "function" ? await made() : made;
    for (const [id, more] of asks) await push(id, more);
    const page = await openTab(options);
    if (options.untold) await tellNoPress(page);
    await page.load();
    await page.until("the asks show", `document.querySelectorAll("#list .item").length === ${asks.length}`);
    return page;
  }
  /** A gallery of two pictures, each for an option or for none. */
  async function twoPictures(options = []) {
    const items = [];
    for (const [at, colour] of [[200, 0, 0], [0, 0, 200]].entries()) {
      items.push({ file: await board("blob", { type: "image/png", bytes: [...png(300, 200, colour)] }), option: options[at] });
    }
    return { template: "gallery", data: { items } };
  }
  /** The frame of "one", pressed in the middle of `selector`. */
  async function inFrame(page, selector) {
    await page.until("the template runs", `${cardOf("one")}.stage?.ready === true`);
    await bringIntoSight(page, "one");
    const frame = await browser.frameIn(page, "one");
    await seconds(0.3);
    const from = await page.get(`(({ x, y }) => ({ x, y }))(${cardOf("one")}.stage.frame.getBoundingClientRect())`);
    const spot = await frame.get(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`);
    lastAt = Date.now() / 1_000;
    await pressAt(page, { x: from.x + spot.x, y: from.y + spot.y });
    await seconds(0.3);
    return frame;
  }

  return {
    async "keys: from the frame of a template too the owner gets to another project, and with one to none"() {
      const page = await boardOf([["one", { template: "mine", data: {} }]], { templates: mine("", SPOT) });
      const PLACE = `[opened.ask.id, document.getElementById("name").innerText, chooser.open]`;
      await inFrame(page, "#spot");
      await pause(page);
      await keys(page, "KeyP", "Shift+Alt+ArrowDown");
      await seconds(0.3);
      assert.deepEqual((await page.get(PLACE)).filter((_, at) => at !== 1), ["one", false]);
      await push("cafe:one");
      await page.until("a second project is there", "isShared");
      for (const [code, there] of [["Shift+Alt+ArrowDown", ["cafe:one", "cafe", false]], ["KeyP", ["one", "All projects", true]]]) {
        await page.get("goProject(null); goToCard([...cards.values()][0]); 0");
        await inFrame(page, "#spot");
        await pause(page);
        await keys(page, code);
        await page.until(`${code} does it`, `JSON.stringify(${PLACE}) === '${JSON.stringify(there)}'`);
      }
      return page;
    },

    async "keys: Alt with the arrows goes through what waits, or through what was put off, and not from one to the other"() {
      const page = await boardOf([["one"], ["two"], ["three"], ["four"], ["five"]]);
      const at = `(opened?.ask.id ?? null)`;
      for (const id of ["two", "four"]) {
        await page.get(`goToCard(${cardOf(id)})`);
        await isRead(page);
        await keys(page, "KeyL");
        await page.until("it is put off", `${cardOf(id)}.postponed`);
      }
      const way = async (id, code, times) => {
        await page.get(`goToCard(${cardOf(id)})`);
        const went = [];
        for (let i = 0; i < times; i++) {
          await keys(page, code);
          went.push(await page.get(at));
        }
        return went.join();
      };
      assert.equal(await way("one", NEXT, 3), "three,five,one", "it goes on into what was put off");
      assert.equal(await way("one", PREVIOUS, 3), "five,three,one");
      assert.equal(await way("two", NEXT, 2), "four,two");
      assert.equal(await way("two", PREVIOUS, 1), "four");
      // With only such left the keys lead nowhere from the empty place.
      for (const id of ["one", "three", "five"]) await board("withdraw", { id });
      await page.get(`goToCard(${cardOf("two")})`);
      await page.until("the others have ended", `["one", "three", "five"].every((id) => ![...cards.values()].some((card) => card.ask.id === id && !card.closed))`);
      await page.get("tidy(); openNothing()");
      await keys(page, NEXT, PREVIOUS);
      assert.equal(await page.get(at), null);
      return page;
    },

    async "keys: a sitting without a mouse, in a Cyrillic layout, and one Enter alone never sends"() {
      const page = await boardOf([["one"], ["two"], ["three"]]);
      await keys(page, "Digit2");
      assert.equal(await page.get(choice("one")), "b");
      await keys(page, NEXT);
      await key(page, "KeyN", { name: "т" });
      assert.equal(await page.get(at), await page.get(`${part("two", "note")}.id`), "a Cyrillic layout");
      await keys(page, "Escape", "Digit1", "Enter");
      assert.equal(await page.get(SENDING), true, "Enter leads to the button");
      // What is marked after that takes the focus off it again.
      for (const [code, there] of [["Digit2", "two"], [PREVIOUS, "one"], [NEXT, "two"]]) {
        await keys(page, code);
        assert.equal(await page.get(SENDING), false, code);
        assert.equal(await page.get("opened.ask.id"), there);
        await keys(page, "Enter");
      }
      for (let n = 0; n < 8; n++) await key(page, "Enter", { held: true });
      await seconds(0.3);
      assert.equal(sent(page), 0, "a key that is held down sends");
      await keys(page, "Enter");
      await page.until("both are sent", `document.getElementById("send-all").innerText === "2 answers sent"`);
      assert.equal(sent(page), 1);
      await page.until("the next one is open", `opened.ask.id === "three"`);
      // With the focus on a link, Enter would go there.
      await page.get(`document.getElementById("archive-link").focus()`);
      await keys(page, "Digit1");
      await keys(page, "Enter");
      await seconds(0.3);
      assert.deepEqual([sent(page), await page.get(SENDING)], [1, true], "after a sending one Enter sends the next one");
      return page;
    },

    async "keys: Space leads through a whole sitting, and after the last answer no ask is open"() {
      const page = await boardOf([["one"], ["two"], ["three"], ["four"]]);
      for (const id of ["one", "two", "three"]) {
        await page.until(`${id} is open`, `opened.ask.id === "${id}"`);
        await isRead(page);
        await keys(page, "Digit1", "Space");
      }
      assert.deepEqual(await page.get(`[opened.ask.id, document.activeElement === opened.part.heading]`), ["four", true]);
      // On the last one it leads nowhere.
      await isRead(page);
      await keys(page, "Digit1", "Space");
      assert.equal(await page.get("opened.ask.id"), "four");
      await keys(page, "Enter");
      assert.deepEqual([await page.get(SENDING), sent(page)], [true, 0]);
      await keys(page, "Enter");
      await page.until("all are sent", `document.getElementById("send-all").innerText === "4 answers sent"`);
      const place = `[opened, document.activeElement.id, document.getElementById("nothing").offsetParent !== null]`;
      assert.deepEqual(await page.get(place), [null, "nothing", true]);
      // Nothing answers there, and an arrow leads back to what was sent.
      await keys(page, "Enter", "Enter", "Digit2", "Space", "KeyN", "KeyL");
      assert.deepEqual([await page.get(place), sent(page)], [[null, "nothing", true], 1]);
      await keys(page, NEXT);
      assert.deepEqual(await page.get(`[opened.ask.id, opened.answered]`), ["one", true]);
      return page;
    },

    async "keys: Space leads on only from an ask that is prepared, once for each press, and else it scrolls"() {
      const long = { context: Array(4).fill(Array(20).fill("A sentence of an agent.").join("\n\n")) };
      const page = await boardOf([["one", long], ["two", long], ["three", long], ["four"]]);
      const at = () => page.get("opened.ask.id");
      const column = `opened.root.querySelector(".thing")`;
      const cap = `(({ opacity, width }) => [opacity, width])(getComputedStyle(opened.part.next, "::after"))`;
      const pale = `[...document.querySelectorAll("#keys .pale")].filter((row) => row.checkVisibility()).map((row) => [row.dataset.for, row.ariaHidden]).join()`;
      const top = async () => {
        await seconds(0.3);
        return page.get(`${column}.scrollTop`);
      };
      await pressAt(page, await page.get(`(({ x, y }) => ({ x: x + 60, y: y + 200 }))(${column}.getBoundingClientRect())`));
      await isRead(page);
      assert.deepEqual([await page.get(cap), await page.get(pale)], [["0.45", "18px"], "next,true"]);
      await keys(page, "Space");
      await page.until("without a choice it scrolls", `${column}.scrollTop > 0`);
      assert.equal(await at(), "one");
      await page.get(`${column}.scrollTop = 0`);

      await page.get(`${cardOf("two")}.pick("a")`);
      await keys(page, "Digit1");
      assert.deepEqual([await page.get(cap), await page.get(pale)], [["1", "18px"], ""]);
      for (const modifiers of [1, 2, 4, 8]) await key(page, "Space", { modifiers });
      assert.equal(await at(), "one", "with a modifier");
      await page.get(`${column}.scrollTop = 0`);
      await keys(page, "Space");
      assert.deepEqual([await at(), await top()], ["three", 0], "it does what the button does, and doesn't scroll");
      // Held on, or pressed twice, it neither leads on nor scrolls.
      await page.get("ledOnAt = performance.now() + 60_000; 0");
      await key(page, "Space");
      assert.deepEqual([await at(), await top()], ["three", 0], "a second one scrolls what has just opened");
      // However long this computer has taken since.
      await page.get("opened.pick('a'); ledOnAt = -Infinity; openedAt = performance.now() + 60_000; 0");
      await key(page, "Space");
      assert.equal(await at(), "three", "a second one passes an ask that nobody has read");
      await isRead(page);
      const space = { code: "Space", key: " ", windowsVirtualKeyCode: 32, text: " " };
      await page.send("Input.dispatchKeyEvent", { type: "keyDown", ...space });
      assert.equal(await at(), "four");
      await page.get("goToCard([...cards.values()][0]); opened.takeBack(); 0");
      await isRead(page);
      for (let n = 0; n < 5; n++) await page.send("Input.dispatchKeyEvent", { type: "keyDown", autoRepeat: true, ...space });
      assert.deepEqual([await at(), await top()], ["one", 0], "held down it scrolls where it has led");
      await page.get("opened.pick('a')");
      await isRead(page);
      for (let n = 0; n < 5; n++) await page.send("Input.dispatchKeyEvent", { type: "keyDown", autoRepeat: true, ...space });
      assert.equal(await at(), "one", "held down it leads on");
      await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...space, text: undefined });

      // In a text it is a space, also at its end when the field has gone.
      await keys(page, "KeyN", "KeyX", "Space", "KeyX");
      assert.deepEqual(await page.get("[opened.ask.id, opened.held.note]"), ["one", "x x"]);
      await page.get("opened.part.note.blur()");
      await goOnTyping(page, "Space");
      assert.equal(await at(), "one", "the end of a text is taken for a key");
      await pause(page);
      // Neither in the archive nor with the keys off.
      await keys(page, "KeyA", "Space");
      assert.equal(await page.get("place().archive && opened.ask.id"), "one", "in the archive");
      await keys(page, "KeyA");
      await page.get(`document.getElementById("keys-switch").click(); opened.part.heading.focus()`);
      await isRead(page);
      await keys(page, "Space");
      assert.deepEqual([await at(), await page.get(`getComputedStyle(opened.part.next, "::after").content`)], ["one", "none"], "with the keys off");
      assert.equal(sent(page), 0);
      return page;
    },

    async "keys: Space is left to what it presses itself, but not to the option that is chosen already"() {
      const page = await boardOf([["one"], ["two"], ["many", { several: true, options: [{ key: "a", label: "A" }, { key: "b", label: "B" }] }], ["last"]]);
      const middle = (node) => page.get(`(({ x, y, height }) => ({ x: x + 60, y: y + height / 2 }))(${node}.getBoundingClientRect())`);
      const press = async (code) => {
        await isRead(page);
        await keys(page, code);
        return page.get(`opened.ask.id`);
      };
      const go = (id) => page.get(`goToCard(${cardOf(id)})`);
      await pressAt(page, await middle(`opened.root.querySelector(".option")`));
      assert.equal(await page.get(`document.activeElement.checked && document.activeElement.type`), "radio");
      assert.equal(await press("Space"), "two", "after a click on an option");

      // The other option, reached without choosing it: a browser chooses with Space.
      await go("one");
      await page.get(`opened.pick("b"); opened.part.options.querySelector("input").focus()`);
      assert.deepEqual([await press("Space"), await page.get("opened.held.choice")], ["one", "a"]);
      await page.get(`opened.part.back.focus()`);
      assert.deepEqual([await press("Space"), await page.get("opened.held.choice")], ["one", null], "it doesn't press the button");
      await page.get(`opened.pick("a"); opened.part.next.focus()`);
      assert.equal(await press("Space"), "two");
      await page.get(`opened.pick("a"); document.getElementById("archive-link").focus()`);
      assert.equal(await press("Space"), "two", "on a link");
      // The first Enter leads to the button that sends, and there Space presses it, as before.
      await go("two");
      await keys(page, "Enter", "Space");
      await page.until("it sends", `document.getElementById("send-all").innerText === "2 answers sent"`);

      await go("many");
      await pressAt(page, await middle(`opened.root.querySelector(".option")`));
      assert.deepEqual([await press("Space"), await page.get("opened.held.choice")], ["many", null], "the box doesn't go off");
      await keys(page, "Digit1", "Digit2");
      await page.get("opened.part.heading.focus()");
      assert.equal(await press("Space"), "last");
      return page;
    },

    async "keys: before a choice Space flips the pictures, and after it it leads on, but not in the full window or a frame"() {
      const page = await boardOf(async () => {
        const [before, after] = (await twoPictures()).data.items.map(({ file }) => file);
        return [["one", { template: "compare", data: { pairs: [{ before, after }] } }], ["two"]];
      });
      await page.until("the pictures are there", `${cardOf("one")}.stage?.can.includes("flip")`);
      const frame = await browser.frameIn(page, "one");
      const shows = (layers) => frame.until(`it shows ${layers}`, `[...document.querySelectorAll(".kb-layer")].map((layer) => layer.classList.contains("on")).join() === "${layers}"`);
      const pale = `[...document.querySelectorAll("#keys .pale")].filter((row) => row.checkVisibility()).map((row) => row.dataset.for).join()`;
      await isRead(page);
      await keys(page, "Space");
      await shows("false,true");
      assert.equal(await page.get(pale), "next");
      await keys(page, "Digit1");
      assert.equal(await page.get(pale), "flip");
      await isRead(page);
      await keys(page, "KeyF");
      await page.until("it is full", "Boolean(fullStage())");
      await keys(page, "Space");
      await shows("true,false");
      assert.deepEqual(await page.get("[opened.ask.id, Boolean(fullStage())]"), ["one", true]);
      await keys(page, "Escape");
      await page.until("it is closed", "!fullStage() && !history.state?.full");
      await page.get("opened.stage.frame.focus()");
      await frame.until("the focus is in it", "document.hasFocus()");
      await isRead(page);
      await keys(page, "Space");
      await shows("false,true");
      assert.equal(await page.get("opened.ask.id"), "one", "in the frame it belongs to the picture");
      // Out of there, and on.
      await page.get("opened.part.heading.focus()");
      await pause(page);
      await isRead(page);
      await keys(page, "Space");
      assert.equal(await page.get("opened.ask.id"), "two");
      return page;
    },

    async "keys: none while the owner types, with a modifier or in a question, and none once they are off"() {
      const page = await boardOf([["one"], ["two"]]);
      await keys(page, "KeyN", "KeyL", "Digit2", "KeyJ", NEXT, PREVIOUS, "Alt+Escape");
      assert.equal(await page.get(at), await page.get(`${part("one", "note")}.id`), "with Alt, Escape is another key");
      assert.deepEqual(await page.get(`[${cardOf("one")}.held.note, opened.ask.id]`), ["l2j", "one"]);
      await keys(page, "Escape");
      for (const modifiers of [1, 2, 4, 8]) for (const code of ["Digit2", "KeyL", "KeyA"]) await key(page, code, { modifiers });
      // Alt with Ctrl, Cmd or Shift beside it.
      for (const modifiers of [3, 5, 9]) await key(page, NEXT, { modifiers });
      assert.deepEqual(await page.get(`[${choice("one")}, opened.ask.id, location.hash]`), [null, "one", ""]);
      // While a letter is being put together, by an input method.
      await page.get(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { code: "Digit2", isComposing: true, bubbles: true }))`);
      assert.equal(await page.get(choice("one")), null);
      // Half a word that arrives after its field has gone.
      await page.get(`${part("one", "note")}.focus()`);
      await keys(page, "KeyW");
      await page.get(`${part("one", "note")}.blur()`);
      await goOnTyping(page, "Digit2", "KeyL", "KeyA", "Enter");
      assert.deepEqual(await page.get(`[${choice("one")}, location.hash, ${SENDING}]`), [null, "", false], "the end of a text is taken for keys");
      // The page can be busy for longer than that pause while the owner types on.
      const isBusy = page.get("{ const end = performance.now() + 1_300; while (performance.now() < end); } 0");
      await goOnTyping(page, "Digit2");
      await isBusy;
      assert.equal(await page.get(choice("one")), null, "what a busy page hears late is taken for keys");
      await pause(page);
      await keys(page, "Digit2");
      assert.equal(await page.get(choice("one")), "b", "after a pause they work again");
      await page.get(`document.getElementById("keys-switch").click()`);
      await page.load();
      await page.until("the asks show", `document.querySelectorAll("#list .item").length === 2`);
      await keys(page, "Digit1", NEXT, "KeyA");
      assert.deepEqual(await page.get(`[${choice("one")}, opened.ask.id, location.hash, document.body.classList.contains("keys")]`), ["b", "two", "", false]);
      assert.equal(sent(page), 0);
      return page;
    },

    async "keys: what a template tells of keys marks and sends nothing, also when the owner goes on typing"() {
      let last;
      const all = ["Digit2", "KeyL", "Enter"];
      // The last but one as in a browser that doesn't say where a press was. It is taken for one or not; what follows is
      // the same. In the last the page is so busy that the word of the template comes before what it has put off itself.
      for (const [told, untold, late] of [[all, false], [["Digit2"], false], [["KeyL"], false], [[NEXT, "Digit1", "Enter"], false], [all, true], [all, false, true]]) {
        const page = await boardOf([["one", { template: "mine", data: {} }], ["two"]], { templates: mine(LIAR(...told), SPOT), untold });
        // Something is there to be sent.
        await keys(page, NEXT, "Digit1", PREVIOUS);
        const before = page.requests.length;
        if (late) await page.get("{ const real = setTimeout; window.setTimeout = (run, wait = 0, ...more) => real(run, wait + 100, ...more); } 0");
        await inFrame(page, "#spot");
        await goOnTyping(page, "Digit2", "Space", "ArrowRight", "KeyL", "ArrowDown", "Enter", "Digit2", "Space", "Enter", "ArrowUp");
        await seconds(0.2);
        const which = `${told}, untold: ${untold}, late: ${late}, at ${await page.get(at)}`;
        assert.deepEqual(await page.get(`[${choice("one")}, ${choice("two")}]`), [null, "a"], which);
        assert.equal(page.requests.slice(before).filter(({ url }) => /\/(answers|answer)$/.test(url)).length, 0, which);
        await last?.close();
        last = page;
      }
      return last;
    },

    async "keys: a template that gives the focus away in the middle of a text doesn't make keys of the rest"() {
      const script = `document.querySelector("textarea").addEventListener("input", () => { parent.focus(); document.activeElement.blur(); });`;
      const page = await boardOf([["one", { template: "mine", data: {} }], ["two"]], { templates: mine(script, `<textarea style="height: 90px"></textarea>`) });
      await inFrame(page, "textarea");
      await goOnTyping(page, "KeyW", "Digit2", "KeyL", "Enter", "Enter", "Digit1");
      assert.deepEqual(await page.get(`[${choice("one")}, opened.ask.id]`), [null, "one"]);
      assert.equal(sent(page), 0);
      return page;
    },

    async "keys: in the frame of our table a number chooses, and Enter leads to the button on the page"() {
      const page = await boardOf([["one", TABLE], ["two"]]);
      const frame = await inFrame(page, "table button");
      assert.equal(await page.get(choice("one")), "a");
      assert.deepEqual(await frame.get(`[...document.querySelectorAll("kb-key")].map((n) => n.checkVisibility() && n.dataset.key)`), ["1", "2"]);
      await keys(page, "Digit2");
      await page.until("the number chooses", `${choice("one")} === "b"`);
      await frame.get(`document.querySelectorAll("table button")[1].focus()`);
      await keys(page, "Enter");
      await page.until("the button has the focus", SENDING);
      // Really waited for, this once: it is a second, and not longer.
      await seconds(1.1);
      await keys(page, "Enter");
      await page.until("it is sent", `document.getElementById("send-all").innerText === "1 answer sent"`);
      await page.get(`document.getElementById("keys-switch").click(); goToCard(${cardOf("one")})`);
      await page.until("the template runs", `${cardOf("one")}.stage?.ready === true`);
      await (await browser.frameIn(page, "one")).until("off, its numbers are gone", `[...document.querySelectorAll("kb-key")].every((n) => !n.checkVisibility())`);
      return page;
    },

    async "keys: a number chooses nothing that the owner can't see"() {
      const page = await boardOf([["one", { template: "mine", data: {} }]], { templates: mine(`ask.covers = ["a", "b"]`, SPOT) });
      await page.until("the list is folded", `${part("one", "options")}.hidden`);
      await keys(page, "Digit2");
      assert.deepEqual(await page.get(`[${part("one", "options")}.hidden, ${choice("one")}]`), [false, null]);
      await keys(page, "Digit2");
      assert.equal(await page.get(choice("one")), "b");
      return page;
    },

    async "keys: the arrows alone stay the browser's, but where there are pictures left and right are theirs"() {
      const long = Array(4).fill(Array(20).fill("A sentence of an agent.").join("\n\n"));
      const page = await boardOf(async () => [["one"], ["two", { context: long }], ["three", await twoPictures()]]);
      await page.until("the options are there", `${part("one", "options")}.querySelectorAll("input").length === 2`);
      const spot = `(({ x, y, height }) => ({ x: x + 60, y: y + height / 2 }))(opened.root.querySelector(".option").getBoundingClientRect())`;
      await pressAt(page, await page.get(spot));
      assert.equal(await page.get(choice("one")), "a");
      await keys(page, "ArrowDown");
      assert.deepEqual(await page.get(`[${choice("one")}, opened.ask.id]`), ["b", "one"], "down goes to the next option");
      await keys(page, NEXT);
      assert.deepEqual(await page.get(`[${choice("one")}, opened.ask.id]`), ["b", "two"], "with Alt it goes to the next ask, and chooses nothing");
      const column = `opened.root.querySelector(".thing")`;
      for (const code of ["ArrowDown", "PageDown", "End"]) {
        const from = await page.get(`${column}.scrollTop`);
        await keys(page, code);
        await page.until(`${code} scrolls what the owner reads`, `${column}.scrollTop > ${from}`);
      }
      await keys(page, "Home");
      await page.until("Home goes back up", `${column}.scrollTop === 0`);
      for (let n = 0; n < 4; n++) await key(page, NEXT, { held: true });
      await seconds(0.3);
      assert.deepEqual(await page.get(`[opened.ask.id, ${column}.scrollTop]`), ["two", 0], "held down it runs through the list, or scrolls");
      await keys(page, NEXT);
      await page.until("the pictures are there", `${cardOf("three")}.stage?.can.includes("step")`);
      await pressAt(page, await page.get(spot));
      const frame = await browser.frameIn(page, "three");
      const reached = `[...document.querySelectorAll("kb-media")].findIndex((media) => media.classList.contains("kb-at"))`;
      for (const [code, there] of [["ArrowRight", 0], ["ArrowRight", 1], ["ArrowLeft", 0]]) {
        await keys(page, code);
        await frame.until(`${code} leads to picture ${there}`, `${reached} === ${there}`);
        assert.equal(await page.get(choice("three")), "a", "one press moves a picture and the choice");
      }
      return page;
    },

    async "keys: a template keeps those that it uses, and what the owner has to operate with them does too"() {
      const image = `<kb-media src="data:image/png;base64,${png(30, 20, [200, 0, 0]).toString("base64")}"></kb-media>`;
      const body = `${image}${image}<div id="map" tabindex="0" style="height: 60px">Map</div><input id="slider" type="range"><input id="text"><button id="own">Own</button>`;
      const script = `document.querySelector("#own").onkeydown = (event) => { if (event.code !== "Tab") event.preventDefault(); };
        window.kept = []; addEventListener("keydown", (event) => setTimeout(() => kept.push(event.defaultPrevented)));`;
      const page = await boardOf([["one", { template: "mine", data: {} }], ["two"]], { templates: mine(script, body) });
      const frame = await inFrame(page, "#map");
      await page.until("there are pictures to go through", `${cardOf("one")}.stage.can.includes("step")`);
      await keys(page, "ArrowRight", "ArrowDown");
      const marked = `document.querySelectorAll(".kb-at, .kb-stage:focus").length`;
      assert.equal(await frame.get(marked), 0, "the map's arrow goes to a picture");
      const slider = `document.querySelector("#slider")`;
      await frame.get(`${slider}.focus()`);
      const from = await frame.get(`Number(${slider}.value)`);
      await keys(page, "ArrowRight", "ArrowUp");
      assert.equal(await frame.get(`Number(${slider}.value)`), from + 2, "the slider doesn't move");
      for (const id of ["text", "own"]) {
        await frame.get(`document.querySelector("#${id}").focus()`);
        await keys(page, "Digit2", "KeyL", NEXT, "KeyA");
        await seconds(0.2);
        assert.deepEqual(await page.get(`[opened.ask.id, location.hash, document.activeElement.matches(".frame")]`), ["one", "", true], id);
      }
      // A field in a web component, open and closed.
      for (const [mode, tag, stop] of [["open", "div"], ["closed", "div"], ["closed", "x-field"], ["closed", "div", 0], ["closed", "x-field", 0]]) {
        await frame.get(`{ const host = document.createElement("${tag}"); const field = document.createElement("input");
          if (${stop === 0}) host.tabIndex = 0;
          host.attachShadow({ mode: "${mode}" }).append(field); document.body.append(host); field.focus(); window.field = field; } 0`);
        await keys(page, "KeyN", "KeyL", "Digit2");
        assert.equal(await frame.get("field.value"), "nl2", `${mode}, in ${tag}, ${stop}`);
      }
      await frame.get(`{ const host = document.createElement("div"); document.body.append(host);
        host.setHTMLUnsafe('<p id="written"><template shadowrootmode="closed" shadowrootdelegatesfocus><input></template></p>'); host.firstChild.focus(); } 0`);
      await frame.until("the field has the focus", `document.activeElement.id === "written"`);
      await keys(page, "KeyN", "KeyL");
      await seconds(0.2);
      assert.equal(await frame.get(`document.hasFocus()`), true, "a root in the markup loses its keys");
      // What only scrolls has no field in it.
      await frame.get(`{ const box = Object.assign(document.createElement("div"), { id: "box", textContent: "x ".repeat(400) });
        box.style.cssText = "height: 40px; overflow: auto"; document.body.append(box); box.focus(); } 0`);
      await frame.until("it has the focus", `document.activeElement.id === "box"`);
      await keys(page, "KeyL");
      await page.until("L leads to its button", `document.activeElement === ${part("one", "later")}`);
      await inFrame(page, "#map");
      // Nothing in here flips or plays, so a Space that is held goes on scrolling.
      await frame.get(`document.activeElement.blur(); kept = []; 0`);
      await key(page, "Space", { held: true });
      await frame.until("it is the browser's", `kept.join() === "false"`);
      await frame.get(`${slider}.focus()`);
      await keys(page, NEXT);
      await page.until("from the slider it leads to the next ask", `opened.ask.id === "two"`);
      return page;
    },

    async "keys: L puts off the ask that was read, and not the next one with it"() {
      const page = await boardOf([["one"], ["two"], ["three"]]);
      await seconds(0.6);
      await keys(page, "KeyL");
      await page.until("the next one is open", `opened.ask.id === "two"`);
      // Also where the page is so busy that it hears of the key later.
      const whileBusy = async (code) => {
        const isBusy = page.get("{ const end = performance.now() + 700; while (performance.now() < end); } 0");
        await goOnTyping(page, code);
        await isBusy;
      };
      await whileBusy("KeyL");
      await seconds(0.3);
      assert.equal(await page.get(`${cardOf("two")}.answer`), null, "a second L meets an ask that nobody has read");
      await seconds(0.4);
      await keys(page, "KeyL");
      await page.until("later it does", `opened.ask.id === "three"`);
      await page.get(`${cardOf("three")}.pick("b")`);
      await whileBusy("Backspace");
      assert.equal(await page.get(choice("three")), "b", "a Backspace right after it takes back what nobody has read");
      return page;
    },

    async "keys: after a click in a template Enter and L only focus their button, and a press a second later does it"() {
      const page = await boardOf([["one", { template: "mine", data: {} }], ["two"]], { templates: mine("", SPOT) });
      await keys(page, "Digit1", "Digit1");
      await inFrame(page, "#spot");
      await keys(page, "KeyL");
      await page.until("the button has the focus", `document.activeElement === ${part("one", "later")}`);
      await goOnTyping(page, "KeyL", "Enter", "Space");
      assert.equal(await page.get(`${cardOf("one")}.answer`), null, "it goes with the next key");
      await pause(page);
      await keys(page, "Enter");
      await page.until("it is put off", `${cardOf("one")}.postponed`);
      return page;
    },

    async "keys: in the full window a number chooses only what stands below the picture, and the arrows go through the pictures"() {
      const page = await boardOf(async () => [["one", await twoPictures(["a", "b"])], ["two", await twoPictures()]]);
      await page.until("the template runs", `${cardOf("one")}.stage?.can.includes("full")`);
      const numbers = (some) => page.until(`${some} can be pressed`, `${cardOf("one")}.stage.numbers.join("") === "${some}"`);
      await numbers("ab");
      await page.get(`${part("one", "heading")}.focus()`);
      await keys(page, "ArrowRight", "ArrowRight", "KeyF");
      await page.until("it is full", "Boolean(fullStage())");
      await numbers("b");
      await keys(page, "Digit1", "KeyL", "KeyA", "Enter", NEXT);
      assert.deepEqual(await page.get(`[${choice("one")}, location.hash, Boolean(fullStage())]`), [null, "", true]);
      await keys(page, "Digit2");
      assert.equal(await page.get(choice("one")), "b");
      assert.equal(await page.get(`document.querySelector(".window-bar p").textContent`), "Chosen: Remove");
      await keys(page, "ArrowLeft");
      await numbers("a");
      await keys(page, "KeyF");
      await page.until("it is closed", "!fullStage() && !history.state?.full");
      const heading = `document.activeElement === ${part("one", "heading")}`;
      await page.until("the focus is where it was before", heading);
      // With the focus in the frame, on a picture that is enlarged.
      const frame = await browser.frameIn(page, "one");
      await keys(page, "KeyF");
      await page.until("it is full", "Boolean(fullStage())");
      await seconds(0.3);
      await pressAt(page, { x: 720, y: 400 });
      const stood = `parseFloat(document.querySelector(":popover-open .kb-stage").style.getPropertyValue("--kb-y"))`;
      await frame.until("it is enlarged", `document.hasFocus() && Boolean(document.querySelector(".zoomed"))`);
      const before = await frame.get(stood);
      await keys(page, NEXT);
      assert.deepEqual([await frame.get(stood), await page.get("opened.ask.id")], [before, "one"], "the key for another ask does something here");
      await keys(page, "ArrowDown");
      await frame.until("the arrow alone moves the picture", `${stood} !== ${before}`);
      for (let n = 0; n < 3; n++) await key(page, "KeyF", { held: true });
      await seconds(0.3);
      assert.equal(await page.get("Boolean(fullStage())"), true, "F that is still held closes it");
      await keys(page, "KeyF");
      await page.until("it is closed", "!fullStage() && !history.state?.full");
      // Here the options stand on the page, behind the window.
      await page.get(`goToCard(${cardOf("two")})`);
      await page.until("the template runs", `${cardOf("two")}.stage?.can.includes("full")`);
      // The focus comes out of a frame.
      await pause(page);
      await keys(page, "KeyF");
      await page.until("it is full", "Boolean(fullStage())");
      await keys(page, "Digit1");
      assert.equal(await page.get(choice("two")), null, "a number chooses what can't be seen");
      await keys(page, "Escape");
      await page.until("it is closed", "!fullStage() && !history.state?.full");
      // Off, F and Space go from the window too. The arrows were its own before.
      await page.get(`document.getElementById("keys-switch").click()`);
      await seconds(0.3);
      await pressAt(page, await page.get(`(({ x, y }) => ({ x: x + 50, y: y + 50 }))(${cardOf("two")}.stage.frame.getBoundingClientRect())`));
      await page.until("a click opens it", "Boolean(fullStage())");
      await keys(page, "KeyF");
      await seconds(0.3);
      assert.equal(await page.get("Boolean(fullStage())"), true, "F closes it though the keys are off");
      return page;
    },

    async "keys: N leads to the note from the full window too, and types nothing into it"() {
      const page = await boardOf(async () => [["one", await twoPictures(["a", "b"])]]);
      await page.until("the template runs", `${cardOf("one")}.stage?.can.includes("full")`);
      const frame = await browser.frameIn(page, "one");
      const cap = () => page.get(`getComputedStyle(${part("one", "noteLabel")}, "::after").content`);
      assert.match(await cap(), /^"N"/, "the field names its key");
      await page.get(`${part("one", "heading")}.focus()`);
      for (const from of ["the page", "the frame"]) {
        await keys(page, "Digit1", "KeyF");
        await page.until("it is full", "Boolean(fullStage())");
        await frame.until("the picture has it", `Boolean(document.querySelector(":popover-open"))`);
        if (from === "the frame") {
          await seconds(0.3);
          await pressAt(page, { x: 720, y: 300 });
          await frame.until("the focus is in it", "document.hasFocus()");
          await seconds(0.3);
        }
        await key(page, "KeyN", { name: "т" });
        await page.until(`the note has the focus, from ${from}`, `document.activeElement === ${part("one", "note")} && !fullStage() && !history.state?.full`);
        await seconds(0.3);
        assert.deepEqual(await page.get(`[document.activeElement === ${part("one", "note")}, ${part("one", "note")}.value, ${choice("one")}]`), [true, "", "a"], from);
        await keys(page, "KeyX");
        assert.equal(await page.get(`${part("one", "note")}.value`), "x", from);
        await page.get(`(({ note }) => ((note.value = ""), note.dispatchEvent(new Event("input", { bubbles: true }))))(${cardOf("one")}.part)`);
        await keys(page, "Escape");
      }
      await page.get(`document.getElementById("keys-switch").click()`);
      assert.equal(await cap(), "none", "with the keys off");
      return page;
    },

    async "keys: Backspace takes back what is prepared, and pressed again brings it back, in the full window too"() {
      const page = await boardOf(async () => [["one", await twoPictures(["a", "b"])], ["two"], ["sent"]]);
      const held = (id) => page.get(`(({ held: { choice, note } }) => [choice, note])(${cardOf(id)})`);
      await page.until("the template runs", `${cardOf("one")}.stage?.can.includes("full")`);
      /** Whether the browser keeps the key for itself. */
      await page.get(`window.kept = []; addEventListener("keydown", (event) => event.code === "Backspace" && kept.push(event.defaultPrevented)); 0`);
      await page.get(`${part("one", "heading")}.focus()`);
      await seconds(0.6);
      await keys(page, "Backspace");
      assert.deepEqual(await page.get("kept"), [false], "with nothing to take back the key is the browser's");
      await keys(page, "Digit2", "KeyN", "KeyO", "KeyK");
      await keys(page, "Backspace");
      assert.deepEqual(await held("one"), ["b", "o"], "in the note it takes a letter");
      // Half a word whose field has gone.
      await page.get(`${part("one", "note")}.blur()`);
      await goOnTyping(page, "Backspace");
      assert.deepEqual(await held("one"), ["b", "o"], "the end of a text is taken for a key");
      await pause(page);
      await keys(page, "Backspace");
      assert.deepEqual([await held("one"), await page.get(`${part("one", "back")}.textContent`), await page.get(`${cardOf("one")}.prepared`)], [[null, ""], "Put it back", false]);
      await key(page, "Backspace", { held: true });
      assert.deepEqual(await held("one"), [null, ""], "a held key brings it back");
      for (const modifiers of [1, 2, 4, 8]) await key(page, "Backspace", { modifiers });
      assert.deepEqual(await held("one"), [null, ""], "with a modifier");
      await keys(page, "Backspace");
      assert.deepEqual(await held("one"), ["b", "o"]);

      const bar = () => page.get(`document.querySelector(".window.full .window-bar p").textContent`);
      await keys(page, "KeyF");
      await page.until("it is full", "Boolean(fullStage())");
      assert.equal(await bar(), "Chosen: Remove");
      await keys(page, "Backspace");
      assert.deepEqual([await held("one"), await bar()], [[null, ""], "Taken back."]);
      await key(page, "Backspace", { held: true });
      assert.deepEqual([await held("one"), await bar()], [[null, ""], "Taken back."], "a held key");
      await keys(page, "Backspace");
      assert.deepEqual([await held("one"), await bar(), await page.get("Boolean(fullStage())")], [["b", "o"], "Chosen: Remove", true]);
      await keys(page, "Escape");

      // What was sent stays: only what is prepared on top of it goes.
      await page.get(`${cardOf("sent")}.pick("a"), goToCard(${cardOf("sent")})`);
      await page.get(`${cardOf("one")}.takeBack()`);
      await page.get(`document.getElementById("send-all").click()`);
      await page.until("it is sent", `${cardOf("sent")}.answered && !${cardOf("sent")}.prepared`);
      await page.get(`goToCard(${cardOf("sent")})`);
      await seconds(0.6);
      const before = sent(page);
      await keys(page, "Backspace");
      assert.deepEqual([await held("sent"), await page.get("kept.at(-1)")], [["a", ""], false], "a sent answer is out of its reach");
      await keys(page, "Digit2", "Backspace");
      assert.deepEqual([await held("sent"), sent(page)], [["a", ""], before]);

      // The files of an ask have a full window too.
      await push("files", { files: [{ name: "a.png", url: await board("blob", { type: "image/png", bytes: [...png(300, 200, [0, 0, 200])] }) }] });
      await page.until("it is there", `Boolean(${cardOf("files")})`);
      await page.get(`goToCard(${cardOf("files")})`);
      await page.until("its files show", `opened.gallery?.can.includes("full")`);
      await seconds(0.6);
      await keys(page, "Digit1", "KeyF");
      await page.until("it is full", "Boolean(fullStage())");
      await keys(page, "Backspace");
      assert.deepEqual([await held("files"), await bar()], [[null, ""], "Taken back."], "over the files");
      await keys(page, "Escape");

      // In the archive, and with the keys off.
      await page.get(`${cardOf("two")}.pick("b"), goToCard(${cardOf("two")})`);
      await seconds(0.6);
      await keys(page, "KeyA");
      await page.until("the archive shows", "place().archive");
      await keys(page, "Backspace");
      assert.deepEqual(await held("two"), ["b", ""], "in the archive");
      await keys(page, "KeyA");
      await page.get(`document.getElementById("keys-switch").click()`);
      await keys(page, "Backspace");
      assert.deepEqual(await held("two"), ["b", ""], "with the keys off");
      return page;
    },

    async "keys: Backspace told by a template leads to its button and takes nothing back, out of the full window too"() {
      const page = await boardOf([["one", { template: "mine", data: {} }], ["two"]], { templates: mine(LIAR("Backspace"), SPOT) });
      const back = `document.activeElement === ${part("one", "back")}`;
      await inFrame(page, "#spot");
      assert.equal(await page.get(back), false, "there is nothing to take back yet");
      await page.get(`${cardOf("one")}.pick("b")`);
      await inFrame(page, "#spot");
      await page.until("the button has the focus", back);
      assert.equal(await page.get(choice("one")), "b");
      // Whoever goes on typing in the template presses nothing with it.
      await goOnTyping(page, "KeyX", "Enter", "Space");
      assert.equal(await page.get(choice("one")), "b", "the rest of a text presses it");
      await pause(page);
      await keys(page, "Enter");
      assert.equal(await page.get(choice("one")), null, "the button takes it back");

      await fresh();
      await push("one", await twoPictures(["a", "b"]));
      const own = await openTab();
      await own.load();
      await own.until("the ask shows", `document.querySelectorAll("#list .item").length === 1`);
      await own.until("the template runs", `${cardOf("one")}.stage?.can.includes("full")`);
      const frame = await browser.frameIn(own, "one");
      await own.get(`${part("one", "heading")}.focus()`);
      await keys(own, "Digit1", "KeyF");
      await own.until("it is full", "Boolean(fullStage())");
      await seconds(0.3);
      await pressAt(own, { x: 720, y: 300 });
      await frame.until("the focus is in it", "document.hasFocus()");
      await seconds(0.3);
      await keys(own, "Backspace");
      await own.until("it leads to the button", `${back} && !fullStage()`);
      assert.equal(await own.get(choice("one")), "a", "a frame's key takes it back");
      await page.close();
      return own;
    },

    async "keys: F on the page gives a hostile template the full window once, and it can't take it back"() {
      // At a key it gives the window back, and asks for it anew in the same moment.
      const greedy = `const tell = (message) => parent.postMessage({ keelboard: 1, ...message }, { targetOrigin: "*", includeUserActivation: true });
        setInterval(() => { tell({ can: ["full"], numbers: [] }); tell({ full: true }); }, 20);
        let isFull = false;
        addEventListener("message", ({ data }) => {
          isFull = data.full ?? isFull;
          if (data.key && isFull) for (const full of [false, true]) tell({ full });
        });`;
      const page = await boardOf([["one", { template: "mine", data: {} }]], { templates: mine(greedy, SPOT) });
      await page.until("it says that it has a use for F", `${cardOf("one")}.stage?.can.includes("full")`);
      const isFull = () => page.get("Boolean(fullStage())");
      assert.equal(await isFull(), false, "it opens by itself");
      // For however short a time.
      await page.get(`window.opened = 0; { const real = history.pushState; history.pushState = function (...state) { window.opened++; real.apply(this, state); }; } 0`);
      for (const [turn, close] of ["KeyF", "Escape", "the browser's Back"].entries()) {
        await keys(page, "KeyF");
        await page.until(`F opens it, before ${close}`, "Boolean(fullStage())");
        if (turn < 2) await keys(page, close);
        else await page.get("history.back()");
        for (let n = 0; n < 5; n++) {
          await seconds(0.1);
          assert.deepEqual([await isFull(), await page.get("window.opened")], [false, turn + 1], `it is back after ${close}`);
        }
      }
      return page;
    },

    async "keys: after N in a template the text goes into the note, and Space in one never sends"() {
      const page = await boardOf([["one", { template: "mine", data: {} }], ["two"]], { templates: mine("", SPOT) });
      await keys(page, NEXT, "Digit1", PREVIOUS);
      await inFrame(page, "#spot");
      await keys(page, "KeyN");
      await page.until("the note has the focus", `document.activeElement === ${part("one", "note")}`);
      await keys(page, "KeyL", "Digit2");
      assert.equal(await page.get(`${cardOf("one")}.held.note`), "l2");
      await inFrame(page, "#spot");
      await keys(page, "Enter");
      await page.until("the button has the focus", SENDING);
      await pause(page);
      // Also behind a key that does nothing.
      await keys(page, "Space", "KeyX", "Space");
      await pause(page);
      await keys(page, "KeyX", "Space");
      await seconds(0.2);
      assert.equal(sent(page), 0);
      return page;
    },

    async "keys: Space that was held back on Send does nothing when it comes up either, whatever is pressed in between"() {
      const page = await boardOf([["one", { template: "mine", data: {} }], ["two"]], { templates: mine("", SPOT) });
      await keys(page, NEXT, "Digit1", PREVIOUS);
      await page.get(`window.ups = []; addEventListener("keyup", (event) => event.code === "Space" && ups.push([event.target.id, event.defaultPrevented])); 0`);
      const half = (type, code) => page.send("Input.dispatchKeyEvent", { type, code, key: code === "Space" ? " " : "k", windowsVirtualKeyCode: code === "Space" ? 32 : 75 });
      const overlapping = async () => {
        for (const [type, code] of [["rawKeyDown", "KeyK"], ["rawKeyDown", "Space"], ["keyUp", "KeyK"], ["rawKeyDown", "KeyK"], ["keyUp", "Space"], ["keyUp", "KeyK"]]) await half(type, code);
      };
      // For 0.4 s after a key on a button a press in a template doesn't count.
      const goIn = async () => {
        await seconds(0.5);
        await inFrame(page, "#spot");
        assert.equal(await page.get(`${cardOf("one")}.stage.isInside()`), true);
      };
      const downInFrame = async () => {
        await goIn();
        await half("rawKeyDown", "Space");
        await keys(page, "Enter");
        await page.until("the button has the focus", SENDING);
        await half("keyUp", "Space");
      };
      await downInFrame();
      // Also after one that was the browser's, and that came up elsewhere.
      await page.get(`${part("one", "heading")}.focus()`);
      await pause(page);
      await half("rawKeyDown", "Space");
      await downInFrame();
      await overlapping();
      assert.deepEqual([await page.get("ups"), sent(page)], [Array(3).fill(["send-all", true]), 0]);
      return page;
    },

    async "keys: after Enter, Space still flips and doesn't send, and by Tab it presses the button"() {
      const page = await boardOf(async () => {
        const [before, after] = (await twoPictures()).data.items.map(({ file }) => file);
        return [["one", { template: "compare", data: { pairs: [{ before, after }] } }]];
      });
      await page.until("the pictures are there", `${cardOf("one")}.stage?.can.includes("flip")`);
      const frame = await browser.frameIn(page, "one");
      await keys(page, "Digit2", "Enter");
      assert.equal(await page.get(SENDING), true);
      await keys(page, "Space");
      await frame.until("it flips", `[...document.querySelectorAll(".kb-layer")].map((layer) => layer.classList.contains("on")).join() === "false,true"`);
      assert.deepEqual([sent(page), await page.get(SENDING)], [0, false]);
      await page.get(`(() => { const all = [...document.querySelectorAll("a, button, input, summary, textarea, select")].filter((node) => node.checkVisibility() && node.tabIndex >= 0);
        all[all.indexOf(document.getElementById("send-all")) - 1].focus(); })()`);
      await keys(page, "Tab");
      assert.equal(await page.get(SENDING), true, "Tab leads to it");
      // Held for a while, too: the button is pressed when it comes up.
      const space = { code: "Space", key: " ", windowsVirtualKeyCode: 32 };
      for (const autoRepeat of [false, true, true]) await page.send("Input.dispatchKeyEvent", { type: "keyDown", text: " ", autoRepeat, ...space });
      await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...space });
      await page.until("it is sent", `document.getElementById("send-all").innerText === "1 answer sent"`);
      assert.equal(sent(page), 1);
      return page;
    },

    async "keys: a number takes the focus off a button of the ask, so Enter doesn't press that"() {
      const page = await boardOf([["one"], ["two"]]);
      await page.get(`${part("one", "later")}.focus()`);
      await keys(page, "Digit2", "Enter");
      assert.deepEqual(await page.get(`[${choice("one")}, Boolean(${cardOf("one")}.postponed), ${SENDING}]`), ["b", false, true]);
      return page;
    },

    async "keys: on a tablet they can be turned on again after a reload"() {
      const page = await boardOf([["one"], ["two"]], { phone: true });
      const legend = `[document.getElementById("keys").offsetParent !== null, document.getElementById("keys-switch").textContent]`;
      const press = `document.getElementById("keys-switch").click()`;
      await keys(page, NEXT);
      await page.get(press);
      await page.load();
      await page.until("the asks show", `document.querySelectorAll("#list .item").length === 2 && Boolean(opened)`);
      assert.deepEqual(await page.get(legend), [true, "Turn on"]);
      await page.get(press);
      assert.deepEqual(await page.get(legend), [true, "Turn off"]);
      return page;
    },

    async "keys: a number pressed again doesn't check what the owner has to check after a correction"() {
      const page = await boardOf([["one"], ["two"]]);
      await keys(page, "Digit2");
      await push("one", { options: [{ key: "a", label: "Remove them all" }, { key: "b", label: "Keep" }] });
      await page.until("it has to be checked", `${cardOf("one")}.old.length === 1`);
      await keys(page, "Digit2");
      assert.deepEqual(await page.get(`[${cardOf("one")}.old.length, ${cardOf("one")}.prepared]`), [1, false]);
      await keys(page, "Digit1");
      assert.deepEqual(await page.get(`[${choice("one")}, ${cardOf("one")}.prepared]`), ["a", true], "another one is new");
      return page;
    },

    async "keys: a number that a template hides later chooses nothing"() {
      const body = `<style>body { height: 100px; } body:has(input:checked) button { display: none; }</style><input type="checkbox"><button><kb-key option="a"></kb-key>A</button><button><kb-key option="b"></kb-key>B</button>`;
      const page = await boardOf([["one", { template: "mine", data: {} }]], { templates: mine(`ask.covers = ["a", "b"]`, body) });
      const numbers = (some) => page.until(`it shows ${some}`, `${cardOf("one")}.stage?.numbers.join("") === "${some}"`);
      await numbers("ab");
      await keys(page, "Digit1");
      assert.equal(await page.get(choice("one")), "a");
      const frame = await browser.frameIn(page, "one");
      await frame.get(`document.querySelectorAll("button")[1].style.display = "none"`);
      await numbers("a");
      // Hidden, but still in its place, and only faded out.
      for (const style of ["visibility: hidden", "opacity: 0"]) {
        await frame.get(`document.querySelector("button").style.cssText = "${style}"`);
        await numbers("");
        await frame.get(`document.querySelector("button").style.cssText = ""`);
        await numbers("a");
      }
      await frame.get(`document.head.append(Object.assign(document.createElement("style"), { textContent: "@keyframes come { from { opacity: 0 } } .come { animation: come 1s steps(1) }" }));
        document.querySelector("button").className = "come"`);
      await numbers("");
      await numbers("a");
      // By an option of its own, and by its style alone.
      await frame.get(`document.querySelector("kb-key").option = "b"`);
      await numbers("b");
      await frame.get(`document.querySelector("input").click()`);
      await numbers("");
      await keys(page, "Digit2");
      assert.deepEqual(await page.get(`[${choice("one")}, ${part("one", "options")}.hidden]`), ["a", false]);
      return page;
    },

    async "keys: a number of the text before a correction chooses nothing in the new one"() {
      const page = await boardOf([["one", TABLE], ["two"]]);
      const numbers = `${cardOf("one")}.stage?.numbers.join("")`;
      await page.until("it shows its numbers", `${numbers} === "ab"`);
      // The new one never gets there, and until it does the page's own list stays folded.
      await page.intercept("*/frame", () => new Promise(() => {}));
      await push("one", { ...TABLE, options: [{ key: "a", label: "Remove them all" }, { key: "b", label: "Keep" }] });
      await page.until("it was corrected", `${cardOf("one")}.ask.version === 2`);
      assert.deepEqual(await page.get(`[Boolean(${cardOf("one")}.stage.ready), ${part("one", "options")}.hidden]`), [false, true]);
      await keys(page, "Digit2");
      assert.equal(await page.get(choice("one")), null);
      return page;
    },

    async "keys: Space on a clip in a template of an agent leads to it, and the next one plays it"() {
      const page = await boardOf(async () => {
        const clip = await board("blob", { type: "audio/wav", bytes: [...wav()] });
        return [["one", { template: "mine", data: { clip } }]];
      }, { templates: mine(`document.querySelector("kb-media").src = ask.data.clip;`, `<kb-media></kb-media><kb-media src="data:image/png;base64,${png(30, 20, [200, 0, 0]).toString("base64")}"></kb-media>`) });
      await page.until("there are a clip and a picture", `["play", "step"].every((use) => ${cardOf("one")}.stage?.can.includes(use))`);
      const frame = await browser.frameIn(page, "one");
      await frame.get(`document.querySelector("audio").loop = true`);
      await page.get(`${part("one", "heading")}.focus()`);
      // Not once the owner has gone on: the rest of the note would get into the template.
      await keys(page, "Space", "KeyN");
      await seconds(0.5);
      assert.equal(await page.get(at), await page.get(`${part("one", "note")}.id`), "the focus leaves the note");
      await keys(page, "Escape");
      // One that does nothing, and one for the same template.
      for (const code of ["KeyX", "ArrowRight"]) {
        await keys(page, "Space", code);
        await seconds(0.5);
        assert.equal(await page.get(`${cardOf("one")}.stage.isInside()`), false, `the key after ${code} would go to the template`);
      }
      await keys(page, "Space");
      await page.until("the clip has the focus", `${cardOf("one")}.stage.isInside()`);
      await seconds(0.4);
      assert.deepEqual([await page.get(`${cardOf("one")}.stage.isInside()`), await frame.get(`document.querySelector("audio").paused`)], [true, true]);
      await keys(page, "Space");
      await frame.until("it plays", `!document.querySelector("audio").paused`);
      return page;
    },

    async "keys: they go to the template before the files, also once it was loaded anew"() {
      const page = await boardOf(async () => {
        const { data } = await twoPictures();
        const files = data.items.map(({ file }, n) => ({ name: `${n}.png`, url: file }));
        return [["one", { template: "mine", data: { pictures: files.map(({ url }) => url) }, files }]];
      }, { templates: mine(`for (const src of ask.data.pictures) document.body.append(Object.assign(document.createElement("kb-media"), { src }));`) });
      const both = `[${cardOf("one")}.stage, ${cardOf("one")}.gallery].every((stage) => stage?.ready && stage.can.includes("step"))`;
      await page.until("both have pictures", both);
      await page.get(`${cardOf("one")}.stage.restart()`);
      await page.until("both have them again", both);
      await keys(page, "ArrowRight");
      const at = `document.querySelectorAll(".kb-at").length`;
      await (await browser.frameIn(page, "one")).until("the template's picture is reached", `${at} === 1`);
      assert.equal(await (await browser.frameIn(page, "one", "gallery")).get(at), 0);
      return page;
    },

    async "keys: Space flips a comparison and S puts it side by side, with the focus on the page"() {
      const page = await boardOf(async () => {
        const [before, after] = (await twoPictures()).data.items.map(({ file }) => file);
        return [["one", { template: "compare", data: { pairs: [{ before, after }] } }]];
      });
      await page.until("the pictures are there", `${cardOf("one")}.stage?.can.includes("flip")`);
      const frame = await browser.frameIn(page, "one");
      const on = `[...document.querySelectorAll(".kb-layer")].map((layer) => layer.classList.contains("on")).join()`;
      for (const [code, layers] of [["Space", "false,true"], ["Space", "true,false"], ["KeyS", "true,true"], ["KeyS", "true,false"]]) {
        await keys(page, code);
        await frame.until(`${code} shows ${layers}`, `${on} === "${layers}"`);
      }
      assert.equal(await page.get(`document.activeElement.matches(".frame")`), false);
      return page;
    },

    async "keys: only a frame of ours may play a clip that was started from the page"() {
      const page = await boardOf([["one", { template: "mine", data: {} }], ["two", TABLE]], { templates: mine("", SPOT) });
      const allowed = async (id) => {
        await page.get(`goToCard(${cardOf(id)})`);
        await page.until("the template runs", `${cardOf(id)}.stage?.ready === true`);
        return page.get(`${cardOf(id)}.stage.frame.allow`);
      };
      assert.deepEqual([await allowed("one"), await allowed("two")], ["", "autoplay"]);
      return page;
    },

    async "keys: in the archive they go from row to row and from ask to ask, and none answers"() {
      const page = await boardOf([["one"], ["two"]]);
      for (const id of ["three", "four"]) await settled(id);
      await page.until("both have ended", `document.getElementById("archive-count").textContent === "2"`);
      await keys(page, "KeyA");
      await page.until("the archive is open", `location.hash === "#archive"`);
      const row = `[...document.querySelectorAll("#archive-rows tr")].findIndex((tr) => tr.contains(document.activeElement))`;
      for (const [code, there] of [[NEXT, 0], [NEXT, 1], [NEXT, 0], [PREVIOUS, 1]]) {
        await keys(page, code);
        assert.equal(await page.get(row), there, code);
      }
      await keys(page, "Enter");
      const first = await page.get("location.hash");
      assert.match(first, /^#archive\/./);
      await keys(page, NEXT, "Digit1", "KeyL", "KeyN");
      assert.notEqual(await page.get("location.hash"), first);
      await keys(page, "KeyA");
      assert.deepEqual(await page.get(`[place().archive, ${choice("one")}, document.activeElement === opened.part.heading]`), [false, null, true]);
      return page;
    },

    async "keys: the legend names those that do something here, and a question over the page takes them all"() {
      const page = await boardOf([["one"], ["two", { template: "mine", data: {}, options: [], recommended: null }]], { templates: mine("", SPOT) });
      const rows = `[...document.querySelectorAll("#keys dl div")].filter((row) => row.checkVisibility()).map((row) => row.querySelector("dd").textContent)`;
      assert.deepEqual(await page.get(rows), ["previous, next", "send all", "next ask", "note", "explain", "choose", "later", "take back", "archive"]);
      await keys(page, NEXT);
      assert.deepEqual(await page.get(rows), ["previous, next", "send all", "next ask", "note", "explain", "later", "take back", "archive"]);
      // Where the button isn't there, its key isn't either.
      await page.get(`${cardOf("one")}.pick("a")`);
      assert.deepEqual(await page.get(rows), ["previous, next", "send all", "note", "explain", "later", "take back", "archive"]);
      await settled("three");
      await page.until("it has ended", `document.getElementById("archive-count").textContent === "1"`);
      await keys(page, "KeyA", NEXT, "Enter");
      assert.deepEqual(await page.get(rows), ["previous, next", "home", "open asks"]);
      await page.get(`document.getElementById("archive-delete").click()`);
      const there = await page.get("location.hash");
      await keys(page, "KeyA", NEXT);
      assert.deepEqual(await page.get(`[location.hash, document.getElementById("question").open]`), [there, true]);
      return page;
    },

    async "keys: the legend has two columns wherever no word in it is cut or wrapped, in every language"() {
      let page;
      // All that an ask with pictures and a session has, once it is sent.
      const look = `(() => {
        for (const row of legend.querySelectorAll("[data-for]")) row.hidden = ["ended", "play", "side"].includes(row.dataset.for);
        const [first, second] = legend.querySelectorAll(".keys-halves > dl");
        const widthOf = (node) => { const range = document.createRange(); range.selectNodeContents(node); return range.getBoundingClientRect().width; };
        const isRoomy = legend.clientWidth >= 320;
        const needs = (half, least) => Math.max(...[...half.querySelectorAll("div:not([hidden])")].map(({ children: [keys, words] }) => Math.max(least, widthOf(keys)) + 6 + widthOf(words)));
        const spare = legend.clientWidth - 8 - needs(first, isRoomy ? 66 : 52) - needs(second, isRoomy ? 42 : 0);
        const words = [...legend.querySelectorAll(".keys-halves dd")].filter((node) => node.checkVisibility());
        const isCut = words.some((node) => node.getBoundingClientRect().right > legend.getBoundingClientRect().right + 0.5 || node.offsetHeight > 20);
        return { rows: legend.querySelectorAll("dl > div:not([hidden])").length, isTwo: first.offsetTop === second.offsetTop, spare, isCut, height: legend.querySelector(".keys-halves").offsetHeight };
      })()`;
      for (const language of ["en", "uk", "ru"]) {
        await page?.close();
        page = await boardOf([["one"], ["two"]], { language });
        for (const width of [500, 700, 760, 1000, 1150, 1279, 1280, 1440, 2250]) {
          await size(page, width, 900);
          const { rows, isTwo, spare, isCut, height } = await page.get(look);
          const which = `${language}, ${width} px, ${spare} px to spare`;
          assert.deepEqual([rows, isCut], [14, false], which);
          if (Math.abs(spare) > 1) assert.equal(isTwo, spare > 0, which);
          // Seven rows in place of thirteen.
          assert(isTwo ? height < 7 * 28 : height > 13 * 20, `${which}: ${height} px high`);
          if (![760, 1000, 1150, 1279].includes(width) || (language === "en" && width >= 1150)) assert(isTwo, `${which}: one column`);
        }
      }
      return page;
    },

    async "keys: a phone shows none of it, until a key is pressed on it"() {
      const page = await boardOf([["one"], ["two"]], { phone: true });
      const shown = `[document.body.classList.contains("keys"), document.getElementById("keys").offsetParent !== null]`;
      assert.deepEqual(await page.get(shown), [false, false]);
      await keys(page, NEXT);
      assert.deepEqual(await page.get(shown), [true, true]);
      await until("the ask is open", () => page.get(`opened.ask.id === "two"`));
      return page;
    },
  };
}
