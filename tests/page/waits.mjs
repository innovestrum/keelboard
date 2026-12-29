// The sessions that wait in their chats, below the asks (ADR-0032). What goes there and when is in `tests/contract.rs`
// and `tests/hook.rs`. `check.mjs` runs this with its own helpers. No link to the app is followed: see `session.mjs`.

import assert from "node:assert/strict";
import { cardOf } from "./templates.mjs";

const IN_APP = "local_0a0f0c1e-0000-4000-8000-00000000000a";
const HOSTILE = `<img src=x onerror=alert(1)> \u202eready?`;
const ids = ["claude-0123456789abcde1-1", "claude-0123456789abcde2-1"];
/** What the owner sees of each: its question, whose it is, where that leads, and whether it can go. */
const SHOWN = `[...document.querySelectorAll("#waits .wait")].filter((row) => row.checkVisibility()).map((row) => {
  const of = (part) => row.querySelector("[data-part=" + part + "]");
  return [of("question").innerText, of("whose").innerText, of("session")?.href ?? null, of("off").checkVisibility()];
})`;
const COUNT = `document.getElementById("count").innerText`;

export function waitsChecks({ browser, board, push, fresh, seconds, size }) {
  const wait = (id, question, folder, from) => push(id, { title: question, question, refs: { session: "s", folder }, options: undefined, recommended: undefined, from });

  async function open({ asks = ["one"], phone = false, ...fields } = {}) {
    const base = await fresh({ home: "alone", ...fields });
    for (const id of asks) await push(id);
    await wait(ids[0], HOSTILE, "shop");
    await wait(ids[1], "Is the address typed in?", "prices");
    const page = await browser.open(base, { phone });
    await page.intercept(`${base}/api/board*`, async ({ url }) => {
      const { search } = new URL(url);
      const reply = await (await fetch(`${base}/api/board${search}`)).json();
      for (const one of reply.inChat) if (one.id.endsWith(ids[0])) one.appSession = IN_APP;
      return { body: JSON.stringify(reply) };
    });
    await page.load();
    await page.until("they show", `${SHOWN}.length === 2`);
    return page;
  }

  return {
    async "waits: a session that waits in its chat is no ask, and has the way there or its name"() {
      const page = await open();
      assert.deepEqual(await page.get(SHOWN), [
        [HOSTILE, "engineering\u00a0\u2197\ufe0e", `claude://claude.ai/epitaxy/${IN_APP}`, true],
        ["Is the address typed in?", "engineering · prices", null, true],
      ]);
      assert.equal(await page.get(COUNT), "1 ask waits for you");
      assert.equal(await page.get(`cards.size`), 1);
      assert.equal(await page.get(`document.querySelectorAll("#waits :is(input, textarea, img)").length`), 0);
      const spoken = (await page.spoken()).filter(({ name, role }) => name === "Waits in the chat" && role === "list");
      assert.equal(spoken.length, 1);
      // It is among the asks, and still nothing for the keys that go through them.
      await page.get(`goAlong(1)`);
      assert.equal(await page.get("opened.ask.id"), "one");

      // The last ask goes, and the page doesn't say that nothing waits.
      await board("withdraw", { id: "one" });
      await page.until("it has ended", `${cardOf("one")}.closed`);
      await page.load();
      await page.until("they show", `${SHOWN}.length === 2`);
      assert.equal(await page.get(COUNT), "There is no open ask");
      return page;
    },

    async "waits: one that goes leaves the other one and its focus, and the owner takes one off with a press"() {
      const page = await open();
      const off = (n) => `document.querySelectorAll("#waits .off")[${n}]`;
      await page.get(`${off(1)}.focus()`);
      await board("withdraw", { id: ids[0] });
      await page.until("it is gone", `${SHOWN}.length === 1`);
      assert.equal(await page.get(`document.activeElement === ${off(0)}`), true);
      assert.match(await page.get(`document.activeElement.ariaLabel`), /Take off the board: Is the address typed in/);

      await page.intercept("*/api/asks/*/remove", () => ({ status: 503, body: `{"code":"busy"}` }));
      await page.get(`${off(0)}.click()`);
      await page.until("it says that it is still there", `document.querySelector("#waits .problem").innerText.includes("Nothing was removed")`);
      page.problems = [];
      await page.intercept("*/api/asks/*/remove", () => null);
      await page.get(`${off(0)}.click()`);
      await page.until("none is left", `!document.getElementById("waits").checkVisibility()`);
      assert.equal(await page.get(COUNT), "1 ask waits for you");
      return page;
    },

    async "waits: with several projects each has its mark, and a chosen one shows its own only"() {
      const page = await open({ asks: ["garden-shop:one", "cafe:two"] });
      await wait("cafe:claude-0123456789abcde3-1", "Is the oven on?", "cafe");
      await page.until("it comes in", `${SHOWN}.length === 3`);
      assert.match(await page.get(`${SHOWN}[2][1]`), /CA/);
      await page.get(`goProject("cafe")`);
      await seconds(0.2);
      assert.deepEqual(await page.get(SHOWN), [["Is the oven on?", "engineering · cafe", null, true]]);
      await page.get(`goProject("garden-shop")`);
      await seconds(0.2);
      assert.deepEqual(await page.get(SHOWN), []);
      return page;
    },

    async "waits: they stand whole beside the asks, and on a phone below the open one"() {
      let page;
      const place = `(() => {
        const [box, open] = ["waits", "open"].map((id) => document.getElementById(id).getBoundingClientRect());
        const isOut = [...document.querySelectorAll("#waits .wait > *")].some((node) => {
          const [own, row] = [node.getBoundingClientRect(), node.parentElement.getBoundingClientRect()];
          return own.width > 0 && (own.left < row.left || own.right > row.right + 0.5 || own.bottom > row.bottom);
        });
        // What a thumb gets of the link, and of each button with what is around it (board.css).
        const links = [...document.querySelectorAll("#waits .way")].flatMap((link) => [...link.getClientRects()]);
        const offs = [...document.querySelectorAll("#waits .off")].map((off) => {
          const [own, around] = [off.getBoundingClientRect(), getComputedStyle(off, "::before")];
          return { left: own.left + parseFloat(around.left), right: own.right - parseFloat(around.right), top: own.top + parseFloat(around.top), bottom: own.bottom - parseFloat(around.bottom) };
        });
        const isOver = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom - 1 && b.top < a.bottom - 1;
        const isShared = links.some((link) => offs.some((off) => isOver(link, off)));
        const isSmall = matchMedia("(pointer: coarse)").matches && [...links, ...offs.map(({ top, bottom }) => ({ height: bottom - top }))].some(({ height }) => height < 43.5);
        return { isShared, isSmall, isBeside: box.right <= open.left, isBelow: box.top >= open.bottom - 1, isOut, isWide: document.documentElement.scrollWidth > innerWidth };
      })()`;
      for (const language of ["en", "uk", "ru"]) {
        for (const [phone, widths] of [[true, [320, 390]], [false, [760, 1000, 1440, 2250]]]) {
          await page?.close();
          page = await open({ language, phone });
          for (const width of widths) {
            await size(page, width, 1018);
            const which = `${language}, ${width} px`;
            assert.deepEqual(await page.get(place), { isShared: false, isSmall: false, isBeside: !phone, isBelow: phone, isOut: false, isWide: false }, which);
          }
        }
      }
      // In one column the archive has the page for itself.
      await size(page, 390, 800);
      await page.get(`goTo("#archive")`);
      assert.deepEqual(await page.get(SHOWN), []);
      return page;
    },
  };
}
