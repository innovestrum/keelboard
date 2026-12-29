// The way from an ask to its session in Claude's desktop app (ADR-0031). Which ask has one is in `tests/wake.rs`; here
// it is put into the board's replies. `check.mjs` runs this with its own helpers.
//
// No link to the app is ever followed: on the computer of whoever runs this it would move their app about.

import assert from "node:assert/strict";
import { bringIntoSight, cardOf, part, pressAt } from "./templates.mjs";

const [ONE, TWO] = ["local_0a0f0c1e-0000-4000-8000-00000000000a", "local_0b0f0c1e-0000-4000-8000-00000000000b"];
const APP = "claude://claude.ai/epitaxy/";
const SPOT = `<title>x</title><script type="application/json" id="example">{}</script><p style="height: 90px">Here</p>`;
const HERE = `(place().archive ? document.querySelector("#archive-entry [data-part=session]") : opened.part.session)`;
/** Where the link of what is open leads, and null if the owner sees none. */
const WAY = `(${HERE}.checkVisibility() ? ${HERE}.href : null)`;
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
  if (link) [window.pressedLink, link.href] = [link.href, "keelboard-nobody://x"];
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
      const spoken = (await page.spoken()).filter(({ name, role }) => name === "Open the session" && role === "link");
      assert.equal(spoken.length, 1, "its name is its words");
      await go(page, "two");
      assert.deepEqual([await page.get(WAY), await page.get(legend), await page.get(`${HERE}.hasAttribute("href")`)], [null, false, false]);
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
      assert.equal(await page.get(`document.querySelector("#archive-entry .asker").offsetHeight`), 0, "it leaves a gap");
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

    async "session: out of a frame, where an agent's code can make the key up, it only leads to the button"() {
      const page = await open([["mine", { template: "mine", data: {} }]], { mine: TWO }, { templates: { mine: SPOT } });
      await page.until("the template runs", "opened.stage?.ready === true");
      await bringIntoSight(page, "mine");
      await seconds(0.3);
      await pressAt(page, await page.get(`(({ x, y }) => ({ x: x + 20, y: y + 40 }))(opened.stage.frame.getBoundingClientRect())`));
      await seconds(0.3);
      await key(page, "KeyO");
      await page.until("it leads to the button", `document.activeElement === ${HERE}`);
      await seconds(0.3);
      assert.equal(await followed(page), 0, "a template has opened the app");
      return page;
    },

    async "session: the button is whole beside the other one, in each language and on a phone"() {
      let page;
      const WORDS = { en: "Open the session", uk: "Відкрити сесію", ru: "Открыть сессию" };
      const seen = `(() => {
        const box = (node) => node.getBoundingClientRect();
        const [own, thing] = [box(${HERE}), box(${HERE}.closest(".thing"))];
        const isOver = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5;
        const explain = ${HERE}.parentElement.querySelector("[data-part=explain]:not([hidden])");
        const others = [...${HERE}.closest(".said").querySelectorAll("[data-part=heading], [data-part=meta]")].filter((n) => n.checkVisibility()).map(box);
        const { top, bottom } = getComputedStyle(${HERE}, "::before");
        const [from, to] = [own.top + parseFloat(top), own.bottom - parseFloat(bottom)];
        return {
          high: to - from, isOver: others.some((other) => isOver({ left: own.left, right: own.right, top: from, bottom: to }, other)),
          // A finger beside one must not press the other.
          isShared: Boolean(explain) && isOver(own, box(explain)),
          isOut: own.right > thing.right || document.documentElement.scrollWidth > innerWidth,
          isSmall: matchMedia("(pointer: coarse)").matches && own.height < 44,
        };
      })()`;
      for (const [language, words] of Object.entries(WORDS)) {
        for (const [phone, widths] of [[true, [250, 320, 390]], [false, [740, 760, 1280, 1440, 2250]]]) {
          await page?.close();
          page = await open([["one"], ["ended"]], { one: ONE, ended: ONE }, { language, phone });
          await board("withdraw", { id: "ended" });
          await page.until("one has ended", `latest.size === 1`);
          for (const width of widths) {
            await size(page, width, 1018);
            for (const address of ["one", "archive/ended"]) {
              await page.get(address === "one" ? `goToCard(${cardOf("one")})` : `goTo("#${address}")`);
              const which = `${language}, ${width} px, ${address}`;
              assert.equal((await page.get(`${HERE}.innerText`)).split("\n")[0].trim(), words, which);
              assert.deepEqual(await page.get(seen), { high: 28, isOver: false, isShared: false, isOut: false, isSmall: false }, which);
            }
          }
        }
      }
      return page;
    },
  };
}
