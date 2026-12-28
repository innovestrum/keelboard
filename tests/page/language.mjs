// The page in Ukrainian and Russian (#69). English is the default, and every other check runs in it. `check.mjs` runs
// these with its own helpers.

import assert from "node:assert/strict";
import { bringIntoSight, cardOf, part } from "./templates.mjs";
import { png } from "./media.mjs";

/** What the owner reads and hears now, in the page or in a frame. A template's `<title>` is for agents. */
const SAID = `(() => {
  const said = new Set(window === top ? [document.title] : []);
  const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) if (texts.currentNode.parentElement.checkVisibility() && !texts.currentNode.parentElement.closest("script, style, kbd, code")) said.add(texts.currentNode.data.trim());
  for (const node of document.querySelectorAll("*")) {
    if (node.checkVisibility()) for (const name of ["aria-label", "title", "placeholder", "alt"]) if (node.hasAttribute(name)) said.add(node.getAttribute(name));
  }
  return [...said].filter(Boolean);
})()`;
/** Names, which no language translates. */
const NAMES = /\b(engineering|design|keelboard|Docker|Escape|Enter|Tab|OK|passkey|JavaScript|PowerShell|Windows|Mac|Chrome|Linux|macOS|Wayland|X11|https?:\S+|docs\/\S+|tracker\.example|issue|KB)\b/g;
/** What has no room. A row cuts its texts with a mark, because they are the ask's. */
const CUT = `[...document.querySelectorAll("button, #count, #to-answer, dd")].filter((n) => n.checkVisibility() && (n.scrollWidth > n.clientWidth + 1 || n.getBoundingClientRect().right > (n.closest(".column")?.getBoundingClientRect().right ?? Infinity) + 1 || (n.matches(".tight button, #send-all") && n.offsetHeight > 46))).map((n) => n.innerText).concat(document.documentElement.scrollWidth > innerWidth ? ["the page is wider than the window"] : [])`;
const COUNT = `document.getElementById("count").innerText`;
const SEND = `document.getElementById("send-all").innerText.replace(/\\s+/g, " ").trim()`;

/** An ask in the owner's language, so that what is left in Latin letters is the page's. */
const OWN = {
  title: "Заказы", question: "Оставить их?",
  options: [{ key: "a", label: "Оставить", detail: "Неделя работы." }, { key: "b", label: "Удалить", detail: "Час работы." }],
};
const SPOKEN = {
  uk: {
    door: "Вхід", counts: { 1: "1 питання чекає на вас", 2: "2 питання чекають на вас", 5: "5 питань чекають на вас", 11: "11 питань чекають на вас", 21: "21 питання чекає на вас" },
    all: "Усі", empty: "Відкритих питань немає Нове з'явиться тут саме", frame: ["Рекомендовано", "Було", "Стало"],
  },
  ru: {
    door: "Вход", counts: { 1: "1 вопрос ждёт вас", 2: "2 вопроса ждут вас", 5: "5 вопросов ждут вас", 11: "11 вопросов ждут вас", 21: "21 вопрос ждёт вас" },
    all: "Все", empty: "Открытых вопросов нет Новый появится здесь сам", frame: ["Рекомендуется", "Было", "Стало"],
  },
};

