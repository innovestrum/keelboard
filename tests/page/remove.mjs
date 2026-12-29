// The button that removes an ask, in its row of the list (#225). `check.mjs` runs these with its own helpers.

import assert from "node:assert/strict";
import { bringIntoSight, cardOf, part, tapAt } from "./templates.mjs";

const OPENED = `(opened?.ask.id ?? null)`;
/** The rows from the top, as the eye finds them. */
const ROWS = `[...document.querySelectorAll("#list li")].filter((li) => li.offsetParent).map((li) => [...cards.values()].find((card) => card.item === li).ask.id).join()`;
/** Those whose button can be seen, and the one that asks. */
const SEEN = `[...cards.values()].filter(({ part }) => part.remove.checkVisibility({ opacityProperty: true })).map((card) => card.ask.id).join()`;
const ASKS = `(asking ? [asking.ask.id, asking.part.remove.innerText] : null)`;
/** The keyboard is at the open ask. */
const LED = `(document.activeElement === opened.part.heading)`;
const [BARE, ANSWERED] = ["Remove without answering?", "Remove with its answer?"];

const TABLE = { template: "table", data: { head: ["", "Weeks"], rows: [["Keep", 1], ["Remove", 0]], options: ["a", "b"] } };

export function removeChecks({ board, push, openTab, fresh, settled, sendAnswer, size, seconds, pointAt, HEARD }) {
  const bin = (id) => part(id, "remove");
  const exists = (id) => `Boolean(${cardOf(id)})`;
  const middle = (page, node) => page.get(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(${node}.getBoundingClientRect())`);
  const box = (page, node) => page.get(`(({ left, right, top, bottom }) => ({ left, right, top, bottom }))(${node}.getBoundingClientRect())`);
  const removals = (page) => page.requests.filter(({ url }) => url.endsWith("/remove")).length;

  async function boardOf(asks, { tab, ...fields } = {}) {
    await fresh(fields);
    for (const [id, more] of asks) await push(id, more);
    const page = await openTab(tab);
    await page.load();
    await page.until("the asks show", `document.querySelectorAll("#list .item").length === ${asks.length}`);
    await page.get(`goToCard(${cardOf(asks[0][0])})`);
    return page;
  }
  /** With the mouse, where it is now. `count`: the second click of a double click says 2. */
  async function clickAt(page, at, count = 1) {
    await pointAt(page, at);
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, ...at, button: "left", clickCount: count });
  }
  /** As the owner does it: to the row first, where the button then shows. */
  async function toBin(page, id) {
    await pointAt(page, await middle(page, part(id, "head")));
    return middle(page, bin(id));
  }

  /** Until the frame has the focus: on a slow computer it may not hear a press that comes with its first picture. */
  async function pressInto(page, frame) {
    await page.until("the template runs", `[...stages].some((stage) => stage.ready)`);
    for (let n = 0; n < 20; n++) {
      await clickAt(page, await middle(page, frame));
      await seconds(0.2);
      if (await page.get(`document.activeElement === ${frame}`)) return;
    }
    assert.fail(`the frame never gets the focus: ${await page.get("document.activeElement.outerHTML.slice(0, 200)")}`);
  }

  return {
    async "remove: a press on another ask asks about that one, and opens and changes nothing"() {
      const page = await boardOf([["one"], ["two"], ["three"]]);
      await page.get(`opened.pick("a")`);
      assert.equal(await page.get(SEEN), "one", "without a pointer only the open ask has it");
      const at = await toBin(page, "two");
      assert.equal(await page.get(SEEN), "one,two");
      await clickAt(page, at);
      assert.deepEqual(await page.get(`[${ASKS}, ${OPENED}, opened.held.choice, opened.prepared]`), [["two", BARE], "one", "a", true]);
      assert.equal(await page.get(HEARD), "Title two: Press again to remove the ask. Escape cancels.");
      assert.equal(await page.get(`${bin("two")}.ariaLabel`), `${BARE} Title two`);
      // It is still marked when the pointer has gone.
      await pointAt(page, { x: 700, y: 600 });
      assert.deepEqual(await page.get(`[${SEEN}, getComputedStyle(${part("two", "head")}).boxShadow !== "none", getComputedStyle(${part("three", "head")}).boxShadow]`), ["one,two", true, "none"]);
      await clickAt(page, await middle(page, bin("two")));
      await page.until("it is gone", `!${exists("two")}`);
      assert.deepEqual(await page.get(`[${ROWS}, ${OPENED}, opened.held.choice, document.activeElement === opened.part.heading, ${HEARD}]`), ["one,three", "one", "a", true, "Ask removed."]);

      // Beside the button the row opens its ask.
      const { left, top } = await box(page, bin("one"));
      await pointAt(page, await middle(page, part("three", "head")));
      const three = await box(page, bin("three"));
      assert(three.left === left && three.top > top, "the buttons stand below each other");
      await clickAt(page, { x: three.left - 4, y: (three.top + three.bottom) / 2 });
      assert.deepEqual(await page.get(`[${OPENED}, ${ASKS}]`), ["three", null]);
      return page;
    },

    async "remove: when the list moves between the presses, no other ask goes"() {
      const page = await boardOf([["one"], ["two"], ["three"], ["four"], ["five"]]);
      const at = await toBin(page, "two");
      await clickAt(page, at);
      // Another device answers the first one, and its row goes to those that are sent, in sight while it is open.
      await sendAnswer("one", { choice: "a" });
      await page.until("the rows have moved up", `${ROWS} === "two,three,four,five,one"`);
      const under = `[...cards.values()].find((card) => card.item.contains(document.elementFromPoint(${at.x}, ${at.y}))).ask.id`;
      assert.equal(await page.get(under), "three", "the test needs another row under the pointer");
      assert.deepEqual(await page.get(ASKS), ["two", BARE]);
      await clickAt(page, at);
      await seconds(0.3);
      assert.deepEqual([removals(page), await page.get(`${ROWS}`)], [0, "two,three,four,five,one"]);
      assert.deepEqual(await page.get(ASKS), ["three", BARE], "a first press on that one, and nothing more");

      // Where the row stands now, the second press is meant for it.
      await sendAnswer("two", { choice: "a" });
      await page.until("the rows have moved up", `${ROWS} === "three,four,five,one"`);
      await clickAt(page, await middle(page, bin("three")));
      await page.until("it is gone", `!${exists("three")}`);
      assert.deepEqual([removals(page), await page.get(ROWS)], [1, "four,five,one"]);

      // One that gets another text, or an answer, isn't the one that the owner was asked about.
      await clickAt(page, await toBin(page, "four"));
      await push("four", { question: "Another question?" });
      await page.until("the correction is there", `${cardOf("four")}.ask.question === "Another question?"`);
      assert.deepEqual(await page.get(ASKS), null, "the text has changed");
      await clickAt(page, await toBin(page, "four"));
      await sendAnswer("four", { choice: "a" });
      await page.until("the answer is there", `${cardOf("four")}.answered`);
      assert.deepEqual(await page.get(ASKS), null, "an answer has come");
      await page.get("QUIET.sent.turn()");
      await clickAt(page, await toBin(page, "four"));
      assert.deepEqual(await page.get(ASKS), ["four", ANSWERED]);
      await page.press("Escape");

      // An ask that ends takes its question along.
      await clickAt(page, await toBin(page, "five"));
      const where = await middle(page, bin("five"));
      await board("withdraw", { id: "five" });
      await page.until("it has ended", `${cardOf("five")}.closed`);
      assert.deepEqual(await page.get(`[${ASKS}, ${bin("five")}.checkVisibility()]`), [null, false]);
      await clickAt(page, where);
      await seconds(0.3);
      assert.equal(removals(page), 1);
      return page;
    },

    async "remove: a double click, a held key and whatever leads elsewhere remove nothing"() {
      const page = await boardOf([["one", TABLE], ["two"], ["cafe:three"]], { name: "Guest shop" });
      const at = await toBin(page, "two");
      const ask = async (id = "two") => {
        await page.get(`asking?.arm(false)`);
        await clickAt(page, await toBin(page, id));
        assert.equal((await page.get(ASKS))?.[0], id);
      };
      await clickAt(page, at);
      await clickAt(page, at, 2);
      await clickAt(page, at, 3);
      assert.deepEqual(await page.get(ASKS), ["two", BARE], "a double click");

      const elsewhere = {
        "Escape, wherever the focus is": async () => {
          await page.get("opened.part.note.focus()");
          await page.press("Escape");
        },
        "another window": () => page.get(`window.dispatchEvent(new Event("blur"))`),
        "a press in the frame of a template": async () => {
          await bringIntoSight(page, "one");
          await pressInto(page, `opened.root.querySelector(".stage .frame")`);
          assert.equal(await page.get(ASKS), null, "it still asks");
          // From in there the bin takes the focus back to the page, or Escape would go to the template.
          await clickAt(page, await toBin(page, "two"));
          assert.deepEqual(await page.get(`[${ASKS}?.[0], ${LED}]`), ["two", true]);
          await page.press("Escape");
        },
        "a press on the page": () => clickAt(page, { x: 700, y: 600 }),
        "the next ask": () => page.get("goAlong(1)"),
        "a project without it": () => page.get(`goProject("cafe")`),
      };
      for (const [what, act] of Object.entries(elsewhere)) {
        await page.get(`goProject(null); goToCard(${cardOf("one")})`);
        await ask();
        await act();
        assert.equal(await page.get(ASKS), null, what);
      }

      await page.get(`goProject(null); goToCard(${cardOf("one")}); ${bin("one")}.focus()`);
      const enter = { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r", type: "keyDown" };
      await page.send("Input.dispatchKeyEvent", enter);
      for (let n = 0; n < 5; n++) await page.send("Input.dispatchKeyEvent", { ...enter, autoRepeat: true });
      await page.send("Input.dispatchKeyEvent", { ...enter, type: "keyUp" });
      assert.deepEqual(await page.get(ASKS), ["one", BARE], "a held Enter");
      await seconds(0.3);
      assert.equal(removals(page), 0);
      return page;
    },

    async "remove: beside the archive it works too, and Escape cancels also after a press in a frame there"() {
      await fresh({});
      await settled("done", TABLE);
      for (const id of ["one", "two"]) await push(id);
      const page = await openTab();
      page.url += "/#archive/done";
      await page.load();
      const frame = `document.querySelector("#archive-entry .stage .frame")`;
      await pressInto(page, frame);
      await clickAt(page, await toBin(page, "two"));
      assert.deepEqual(await page.get(ASKS), ["two", BARE]);
      await page.press("Escape");
      assert.equal(await page.get(ASKS), null);
      await clickAt(page, await toBin(page, "two"));
      await clickAt(page, await middle(page, bin("two")));
      await page.until("it is gone", `!${exists("two")}`);
      assert.equal(await page.get("place().archive"), true, "it has led out of the archive");
      return page;
    },

    async "remove: what the board didn't take is said in the row, and in the ask"() {
      const page = await boardOf([["one"], ["two"]]);
      await page.intercept("*/remove", () => "lost");
      await clickAt(page, await toBin(page, "two"));
      await clickAt(page, await middle(page, bin("two")));
      await page.until("the row says it", `${part("two", "tag")}.innerText === "Not removed"`);
      assert.deepEqual(await page.get(`[${OPENED}, ${ASKS}, ${HEARD}]`), ["one", null, "Title two: Not removed. Try again."]);
      await page.get(`goToCard(${cardOf("two")})`);
      assert.equal(await page.get(`opened.part.problem.innerText`), "Not removed. Try again.");
      await page.get(`goToCard(${cardOf("one")})`);
      assert.equal(await page.get(`${part("two", "tag")}.textContent`), "Waiting", "it has been read");
      await page.intercept("*/remove", () => null);
      await clickAt(page, await toBin(page, "two"));
      await clickAt(page, await middle(page, bin("two")));
      await page.until("the second try does it", `!${exists("two")}`);
      page.problems = page.problems.filter((text) => !text.includes("ERR_CONNECTION_RESET"));
      return page;
    },

    async "remove: by keyboard the open ask has it, after its row, and nothing leads there by itself"() {
      const page = await boardOf([["one"], ["two"], ["three"]]);
      const FOCUS = `(() => { const card = [...cards.values()].find(({ item }) => item.contains(document.activeElement)); return [card?.ask.id, document.activeElement.dataset.part].join(" "); })()`;
      await page.get(`${part("one", "head")}.focus()`);
      const stops = [];
      for (let n = 0; n < 4; n++) {
        stops.push(await page.get(FOCUS));
        await page.press("Tab");
      }
      assert.deepEqual(stops, ["one head", "one remove", "two head", "three head"]);
      const names = (await page.spoken()).filter(({ role, name }) => role === "button" && name.startsWith("Remove")).map(({ name }) => name);
      assert.deepEqual(names, ["Remove ask Title one"]);

      // Nor the mouse, on the button of another ask: Enter would press it later.
      await page.get("opened.part.note.focus()");
      const [on, off] = [await toBin(page, "two"), { x: 700, y: 600 }];
      await pointAt(page, on);
      await page.send("Input.dispatchMouseEvent", { type: "mousePressed", ...on, button: "left", clickCount: 1 });
      await pointAt(page, off);
      await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", ...off, button: "left", clickCount: 1 });
      assert.deepEqual(await page.get(`[${ASKS}, document.activeElement === opened.part.note]`), [null, true], "a press that slides off it");
      await clickAt(page, await toBin(page, "two"));
      assert.deepEqual(await page.get(`[${ASKS}?.[0], document.activeElement === opened.part.note]`), ["two", true], "a press on it");
      await page.press("Escape");

      // From where the page puts the focus, neither key removes.
      await page.get(`goToCard(${cardOf("two")})`);
      await page.press("Space", "Enter", "Space");
      assert.deepEqual(await page.get(`[${ASKS}, ${ROWS}]`), [null, "one,two,three"]);
      // Nor does the next Enter after a removal.
      await page.get(`${bin("two")}.focus()`);
      await page.press("Enter", "Enter");
      await page.until("it is gone", `!${exists("two")}`);
      assert.equal(await page.get(`document.activeElement === opened.part.heading`), true);
      await page.press("Enter", "Enter");
      await seconds(0.2);
      assert.deepEqual([removals(page), await page.get(ASKS)], [1, null]);
      return page;
    },

    async "remove: on a phone only the open ask has it, 44 px of its own corner, and a swipe from there moves the list"() {
      const page = await boardOf(["one", "two", "three", "four", "five"].map((id) => [id]), { tab: { phone: true } });
      assert.equal(await page.get(SEEN), "one");
      const [row, own] = [await box(page, part("one", "head")), await box(page, bin("one"))];
      assert(own.right - own.left >= 44 && own.bottom - own.top >= 44, JSON.stringify(own));
      assert(own.right <= row.right && own.bottom <= row.bottom && own.left > (row.left + row.right) / 2, `it reaches out of its row: ${JSON.stringify({ row, own })}`);
      // Another row opens in every place.
      const two = await box(page, part("two", "head"));
      await tapAt(page, { x: two.right - 12, y: two.bottom - 12 });
      await page.until("it is open", `${OPENED} === "two"`);
      assert.equal(await page.get(ASKS), null);

      const from = await middle(page, bin("two"));
      const before = await page.get("list.scrollLeft");
      // By single touches: Chrome's own gesture for it scrolled nothing on CI's Linux.
      const touch = (type, x) => page.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y: from.y }] });
      await touch("touchStart", from.x);
      for (let way = 20; way <= 200; way += 20) await touch("touchMove", from.x - way);
      await touch("touchEnd");
      await seconds(1);
      const now = await page.get(`({ at: list.scrollLeft, width: list.scrollWidth, shown: list.clientWidth, under: document.elementFromPoint(${from.x}, ${from.y})?.outerHTML.slice(0, 80) })`);
      assert(now.at > before + 80, `the list hasn't moved: ${JSON.stringify({ from, before, now })}`);
      assert.deepEqual(await page.get(`[${ASKS}, ${OPENED}]`), [null, "two"]);

      await page.get(`showRow()`);
      await tapAt(page, await middle(page, bin("two")));
      await page.until("it asks", `${ASKS}?.[0] === "two"`);
      await tapAt(page, await middle(page, bin("two")));
      await page.until("it is gone", `!${exists("two")}`);
      return page;
    },

    async "remove: the question has room in its row in every language and width, and moves nothing"() {
      let last;
      const isLine = (id) => ["cafe:two", "cafe:off"].includes(id);
      for (const [language, phone] of ["en", "uk", "ru"].flatMap((language) => [[language, false], [language, true]])) {
        // Of the café there is one ask that says no more than its title, and one that has an answer.
        const page = await boardOf([["cafe:one", { title: "Tables" }], ["cafe:two"], ["one", { title: "A title that is long enough for a second line" }], ["cafe:off", { title: "When to ask again" }]], { language, name: "Guest shop", tab: { phone } });
        await sendAnswer("cafe:two", { choice: "a" });
        // Each of the two has one line, and on a phone they stand below the open ask.
        await board("relay", { id: "cafe:off", given: { later: true, quote: "next week" } });
        await page.until("it is put off", `${cardOf("cafe:off")}.postponed`);
        await page.until("the answer is there", `${cardOf("cafe:two")}.answered`);
        const PLACES = `JSON.stringify([...document.querySelectorAll("#list li, #later li, .item .title")].map((n) => { const { x, y, width, height } = n.getBoundingClientRect(); return [x, y, width, height].map(Math.round); }))`;
        for (const width of [2000, 1440, 1200, 1199, 900, 760, 390, 320]) {
          await size(page, width, 900);
          await page.until("the lower part has its place", `list.contains(QUIET.later.part) === wide.matches`);
          for (const [project, id] of [[null, "one"], [null, "cafe:two"], [null, "cafe:off"], ["cafe", "cafe:one"], ["cafe", "cafe:off"]]) {
            await page.get(`goProject(${JSON.stringify(project)}); goToCard(${cardOf(id)})`);
            if (!phone) await pointAt(page, { x: width - 5, y: 890 });
            const what = `${language}, ${phone ? "a finger, " : ""}${width} px, ${id}`;
            await page.get(`${bin(id)}.scrollIntoView({ block: "nearest" })`);
            const before = await page.get(PLACES);
            const button = await middle(page, bin(id));
            await page.get(`${bin(id)}.click()`);
            assert.equal(await page.get(PLACES), before, `${what}: the rows have moved`);
            const found = await page.get(`(() => {
              const [row, words, button] = [${part(id, "head")}, ${part(id, "removeWord")}, ${bin(id)}].map((n) => n.getBoundingClientRect());
              const title = document.createRange();
              title.selectNodeContents(${part(id, "title")});
              const [first] = title.getClientRects();
              const rim = parseFloat(getComputedStyle(${bin(id)}).paddingLeft);
              // Without its border.
              const seen = parseFloat(getComputedStyle(${bin(id)}, "::before").height);
              return {
                meets: ${bin(id)}.contains(document.elementFromPoint(${button.x}, ${button.y})),
                inRow: words.left >= row.left && words.right <= row.right && button.left >= row.left && button.right <= row.right && button.bottom <= row.bottom,
                whole: words.height <= seen + 2 && ${bin(id)}.scrollWidth <= ${bin(id)}.clientWidth,
                // What the title begins with still says which ask it is.
                named: ${phone && (project === null || isLine(id))} || ${project === null && isLine(id) && width <= 1200} || button.top > first.top + 8 || button.left + rim > first.left + 24,
              };
            })()`);
            assert.deepEqual(found, { meets: true, inRow: true, whole: true, named: true }, what);
            await page.get("asking.arm(false)");
          }
        }
        await last?.close();
        last = page;
      }
      return last;
    },
  };
}
