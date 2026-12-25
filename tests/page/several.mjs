// An ask of which the owner may choose several options, or none (#149). `check.mjs` runs these with its own helpers.

import assert from "node:assert/strict";
import { png } from "./media.mjs";
import { bringIntoSight, cardOf, focusHead, part, pressAt, tapAt } from "./templates.mjs";

const OPTIONS = [{ key: "a", label: "Home page" }, { key: "b", label: "Plant pages", detail: "Two weeks." }, { key: "c", label: "Checkout, all of it" }];
const ASK = { options: OPTIONS, recommended: "a", several: true };
const TABLE = { template: "table", data: { head: ["", "Days"], rows: [["Home page", 1], ["Plant pages", 14]], options: ["a", "b"] } };
const mine = (script) => ({ mine: `<title>x</title><script type="application/json" id="example">{}</script><p id="spot" style="height: 90px">Here</p><script>${script}</script>` });

export function severalChecks({ board, browser, push, openTab, fresh, answerTo, sendAll, sendAnswer, seconds, away, SEND, NOTE }) {
  const held = (id) => `${cardOf(id)}.held.choice`;
  /** The boxes as they are drawn, by their key; the last one is "None of these". */
  const boxes = (id) => `[...${part(id, "options")}.querySelectorAll("input:checked")].map(({ value }) => value || "none").join()`;
  const box = (id, at) => `${part(id, "options")}.querySelectorAll("input")[${at}]`;
  const tag = (id) => `${part(id, "tag")}.textContent`;
  const middleOf = (page, id, at) => page.get(`((row) => { row.scrollIntoView({ block: "center" }); const { x, y, width, height } = row.getBoundingClientRect(); return { x: x + width / 2, y: y + height / 2 }; })(${box(id, at)}.closest(".option"))`);

  async function boardOf(asks, { tab, ...fields } = {}) {
    await fresh(fields);
    for (const [id, more] of asks) await push(id, more);
    const page = await openTab(tab);
    await page.load();
    await page.until("the asks show", `document.querySelectorAll("#list button").length === ${asks.length}`);
    await page.get(`goToCard(${cardOf(asks[0][0])})`);
    return page;
  }

  async function keys(page, ...codes) {
    for (const code of codes) {
      const [virtual, text] = { Enter: [13, "\r"], Space: [32, " "], KeyF: [70, "f"] }[code] ?? [code.charCodeAt(5), code[5]];
      const event = { code, key: text, windowsVirtualKeyCode: virtual };
      await page.send("Input.dispatchKeyEvent", { type: "keyDown", text, ...event });
      await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...event });
      await seconds(0.05);
    }
  }

  return {
    async "several: a box goes on and off by number, mouse and finger, and none of them stands alone"() {
      const page = await boardOf([["many", ASK], ["one"]]);
      for (const [code, drawn] of [["Digit1", "a"], ["Digit3", "a,c"], ["Digit1", "c"], ["Digit0", "none"], ["Digit2", "b"], ["Digit2", ""], ["Digit0", "none"], ["Digit0", ""], ["Digit4", ""]]) {
        await keys(page, code);
        assert.equal(await page.get(boxes("many")), drawn, code);
      }
      assert.equal(await page.get(held("many")), null, "nothing is chosen, and that is no answer");
      for (const [at, drawn] of [[2, "c"], [0, "a,c"], [3, "none"], [1, "b"], [0, "a,b"]]) {
        await pressAt(page, await middleOf(page, "many", at));
        assert.equal(await page.get(boxes("many")), drawn, `row ${at}`);
      }
      // The box has the focus: Space is the browser's own, and Enter leads on to the button.
      await keys(page, "Space");
      assert.equal(await page.get(boxes("many")), "b");
      await keys(page, "Digit3", "Enter");
      assert.equal(await page.get(`document.activeElement.id`), "send-all");
      await keys(page, "Enter");
      await page.until("it is sent", `${SEND} === "1 answer sent"`);
      const { choice, choices } = await answerTo("many");
      assert.deepEqual([choice, choices], [null, ["b", "c"]]);
      assert.equal(await page.get(tag("many")), "Answered: Plant pages, Checkout, all of it");

      // At a glance: a box where several can be chosen, and only the number where it is one.
      const looks = (id) => page.get(`(goToCard(${cardOf(id)}), [document.body.classList.contains("keys"), ${box(id, 0)}.type, getComputedStyle(${box(id, 0)}).opacity])`);
      assert.deepEqual(await looks("many"), [true, "checkbox", "1"]);
      assert.deepEqual(await looks("one"), [true, "radio", "0"]);
      await keys(page, "Digit0");
      assert.equal(await page.get(held("one")), null, "0 does something where one is chosen");

      const phone = await openTab({ phone: true });
      await phone.load();
      await phone.until("the ask shows", `Boolean(${cardOf("many")}?.answer)`);
      await phone.get(`goToCard(${cardOf("many")})`);
      for (const [at, drawn] of [[1, "c"], [3, "none"]]) {
        await tapAt(phone, await middleOf(phone, "many", at));
        await phone.until(`a tap on row ${at}`, `${boxes("many")} === "${drawn}"`);
      }
      assert.equal(await phone.get("document.documentElement.scrollWidth"), 375);
      await sendAll(phone);
      await phone.until("it is sent", `${SEND} === "1 answer sent"`);
      assert.deepEqual((await answerTo("many")).choices, []);
      await page.until("the other one hears of it", `${tag("many")} === "Answered: None of these"`);
      await phone.close();
      return page;
    },

    async "several: each box starts the time anew, and nothing goes by itself after the first one"() {
      const page = await boardOf([["many", ASK]], { autoSend: 60 });
      await page.get(`document.getElementById("by-itself").click()`);
      const sendings = () => page.requests.filter(({ url }) => url.endsWith("/api/answers")).length;
      for (const code of ["Digit1", "Digit2", "Digit3"]) {
        await keys(page, code);
        assert.match(await page.get(NOTE), /^Sends in 60 s$/, `${code} doesn't start it anew`);
        await away(page, 45);
        await seconds(1.2);
        assert.equal(sendings(), 0, `it went after ${code}`);
      }
      await away(page, 20);
      await page.until("it goes, all of it", `${tag("many")} === "Answered: Home page, Plant pages, Checkout, all of it"`);
      assert.equal(sendings(), 1);
      assert.deepEqual((await answerTo("many")).choices, ["a", "b", "c"]);
      return page;
    },

    async "several: when an option goes, the owner checks the rest, and what goes is what they see"() {
      const page = await boardOf([["many", ASK]]);
      await keys(page, "Digit1", "Digit3");
      await push("many", { ...ASK, options: OPTIONS.slice(0, 2) });
      const lines = `[...${part("many", "oldParts")}.children].map((line) => line.textContent).join()`;
      await page.until("the card says so", `${lines} === "you chose “Home page, Checkout, all of it”, and part of that is no longer there"`);
      assert.equal(await page.get(`${cardOf("many")}.prepared`), false);
      await page.get(`${part("many", "keep")}.click()`);
      assert.deepEqual(await page.get(`[${boxes("many")}, ${held("many")}, ${cardOf("many")}.prepared]`), ["a", "a", true]);
      await push("many", { ...ASK, options: [{ key: "a", label: "Every page" }, OPTIONS[1]] });
      await page.until("another text", `${lines} === "what you chose: “Every page”; when you chose it, it said “Home page”"`);
      await page.get(`${part("many", "keep")}.click()`);
      await sendAll(page);
      await page.until("it is sent", `${SEND} === "1 answer sent"`);
      assert.deepEqual((await answerTo("many")).choices, ["a"]);

      // A box marked now doesn't vouch for one that was marked before the text changed, on an answer that was sent too.
      await push("many", { ...ASK, options: [{ key: "a", label: "Every page, and the shop" }, OPTIONS[1]] });
      await page.until("the answer is for an older text", `${cardOf("many")}.old.length === 1`);
      await keys(page, "Digit2");
      assert.deepEqual(await page.get(`[${boxes("many")}, ${cardOf("many")}.old.includes("choice"), ${cardOf("many")}.prepared]`), ["a,b", true, false]);
      await keys(page, "Digit1");
      assert.deepEqual(await page.get(`[${boxes("many")}, ${cardOf("many")}.old.length]`), ["b", 0], "the old one is off, and the new one still waits");
      // The same with a second correction: now both of them were marked before.
      await keys(page, "Digit1", "Digit2", "Digit2");
      await push("many", { ...ASK, options: [{ key: "a", label: "Every page, once more" }, OPTIONS[1], OPTIONS[2]] });
      await page.until("both are old", `${cardOf("many")}.old.length === 1`);
      await keys(page, "Digit3");
      await push("many", { ...ASK, options: [{ key: "a", label: "Every page, once more" }, OPTIONS[1], { key: "c", label: "Something else" }] });
      await page.until("the third too", `${part("many", "options")}.innerText.includes("Something else")`);
      await keys(page, "Digit1", "Digit2");
      assert.deepEqual(await page.get(`[${boxes("many")}, ${cardOf("many")}.old.length]`), ["c", 1], "the text of the third has changed since");
      // Off and on again is a look at the text of now.
      await keys(page, "Digit2", "Digit3", "Digit3");
      assert.deepEqual(await page.get(`[${boxes("many")}, ${cardOf("many")}.old.length]`), ["b,c", 0]);
      await push("many", { ...ASK, options: [{ key: "a", label: "Every page, once more" }, OPTIONS[1], { key: "c", label: "One more text" }] });
      await page.until("both are old again", `${cardOf("many")}.old.length === 1`);
      await keys(page, "Digit2", "Digit2");
      assert.equal(await page.get(`${cardOf("many")}.old.length`), 1, "the other one is still old");
      await keys(page, "Digit3");
      assert.deepEqual(await page.get(`[${boxes("many")}, ${cardOf("many")}.old.length]`), ["b", 0]);
      await keys(page, "Digit2");
      assert.equal(await page.get(boxes("many")), "");
      await keys(page, "Digit1");
      assert.equal(await page.get(`${cardOf("many")}.old.length`), 0, "marked anew, on the text of now");
      await keys(page, "Digit1");
      // All of it gone, with nothing else to keep.
      await keys(page, "Digit1", "Digit2");
      await push("many", { ...ASK, options: [{ key: "x", label: "Another" }], recommended: "x" });
      await page.until("nothing is left", `${lines}.endsWith("part of that is no longer there") && ${part("many", "keep")}.hidden`);
      return page;
    },

    async "several: words that a template made for the one option go with the boxes"() {
      const script = `document.querySelector("#spot").onclick = () => ask.answer({ choice: "a", words: "Seen" }); ask.onchange = () => {};`;
      const one = { ...ASK, several: false, template: "mine", data: {} };
      const page = await boardOf([["mine", one]], { templates: mine(script) });
      await page.until("the template is there", `${cardOf("mine")}.stage?.ready`);
      await bringIntoSight(page, "mine");
      await seconds(0.3);
      await pressAt(page, await page.get(`(({ x, y }) => ({ x: x + 30, y: y + 40 }))(${cardOf("mine")}.stage.frame.getBoundingClientRect())`));
      await page.until("its words are there", `${cardOf("mine")}.held.extra?.wordsFor === "a"`);
      await push("mine", { ...one, several: true });
      await page.until("it takes several now", `${cardOf("mine")}.ask.several && ${cardOf("mine")}.old.length === 2`);
      await page.get(`${part("mine", "keep")}.click()`);
      await seconds(1.1);
      await keys(page, "Digit3");
      await sendAll(page);
      await page.until("it is sent", `${SEND} === "1 answer sent"`);
      const { choices, words, wordsFor } = await answerTo("mine");
      assert.deepEqual([choices, words, wordsFor], [["a", "c"], "Seen", undefined]);
      return page;
    },

    async "several: put off, taken on, reopened, relayed and in the archive"() {
      const page = await boardOf([["many", ASK], ["chat", ASK], ["none", ASK], ["next"], ["moot", ASK]]);
      await sendAnswer("moot", { choice: "later" });
      await board("withdraw", { id: "moot" });
      await keys(page, "Digit1", "Digit2");
      await page.get(`${part("many", "note")}.focus()`);
      await page.type("Not before May");
      await page.get(`${part("many", "later")}.click()`);
      await page.until("it is put off", `${tag("many")} === "Later"`);
      const { choice, choices, note } = await answerTo("many");
      assert.deepEqual([choice, choices, note], ["later", undefined, "Not before May"]);
      await page.get(`goToCard(${cardOf("many")})`);
      assert.deepEqual(await page.get(`[${boxes("many")}, ${part("many", "note")}.value]`), ["", "Not before May"]);

      await sendAnswer("many", { choices: ["b", "a"], note: "Go" });
      await sendAnswer("none", { choices: [] });
      for (const id of ["many", "none"]) await board("settle", { id });
      // The hook, where the chat was first although an answer was here: the same one isn't told as another.
      await push("both", ASK);
      await sendAnswer("both", { choices: ["b", "c"] });
      await board("settle", { id: "both", record: 'Answered in the chat: Plant pages, "Checkout, all of it"' });
      await push("neither", ASK);
      await sendAnswer("neither", { choices: [], note: "Later on" });
      await board("settle", { id: "neither", record: "Answered in the chat: None of these (note: Later on)" });
      await push("other", ASK);
      await sendAnswer("other", { choices: [] });
      await board("settle", { id: "other", record: "Answered in the chat: Home page" });
      await board("relay", { id: "chat", given: { choices: ["c"], quote: "The checkout" } });
      await page.until("all of them have ended", `["many", "none", "chat", "both", "neither", "other"].every((id) => [...cards.values()].find((card) => card.ask.id === id)?.closed ?? true)`);
      await page.get(`goTo("#archive")`);
      const decisions = `[...document.querySelectorAll("#archive-rows [data-part=decision]")].map((node) => node.textContent).sort().join(" | ")`;
      await page.until("the archive names what was chosen", `${decisions} === "Answered in the chat, says the agent | Checkout, all of it | Home page, Plant pages | None of these | None of these | Plant pages, Checkout, all of it | Withdrawn by the agent"`);
      for (const [id, drawn] of [["moot", ""], ["none", "none"], ["chat", "c"], ["many", "a,b"]]) {
        await page.get(`goTo(archiveAddress("${id}"))`);
        const marked = `[...document.querySelectorAll("#archive-entry .option input")].filter((input) => input.checked && input.disabled).map(({ value }) => value || "none").join()`;
        await page.until(`${id} shows its boxes`, `document.querySelectorAll("#archive-entry .option").length === 4 && single?.ask.id === "${id}" && ${marked} === "${drawn}"`);
      }

      await page.get(`document.getElementById("archive-reopen").click(); document.getElementById("question-yes").click()`);
      await page.until("it is open again", `${cardOf("many")}?.reopened === true`);
      await page.get(`goToCard(${cardOf("many")})`);
      assert.equal(await page.get(boxes("many")), "a,b");
      await page.get(`${part("many", "again")}.click()`);
      await sendAll(page);
      await page.until("the same answer again", `${SEND} === "1 answer sent"`);
      const again = await answerTo("many");
      assert.deepEqual([again.choices, again.note, again.reopened], [["a", "b"], "Go", undefined]);
      return page;
    },

    async "several: a template beside it only shows, and marks no box and takes none away"() {
      // The first two in it are for the boxes, the third is its own.
      const script = `document.querySelector("#spot").onclick = () => { for (const part of [{ choice: "b" }, null, { words: "Seen", data: { seen: 1 } }]) ask.answer(part); }; ask.onchange = () => {};`;
      const page = await boardOf([["table", { ...ASK, ...TABLE }], ["mine", { ...ASK, template: "mine", data: {} }]], { templates: mine(script) });
      const shot = await board("blob", { type: "image/png", bytes: [...png(300, 200, [0, 120, 0])] });
      await push("shots", { ...ASK, files: [{ name: "One", url: shot }] });
      await page.until("the table is there", `${cardOf("table")}.stage?.ready`);
      const table = await browser.frameIn(page, "table");
      assert.deepEqual(await table.get(`[ask.several, ask.options.length, document.querySelectorAll("tbody tr").length, document.querySelectorAll("button").length]`), [true, 0, 2, 0]);
      await keys(page, "Digit1", "Digit3");
      assert.deepEqual(await page.get(`[${boxes("table")}, ${part("table", "options")}.hidden]`), ["a,c", false]);
      assert.equal(await table.get("ask.current.choice"), null, "a template knows only of one");

      await page.get(`goToCard(${cardOf("mine")})`);
      await page.until("the template is there", `${cardOf("mine")}.stage?.ready`);
      await keys(page, "Digit1", "Digit2");
      const frame = await browser.frameIn(page, "mine");
      await bringIntoSight(page, "mine");
      await seconds(0.3);
      const at = await page.get(`(({ x, y }) => ({ x: x + 30, y: y + 40 }))(${cardOf("mine")}.stage.frame.getBoundingClientRect())`);
      await pressAt(page, at);
      await page.until("its words are there", `${cardOf("mine")}.held.extra?.words === "Seen"`);
      assert.equal(await page.get(boxes("mine")), "a,b");
      // A key in the frame may be made up, so it leads to the box and marks nothing.
      await keys(page, "Digit0");
      await page.until("0 leads to the last row", `document.activeElement === ${box("mine", 3)}`);
      assert.equal(await page.get(boxes("mine")), "a,b");
      await focusHead(page, "mine", frame);
      await sendAll(page);
      await page.until("both are sent", `${SEND} === "2 answers sent"`);
      const { choices, words, data, wordsFor } = await answerTo("mine");
      assert.deepEqual([choices, words, data, wordsFor], [["a", "b"], "Seen", { seen: 1 }, undefined]);

      await page.until("the pictures have come", `Boolean(${cardOf("shots")})`);
      await page.get(`goToCard(${cardOf("shots")})`);
      await page.until("the picture is there", `${cardOf("shots")}.gallery?.can.includes("full")`);
      // The focus has just come out of a frame, where the owner may have been typing.
      await seconds(1.1);
      await keys(page, "Digit1", "Digit2", "KeyF");
      await page.until("the bar over the picture names both", `fullStage()?.bar.firstChild.textContent === "Chosen: Home page, Plant pages"`);
      return page;
    },
  };
}
