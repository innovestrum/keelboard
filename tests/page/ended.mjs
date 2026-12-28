// How an ask that has ended leaves the list by itself (#153). `check.mjs` runs this with its own helpers.

import assert from "node:assert/strict";
import { cardOf, part } from "./templates.mjs";

export function endedChecks({ board, push, openTab, fresh, prepare, sendAll, seconds, pointAt, tapAt, SEND, HEARD }) {
  const OPENED = "(opened?.ask.id ?? null)";
  const SHOWN = `document.querySelector(".card:not([hidden])").innerText`;
  /** The rows in the list, each with its place. */
  const ROWS = `[...document.querySelectorAll("#list .item")].map((b) => [b.querySelector(".title").textContent.slice(6), Math.round(b.getBoundingClientRect().top)])`;
  const LISTED = `${ROWS}.map(([id]) => id).join()`;
  const ENDED = `[...document.querySelectorAll("#list-ended .title")].map((n) => n.textContent.slice(6)).join()`;
  const BUTTONS = `[...document.querySelectorAll("#roles button")].map((b) => b.dataset.role || "all").join()`;
  const middleOf = (page, id) => page.get(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(${part(id, "head")}.getBoundingClientRect())`);

  async function pressRow(page, id) {
    const at = await middleOf(page, id);
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, ...at, button: "left", clickCount: 1 });
  }

  return {
    // All of it at once, for each wait is one of seconds.
    async "an ask that ends leaves the list by itself, and nothing moves under the pointer, the keyboard or a finger"() {
      await fresh();
      for (const id of ["open", "note", "plain", "old", "keys", "off", "last"]) await push(id);
      await push("sent", { role: "design" });
      const tab = async (options) => {
        const page = await openTab(options);
        await page.load();
        await page.until("the asks show", `document.querySelectorAll("#list .item").length === 8`);
        await page.get("window.isSame = true");
        return page;
      };
      const [away, pointing, typing, phone] = await Promise.all([tab(), tab(), tab(), tab({ phone: true })]);

      await prepare(away, "note", null, "my own words");
      await away.get(`${part("open", "head")}.click()`);
      await pointAt(pointing, await middleOf(pointing, "last"));
      await typing.get(`${part("keys", "head")}.focus()`);
      // A finger was on the list last, and for the browser it still is.
      await phone.get(`${part("sent", "head")}.scrollIntoView()`);
      await tapAt(phone, await middleOf(phone, "sent"));
      await phone.until("it is open", `${OPENED} === "sent"`);
      await phone.get(`${part("sent", "options")}.querySelector("input").click()`);
      await sendAll(phone);
      await phone.until("it is sent", `${SEND} === "1 answer sent" && ${OPENED} === "open"`);

      const [all, held] = [[away, pointing, typing, phone], [pointing, typing]];
      for (const page of held) await page.until("the answer shows", `${cardOf("sent")}.group === "sent"`);
      await push("new", { replaces: "old" });
      for (const page of all) await page.until("the newer one is there", `${part("old", "tag")}.textContent === "Replaced"`);
      const rows = await pointing.get(ROWS);

      for (const id of ["open", "note", "plain", "keys", "off"]) await board("withdraw", { id });
      await board("settle", { id: "sent" });
      await away.until("the list says that it has ended", `${ENDED}.includes("plain") && ${ENDED}.includes("sent")`);
      await board("delete", { id: "off" });
      for (const page of all) await page.until("its row says that it is off the board", `${part("off", "tag")}.textContent === "Off the board"`);
      for (const page of all) assert.equal(await page.get(`${part("plain", "tag")}.textContent`), "Withdrawn");
      // The page has led on from the open one. The owner goes back to it, or it is opened where the keyboard is in the list.
      for (const page of [away, phone]) await page.get(`${part("open", "head")}.click()`);
      await typing.get(`openCard(${cardOf("open")})`);
      const [heard, top] = [await phone.get(HEARD), await phone.get(`opened.root.getBoundingClientRect().top`)];

      // The open one says how it ended, and the note isn't lost.
      await away.until("the list has only what waits, is open or wasn't sent", `${LISTED} === "last,new,open,note"`);
      assert.match(await away.get(SHOWN), /The agent has withdrawn this ask\./);
      assert.equal(await away.get(`${part("note", "tag")}.textContent`), "Not sent");
      await phone.until("a phone's too", `${LISTED} === "last,new,open"`);
      assert.equal(await phone.get(SEND), "1 answer sent", "the owner doesn't see any more that it went");
      assert.equal(await phone.get(HEARD), heard, "a screen reader hears of it");
      assert.equal(await phone.get(BUTTONS), "all,design,engineering");
      assert.equal(await phone.get(`opened.root.getBoundingClientRect().top`), top, "the question has moved");
      // A finger that swipes is still on the list.
      const at = await middleOf(phone, "open");
      const touch = (type, ...touchPoints) => phone.send("Input.dispatchTouchEvent", { type, touchPoints });
      await touch("touchStart", at);
      for (const by of [20, 40, 60, 80]) await touch("touchMove", { ...at, x: at.x + by });
      await phone.until("the list is swiped", `list.scrollLeft < ${await phone.get("list.scrollWidth - list.clientWidth")}`);
      assert.equal(await phone.get("isAtList()"), true);
      await touch("touchEnd");
      await phone.until("the finger has left", "!isAtList()");
      await seconds(0.7);
      for (const page of held) assert.deepEqual(await page.get(ROWS), rows, "something moved under the owner's hand");
      assert.equal(await typing.get(`document.activeElement === ${part("keys", "head")}`), true, "the keyboard is lost");

      // One press, and the next one is there with the keyboard.
      assert.equal(await away.get(`Boolean(${part("open", "dismiss")}.offsetParent)`), true, "it has no button to go on");
      await away.get(`${part("open", "dismiss")}.focus(); ${part("open", "dismiss")}.click()`);
      assert.deepEqual(await away.get(`[${OPENED}, document.activeElement === ${part("last", "heading")}, ${LISTED}]`), ["last", true, "last,new,note"]);
      await away.get(`${part("note", "head")}.click()`);
      assert.match(await away.get(SHOWN), /The agent has withdrawn this ask\. Your text was not sent\.[^]*my own words/);

      // Also what a click leads away from stays under the pointer.
      await pressRow(pointing, "off");
      await pointing.until("it says why", `${OPENED} === "off" && ${SHOWN}.includes("This ask is no longer on the board.")`);
      await pressRow(pointing, "last");
      await pointing.until("the last one is open", `${OPENED} === "last"`);
      assert.deepEqual(await pointing.get(ROWS), rows, "something moved under the pointer");
      // They rest once more after that, and don't leave the moment the pointer is off them.
      const goneAfter = async (page, leave, rest) => {
        const start = Date.now();
        await leave();
        await page.until("they leave once the owner has left the list", `${LISTED} === "${rest}"`);
        assert(Date.now() - start > 4_500, `after ${Date.now() - start} ms`);
      };
      await Promise.all([
        goneAfter(pointing, () => pointAt(pointing, { x: 700, y: 600 }), "last,new"),
        goneAfter(typing, () => typing.get(`opened.part.heading.focus()`), "last,new,open"),
      ]);
      assert.deepEqual(await typing.get(`[${ENDED}, document.activeElement === opened.part.heading]`), ["open", true]);

      // Nothing came from the board while the pointer was there, and it has only just left.
      await pointAt(away, await middleOf(away, "last"));
      await pointAt(away, { x: 700, y: 600 });
      await board("withdraw", { id: "new" });
      await away.until("its row says so", `${part("new", "tag")}.textContent === "Withdrawn"`);
      assert.equal(await away.get(ENDED), "note", "it went elsewhere at once");

      for (const page of all) assert.equal(await page.get("window.isSame"), true, "it was loaded anew");
      for (const page of all.slice(1)) await page.close();
      return away;
    },
  };
}
