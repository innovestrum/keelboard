// The way from an ask to its session in Claude's desktop app (ADR-0031). Which ask has one is in `tests/wake.rs`; here
// it is put into the board's replies. `check.mjs` runs this with its own helpers.
//
// No link to the app is ever followed: on the computer of whoever runs this it would move their app about.

import assert from "node:assert/strict";
import { bringIntoSight, cardOf, part, pressAt } from "./templates.mjs";

const [ONE, TWO] = ["local_0a0f0c1e-0000-4000-8000-00000000000a", "local_0b0f0c1e-0000-4000-8000-00000000000b"];
const APP = "claude://claude.ai/epitaxy/";
const SPOT = `<title>x</title><script type="application/json" id="example">{}</script><p style="height: 90px">Here</p>`;
const HERE = `(place().archive ? document.getElementById("archive-about") : opened.part.meta).querySelector("[data-part=session]")`;
/** Where the link of what is open leads, and null if the owner sees none. */
const WAY = `(${HERE}?.checkVisibility() ? ${HERE}.href : null)`;
/**
 * An address like the app's that nobody has: Chrome does all that it does for the app's, and then finds none. Each press
 * goes there, whatever the page has made of the link by then. How often Chrome was about to leave the page is counted.
 *
 * One press or key on it for each page. On Linux something of Chrome's own then takes the focus within about a second,
 * most likely its word that no app opens this. The next key or press only gives the focus back, and the page never hears
 * of it (#309).
 */
const NOBODY = `addEventListener("click", ({ target }) => {
  const link = target.closest?.("[data-part=session]");
  if (!link) return;
  // The page draws it only once.
  window.pressedLink = link.led ??= link.href;
  link.href = "keelboard-nobody://x";
}, true);
window.timesFollowed = 0;
addEventListener("beforeunload", () => timesFollowed++);`;

