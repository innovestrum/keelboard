// A template that waits for the owner's yes (#175). `check.mjs` runs these with its own helpers.

import assert from "node:assert/strict";
import { bringIntoSight, cardOf, part, pressAt } from "./templates.mjs";

/** Says that all options can be chosen in it, and takes whatever is pressed for the first one. */
const HTML = `<title>Rows to press</title>
<script type="application/json" id="example">{"rows": ["One", "Two"]}</script>
<kb-pick option="b"></kb-pick><kb-media id="picture"></kb-media>
<p id="spot" style="height: 60px">Press me</p>
<script>
  ask.covers = ask.options.map(({ key }) => key);
  ask.onchange = () => {};
  document.getElementById("spot").addEventListener("click", () => ask.answer({ choice: "a", words: "Yes, use it", data: { yes: true } }));
</script>`;
const ID = "template-rows-1";
const EXAMPLE = {
  title: "Free delivery", question: "From which sum?", recommended: "b", data: { rows: ["One"] },
  options: [{ key: "a", label: "From 800" }, { key: "b", label: "From 1200" }, { key: "c", label: "Never" }],
};

export function proposalChecks({ board, browser, openTab, fresh, answerTo, sendAll, seconds, SEND }) {
  /** The calls of an agent, as its program makes them. */
  async function agentAt(page) {
    const at = `${await page.get("location.origin")}/api/agent/`;
    const headers = { Authorization: `Bearer ${await board("agent", { role: "engineering" })}`, "Content-Type": "application/json" };
    return async (call, body) => {
      const reply = await fetch(at + call, { headers, ...(body && { method: "POST", body: JSON.stringify(body) }) });
      return reply.json();
    };
  }
  async function digit(page, n) {
    const key = { key: `${n}`, code: `Digit${n}`, windowsVirtualKeyCode: 48 + n };
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", text: key.key, ...key });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...key });
  }
  const using = { id: "q", ask: { title: "Rows", question: "Which?", template: "rows", data: { rows: ["One"] } } };
  const labels = (id) => `[...${part(id, "options")}.querySelectorAll(".option")].map((node) => node.innerText.split("\\n")[0].trim()).join(" | ")`;

  return {
    async "proposal: the owner tries the example, says yes, and only then agents can use it"() {
      await fresh();
      const page = await openTab();
      await page.load();
      const agent = await agentAt(page);
      assert.equal((await agent("template", { name: "rows", html: HTML, ask: EXAMPLE })).ask, ID);
      assert.equal((await agent("push", using)).code, "unknown_template");
      await page.until("the ask is there", `Boolean(${cardOf(ID)}?.stage?.ready)`);
      await seconds(0.3);

      // The template gets its own question, and the page keeps the one that is the owner's.
      const frame = await browser.frameIn(page, ID);
      assert.deepEqual(await frame.get(`[ask.question, ask.recommended, ask.options.length]`), ["From which sum?", "b", 3]);
      assert.equal(await page.get(`!${part(ID, "options")}.hidden`), true, "the page's list folded for the example");
      const asked = await page.get(labels(ID));
      assert.match(asked, /Yes, use it.*\|.*No/);
      const numbers = `[...document.querySelectorAll("kb-key")].filter((key) => key.checkVisibility()).length`;
      assert.equal(await frame.get(numbers), 0, "a number in the example is one of the page's options");

      // What is pressed there shows there, and nowhere else.
      for (const [where, marked] of [["#spot", "a"], ["kb-pick button", "b"]]) {
        await bringIntoSight(page, ID);
        await seconds(0.2);
        const { x, y } = await page.get(`(({ x, y }) => ({ x, y }))(${cardOf(ID)}.stage.frame.getBoundingClientRect())`);
        const spot = await frame.get(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(document.querySelector("${where}").getBoundingClientRect())`);
        await pressAt(page, { x: x + spot.x, y: y + spot.y });
        await frame.until(`${where} is marked in the example`, `ask.current.choice === "${marked}"`);
        await seconds(0.2);
        assert.deepEqual(await page.get(`[${cardOf(ID)}.held.choice, ${cardOf(ID)}.held.extra, ${cardOf(ID)}.prepared]`), [null, null, false], where);
      }
      // Nor does a message that the page didn't expect: a choice of the ask itself.
      await frame.get(`parent.postMessage({ keelboard: 1, answer: { choice: "b" } }, "*")`);
      await seconds(0.2);
      assert.equal(await page.get(`${cardOf(ID)}.held.choice`), null);


      // In the full window neither: a number there is one that the template shows, and this one claims to.
      await frame.get(`parent.postMessage({ keelboard: 1, can: ["full"], numbers: ["a", "b"] }, "*")`);
      await seconds(0.2);
      await page.get(`(${cardOf(ID)}.part.heading.focus(), ${cardOf(ID)}.stage.enlarge(false, true))`);
      await seconds(1.2);
      assert.equal(await page.get(`Boolean(fullStage())`), true);
      await digit(page, 1);
      await seconds(0.2);
      assert.equal(await page.get(`${cardOf(ID)}.held.choice`), null, "a number in the full window said yes");
      await page.get(`closeFull()`);
      await page.until("the page is back", `!fullStage()`);

      await page.get(`${cardOf(ID)}.part.heading.focus()`);
      // Out of a frame the page takes the next second for typing.
      await seconds(1.2);
      await digit(page, 1);
      await page.until("yes is chosen", `${cardOf(ID)}.held.choice === "a" && ${cardOf(ID)}.prepared`);
      await sendAll(page);
      await page.until("it is sent", `${SEND} === "1 answer sent"`);
      const { choice, words, data, via } = await answerTo(ID);
      assert.deepEqual([choice, words, data, via.kind], ["a", undefined, undefined, "page"]);
      assert.equal((await agent("push", using)).template.version, 1);

      // In the archive it is still an example.
      await agent("settle", { id: ID, answerVersion: 1 });
      await page.until("it has ended", `${cardOf(ID)}?.closed !== false`);
      await page.get(`goTo(archiveAddress("${ID}"))`);
      await page.until("the archive draws it", `Boolean(document.getElementById("archive-entry").stage?.ready)`);
      assert.equal(await page.get(`document.getElementById("archive-entry").stage.ask.options.length`), 3);
      return page;
    },
  };
}
