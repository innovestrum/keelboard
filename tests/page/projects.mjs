// Several projects on one board (ADR-0025): which one an ask is from, one alone in the list and in the archive, and
// with a single project nothing of that. `check.mjs` runs these with its own helpers.

import assert from "node:assert/strict";
import { FILTER } from "./roles.mjs";
import { cardOf, part } from "./templates.mjs";

const NAME = `document.getElementById("name").innerText`;
const COUNT = `document.getElementById("count").innerText`;
const OPENED = `(typeof opened === "undefined" ? null : (opened?.ask.id ?? null))`;
/** What stands in the list. On a phone it is a strip. */
const ROWS = `[...document.querySelectorAll("#list .item")].filter((row) => row.offsetParent).map((row) => row.querySelector(".title").textContent.replace("Title ", "")).join()`;
const FROM = `Object.fromEntries([...cards.values()].map((card) => [card.ask.id, card.part.from.offsetParent ? card.part.from.innerText : ""]))`;
/** The rows of the archive that show, and the number at the link to it. */
const ARCHIVE = `[[...document.querySelectorAll("#archive-rows tr")].filter((row) => row.offsetParent).map((row) => row.querySelector(".title").innerText.replace("Title ", "") + "/" + row.querySelector(".from").innerText).join(), document.getElementById("archive-count").innerText]`;