export function sessionChecks({ browser, board, push, fresh, seconds, size }) {
  /** The page at home with these asks. `ways` says to which session of the app each leads, and can be changed. */
  async function open(asks, ways, { phone = false, ...fields } = {}) {
    const base = await fresh({ home: "alone", ...fields });
    for (const [id, more] of asks) await push(id, more);
    const page = await browser.open(base, { phone });
    await page.intercept(`${base}/api/board*`, async ({ url }) => {
      const { search } = new URL(url);
      const reply = await (await fetch(`${base}/api/board${search}`)).json();
      for (const ask of reply.asks) if (ways[ask.id]) ask.appSession = ways[ask.id];
      return { body: JSON.stringify(reply) };
    });
    await page.before(NOBODY);
    await page.load();
    await page.until("the asks show", `cards.size === ${asks.length}`);
    await go(page, asks[0][0]);
    return page;
  }
  const go = (page, id) => page.get(`goToCard(${cardOf(id)}); openedAt = typedAt = -Infinity; 0`);
  async function key(page, code) {
    const event = { code, key: code.slice(-1).toLowerCase(), windowsVirtualKeyCode: code.charCodeAt(3), modifiers: 1 };
    for (const type of ["rawKeyDown", "keyUp"]) await page.send("Input.dispatchKeyEvent", { type, ...event });
    await seconds(0.1);
  }
  const middle = (page, node) => page.get(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(${node}.getBoundingClientRect())`);
  /** How often such a link was followed. */
  const followed = (page) => page.get("timesFollowed");
  /** With something half written: the link to `session` was followed so many `times`, and the browser asked nothing. */
  async function hasLedTo(page, session, times = 1) {
    await page.until("the link is followed", `timesFollowed >= ${times}`);
    // A question would come after that.
    await seconds(0.5);
    assert.deepEqual([await followed(page), page.asked, await page.get("pressedLink")], [times, [], APP + session], "it asks whether the owner wants to leave");
  }
  /** Who really leaves is still asked. */
  async function asksWhoLeaves(page) {
    await page.get("ledToAppAt = -Infinity; 0");
    await page.reload();
    assert.deepEqual(page.asked, ["beforeunload"]);
    page.problems = [];
    page.requests = page.requests.filter(({ url }) => !url.startsWith("keelboard-nobody:"));
    return page;
  }

  return {
    async "session: an ask leads to its session in the app, also another one's and in the archive, and without one to none"() {
      const ways = { one: ONE };
      const page = await open([["one"], ["two"]], ways);
      const legend = `[...document.querySelectorAll("#keys [data-for=session]")].some((row) => row.checkVisibility())`;
      assert.deepEqual([await page.get(WAY), await page.get(legend)], [APP + ONE, true]);
      const spoken = (await page.spoken()).filter(({ name, role }) => name === "engineering, open the session" && role === "link");
      assert.equal(spoken.length, 1, "it says only a name");
      await go(page, "two");
      assert.deepEqual([await page.get(WAY), await page.get(legend)], [null, false]);
      await key(page, "KeyO");
      assert.equal(page.problems.length, 0);

      // Another session takes the ask, and later nobody knows of that any more.
      await go(page, "one");
      ways.one = TWO;
      await page.get("readAgain()");
      await page.until("it leads to the other one", `${WAY} === "${APP + TWO}"`);
      await board("withdraw", { id: "one" });
      await page.until("it has ended", `${cardOf("one")}.closed`);
      await go(page, "one");
      assert.equal(await page.get(WAY), APP + TWO);
      await page.get(`goTo("#archive/one")`);
      await page.until("the archive has it", `${WAY} === "${APP + TWO}"`);
      assert.equal(await page.get(legend), true);
      delete ways.one;
      await page.get("readAgain()");
      await page.until("the board doesn't know it", `${WAY} === null`);
      assert.match(await page.get(`document.getElementById("archive-about").textContent`), /^From engineering, asked /);
      return page;
    },

    async "session: a press on it asks nothing, keeps what the owner writes, and the page goes on by itself"() {
      const page = await open([["one"], ["two"]], { one: ONE });
      await page.get(`${part("one", "note")}.focus()`);
      await page.type("Half a sente");
      await pressAt(page, await middle(page, HERE));
      await hasLedTo(page, ONE);
      await push("new");
      await page.until("a new ask comes in", `cards.size === 3 && connected`);
      assert.equal(await page.get(`${part("one", "note")}.value`), "Half a sente");
      // Once more, from the page itself: a second press may never get there, see `NOBODY`.
      await page.get(`ledToAppAt = -Infinity; ${HERE}.click()`);
      await hasLedTo(page, ONE, 2);
      return asksWhoLeaves(page);
    },

    async "session: its key does the same as a press, and in the note it belongs to the text"() {
      const page = await open([["one"], ["two"]], { one: ONE });
      await page.get(`${part("one", "note")}.focus()`);
      await page.type("Half a sente");
      await key(page, "KeyO");
      assert.equal(await followed(page), 0);
      await page.get("document.activeElement.blur(); typedAt = -Infinity; 0");
      await key(page, "KeyO");
      await hasLedTo(page, ONE);
      return asksWhoLeaves(page);
    },

    async "session: out of a frame, where an agent's code can make the key up, it only leads to the link"() {
      const page = await open([["mine", { template: "mine", data: {} }]], { mine: TWO }, { templates: { mine: SPOT } });
      await page.until("the template runs", "opened.stage?.ready === true");
      await bringIntoSight(page, "mine");
      await seconds(0.3);
      await pressAt(page, await page.get(`(({ x, y }) => ({ x: x + 20, y: y + 40 }))(opened.stage.frame.getBoundingClientRect())`));
      await seconds(0.3);
      await key(page, "KeyO");
      await page.until("it leads to the link", `document.activeElement === ${HERE}`);
      await seconds(0.3);
      assert.equal(await followed(page), 0, "a template has opened the app");
      return page;
    },

    async "session: its name is text of somebody and only text, and without one the link says what it does"() {
      const HOSTILE = `<img src=x onerror=alert(1)> javascript:alert(1) \u202eready`;
      const page = await open([["shop:one", { from: { session: "s1", name: HOSTILE } }], ["cafe:two"], ["cafe:bare", { from: { session: "s2", name: HOSTILE } }]], { "shop:one": ONE, "cafe:two": TWO });
      assert.deepEqual(await page.get(`[${HERE}.querySelector("bdi").textContent, ${WAY}, ${HERE}.children.length]`), [HOSTILE, APP + ONE, 2]);
      const labelled = `${HERE}.ariaLabel`;
      assert.equal(await page.get(labelled), `${HOSTILE}, open the session`);
      // Its role is only called after the project, which stands before it already.
      await page.get(`${cardOf("cafe:two")}.ask.noRole = true; ${cardOf("cafe:two")}.render()`);
      await go(page, "cafe:two");
      assert.deepEqual(await page.get(`[${HERE}.innerText.replace(/\\s/g, " "), ${WAY}, ${labelled}]`), ["Open the session \u2197\ufe0e", APP + TWO, null]);
      await go(page, "cafe:bare");
      assert.equal(await page.get(WAY), null);
      assert((await page.get("opened.part.meta.textContent")).includes(HOSTILE), "without a way there it is as it was");
      return page;
    },

    async "session: the link stays the same one while the ask gets older, and its focus also if the session changes"() {
      const ways = { one: ONE };
      const page = await open([["one"]], ways);
      await page.get(`(window.linkBefore = ${HERE}).focus()`);
      const line = "opened.part.meta.textContent";
      const before = await page.get(line);
      await page.get("clockAhead += 400 * 86400000; opened.renderAge()");
      assert.notEqual(await page.get(line), before);
      assert.equal(await page.get(`${HERE} === linkBefore && document.activeElement === linkBefore`), true);
      ways.one = TWO;
      await page.get("readAgain()");
      await page.until("it leads to the other one", `${WAY} === "${APP + TWO}"`);
      assert.equal(await page.get(`document.activeElement === ${HERE}`), true);
      return page;
    },

    async "session: the name is whole with its arrow, moves nothing, and a thumb has room for it, in each language"() {
      let page;
      const LONG = "Harbour and lighthouse restoration, the northern part of it";
      const seen = `(() => {
        const [link, line, thing] = [${HERE}, ${HERE}.parentElement, ${HERE}.closest(".thing, .archive-head")];
        const boxes = [...link.getClientRects()].map(({ left, right, top, bottom }) => ({ left, right, top, bottom }));
        const explain = place().archive ? null : opened.part.explain.getBoundingClientRect();
        const title = (place().archive ? byId("archive-title") : opened.part.heading).getBoundingClientRect();
        const others = [title, ...(explain ? [explain] : [...document.querySelectorAll("#archive-actions button")].filter((node) => node.checkVisibility()).map((node) => node.getBoundingClientRect()))];
        const isOver = (a, b) => a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5;
        const arrow = link.lastChild.getBoundingClientRect();
        const word = document.createRange();
        const text = link.querySelector("bdi").firstChild;
        word.setStart(text, text.length - 1);
        word.setEnd(text, text.length);
        return {
          isParted: Math.abs(word.getBoundingClientRect().top - arrow.top) > 4,
          // What a thumb gets of each lies over nothing else that can be pressed or read.
          isShared: boxes.some((box) => others.some((other) => isOver(box, other))) || (Boolean(explain) && isOver(explain, title)),
          isOut: boxes.some((box) => box.right > thing.getBoundingClientRect().right) || document.documentElement.scrollWidth > innerWidth,
          isSmall: matchMedia("(pointer: coarse)").matches && !(boxes.every((box) => box.bottom - box.top > 43.5) && boxes.some((box) => box.right - box.left > 43.5)),
          isHit: link.contains(document.elementFromPoint(arrow.left + 1, (arrow.top + arrow.bottom) / 2)),
        };
      })()`;
      const heights = `((line, title) => [Math.round(line.height), Math.round(title.top - line.bottom)])(...[opened.part.meta, opened.part.heading].map((node) => node.getBoundingClientRect()))`;
      for (const language of ["en", "uk", "ru"]) {
        for (const [phone, widths] of [[true, [320, 390, 800, 1280]], [false, [640, 760, 1280, 1440, 2250]]]) {
          await page?.close();
          const asks = ["one", "long", "plain", "cafe:other"].map((id) => [id, { from: { session: id, ...(id === "long" && { name: LONG }) } }]);
          page = await open(asks, { one: ONE, long: ONE, "cafe:other": TWO }, { language, phone });
          await board("withdraw", { id: "cafe:other" });
          await page.until("one has ended", `latest.size === 1`);
          for (const width of widths) {
            await size(page, width, 1018);
            await go(page, "plain");
            const without = await page.get(heights);
            // 1 px of it may be: beside the text it stands so much lower (board.css).
            const over = await page.get(`opened.part.explain.getBoundingClientRect().bottom - opened.part.heading.getBoundingClientRect().top`);
            assert(over <= 1.5, `${language}, ${width} px: "Explain better" lies ${over} px over the title without a link`);
            for (const address of ["one", "long", "archive/cafe:other"]) {
              await (address.startsWith("archive") ? page.get(`goTo("#${address}")`) : go(page, address));
              const which = `${language}, ${width} px, ${address}`;
              assert.deepEqual(await page.get(seen), { isParted: false, isShared: false, isOut: false, isSmall: false, isHit: true }, which);
              if (address !== "one") continue;
              // Where the line is just full, the arrow takes the last word into the next one.
              const [high, below] = await page.get(heights);
              assert(high === without[0] || (width < 1280 && high === without[0] + 20), `${which}: ${high} px and not ${without[0]}`);
              // For a thumb the button has its room below there.
              const more = phone ? 9 : 0;
              assert(high === without[0] ? below === without[1] + more : below <= without[1] + more + 40, `${which}: ${below} and not ${without[1] + more} px to the title`);
            }
            await page.get(`goTo("")`);
          }
        }
      }
      return page;
    },
  };
}
