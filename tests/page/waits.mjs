// The sessions that wait in their chats, straight below the asks (ADR-0032). What goes there and when is in `tests/contract.rs`
// and `tests/hook.rs`. `check.mjs` runs this with its own helpers. No link to the app is followed: see `session.mjs`.

import assert from "node:assert/strict";
import { cardOf, pressAt, tapAt } from "./templates.mjs";

const IN_APP = "local_0a0f0c1e-0000-4000-8000-00000000000a";
const HOSTILE = `<img src=x onerror=alert(1)> \u202eready?`;
const ids = ["claude-0123456789abcde1-1", "claude-0123456789abcde2-1"];
/** What the owner sees of each, and a screen reader hears of the way: its question, whose it is, where that leads, and whether it can go. */
const SHOWN = `[...document.querySelectorAll("#waits .wait")].filter((row) => row.checkVisibility()).map((row) => {
  const of = (part) => row.querySelector("[data-part=" + part + "]");
  return [of("question").innerText, of("whose").textContent, of("session").getAttribute("href"), of("off").checkVisibility()];
})`;
const COUNT = `document.getElementById("count").innerText`;

export function waitsChecks({ browser, board, push, fresh, seconds, size, pointAt }) {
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
        [HOSTILE, "engineering", `claude://claude.ai/epitaxy/${IN_APP}`, true],
        ["Is the address typed in?", "engineering · prices", null, true],
      ]);
      assert.equal(await page.get(COUNT), "1 ask waits for you");
      assert.equal(await page.get(`cards.size`), 1);
      assert.equal(await page.get(`document.querySelectorAll("#waits :is(input, textarea, img)").length`), 0);
      const spoken = (await page.spoken()).filter(({ name, role }) => name === "Waits in the chat · 2" && role === "list");
      assert.equal(spoken.length, 1);
      const links = (await page.spoken()).filter(({ role, name }) => role === "link" && name.includes("ready?")).map(({ name }) => name);
      assert.deepEqual(links, [`${HOSTILE}, engineering, open the session`]);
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
      // All that is left is of one project, and beside the others its rows still say whose they are: the line does too.
      await page.get(`goProject(null)`);
      for (const id of ["garden-shop:one", ...ids]) await board("withdraw", { id });
      await page.until("only one is left", `${SHOWN}.length === 1 && cards.size === 1`, 15_000);
      const marks = `[${cardOf("cafe:two")}.mark, document.querySelector("#waits .chip")].map((mark) => Boolean(mark?.checkVisibility()))`;
      assert.deepEqual(await page.get(marks), [true, true]);
      await page.get(`goProject("cafe")`);
      await seconds(0.2);
      assert.deepEqual(await page.get(marks), [false, false]);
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
        return { isBeside: box.right <= open.left, isBelow: box.top >= open.bottom - 1, isOut, isWide: document.documentElement.scrollWidth > innerWidth };
      })()`;
      for (const language of ["en", "uk", "ru"]) {
        for (const [phone, widths] of [[true, [320, 390]], [false, [760, 1000, 1440, 2250]]]) {
          await page?.close();
          page = await open({ language, phone });
          for (const width of widths) {
            await size(page, width, 1018);
            const which = `${language}, ${width} px`;
            assert.deepEqual(await page.get(place), { isBeside: !phone, isBelow: phone, isOut: false, isWide: false }, which);
          }
        }
      }
      // In one column the archive has the page for itself.
      await size(page, 390, 800);
      await page.get(`goTo("#archive")`);
      assert.deepEqual(await page.get(SHOWN), []);
      return page;
    },

    async "waits: the row is the way, and where its arrow stands no press ever takes the line off"() {
      let page;
      const count = `window.led = 0; addEventListener("click", (event) => { if (event.target.closest(".lead[href]")) { led++; event.preventDefault(); } }, true); 0`;
      const HOVERED = `[...document.querySelectorAll("#waits .wait")].map((row) => row.querySelector(".off").offsetWidth)`;
      const boxes = (n) => page.get(`(() => {
        const row = document.querySelectorAll("#waits .wait")[${n}];
        row.scrollIntoView({ block: "center" });
        return ["", ".arrow", ".off", ".asks", "[data-part=whose]"].map((part) => (part ? row.querySelector(part) : row).getBoundingClientRect().toJSON());
      })()`);
      const middleOf = ({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 });
      for (const [phone, widths] of [[true, [320, 390, 800, 1280]], [false, [640, 760, 1280, 1440, 2250]]]) {
        await page?.close();
        page = await open({ phone });
        await page.get(count);
        for (const width of widths) for (const folds of width >= 760 ? [false, true] : [false]) {
          await size(page, width, 1018);
          await page.get(`list.classList.toggle("folds", ${folds}); list.classList.toggle("folds-all", ${folds}); led = 0`);
          const which = `${phone ? "a thumb" : "a mouse"}, ${width} px${folds ? ", in one line" : ""}`;
          for (const n of [0, 1]) {
            // The pointer was elsewhere, and is there with the press.
            await pointAt(page, { x: 1, y: 1 });
            const [row, arrow] = await boxes(n);
            await pressAt(page, middleOf(arrow));
            await pressAt(page, { x: row.right - 1, y: middleOf(row).y });
            const [, after, off, question] = await boxes(n);
            assert.equal(after.x, arrow.x, `${which}: the arrow moves`);
            assert(off.right <= row.right - (phone ? 44 : 24) + 0.5 && off.width >= (phone ? 44 : 24) - 0.5 && off.height >= (phone ? 43.5 : 24), `${which}: the button is ${JSON.stringify(off)}`);
            assert(question.right <= off.left + 0.5 && question.width > 30, `${which}: the question has ${question.width} px`);
            await pressAt(page, middleOf(question));
          }
          assert.deepEqual(await page.get(`[led, ${SHOWN}.length]`), [3, 2], which);
        }
        await pointAt(page, { x: 1, y: 1 });
        assert.deepEqual(await page.get(HOVERED), phone ? [44, 44] : [0, 0]);
      }
      // A finger on a computer with a mouse: with the tap comes the hover, and the button under it.
      const [row] = await boxes(1);
      await page.get(`window.met = 0; addEventListener("click", ({ target }) => { if (target.closest("#waits .off")) met++; }, true); 0`);
      await tapAt(page, { x: row.right - 36, y: middleOf(row).y });
      await page.until("the tap has met the button that came with it", "met === 1");
      await seconds(0.3);
      assert.equal(await page.get(`${SHOWN}.length`), 2, "a tap on a button that nobody has seen takes the line off");
      await pointAt(page, { x: 1, y: 1 });
      // By keyboard the same, and the button shows with the focus, also in a row that is no link.
      await page.get(`document.querySelector("#waits .lead").focus(); led = 0`);
      const press = async (key, code, text) => {
        await page.send("Input.dispatchKeyEvent", { type: "keyDown", key, code: key, windowsVirtualKeyCode: code, text });
        await page.send("Input.dispatchKeyEvent", { type: "keyUp", key, code: key, windowsVirtualKeyCode: code });
      };
      await press("Enter", 13, "\r");
      assert.equal(await page.get("led"), 1);
      await press("Tab", 9);
      assert.deepEqual(await page.get(HOVERED), [24, 0]);
      await press("Tab", 9);
      assert.deepEqual(await page.get(HOVERED), [0, 24]);
      assert.equal(await page.get(`document.activeElement.matches("#waits .wait:last-child .off")`), true);
      return page;
    },

    async "waits: the block stands apart, with one line for each question and words that can be read"() {
      let page;
      const LOOK = `(() => {
        const context = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
        const light = (...colours) => {
          for (const colour of colours) { context.fillStyle = colour; context.fillRect(0, 0, 1, 1); }
          const [r, g, b] = [...context.getImageData(0, 0, 1, 1).data].map((v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
          return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        const of = (node, what) => getComputedStyle(node)[what];
        const ground = [of(document.body, "backgroundColor"), ...(innerWidth < 760 ? [] : [of(byId("rail"), "backgroundColor")]), of(waits, "backgroundColor")];
        const contrasts = [...waits.querySelectorAll("#title-waits, .asks, bdi, .arrow")].map((node) => {
          const at = node.closest(".lead") ? [...ground, of(node.closest(".lead"), "backgroundColor")] : ground;
          const [a, b] = [light(...at), light(...at, of(node, "color"))].sort((one, other) => other - one);
          return (a + 0.05) / (b + 0.05);
        });
        const [one, two] = cardsIn("waiting").map(({ item }) => item.getBoundingClientRect());
        const above = innerWidth < 760 ? byId("open").getBoundingClientRect() : two;
        return { least: Math.min(...contrasts), room: Math.round(waits.getBoundingClientRect().top - above.bottom), between: innerWidth < 760 ? 0 : Math.round(two.top - one.bottom),
          lines: [...waits.querySelectorAll(".asks")].map((node) => node.offsetHeight) };
      })()`;
      for (const phone of [false, true]) {
        await page?.close();
        page = await open({ asks: ["one", "two"], phone });
        await size(page, phone ? 390 : 1150, 1018);
        for (const theme of ["light", "dark"]) {
          await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: theme }] });
          for (const isAt of [false, true]) {
            const row = await page.get(`document.querySelector("#waits .wait").getBoundingClientRect().toJSON()`);
            await pointAt(page, isAt ? { x: row.x + 20, y: row.y + 10 } : { x: 1, y: 1 });
            const { least, room, between, lines } = await page.get(LOOK);
            assert(least >= 4.5, `${theme}, ${phone}, ${isAt}: ${least}`);
            assert(room === 28 && between < 14, `${room} px, and ${between} between two asks`);
            assert.deepEqual(lines, [16, 16]);
          }
        }
      }
      return page;
    },

    async "waits: the sign that a question begins with is for the chat, and isn't shown here"() {
      const page = await open();
      const signed = { "\u2753 Is it on?": "Is it on?", "\u2754\ufe0f\u2753Is it on?": "Is it on?", "\u2753": "\u2753", "Is \u2753 it on?": "Is \u2753 it on?", "\u2753 \u2753": "\u2753 \u2753" };
      for (const [asked, seen] of Object.entries(signed)) {
        const said = await page.get(`(() => {
          inChat[0].question = ${JSON.stringify(asked)};
          return [chatRows, chatRowsHere].flatMap((rows) => {
            rowOfWait(inChat[0], rows);
            const { part } = rows.get(inChat[0].id);
            return [part.question.textContent, part.question.title, part.session.ariaLabel, part.off.ariaLabel];
          });
        })()`);
        const each = [seen, `${seen} · engineering · shop`, `${seen}, engineering, open the session`, `Take off the board: ${seen}`];
        assert.deepEqual(said, [...each, ...each]);
      }
      return page;
    },
  };
}
