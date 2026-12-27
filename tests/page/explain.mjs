// The button that sends a question back when the owner doesn't understand it (#219). `check.mjs` runs these with its own
// helpers.

import assert from "node:assert/strict";
import { bringIntoSight, cardOf, part, pressAt } from "./templates.mjs";

const SENTENCE = "Explain it better, I don't understand the question.";
const [DO, ASKED] = ["Have the agent explain it better", "The agent is to explain it better"];
const WITHOUT = { options: undefined, recommended: undefined };
const TABLE = { template: "table", data: { head: ["", "Weeks"], rows: [["Keep", 1], ["Remove", 0]], options: ["a", "b"] } };
const SPOT = `<title>x</title><script type="application/json" id="example">{}</script><p style="height: 90px">Here</p>`;

export function explainChecks({ board, push, openTab, fresh, answerTo, sendAll, seconds, away, size, press, SEND, HEARD }) {
  const explain = (id) => part(id, "explain");
  const says = (id) => `${explain(id)}.textContent`;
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
      await page.until("a screen reader hears it", `heard.includes("${ASKED}")`);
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
      assert.equal(await page.get(noteOf("bare")), `${SENTENCE}\n\nWhat is a section?`);

      // The agent mends the question in its place: it is another one, and can go back again.
      await push("many", { several: true, question: "Which pages?" });
      await page.until("it can be pressed", `${says("many")} === "${DO}"`);
      await page.get(`${explain("many")}.click()`);
      await page.until("it has gone", `${says("many")} === "${ASKED}"`);
      assert.deepEqual([(await answerTo("many")).note, (await answerTo("many")).askVersion], [SENTENCE, 2]);
      return page;
    },

    async "explain: a choice that was prepared doesn't go, by itself neither, and can be put back"() {
      const page = await boardOf([["one"], ["two"]], { autoSend: 60 });
      await press(page, "by-itself");
      await page.get(`${cardOf("one")}.pick("b"); ${part("one", "note")}.focus()`);
      await page.type("Only the old ones?");
      await page.get(`${explain("one")}.click()`);
      await page.until("it is sent back", `opened.ask.id === "two"`);
      assert.deepEqual((await inbox(page)).one, wants(`${SENTENCE}\n\nOnly the old ones?`));
      await away(page, 90);
      await seconds(1.5);
      assert.equal(await page.get(SEND), "Send");
      assert.equal((await answerTo("one")).choice, null, "the choice went after it");

      // Pressed by mistake. "Take back" then leads to what the agent has.
      await go(page, "one");
      assert.equal(await page.get(`${part("one", "back")}.innerText.trim()`), "Put it back");
      await page.get(`${part("one", "back")}.click()`);
      assert.deepEqual(await page.get(`[${held("one")}, ${noteOf("one")}, ${cardOf("one")}.crossed, ${cardOf("one")}.prepared]`), ["b", "Only the old ones?", false, true]);
      await page.get(`${part("one", "back")}.click()`);
      assert.deepEqual(await page.get(`[${held("one")}, ${noteOf("one")}]`), [null, `${SENTENCE}\n\nOnly the old ones?`]);
      await page.get(`${part("one", "back")}.click()`);
      await sendAll(page);
      await page.until("it is sent", `${SEND} === "1 answer sent"`);
      const { choice, note } = await answerTo("one");
      assert.deepEqual([choice, note], ["b", "Only the old ones?"]);
      return page;
    },

    async "explain: with an option chosen after it the agent no longer reads that the question wasn't clear"() {
      const page = await boardOf([["one"], ["two"], ["three", TABLE]]);
      await page.get(`${explain("one")}.click()`);
      await page.until("it is sent back", `opened.ask.id === "two"`);
      await page.get(`${part("two", "note")}.focus()`);
      await page.type("Before spring.");
      await page.get(`${explain("two")}.click()`);
      await page.until("this one too", `opened.ask.id === "three"`);
      await page.get(`${explain("three")}.click()`);
      await page.until("and the last one", `${cardOf("three")}.answered`);
      for (const id of ["one", "two"]) {
        await go(page, id);
        await page.get(`${part(id, "options")}.querySelector("input").click()`);
      }
      await go(page, "three");
      await page.get(`${cardOf("three")}.take({ choice: "a" }, true)`);
      assert.deepEqual(await page.get(`[${noteOf("one")}, ${noteOf("two")}, ${noteOf("three")}]`), ["", "Before spring.", ""]);
      await sendAll(page);
      await page.until("they are sent", `${SEND} === "3 answers sent"`);
      const said = await Promise.resolve(inbox(page));
      assert.deepEqual([said.one, said.two, said.three].map(({ kind, choice, note }) => [kind, choice, note]), [["choice", "a", undefined], ["choice_with_note", "a", "Before spring."], ["choice", "a", undefined]]);
      return page;
    },

    async "explain: words from a template go along, but not those for an option"() {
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
      await go(page, "tied");
      await page.get(`${part("tied", "back")}.click()`);
      assert.deepEqual(await page.get(`[${held("tied")}, ${cardOf("tied")}.held.extra.words, ${cardOf("tied")}.prepared]`), ["a", "Beds 1 and 2", true]);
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
      assert.deepEqual(await page.get(`[${noteOf("two")}, ${cardOf("two")}.prepared]`), [`${SENTENCE}\n\ntext for two`, false]);
      await page.get(`${part("two", "back")}.click()`);
      assert.equal(await isKept("two"), true);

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
      assert.equal(await isKept("four"), true);
      assert.deepEqual(await page.get(`[${cardOf("four")}.old.length, ${cardOf("four")}.prepared]`), [2, false]);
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

      const spoken = await page.spoken();
      const named = spoken.filter(({ name }) => name === DO).map(({ role }) => role).filter((role) => !role.includes("Text"));
      assert.deepEqual(named, ["button"], "its name is its words, without the key");
      assert(spoken.some(({ role, name }) => role === "heading" && name === "Question three?"), "the heading is only the question");
      return page;
    },

    async "explain: its words show at every width and in each language, beside the question and in no option"() {
      let page;
      for (const [language, words] of [["en", DO], ["uk", "Хай агент пояснить краще"], ["ru", "Пусть агент объяснит лучше"]]) {
        await page?.close();
        page = await boardOf([["one", { question: "Now?" }], ["long", { question: "Which of these pages do we show to a guest who has no account at the shop?" }]], { language });
        for (const width of [320, 390, 760, 1440, 1800]) {
          await size(page, width, 844);
          for (const id of ["one", "long"]) {
            await go(page, id);
            const seen = await page.get(`(() => {
              const [button, question, options] = [${explain(id)}, ${part(id, "question")}, ${part(id, "options")}];
              const box = button.getBoundingClientRect();
              const last = [...question.getClientRects()].at(-1);
              const text = document.createRange();
              text.selectNodeContents(button);
              const words = text.getBoundingClientRect();
              return {
                words: button.innerText, isShown: button.checkVisibility({ opacityProperty: true, visibilityProperty: true }),
                isCut: button.scrollWidth > button.clientWidth || words.right > innerWidth || document.documentElement.scrollWidth > innerWidth,
                isOption: options.contains(button), rows: Math.round((words.top - last.top) / 24), lines: Math.round(words.height / 20),
                isOver: words.bottom > options.getBoundingClientRect().top || (words.top < last.bottom && words.left < last.right && words.top > last.top + 12),
              };
            })()`);
            const { rows, ...rest } = seen;
            assert.deepEqual(rest, { words, isShown: true, isCut: false, isOption: false, lines: 1, isOver: false }, `${language}, ${id}, ${width} px`);
            assert(rows <= 1);
            // The narrowest column has 246 px.
            if (id === "one" && width !== 760) assert.equal(rows, 0, `${language}, ${width} px: a short question has room for it in its line`);
          }
        }
      }
      return page;
    },
  };
}