export function projectChecks({ board, push, openTab, fresh, settled, prepare, sendAll, answerTo, press }) {
  const chip = (page, name) => page.get(`[...document.querySelectorAll("#roles button")].find((b) => b.innerText.startsWith(${JSON.stringify(name)})).click()`);
  const named = (id, name, refLinks) => board("project", { id, name, refLinks });
  /** The tab of an owner on the board of one project, and what `ended` has put into its archive. */
  async function shop(ended = async () => {}) {
    const base = await fresh({ name: "Guest shop" });
    await ended();
    await push("q1");
    const page = await openTab();
    await page.load();
    await page.until("the ask shows", `Boolean(${cardOf("q1")})`);
    return Object.assign(page, { base });
  }
  /** Another tab of the same browser, at this address. */
  async function tabAt(page, address) {
    const tab = await openTab({ beside: page });
    tab.url = `${page.base}/${address}`;
    await tab.load();
    return tab;
  }
  const add = async (page, id, more) => {
    await push(id, more);
    await page.until(`${id} is there`, `Boolean(${cardOf(id)})`);
  };

  return {
    async "projects: with one nothing of them shows, and with a second one each ask says whose it is"() {
      const page = await shop();
      // One that has said its name and asks nothing is none that the owner has to know of.
      await named("cafe", "Café Linden");
      const alone = [NAME, FILTER, FROM, `${part("q1", "meta")}.innerText.split(",")[0]`];
      assert.deepEqual(await page.get(`[${alone}]`), ["Guest shop", "none", { q1: "engineering" }, "From engineering"]);
      await prepare(page, "q1", "a");
      await add(page, "cafe:q1");
      assert.deepEqual(await page.get(`[${alone}]`), ["Board", "[All 2] Café Linden 1 Guest shop 1", { q1: "Guest shop", "cafe:q1": "Café Linden" }, "From Guest shop"]);
      // A second role in a project is told from the first. One that is named after its project isn't.
      await add(page, "cafe:q2", { role: "design" });
      await add(page, "bar:q1", { role: "bar" });
      await add(page, "bar:q2");
      const from = { q1: "Guest shop", "cafe:q1": "Café Linden · engineering", "cafe:q2": "Café Linden · design", "bar:q1": "bar", "bar:q2": "bar · engineering" };
      assert.deepEqual(await page.get(FROM), from);

      // The same id twice, and an answer reaches the one that it was given to.
      await sendAll(page);
      await page.until("it is sent", `Boolean(${cardOf("q1")}?.answer)`);
      assert.equal((await answerTo("q1")).choice, "a");
      assert.equal(await answerTo("cafe:q1"), null);
      await page.get(`${part("cafe:q1", "head")}.click()`);
      assert.equal(await page.get("location.hash"), "#cafe:q1");
      await prepare(page, "cafe:q1", "b");
      await sendAll(page);
      await page.until("it is sent", `Boolean(${cardOf("cafe:q1")}?.answer)`);
      assert.equal((await answerTo("cafe:q1")).choice, "b");
      return page;
    },

    async "projects: one alone shows in the list and in the archive, on a phone too"() {
      const page = await shop(async () => {
        await named("cafe", "Café Linden");
        for (const [id, more] of [["old", {}], ["cafe:old", {}], ["bar:old", { role: "bar" }]]) await settled(id, more);
      });
      await add(page, "cafe:q1");
      const phone = await openTab({ phone: true, beside: page });
      await phone.load();
      for (const tab of [page, phone]) {
        await tab.until("all are there", `${FILTER}.startsWith("[All 2]")`);
        await chip(tab, "Café");
        assert.deepEqual(await tab.get(`[${ROWS}, ${OPENED}, ${NAME}]`), ["cafe:q1", "cafe:q1", "Board"]);
        await tab.get(`location.hash = "#archive"`);
        await tab.until("the archive shows", `${ARCHIVE}[0] === "cafe:old/Café Linden"`);
        assert.equal(await tab.get(`${ARCHIVE}[1]`), "1");
        // A project of which only something ended is left has its button here.
        assert.equal(await tab.get(FILTER), "All 2 bar [Café Linden 1] Guest shop 1");
        await tab.get(`document.getElementById("archive-all").click()`);
        assert.equal(await tab.get(`picked.size`), 1, "it selects what is out of sight");
        await chip(tab, "bar");
        assert.deepEqual(await tab.get(`[${ARCHIVE}, picked.size]`), [["bar:old/bar", "1"], 0]);
        await chip(tab, "All");
        assert.equal(await tab.get(`${ARCHIVE}[1]`), "3");
        assert.ok(await tab.get("document.documentElement.scrollWidth <= innerWidth"), "it scrolls sideways");
        await tab.get(`location.hash = ""`);
      }
      assert.equal(await page.get(COUNT), "2 asks wait for you");
      return page;
    },

    async "projects: an address leads to the ask of its project, and one from before still does"() {
      const page = await shop();
      await push("cafe:q1");
      await settled("cafe:old");
      await settled("old");
      for (const [address, id] of [["#cafe:q1", "cafe:q1"], ["#q1", "q1"]]) {
        await (await tabAt(page, address)).until("it is open", `${OPENED} === "${id}"`);
      }
      const title = `document.getElementById("archive-title").innerText`;
      for (const [address, id] of [["#cafe:old", "cafe:old"], ["#archive/old", "old"], ["#archive/cafe:old", "cafe:old"]]) {
        await (await tabAt(page, address)).until("the archive has it", `${title} === "Title ${id}"`);
      }
      return page;
    },

    async "projects: a name is only text, a topic is its project's, and so is where a ref leads"() {
      const base = await fresh({ name: "Guest shop", refLinks: { issue: "https://shop.example/{}" } });
      const hostile = `<img src=x onerror="document.title='owned'">`;
      await named("cafe", hostile, { issue: "https://cafe.example/{}" });
      const refs = { topic: "Checkout", issue: "7" };
      for (const id of ["q1", "cafe:q1", "bar:q1"]) await push(id, { refs });
      const page = await openTab();
      await page.load();
      await page.until("the asks show", `cards.size === 3`);
      const links = `Object.fromEntries([...cards.values()].map((card) => [card.ask.id, card.part.refs.querySelector("a")?.href ?? null]))`;
      assert.deepEqual(await page.get(links), { q1: "https://shop.example/7", "cafe:q1": "https://cafe.example/7", "bar:q1": null });
      assert.equal(await page.get(`document.querySelectorAll("#list .topic:not([hidden])").length`), 0, "two projects are one thing");
      assert.equal(await page.get(`document.querySelectorAll("#rail img, #open img").length`), 0);
      assert.ok((await page.get(FILTER)).includes(hostile));

      // Two of one name are told apart, and a third one isn't touched.
      for (const id of ["cafe", "bar"]) await named(id, "Corner");
      await page.until("both names are there", `["(bar)", "(cafe)"].every((key) => ${FILTER}.includes(key))`);
      assert.deepEqual(await page.get(FROM), { q1: "Guest shop", "cafe:q1": "Corner (cafe)", "bar:q1": "Corner (bar)" });
      assert.equal(await page.get(FILTER), "[All 3] Corner (bar) 1 Corner (cafe) 1 Guest shop 1");
      return Object.assign(page, { base });
    },
  };
}
