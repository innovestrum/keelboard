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
  // A session each: of one the board shows one line.
  const wait = (id, question, folder, from, about) => push(id, { title: question, question, refs: { session: `s-${folder}`, folder, ...about }, options: undefined, recommended: undefined, from });
  const permission = (id, folder, tool = "Bash") => wait(id, "x", folder, undefined, { waits: "permission", tool: tool ?? undefined });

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
    // A phone without an ask shows them only in the middle.
    await page.until("they show", phone && !asks.length ? `document.querySelectorAll("#nothing-waits .wait").length === 2` : `${SHOWN}.length === 2`);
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
      assert.deepEqual(links, [`Question, ${HOSTILE}, engineering, open the session`]);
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
      for (const [phone, widths] of [[true, [320, 390, 800, 1024, 1280]], [false, [640, 760, 1280, 1440, 2250]]]) {
        await page?.close();
        page = await open({ phone });
        await page.get(count);
        for (const width of widths) for (const folds of width >= 760 ? [false, true] : [false]) {
          await size(page, width, 1018);
          await page.get(`list.classList.toggle("folds", ${folds}); list.classList.toggle("folds-all", ${folds}); led = 0`);
          const isTablet = phone && width >= 760;
          const which = `${phone ? "a thumb" : "a mouse"}, ${width} px${folds ? ", in one line" : ""}`;
          for (const n of [0, 1]) {
            // The pointer was elsewhere, and is there with the press.
            await pointAt(page, { x: 1, y: 1 });
            const [row, arrow] = await boxes(n);
            await pressAt(page, middleOf(arrow));
            // On a tablet the button has the end, and the arrow stands before it.
            await pressAt(page, isTablet ? { x: arrow.right, y: middleOf(arrow).y } : { x: row.right - 1, y: middleOf(row).y });
            const [, after, off, question] = await boxes(n);
            assert.equal(after.x, arrow.x, `${which}: the arrow moves`);
            const end = isTablet ? row.right : row.right - (phone ? 44 : 24);
            assert(off.right <= end + 0.5 && (n || !isTablet || arrow.right <= off.left) && off.width >= (phone ? 44 : 24) - 0.5 && off.height >= (phone ? 43.5 : 24), `${which}: the button is ${JSON.stringify(off)}`);
            assert((question.right <= off.left + 0.5 || question.bottom <= off.top + 0.5) && question.width > (!phone || width === 800 ? 60 : isTablet ? 80 : 90), `${which}: the question has ${question.width} px`);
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
      // The first one folds a moment later.
      await seconds(0.6);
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
            // On a phone the text is whole, and how many lines it takes is a matter of the font.
            assert.deepEqual(phone ? lines.map((height) => height % 16) : lines, phone ? [0, 0] : [16, 16]);
          }
        }
      }
      return page;
    },

    async "waits: each line has the sign of what it is, in the colours of the text and the accent"() {
      const page = await open();
      await permission("claude-0123456789abcde3-1", "bakery");
      await permission("claude-0123456789abcde4-1", "atelier", "ExitPlanMode");
      await wait("claude-0123456789abcde5-1", "❓ 👉 Have you signed in?", "studio", undefined, { waits: "step" });
      await page.until("they come in", `${SHOWN}.length === 5`);
      await page.get(`window.accent = document.body.appendChild(el("i", { style: "color: var(--accent)" })); 0`);
      const seen = `[...document.querySelectorAll("#waits .wait")].map((row) => {
        const sign = row.querySelector("[data-part=sign]");
        const [line, mark] = [...sign.querySelectorAll("path")];
        const name = Object.keys(SIGNS).find((one) => SIGNS[one][0] === line.getAttribute("d") && SIGNS[one][1] === mark.getAttribute("d"));
        const [ofLine, ofMark, ofText, ofAccent] = [line, mark, row.querySelector(".asks"), accent].map((node) => getComputedStyle(node));
        const areColours = ofLine.stroke === ofText.color && ofLine.fill === "none" && (name === "question" ? ofMark.fill : ofMark.stroke) === ofAccent.color;
        const { width, x, y, height } = sign.getBoundingClientRect();
        const [text, whose] = [".asks", "[data-part=whose]"].map((part) => row.querySelector(part).getBoundingClientRect());
        const isInPlace = x + width < text.x && Math.abs(y + height / 2 - (text.top + whose.bottom) / 2) < 1;
        // What it means, under the mouse.
        const isSaid = document.elementFromPoint(x + width / 2, y + height / 2).closest("svg") === sign && sign.querySelector("title").textContent === row.querySelector("[data-part=kind]").textContent;
        return [name, areColours, width, isInPlace && isSaid, row.querySelector(".asks").innerText, row.querySelector("[data-part=kind]").textContent];
      })`;
      for (const theme of ["light", "dark"]) {
        await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: theme }] });
        assert.deepEqual(await page.get(seen), [
          ["question", true, 20, true, HOSTILE, "Question"],
          ["question", true, 20, true, "Is the address typed in?", "Question"],
          ["permission", true, 20, true, "Allow: run a command", "Needs your permission"],
          ["question", true, 20, true, "Approve the plan", "Question"],
          // The signs are for the chat.
          ["step", true, 20, true, "Have you signed in?", "A step for you"],
        ], theme);
      }
      // One that only a newer board knows is a question.
      assert.deepEqual(await page.get(`(() => {
        const { dataset } = rowOfWait({ ...inChat[0], id: "other", kind: "tide" }, new Map());
        return dataset.kind;
      })()`), "question");
      return page;
    },

    async "waits: the signs cost no height, in the list, on a phone and where no ask is open"() {
      const HEIGHTS = `[...document.querySelectorAll(".wait[data-kind=permission]")].filter((row) => row.checkVisibility()).map((row) => row.getBoundingClientRect().height)`;
      let page;
      const measure = async (options, [width, height], isOneLine = false) => {
        await page?.close();
        page = await open(options);
        await permission("claude-0123456789abcde3-1", "bakery");
        await permission("claude-0123456789abcde4-1", "atelier", null);
        await size(page, width, height);
        // Where no ask is open each stands in the list and in the middle.
        await page.until("they come in", `${HEIGHTS}.length === ${options.asks?.length === 0 ? 4 : 2}`);
        await page.until("the list is measured", `list.classList.contains("folds-all") === ${isOneLine}`);
        const heights = await page.get(HEIGHTS);
        await page.get(`document.head.append(el("style", { textContent: ".wait .lead > [data-part=sign] { display: none !important; }" }))`);
        assert.deepEqual(await page.get(HEIGHTS), heights, `${width} px`);
        return heights;
      };
      // As high as before there were signs.
      assert.deepEqual(await measure({}, [1280, 1018]), [40, 40]);
      assert.deepEqual(await measure({ asks: ["one", "two"] }, [1280, 330], true), [24, 24]);
      assert.deepEqual(await measure({ phone: true }, [390, 844]), [44, 44]);
      assert.deepEqual(await measure({ phone: true }, [1024, 1018]), [44, 44]);
      for (const phone of [false, true]) {
        const both = await measure({ asks: [], phone }, [1280, 1018]);
        // In the list and in the middle. There the font has a say.
        assert.equal(both.length, 4);
        assert.equal(new Set(both.slice(2)).size, 1);
        await page.get("document.head.lastElementChild.remove()");
        const off = await page.get(`[...document.querySelectorAll("#nothing-waits .wait")].map((row) => {
          const [sign, text] = ["[data-part=sign]", ".asks"].map((part) => row.querySelector(part).getBoundingClientRect());
          return Math.abs(sign.y + 10 - text.y - 10);
        })`);
        assert(off.every((by) => by < 2), `beside its line: ${off}`);
      }
      return page;
    },

    async "waits: the sign stays where it is when the text unfolds, also in a list with one line for each"() {
      const page = await open({ asks: ["one", "two"] });
      const at = `document.querySelector("#waits [data-part=sign]").getBoundingClientRect().y - document.querySelector("#waits .asks").getBoundingClientRect().y`;
      for (const [height, isOneLine] of [[1018, false], [330, true]]) {
        await size(page, 1280, height);
        await page.until("the list is measured", `list.classList.contains("folds-all") === ${isOneLine}`);
        const before = await page.get(at);
        await page.get(`unfold(document.querySelector("#waits .wait")); 0`);
        assert.equal(await page.get(`document.querySelector("#waits .whole") !== null && list.classList.contains("folds-all") === ${isOneLine}`), true);
        assert.equal(await page.get(at), before, `${height} px`);
        await page.get(`document.querySelector("#waits .whole").classList.remove("whole")`);
      }
      return page;
    },

    async "waits: at rest a line about a permission says for what kind of tool, in each language"() {
      const TOOLS = ["Bash", "Edit", "Read", "WebFetch", "ExitPlanMode", null];
      let page;
      for (const language of ["en", "uk", "ru"]) {
        await page?.close();
        page = await open({ language });
        for (const [n, tool] of TOOLS.entries()) await permission(`claude-0123456789abcde${n + 3}-1`, `folder-${n}`, tool);
        await page.until("they come in", `${SHOWN}.length === ${TOOLS.length + 2}`);
        await size(page, 1280, 1018);
        const lines = await page.get(`[...document.querySelectorAll("#waits .asks")].slice(2).map((text) => [text.innerText, text.scrollWidth <= text.offsetWidth, text.closest(".wait").querySelector("[data-part=kind]").textContent])`);
        assert.equal(new Set(lines.map(([text]) => text)).size, TOOLS.length);
        assert.deepEqual(lines.filter(([, isWhole]) => !isWhole), [], language);
        // Without a kind the text is that word itself, and is heard once.
        assert.deepEqual(lines.map(([, , sort]) => sort !== ""), [true, true, true, true, true, false], language);
      }
      return page;
    },

    async "waits: a line's text unfolds where the mouse rests, and nothing gets away from under it"() {
      const LONG = "Have you typed the new address into the page of the domain, and does the shop open there by now, also on your phone?";
      const page = await open({ asks: ["one", "two"] });
      await wait("claude-0123456789abcde3-1", LONG, "bakery");
      await wait("claude-0123456789abcde4-1", LONG, "atelier");
      await wait("claude-0123456789abcde5-1", "Is it on?", "studio");
      await page.until("they come in", `${SHOWN}.length === 5`);
      await size(page, 1150, 1018);
      const boxes = () => page.get(`[...document.querySelectorAll("#waits .wait")].map((row) => ({ ...row.getBoundingClientRect().toJSON(), isWhole: row.querySelector(".asks").scrollWidth <= row.querySelector(".asks").offsetWidth && row.offsetHeight > 60 }))`);
      const under = ({ x, y }) => page.get(`[...document.querySelectorAll("#waits .wait")].indexOf(document.elementFromPoint(${x}, ${y})?.closest(".wait"))`);
      const whole = async () => (await boxes()).map(({ isWhole }) => isWhole);
      const NONE = [false, false, false, false, false];
      const middle = ({ x, y, height }) => ({ x: x + 60, y: y + height / 2 });
      const before = await boxes();
      // On its way over all of them.
      for (const box of before) {
        await pointAt(page, middle(box));
        await seconds(0.05);
      }
      await pointAt(page, { x: 900, y: 500 });
      await seconds(0.7);
      assert.deepEqual(await whole(), NONE, "a quick pass opens one");
      await pointAt(page, middle(before[2]));
      await seconds(0.7);
      const first = await boxes();
      assert.deepEqual(first.map(({ isWhole }) => isWhole), [false, false, true, false, false]);
      assert.deepEqual(first.slice(0, 3).map(({ y }) => y), before.slice(0, 3).map(({ y }) => y), "it leaves its place");
      // At the button of a line nothing unfolds: it would get away.
      const [button] = await page.get(`[...document.querySelectorAll("#waits .wait")].slice(4).map((row) => row.getBoundingClientRect().toJSON())`);
      await pointAt(page, { x: button.right - 12, y: button.y + button.height / 2 });
      await seconds(0.05);
      const at = await page.get(`document.querySelectorAll("#waits .off")[4].getBoundingClientRect().toJSON()`);
      await pointAt(page, { x: at.x + at.width / 2, y: at.y + at.height / 2 });
      await seconds(0.7);
      assert.deepEqual(await page.get(`document.querySelectorAll("#waits .off")[4].getBoundingClientRect().toJSON()`), at);
      // Up to the one before it, which is also long. The first stays as it is, or the second would come up and away.
      await pointAt(page, middle(first[3]));
      await seconds(0.7);
      assert.equal(await under(middle(first[3])), 3);
      assert.deepEqual(await whole(), [false, false, true, true, false]);
      assert.equal((await boxes())[3].y, first[3].y);
      // One above goes meanwhile. It keeps its place, and can't be pressed.
      await board("withdraw", { id: "claude-0123456789abcde3-1" });
      await page.until("it has gone", `inChat.length === 4 && document.querySelectorAll("#waits .wait[inert]").length === 1`);
      assert.equal((await boxes())[3].y, first[3].y);
      assert.match(await page.get(`document.getElementById("title-waits").textContent`), /· 4$/);
      await pointAt(page, { x: 900, y: 500 });
      await seconds(0.7);
      assert.deepEqual(await whole(), NONE, "it folds once the mouse has left");
      await page.until("its place closes", `document.querySelectorAll("#waits .wait").length === 4`, 8_000);
      return page;
    },

    async "waits: by keyboard the text unfolds at once, and on a phone it is whole"() {
      const LONG = "Have you typed the new address into the page of the domain, and does the shop open there by now, also on your phone?";
      let page = await open();
      await wait("claude-0123456789abcde3-1", LONG, "bakery");
      await page.until("it comes in", `${SHOWN}.length === 3`);
      await size(page, 1150, 1018);
      const isCut = `(({ scrollWidth, offsetWidth, scrollHeight, offsetHeight }) => scrollWidth > offsetWidth || scrollHeight > offsetHeight)(document.querySelector("#waits .wait:last-child .asks"))`;
      assert.equal(await page.get(isCut), true);
      const tab = async () => {
        await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
        await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
      };
      await page.get(`document.querySelector("#waits .wait:nth-child(2) .off").focus()`);
      await tab();
      assert.equal(await page.get(`document.activeElement === document.querySelector("#waits .wait:last-child .off") || document.activeElement === document.querySelector("#waits .wait:last-child .lead")`), true);
      assert.equal(await page.get(isCut), false);
      // Measured anew, the room is what it is without that: else the list would fold under the owner's hand.
      const fits = await page.get(`[list.className, (fitLower(), list.className)]`);
      assert.equal(fits[0], fits[1]);
      assert.equal(await page.get(isCut), false);
      await page.get(`document.activeElement.blur()`);
      await seconds(0.7);
      assert.equal(await page.get(isCut), true);
      await page.close();
      page = await open({ phone: true });
      await wait("claude-0123456789abcde3-1", LONG, "bakery");
      await page.until("it comes in", `${SHOWN}.length === 3`);
      for (const width of [320, 390]) {
        await size(page, width, 844);
        assert.equal(await page.get(isCut), false, `${width} px`);
      }
      return page;
    },
  };
}
