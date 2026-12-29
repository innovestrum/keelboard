// The button that sends a question back when the owner doesn't understand it (#219). `check.mjs` runs these with its own
// helpers.

import assert from "node:assert/strict";
import { bringIntoSight, cardOf, part, pressAt } from "./templates.mjs";

const SENTENCE = "Explain it better, I don't understand the question.";
const [DO, ASKED] = ["Explain better", "Asked to explain"];
const HOW = "The agent that asked explains it again, more simply.";
const WITHOUT = { options: undefined, recommended: undefined };
const TABLE = { template: "table", data: { head: ["", "Weeks"], rows: [["Keep", 1], ["Remove", 0]], options: ["a", "b"] } };
const SPOT = `<title>x</title><script type="application/json" id="example">{}</script><p style="height: 90px">Here</p>`;

export function explainChecks({ board, push, openTab, fresh, answerTo, sendAll, seconds, away, size, press, SEND, HEARD }) {
  const explain = (id) => part(id, "explain");
  const says = (id) => `${part(id, "explainWord")}.textContent`;
  const noteOf = (id) => `${part(id, "note")}.value`;
  const held = (id) => `${cardOf(id)}.held.choice`;
  const go = (page, id) => page.get(`goToCard(${cardOf(id)})`);
  const calls = (page) => page.requests.filter(({ url }) => /\/answers?$/.test(url)).length;

  async function boardOf(asks, { tab, ...fields } = {}) {
    await fresh(fields);
    for (const [id, more] of asks) await push(id, more);
    const page = await openTab(tab);
    await page.load();
    await page.until("the asks show", `document.querySelectorAll("#list .item").length === ${asks.length}`);
    await go(page, asks[0][0]);
    return page;
  }
  async function key(page, named, { letter, repeats = 0 } = {}) {
    const isAlt = named.startsWith("Alt+");
    const code = named.replace("Alt+", "");
    const [virtual, text] = code === "Backspace" ? [8] : [code.charCodeAt(3), code[3].toLowerCase()];
    const event = { code, key: letter ?? text ?? code, windowsVirtualKeyCode: virtual, modifiers: isAlt ? 1 : 0 };
    const down = isAlt || !text ? { type: "rawKeyDown", ...event } : { type: "keyDown", text: letter ?? text, ...event };
    await page.send("Input.dispatchKeyEvent", down);
    for (let n = 0; n < repeats; n++) {
      // Else the time that an ask has to be open would hide it.
      await seconds(0.3);
      await page.get(`openedAt = -Infinity; 0`);
      await page.send("Input.dispatchKeyEvent", { ...down, autoRepeat: true });
    }
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...event });
    await seconds(0.05);
  }
  /** What an agent of that role reads. */
  async function inbox(page) {
    const headers = { Authorization: `Bearer ${await board("agent", { role: "engineering" })}` };
    const reply = await fetch(`${await page.get("location.origin")}/api/agent/inbox`, { headers });
    return Object.fromEntries((await reply.json()).asks.map(({ id, kind, choice, note, words }) => [id, { kind, choice, note, words }]));
  }
  const wants = (note, words) => ({ kind: "own_words", choice: undefined, note, words });

  return {
    async "explain: one press sends a question back, with options, without them and with a template"() {
      const page = await boardOf([["one"], ["bare", WITHOUT], ["table", TABLE], ["many", { several: true }]]);
      await page.get(`window.heard = []; new MutationObserver(() => heard.push(${HEARD})).observe(document.getElementById("announcer"), { childList: true }); ${explain("one")}.click()`);
      await page.until("the next one is open", `opened.ask.id === "bare"`);
      await page.until("a screen reader hears it", `heard.includes("The agent that asked is to explain it again.")`);
      await page.get(`${part("bare", "note")}.focus()`);
      await page.type("What is a section?");
      await page.get(`${explain("bare")}.click()`);
      await page.until("the one after it is open", `opened.ask.id === "table" && opened.stage?.ready === true`);
      await page.get(`${explain("table")}.click()`);
      await page.until("the last one is open", `opened.ask.id === "many"`);
      await page.get(`${explain("many")}.focus(); ${explain("many")}.click()`);
      await page.until("all are sent back", `[...cards.values()].every((card) => card.group === "sent")`);
      assert.deepEqual(await inbox(page), {
        one: wants(SENTENCE), bare: wants(`${SENTENCE}\n\nWhat is a section?`), table: wants(SENTENCE), many: wants(SENTENCE),
      });
      // Nothing was sent with the button for all, and nothing is left for it.
      assert.equal(page.requests.filter(({ url }) => url.endsWith("/api/answers")).length, 0);
      assert.equal(await page.get(`[...cards.values()].some((card) => card.prepared)`), false);

      // The card says so, and a second press sends nothing.
      const before = calls(page);
      await page.until("it was the last one", `opened === null && document.activeElement.id === "nothing"`);
      await go(page, "many");
      assert.deepEqual(await page.get(`[${says("many")}, ${explain("many")}.ariaDisabled]`), [ASKED, "true"]);
      await page.get(`${explain("many")}.click()`);
      await seconds(0.2);
      assert.equal(calls(page), before);
      assert.equal(await page.get(noteOf("bare")), "What is a section?");

      // The agent mends the question in its place: it is another one, and can go back again.
      await push("many", { several: true, question: "Which pages?" });
      await page.until("it can be pressed", `${says("many")} === "${DO}"`);
      assert.equal(await page.get(`${cardOf("many")}.old.length`), 0, "the sentence asks for a check");
      assert.deepEqual(await page.get(`[${cardOf("many")}.group, ${cardOf("many")}.needsOwner, ${part("many", "tag")}.innerText]`), ["waiting", true, "Answered before the question changed"]);
      await page.get(`${explain("many")}.click()`);
      await page.until("it has gone", `${says("many")} === "${ASKED}"`);
      assert.deepEqual([(await answerTo("many")).note, (await answerTo("many")).askVersion], [SENTENCE, 2]);
      return page;
    },

    async "explain: a choice that was prepared doesn't go, by itself neither, and the owner can still answer"() {
      const page = await boardOf([["one"], ["bare", WITHOUT], ["three", TABLE], ["four"]], { autoSend: 60 });
      await press(page, "by-itself");
      await page.get(`${cardOf("one")}.pick("b"); ${part("one", "note")}.focus()`);
      await page.type("Only the old ones?");
      await page.get(`${explain("one")}.click()`);
      await page.until("it is sent back", `opened.ask.id === "bare"`);
      assert.deepEqual((await inbox(page)).one, wants(`${SENTENCE}\n\nOnly the old ones?`));
      await away(page, 90);
      await seconds(1.5);
      assert.deepEqual([await page.get(SEND), (await answerTo("one")).choice], ["Send", null], "the choice went after it");
      await page.get(`${explain("bare")}.click()`);
      await page.until("this one too", `opened.ask.id === "three"`);
      await page.get(`${explain("three")}.click()`);
      await page.until("and the third", `opened.ask.id === "four"`);

      // Pressed by mistake, or clear meanwhile. The agent no longer reads that it isn't.
      await go(page, "one");
      assert.deepEqual(await page.get(`[${held("one")}, ${noteOf("one")}]`), [null, "Only the old ones?"]);
      await page.get(`${part("one", "options")}.querySelector("input").click()`);
      await go(page, "bare");
      await page.get(`${part("bare", "note")}.focus()`);
      await page.type("Call it Trees.");
      await page.get(`${cardOf("three")}.take({ choice: "a" }, true)`);
      await sendAll(page);
      await page.until("they are sent", `${SEND} === "3 answers sent"`);
      const said = await inbox(page);
      assert.deepEqual(["one", "bare", "three"].map((id) => [said[id].kind, said[id].choice, said[id].note]), [["choice_with_note", "a", "Only the old ones?"], ["own_words", undefined, "Call it Trees."], ["choice", "a", undefined]]);

      // A decision that was sent and that no agent has taken on can still go back, and so can more about what isn't clear.
      await go(page, "one");
      await page.get(`${explain("one")}.click()`);
      await page.until("it is sent back again", `${says("one")} === "${ASKED}"`);
      assert.deepEqual((await inbox(page)).one, wants(`${SENTENCE}\n\nOnly the old ones?`));
      await go(page, "one");
      await page.get(`${part("one", "note")}.focus()`);
      await page.type(" Since when?");
      assert.equal(await page.get(says("one")), DO);
      await page.get(`${explain("one")}.click()`);
      await page.until("with the rest", `${says("one")} === "${ASKED}"`);
      const { one } = await inbox(page);
      assert.equal(one.note.startsWith(SENTENCE) && one.note.includes("Since when?") && one.note.includes("Only the old ones?"), true, one.note);

      // Once it is over, the card says all that went.
      await go(page, "one");
      await board("settle", { id: "one" });
      await page.until("it has ended", `${cardOf("one")}.closed`);
      assert.equal(await page.get(noteOf("one")), one.note);
      return page;
    },

    async "explain: words from a template go along, and those for an option stay"() {
      const page = await boardOf([["free", { ...TABLE, options: undefined, recommended: undefined, data: { ...TABLE.data, options: undefined } }], ["tied", TABLE], ["rest"]]);
      const extra = (words, wordsFor) => JSON.stringify({ words, data: null, wordsFor, madeFor: 1, template: "table" });
      await page.get(`${cardOf("free")}.take({ extra: ${extra("Row two", null)} }, true)`);
      await page.get(`${explain("free")}.click()`);
      await page.until("it is sent back", `opened.ask.id === "tied"`);
      await page.get(`${cardOf("tied")}.take({ choice: "a", extra: ${extra("Beds 1 and 2", "a")} }, true)`);
      await page.get(`${explain("tied")}.click()`);
      await page.until("this one too", `opened.ask.id === "rest"`);
      const { free, tied } = await inbox(page);
      assert.deepEqual([free, tied], [wants(SENTENCE, "Row two"), wants(SENTENCE)]);
      // They outlive a word more in the note and a reload, and nothing sends them unasked.
      await go(page, "tied");
      assert.equal(await page.get(says("tied")), ASKED);
      await page.get(`${part("tied", "note")}.focus()`);
      await page.type("Which beds?");
      assert.equal(await page.get(says("tied")), DO, "what isn't clear can't be sent");
      await page.get(`${explain("tied")}.click()`);
      await page.until("it has gone", `${says("tied")} === "${ASKED}"`);
      assert.deepEqual((await inbox(page)).tied, wants(`${SENTENCE}\n\nWhich beds?`));
      await go(page, "tied");
      await page.reload();
      await page.until("the ask is there", `Boolean(${cardOf("tied")}?.answer)`);
      await go(page, "tied");
      assert.deepEqual(await page.get(`[${held("tied")}, ${cardOf("tied")}.held.extra.words, ${noteOf("tied")}, ${cardOf("tied")}.prepared]`), [null, "Beds 1 and 2", "Which beds?", false]);
      await page.get(`${part("tied", "extraBack")}.click()`);
      assert.deepEqual(await page.get(`[${held("tied")}, ${cardOf("tied")}.prepared]`), ["a", true]);
      return page;
    },

    async "explain: without a reply, refused or after a correction nothing typed is lost"() {
      const page = await boardOf([["one"], ["two"], ["three"], ["four"]]);
      const write = async (id) => {
        await go(page, id);
        await page.get(`${cardOf(id)}.pick("b"); ${part(id, "note")}.focus()`);
        await page.type(`text for ${id}`);
      };
      const isKept = (id) => page.get(`${held(id)} === "b" && ${noteOf(id)} === "text for ${id}"`);
      const at = `${await page.get("location.origin")}/api/asks/*`;

      // It never got there.
      await write("one");
      await page.intercept(at, () => "lost");
      await page.get(`${explain("one")}.click()`);
      await page.until("the page says so", `${part("one", "problem")}.textContent === "Not sent. Your text is kept. Send it again."`);
      assert.equal(await isKept("one"), true);
      assert.deepEqual(await page.get(`[opened.ask.id, ${says("one")}, ${cardOf("one")}.goesByItself]`), ["one", DO, false]);

      // The board has it, and only the reply is lost.
      await write("two");
      const signIn = await page.get(`localStorage.getItem("keelboard.sign-in")`);
      await page.intercept(at, async ({ url, postData }) => {
        const headers = { "Content-Type": "application/json", "Keelboard-Page": "1", Authorization: `Bearer ${signIn}` };
        assert.equal((await fetch(url, { method: "POST", headers, body: postData })).status, 200);
        return "lost";
      });
      await page.get(`${explain("two")}.click()`);
      await page.until("the board tells", `${says("two")} === "${ASKED}"`);
      assert.deepEqual(await page.get(`[${noteOf("two")}, ${cardOf("two")}.prepared]`), ["text for two", false]);
      assert.equal((await answerTo("two")).note, `${SENTENCE}\n\ntext for two`);

      // The agent has closed it meanwhile.
      await write("three");
      const refused = { status: 409, body: JSON.stringify({ code: "closed", message: "" }) };
      await page.intercept(at, () => refused);
      await page.get(`${explain("three")}.click()`);
      await page.until("the page says so", `${part("three", "problem")}.textContent.startsWith("The agent has closed this ask.")`);
      assert.equal(await isKept("three"), true);

      // What was made for the question as it was waits for a look, and the next sending doesn't take it.
      await page.intercept(at, () => null);
      await write("four");
      await push("four", { question: "Another question?" });
      await page.until("it has to be checked", `${cardOf("four")}.old.length === 2`);
      await page.get(`${explain("four")}.click()`);
      await page.until("it is sent back", `${says("four")} === "${ASKED}"`);
      assert.deepEqual((await inbox(page)).four, wants(SENTENCE));
      assert.deepEqual(await page.get(`[${noteOf("four")}, ${cardOf("four")}.old.join(), ${cardOf("four")}.prepared]`), ["text for four", "note", false]);

      // The same with boxes, of which one is gone.
      await push("five", { several: true });
      await page.until("it is there", `Boolean(${cardOf("five")})`);
      await go(page, "five");
      await page.get(`${cardOf("five")}.pick("ab")`);
      await push("five", { several: true, options: [{ key: "a", label: "Keep" }] });
      await page.until("it has to be checked", `${cardOf("five")}.old.length === 1`);
      await page.get(`${explain("five")}.click()`);
      await page.until("it is sent back", `${says("five")} === "${ASKED}"`);
      assert.deepEqual(await page.get(`[${held("five")}, ${cardOf("five")}.old.length, ${cardOf("five")}.draft]`), [null, 0, null]);
      page.problems = [];
      return page;
    },

    async "explain: Alt and E does it, once, not on an ask that has just opened, and from a template it only leads there"() {
      const page = await boardOf([["one"], ["two"], ["three", { template: "mine", data: {} }]], { templates: { mine: SPOT } });
      const legend = `[...document.querySelectorAll("#keys dl > div")].filter((n) => n.checkVisibility()).map((n) => n.innerText.replace(/\\s+/g, " ")).join()`;
      assert.match(await page.get(legend), /(^|,)(⌥|Alt) E explain(,|$)/);
      await page.get(`${part("one", "note")}.focus()`);
      await page.get(`addEventListener("keydown", ({ defaultPrevented }) => { window.isTaken = defaultPrevented; }); openedAt = -Infinity; 0`);
      await key(page, "KeyE");
      await key(page, "Alt+KeyE");
      assert.deepEqual([(await page.get(noteOf("one")))[0], calls(page), await page.get("isTaken")], ["e", 0, false], "in the note it belongs to the text");
      await page.get(`${part("one", "note")}.value = "e"; ${part("one", "note")}.dispatchEvent(new Event("input", { bubbles: true })); 0`);

      // The owner writes, and the focus is nowhere: "exit", and "усе" on a Ukrainian keyboard.
      await page.get(`document.activeElement.blur(); typedAt = -Infinity; 0`);
      for (const [code, letter] of [["KeyE"], ["KeyX"], ["KeyI"], ["KeyT"], ["KeyE", "у"], ["KeyC", "с"], ["KeyT", "е"]]) await key(page, code, { letter });
      await seconds(0.2);
      assert.deepEqual([await page.get("opened.ask.id"), calls(page), await page.get(says("one"))], ["one", 0, DO], "a word has sent the question back");

      // By its place on the keyboard, and kept from the browser, which has a menu for it. Held down, it sends once.
      await key(page, "Alt+KeyE", { letter: "у", repeats: 3 });
      await page.until("the next one is open", `opened.ask.id === "two"`);
      assert.deepEqual([calls(page), await page.get("isTaken"), await page.get(says("two"))], [1, true, DO]);
      assert.equal((await answerTo("one")).note, `${SENTENCE}\n\ne`);
      await page.get(`openedAt = performance.now() + 60_000; 0`);
      await key(page, "Alt+KeyE");
      await seconds(0.2);
      assert.equal(calls(page), 1, "a second one meets an ask that nobody has read");

      // Out of a frame it comes from the code of an agent.
      await go(page, "three");
      await page.until("the template runs", `opened.stage?.ready === true`);
      await bringIntoSight(page, "three");
      await seconds(0.3);
      await pressAt(page, await page.get(`(({ x, y }) => ({ x: x + 20, y: y + 40 }))(opened.stage.frame.getBoundingClientRect())`));
      await seconds(0.3);
      await key(page, "KeyE");
      await seconds(0.2);
      assert.equal(await page.get(`document.activeElement === ${explain("three")}`), false, "E alone leads out of a template");
      await key(page, "Alt+KeyE");
      await page.until("it leads to the button", `document.activeElement === ${explain("three")}`);
      await seconds(0.2);
      assert.equal(calls(page), 1, "a template has sent the question back");

      // From where the page puts the focus Tab leads to the options, and Space chooses. Back from there is the button.
      await go(page, "two");
      assert.equal(await page.get(`document.activeElement === ${part("two", "heading")}`), true);
      await page.press("Tab", "Space");
      assert.deepEqual([await page.get(held("two")), calls(page)], ["a", 1]);
      await page.get(`${part("two", "heading")}.focus()`);
      await page.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9, modifiers: 8 });
      assert.equal(await page.get(`document.activeElement === ${explain("two")}`), true);
      await go(page, "three");

      const spoken = await page.spoken();
      const named = spoken.filter(({ name }) => name === DO).map(({ role }) => role).filter((role) => !role.includes("Text"));
      assert.deepEqual(named, ["button"], "its name is its words");
      assert.equal(await page.get(`${explain("three")}.title`), HOW);
      assert(spoken.some(({ role, name }) => role === "heading" && name === "Question three?"), "the heading is only the question");
      return page;
    },

    async "explain: a small button on the line that says who asks, whole at every width, and the title stays where it is"() {
      let page;
      const SAID = [["en", DO, ASKED], ["uk", "Поясни краще", "Агент пояснить"], ["ru", "Объясни лучше", "Агент объяснит"]];
      const LONG = "Harbour and lighthouse restoration, the northern part of it";
      const seen = (id) => page.get(`(() => {
        const box = (node) => node.getBoundingClientRect();
        const isOver = (a, b) => a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5;
        const [button, thing] = [${explain(id)}, ${cardOf(id)}.root.querySelector(".thing")];
        const own = box(button);
        const { top, bottom } = getComputedStyle(button, "::before");
        const frame = { left: own.left, right: own.right, top: own.top + parseFloat(top), bottom: own.bottom - parseFloat(bottom) };
        const from = document.createRange();
        from.selectNodeContents(${part(id, "meta")});
        const word = document.createRange();
        word.selectNodeContents(${part(id, "explainWord")});
        const others = [...from.getClientRects(), box(${part(id, "heading")})];
        return {
          words: ${part(id, "explainWord")}.innerText,
          key: button.querySelector(".caps").checkVisibility() ? [...button.querySelectorAll("kbd")].map((cap) => getComputedStyle(cap, "::before").content.replaceAll('"', "")).join("+") : "", high: frame.bottom - frame.top, thumb: !matchMedia("(pointer: coarse)").matches || own.height >= 44,
          isOver: others.some((other) => isOver(frame, other)), isLevel: Math.abs(word.getBoundingClientRect().top - from.getClientRects()[0].top) < 1.5, isBelow: frame.top >= from.getBoundingClientRect().bottom - 1,
          isOut: own.right > box(thing).right || own.left < box(thing).left || document.documentElement.scrollWidth > innerWidth || button.scrollWidth > button.clientWidth,
          isInAnswer: ${part(id, "answer")}.contains(button), isHit: button.contains(document.elementFromPoint((frame.left + frame.right) / 2, (frame.top + frame.bottom) / 2)),
        };
      })()`);
      const is = { high: 28, thumb: true, isOver: false, isOut: false, isInAnswer: false, isHit: true };
      const title = (id) => page.get(`Math.round(${part(id, "heading")}.getBoundingClientRect().top)`);
      for (const [language, ...both] of SAID) {
        for (const [phone, widths] of [[true, [320, 390]], [false, [740, 760, 1280, 1440, 1800, 2250]]]) {
          await page?.close();
          page = await boardOf([["one"], ["bare", WITHOUT], ["table", TABLE], ["long", { role: "engineering-of-the-north-harbour" }]], { language, tab: { phone } });
          for (const isShared of [false, true]) {
            if (isShared) {
              await push("cafe:one", { from: { name: LONG } });
              await board("project", { id: "cafe", name: LONG });
              await page.until("several projects are there", `document.body.classList.contains("shared") && Boolean(${cardOf("cafe:one")})`);
            }
            for (const width of widths) {
              await size(page, width, 1018);
              for (const id of ["one", "bare", "table", "long", ...(isShared ? ["cafe:one"] : [])]) {
                await go(page, id);
                await page.get(`${explain(id)}.scrollIntoView({ block: "center" })`);
                const { isBelow, isLevel, key, ...rest } = await seen(id);
                const which = `${language}, ${width} px, ${id}, ${isShared}`;
                assert.deepEqual(rest, { words: both[0], ...is }, which);
                assert.match(key, !phone && width >= 1440 ? /^(⌥|Alt)\+E$/ : /^$/, `${which}: its key`);
                assert.equal(isLevel, !isBelow, `${which}: its words aren't on the line`);
                const without = await page.get(`(({ style }, title) => {
                  const top = () => title.getBoundingClientRect().top;
                  const before = top();
                  style.display = "none";
                  const moved = before - top();
                  style.display = "";
                  return Math.round(moved);
                })(${explain(id)}, ${part(id, "heading")})`);
                assert.equal(without > 0, isBelow, `${which}: it moves the title by ${without} px`);
                // At 760 px the column has 288, so there it goes by the fonts.
                if (id === "one" && width !== 760) assert.equal(isBelow, isShared ? width < 760 : width < 360, `${which}: beside the text or below it`);
              }
            }
          }
          // After the press: its place, and that of the title, are the same.
          for (const width of widths) {
            await size(page, width, 1018);
            await go(page, "one");
            await page.get(`${explain("one")}.scrollIntoView({ block: "center" })`);
            const place = () => page.get(`(({ left, top }) => [left, top].map(Math.round))(${explain("one")}.getBoundingClientRect())`);
            const before = [await place(), await title("one")];
            await page.get(`${cardOf("one")}.answer = { choice: null, note: t("explain.words"), at: "x", askVersion: ${cardOf("one")}.ask.version, via: { kind: "page" } }; ${cardOf("one")}.render()`);
            const { isBelow, isLevel, key, ...rest } = await seen("one");
            assert.deepEqual([rest, await place(), await title("one")], [{ words: both[1], ...is }, ...before], `${language}, ${width} px, after it`);
            await page.get(`${cardOf("one")}.answer = null; ${cardOf("one")}.render()`);
          }
        }
      }
      return page;
    },
  };
}