export function languageChecks({ browser, board, push, openTab, fresh, settled, sendAll, signIn, size }) {
  const ask = (more) => ({ ...OWN, ...more });
  const nothingEnglish = async (page, where) => {
    const left = (await page.get(SAID)).filter((text) => /[A-Za-z]{2,}/.test(text.replace(NAMES, "")));
    assert.deepEqual(left, [], where);
  };
  const store = async (colour) => ({ name: "Снимок", url: await board("blob", { type: "image/png", bytes: [...png(300, 200, colour)] }) });

  const inLanguage = (language) => async () => {
    const says = SPOKEN[language];
    const base = await fresh({ language, refLinks: { issue: "https://tracker.example/{}" } });
    const door = await browser.open(base);
    await door.load();
    await door.until("the form shows", `document.getElementById("sign-in").offsetParent !== null`);
    assert.equal(await door.get("document.documentElement.lang"), language);
    assert((await door.get("document.body.innerText")).includes(says.door));
    await nothingEnglish(door, "the sign-in form");
    await signIn(door, "kbo_wrong");
    await door.until("the key is refused", `document.getElementById("sign-in-problem").textContent !== ""`);
    await nothingEnglish(door, "a wrong key");
    await signIn(door, await board("key"));
    await door.until("nothing waits", `document.getElementById("nothing").offsetParent !== null`);
    assert.equal(await door.get(`document.getElementById("nothing").innerText.replace(/\\s+/g, " ")`), says.empty);
    await nothingEnglish(door, "an empty board");
    await door.close();

    const page = await openTab();
    await page.load();
    for (let n = 1; n <= 21; n++) {
      await push(`n${n}`, ask());
      if (!says.counts[n]) continue;
      await page.until(`${n} are there`, `document.querySelectorAll("#list .item").length === ${n}`);
      assert.equal(await page.get(COUNT), says.counts[n]);
    }
    for (let n = 6; n <= 21; n++) await board("withdraw", { id: `n${n}`, reason: "Уже не нужно" });

    const [before, after] = [await store([200, 30, 30]), await store([30, 200, 30])];
    await push("t1", ask({ role: "design", template: "table", data: { head: ["", "Недели"], rows: [["Оставить", 1], ["Удалить", 0]], options: ["a", "b"] } }));
    await push("t2", ask({ role: "design", template: "compare", data: { pairs: [{ before, after }, { after }] } }));
    await push("t3", ask({ role: "design", why: "Скоро весна.", blocks: "Страница.", refs: { issue: "7", topic: "Весна" }, data: { "Заказ": 7 }, files: [before, after] }));
    await push("t4", ask({ refs: { topic: "Весна" } }));
    await page.until("they are there", `Boolean(${cardOf("t4")})`);
    assert.match(await page.get(`document.getElementById("roles").innerText`), new RegExp(`^${says.all}`));
    const drawn = [];
    for (const id of ["t1", "t2"]) {
      await page.get(`${part(id, "head")}.click()`);
      await page.until("the template runs", `${cardOf(id)}.stage?.ready === true`);
      await bringIntoSight(page, id);
      const frame = await browser.frameIn(page, id);
      await frame.until("it is drawn", `document.body.innerText.trim() !== ""`);
      await nothingEnglish(page, id);
      await nothingEnglish(frame, `the template of ${id}`);
      assert.equal(await frame.get("document.documentElement.lang"), language);
      drawn.push(...(await frame.get(SAID)));
    }
    for (const word of says.frame) assert(drawn.some((text) => text.includes(word)), `${word} isn't in ${drawn}`);

    await page.get(`${part("t3", "head")}.click()`);
    await page.until("its files show", `${cardOf("t3")}.gallery?.ready === true`);
    await nothingEnglish(page, "files, refs and data");
    // The titles are all the same, so the helpers that go by them are of no use here.
    for (const [id, key] of [["n1", "a"], ["n2", "b"]]) await page.get(`${part(id, "head")}.click(); ${cardOf(id)}.pick("${key}")`);
    await nothingEnglish(page, "two are ready");
    // The longest words, in the narrowest places.
    for (const width of [320, 375, 760, 900, 1440]) {
      await size(page, width);
      assert.deepEqual(await page.get(CUT), [], `${width} px`);
    }
    await push("n2", ask({ question: "Оставить их все?" }));
    await page.until("it has to be checked", `${cardOf("n2")}.old.length > 0`);
    await nothingEnglish(page, "an ask that has changed");
    await sendAll(page);
    await page.until("one is sent", `${cardOf("n1")}.answered`);
    await nothingEnglish(page, "one is sent, and one isn't");
    await page.get(`${part("n3", "head")}.click(); ${part("n3", "remove")}.click()`);
    await nothingEnglish(page, "before an ask is removed");
    await page.get(`document.getElementById("add-device").click()`);
    await page.until("the code is there", `document.getElementById("device-link").innerText !== "" || document.getElementById("device-link").value`);
    await nothingEnglish(page, "a device is added");
    await page.get(`document.getElementById("device-close").click()`);

    await settled("done", ask({ record: "docs/1.md" }));
    await page.get(`location.hash = "#archive"`);
    await page.until("the archive shows", `document.querySelector("#archive-rows tr")`);
    await nothingEnglish(page, "the archive");
    await size(page, 375);
    assert.deepEqual(await page.get(CUT), [], "the archive at 375 px");
    await page.get(`document.getElementById("archive-all").click(); document.getElementById("archive-delete").click()`);
    await page.until("it asks first", `document.getElementById("question").open`);
    await nothingEnglish(page, "before asks are deleted");
    await page.get(`document.getElementById("question-no").click(); location.hash = "#archive/done"`);
    await page.until("the entry shows", `document.getElementById("archive-entry").offsetParent !== null`);
    await nothingEnglish(page, "an ask in the archive");
    await board("stop");
    await page.until("the page says so", `document.getElementById("link-text").textContent === t("link.lost")`);
    await nothingEnglish(page, "without a connection");
    await board("start");
    return page;
  };

  return {
    "language: the whole page is Ukrainian, with its plural forms, and the texts of the asks stay": inLanguage("uk"),
    "language: the whole page is Russian, with its plural forms, and the texts of the asks stay": inLanguage("ru"),

    async "language: English is the default, also in the frame of a template"() {
      await fresh({});
      await push("one", { template: "table", data: { head: ["", "Weeks"], rows: [["Keep", 1], ["Remove", 0]], options: ["a", "b"] } });
      const page = await openTab();
      await page.load();
      await page.until("the template runs", `document.querySelectorAll("#list .item").length === 1 && ${cardOf("one")}.stage?.ready === true`);
      const frame = await browser.frameIn(page, "one");
      assert.deepEqual(await page.get(`[document.documentElement.lang, ${COUNT}, ${SEND}]`), ["en", "1 ask waits for you", "Send"]);
      await frame.until("it is drawn", `document.body.innerText.includes("Recommended")`);
      assert.equal(await frame.get("document.documentElement.lang"), "en");
      return page;
    },

    async "language: what we say of a broken template is the owner's language, and the agent reads English"() {
      // The first line of a template can go by the language already.
      const speaks = `<title>For a check</title><script type="application/json" id="example">{}</script><p id="n"></p><script>
        document.querySelector("#n").textContent = (1234.5).toLocaleString(document.documentElement.lang); addEventListener("click", () => dispatchEvent(new ErrorEvent("error", { message: "Script error." })));</script>`;
      await fresh({ language: "uk", templates: { speaks } });
      await push("one", ask({ template: "speaks", data: {} }));
      const page = await openTab();
      await page.load();
      await page.until("the template runs", `document.querySelectorAll("#list .item").length === 1 && ${cardOf("one")}.stage?.ready === true`);
      const frame = await browser.frameIn(page, "one");
      assert.match(await frame.get(`document.querySelector("#n").textContent`), /^1\s234,5$/);
      let told;
      await page.intercept("*/problem", (request) => ((told = request.postData), null));
      // As WebKit tells of an error in there.
      await frame.get(`document.body.click()`);
      await page.until("the owner reads it", `document.body.innerText.includes("цей браузер не каже, яка саме")`);
      await nothingEnglish(page, "an error without a name");
      assert.match(told, /keeps to itself/);
      return page;
    },

    async "language: a template that names its own keeps it"() {
      const its = `<html lang="de"><title>For a check</title><script type="application/json" id="example">{}</script><p>Hallo</p><script>window.first = document.documentElement.lang</script>`;
      await fresh({ templates: { its } });
      await push("one", { template: "its", data: {} });
      const page = await openTab();
      await page.load();
      await page.until("the template runs", `document.querySelectorAll("#list .item").length === 1 && ${cardOf("one")}.stage?.ready === true`);
      assert.equal(await (await browser.frameIn(page, "one")).get("[first, document.documentElement.lang].join()"), "de,de");
      return page;
    },
  };
}
