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
    await page.until("the asks show", `document.querySelectorAll("#list button").length === ${asks.length}`);
    await go(page, asks[0][0]);
    return page;
  }
  async function key(page, code) {
    const [virtual, text] = code === "Backspace" ? [8] : [code.charCodeAt(3), code[3].toLowerCase()];
    const event = { code, key: text ?? code, windowsVirtualKeyCode: virtual };
    await page.send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", text, ...event });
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
      assert.deepEqual(await page.get(`[opened.ask.id, ${says("many")}, ${explain("many")}.ariaDisabled, document.activeElement === ${explain("many")}]`), ["many", ASKED, "true", true]);
      await page.get(`${explain("many")}.click()`);
      await seconds(0.2);
      assert.equal(calls(page), before);
      assert.equal(await page.get(noteOf("bare")), "What is a section?");

      // The agent mends the question in its place: it is another one, and can go back again.
      await push("many", { several: true, question: "Which pages?" });
      await page.until("it can be pressed", `${says("many")} === "${DO}"`);
      assert.equal(await page.get(`${cardOf("many")}.old.length`), 0, "the sentence asks for a check");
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

    async "explain: E does it, not on an ask that has just opened, and from a template it only leads there"() {
      const page = await boardOf([["one"], ["two"], ["three", { template: "mine", data: {} }]], { templates: { mine: SPOT } });
      const legend = `[...document.querySelectorAll("#keys dl > div")].filter((n) => n.checkVisibility()).map((n) => n.innerText.replace(/\\s+/g, " ")).join()`;
      assert.match(await page.get(legend), /(^|,)E explain(,|$)/);
      await page.get(`${part("one", "note")}.focus()`);
      await key(page, "KeyE");
      assert.deepEqual([await page.get(noteOf("one")), calls(page)], ["e", 0], "typed, it is a letter");
      await page.get(`${part("one", "heading")}.focus(); typedAt = -Infinity; openedAt = -Infinity; 0`);
      await key(page, "KeyE");
      await page.until("the next one is open", `opened.ask.id === "two"`);
      assert.equal((await answerTo("one")).note, `${SENTENCE}\n\ne`);
      await page.get(`openedAt = performance.now() + 60_000; 0`);
      await key(page, "KeyE");
      await seconds(0.2);
      assert.equal(calls(page), 1, "a second E meets an ask that nobody has read");

      // Out of a frame it comes from the code of an agent.
      await go(page, "three");
      await page.until("the template runs", `opened.stage?.ready === true`);
      await bringIntoSight(page, "three");
      await seconds(0.3);
      await pressAt(page, await page.get(`(({ x, y }) => ({ x: x + 20, y: y + 40 }))(opened.stage.frame.getBoundingClientRect())`));
      await seconds(0.3);
      await key(page, "KeyE");
      await page.until("it leads to the button", `document.activeElement === ${explain("three")}`);
      await seconds(0.2);
      assert.equal(calls(page), 1, "a template has sent the question back");

      // Among the actions Tab goes as they stand, also where "Take back" is below it.
      for (const [width, order] of [[900, "note,later,explain,back,remove"], [1440, "note,later,back,explain,remove"]]) {
        await size(page, width, 850);
        await go(page, "three");
        await page.get(`${cardOf("three")}.pick("a"); ${part("three", "note")}.focus()`);
        const went = ["note"];
        for (let n = 0; n < 5; n++) {
          await page.press("Tab");
          went.push(await page.get(`document.activeElement.dataset.part`));
        }
        assert.equal(went.filter((name) => name !== "clear" && name !== "next").slice(0, 5).join(), order, `${width} px`);
      }

      const spoken = await page.spoken();
      assert.equal(await page.get(`getComputedStyle(${explain("three")}, "::after").content.includes("E")`), true, "its key isn't on it");
      const named = spoken.filter(({ name }) => name === DO).map(({ role }) => role).filter((role) => !role.includes("Text"));
      assert.deepEqual(named, ["button"], "its name is its words, without the key");
      assert.equal(await page.get(`${explain("three")}.title`), HOW);
      assert(spoken.some(({ role, name }) => role === "heading" && name === "Question three?"), "the heading is only the question");
      return page;
    },

    async "explain: a button with an icon and its words at every width, below the answer, and nothing moves with a choice"() {
      let page;
      const SAID = [["en", DO, ASKED], ["uk", "Поясни краще", "Агент пояснить"], ["ru", "Объясни лучше", "Агент объяснит"]];
      for (const [language, ...both] of SAID) {
        for (const [phone, widths] of [[true, [320, 390]], [false, [740, 760, 1200, 1280, 1440, 1800, 2250]]]) {
          await page?.close();
          page = await boardOf([["one"], ["two"]], { language, tab: { phone } });
          for (const width of widths) {
            await size(page, width, 1018);
            const seen = () => page.get(`(() => {
              const box = (node) => node.getBoundingClientRect();
              const isOver = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
              const button = ${explain("one")};
              const [own, word, icon, note] = [button, ${part("one", "explainWord")}, button.querySelector("svg"), ${part("one", "note")}].map(box);
              const others = [...button.parentElement.children].filter((other) => other !== button && other.checkVisibility({ visibilityProperty: true })).map(box);
              const { borderColor, color } = getComputedStyle(button);
              return {
                words: button.innerText.trim(), isWhole: word.left >= icon.right && icon.left > own.left && word.right < own.right && button.scrollWidth <= button.clientWidth,
                icon: [icon.width, icon.height], isBelow: own.top >= note.bottom, isOver: others.some((other) => isOver(own, other)),
                stands: borderColor === color, high: own.height >= (matchMedia("(pointer: coarse)").matches ? 44 : 36), isWide: document.documentElement.scrollWidth > innerWidth,
              };
            })()`);
            const places = () => page.get(`["next", "later", "explain", "remove", "hint"].map((name) => ${cardOf("one")}.part[name].getBoundingClientRect()).map(({ left, top, width }) => [left, top, width].map(Math.round).join(" ")).join()`);
            const is = { isWhole: true, icon: [22, 22], isBelow: true, isOver: false, high: true, isWide: false };
            const which = `${language}, ${width} px`;
            assert.deepEqual(await seen(), { words: both[0], stands: true, ...is }, which);
            const before = await places();
            await page.get(`${cardOf("one")}.pick("a")`);
            assert.deepEqual(await seen(), { words: both[0], stands: true, ...is }, `${which}, with a choice`);
            assert.equal(await page.get(`${part("one", "back")}.checkVisibility()`), true);
            assert.equal(await places(), before, `${which}: something has moved`);
            await page.get(`${cardOf("one")}.takeBack()`);
          }
          await page.get(`${explain("one")}.click()`);
          await page.until("it is sent back", `opened.ask.id === "two"`);
          await go(page, "one");
          for (const width of widths) {
            await size(page, width, 1018);
            const cut = await page.get(`((button) => [button.innerText.trim(), button.scrollWidth <= button.clientWidth])(${explain("one")})`);
            assert.deepEqual(cut, [both[1], true], `${language}, ${width} px, after it`);
          }
        }
      }
      return page;
    },
  };
}
