// The page at the home door (ADR-0019): no key, no form, and what tries to get in from elsewhere in the same
// browser.

import assert from "node:assert/strict";
import { until } from "./browser.mjs";
import { HTTPS_NAME } from "./https.mjs";

const T1 = "2026-12-21T09:00:00Z";
const isShown = (id) => `Boolean(document.getElementById("${id}").offsetParent)`;
const said = (id) => `document.getElementById("${id}").innerText`;

/** What a website tries, each as a promise of something that it could read. `at` is the board, `blob` a file on it. */
const TRIES = {
  "reading the asks": `fetch(at + "/api/board").then((r) => r.text())`,
  "reading them without a check": `fetch(at + "/api/board", { mode: "no-cors" }).then((r) => r.text())`,
  "a picture": `new Promise((done) => { const img = new Image(); img.onload = () => done("a picture"); img.onerror = () => done(""); img.src = at + blob; })`,
  "the asks as a script": `new Promise((done) => { const s = document.createElement("script"); s.onload = () => done("ran"); s.onerror = () => done(""); s.src = at + "/api/board"; document.head.append(s); })`,
  "an answer": `fetch(at + "/api/asks/one/answer", { method: "POST", headers: { "Content-Type": "application/json" }, body: answer }).then((r) => r.text())`,
  "an answer without asking for leave": `fetch(at + "/api/asks/one/answer", { method: "POST", mode: "no-cors", body: answer }).then((r) => r.text())`,
  "an answer on the way out": `Promise.resolve(navigator.sendBeacon(at + "/api/asks/one/answer", new Blob([answer], { type: "text/plain" }))).then(() => "")`,
  "an answer from a form": `(() => {
    const form = Object.assign(document.createElement("form"), { method: "post", enctype: "text/plain", action: at + "/api/asks/one/answer", target: "hidden" });
    form.append(Object.assign(document.createElement("input"), { name: answer.slice(0, -1) + ',"x":"', value: '"}' }));
    document.body.append(Object.assign(document.createElement("iframe"), { name: "hidden" }), form);
    form.submit();
    return Promise.resolve("");
  })()`,
  "an ask as an agent": `fetch(at + "/api/agent/mine", { headers: { Authorization: "Role engineering" } }).then((r) => r.text())`,
  "a socket": `new Promise((done) => { const s = new WebSocket(at.replace("http", "ws") + "/api/board"); s.onopen = () => done("open"); s.onerror = () => done(""); })`,
};

export function homeChecks({ board, browser, push, fresh, card, text, thief, answerTo, seconds, press }) {
  /** A tab as a browser opens it that has never signed in, with the ask "one". */
  async function atHome(home) {
    const base = await fresh({ home });
    await push("one");
    const page = await browser.open(base);
    // Whether the form was there for a moment.
    await page.before(`window.forms = 0; new MutationObserver(() => {
      if (document.getElementById("door")?.offsetParent) forms++;
    }).observe(document, { subtree: true, childList: true, attributes: true })`);
    await page.load();
    await page.until("the ask shows", card("one"));
    return page;
  }

  /** Another browser signs in at the outside door. */
  async function enterOutside() {
    const headers = { "Content-Type": "application/json" };
    const body = JSON.stringify({ key: await board("key") });
    const reply = await fetch(`${await board("outside")}/api/sign-in`, { method: "POST", headers, body });
    assert.equal(reply.status, 200);
  }

  return {
    async "at home the asks are there at once, with no form and no word of a sign-in"() {
      const page = await atHome("alone");
      assert.equal(await page.get("forms"), 0, "the form flashed up");
      assert.equal(await page.get(isShown("session")), false, "it speaks of a sign-in");
      assert.equal(await page.get(`document.getElementById("rail").getBoundingClientRect().bottom === innerHeight`), true, "the list ends above the bottom");
      assert.equal(await page.get("Object.keys(localStorage).filter((key) => key.includes('sign-in')).length"), 0);
      assert.equal(page.requests.filter(({ url }) => url.includes("sign-in")).length, 0);
      await page.get(`${card("one")}.querySelector("input").click()`);
      await press(page, "send-all");
      await until("the answer is there", async () => (await answerTo("one"))?.auth === "local");
      // It goes on by itself, also after a restart of the board.
      await board("stop");
      await board("start");
      await push("two");
      await page.until("a new ask comes in", card("two"));
      assert.equal(await page.get("forms"), 0);
      return page;
    },

    async "each answer says when, from where and how it came, and one of a program's stands out"() {
      const page = await atHome("beside");
      for (const id of ["two", "three", "four"]) await push(id);
      const answer = async (id, address, headers, choice = "a", note = "") => {
        const body = JSON.stringify({ choice, note, for: T1, askVersion: 1 });
        const sent = { "Content-Type": "application/json", ...headers };
        const reply = await fetch(`${address}/api/asks/${id}/answer`, { method: "POST", headers: sent, body });
        assert.equal(reply.status, 200, await reply.text());
      };
      const [home, outside] = [page.url, await board("outside")].map((address) => new URL(address).origin);
      await answer("two", home, {});
      const iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) Version/26.1 Safari/604.1";
      const signIn = `Bearer ${await board("signed-in")}`;
      const asOwnerOutside = (id) => answer(id, outside, { Authorization: signIn, "Keelboard-Page": "1", "User-Agent": iphone });
      await asOwnerOutside("three");
      // As a page of an older build, which doesn't say that it is the page.
      await answer("four", home, { Origin: home });

      // While it can still be changed, the ask itself warns of a program's answer.
      await page.until("the list marks it", `${text("two")}?.includes("Answered by a program")`);
      await page.get(`[...document.querySelectorAll("#list button")].find((b) => b.innerText.includes("Title two")).click()`);
      assert.match(await page.get(text("two")), /Answered just now by a program, not on the board's page\. Is it yours\?/);
      for (const id of ["three", "four"]) assert.doesNotMatch(await page.get(text(id)), /program/, id);
      await answer("two", home, {}, "later");
      await page.until("the new one is there", `document.querySelector("#list").innerText.includes("Put off by a program")`);
      assert.match(await page.get(text("two")), /Put off just now by a program, not on the board's page\./, "putting off is an answer too");
      // With a note there is something to confirm.
      await answer("two", home, {}, "later", "next week");
      await page.until("the note is there", `${text("two")}.includes("This is my answer")`);
      assert.match(await page.get(text("two")), /Put off just now by a program/);
      await answer("two", home, {});
      // One press makes it the owner's own.
      await answer("three", home, {});
      await page.until("another one is marked", `${text("three")}.includes("Answered by a program")`);
      await page.get(`[...document.querySelectorAll("#list button")].find((b) => b.innerText.includes("Title three")).click()`);
      await page.get(`[...${card("three")}.querySelectorAll("button")].find((b) => b.innerText === "This is my answer").click()`);
      await press(page, "send-all");
      await until("it is confirmed", async () => (await answerTo("three")).via.kind === "page");
      await page.until("the mark is gone", `!${text("three")}.includes("program")`);
      await asOwnerOutside("three");

      await page.get(`[...document.querySelectorAll("#list button")].find((b) => b.innerText.includes("Title one")).click()`);
      await page.get(`${card("one")}.querySelector("input").click()`);
      await press(page, "send-all");
      await until("the answer is there", async () => Boolean(await answerTo("one")));
      const { via } = await answerTo("one");
      assert.equal(via.kind, "page");
      assert.match(via.browser, /^(Headless )?Chrome, (Mac|Linux)$/);

      for (const id of ["one", "two", "three", "four"]) await board("settle", { id });
      await page.until("all have ended", `${said("archive-count")} === "4"`);
      await press(page, "archive-link");
      const line = (id) => page.get(`[...document.querySelectorAll("#archive-rows tr")].find((r) => r.innerText.includes("Title ${id}")).querySelector(".trace").innerText`);
      const today = String.raw`today, \d\d:\d\d · `;
      const want = {
        one: `${today}on the board's computer · the page in ${via.browser}`,
        two: `${today}on the board's computer · a program, not the board's page`,
        three: `${today}from outside, with your key · the page in Safari, iPhone`,
        four: `${today}where from and how isn't known`,
      };
      for (const [id, words] of Object.entries(want)) assert.match(await line(id), new RegExp(`^${words}$`), id);
      assert.equal(await page.get(`document.querySelectorAll("#archive-rows .direct").length`), 1);
      for (const [id, words] of Object.entries(want)) {
        await page.get(`location.hash = "#archive/${id}"`);
        await page.until(`${id} is shown`, `document.getElementById("archive-title").textContent.includes("Title ${id}")`);
        assert.match(await page.get(`document.querySelector("#archive-entry .trace").innerText`), new RegExp(`^Received: ${words}$`), id);
      }
      return page;
    },

    async "beside an outside door, home tells of new sign-ins there and how to add a device"() {
      const page = await atHome("beside");
      await page.until("the foot shows", isShown("session"));
      assert.equal(await page.get(said("signed-in")), "1 browser is signed in at the outside door, just now");
      assert.equal(await page.get(isShown("sign-out")), false);
      assert.equal(await page.get(isShown("news")), false, "it tells of what was there before");
      await press(page, "add-device");
      assert.match(await page.get(said("device-state")), /^Other devices come in at the outside door/);
      for (const id of ["device-new", "device-copy", "device-live"]) assert.equal(await page.get(isShown(id)), false, id);
      await press(page, "device-close");

      await enterOutside();
      await page.until("the notice is there", isShown("news"));
      assert.match(await page.get(said("news")), /with docker exec -it keelboard keelboard owner-key\./);
      await press(page, "news-seen");
      await page.until("it is seen", `!${isShown("news")}`);
      await page.reload();
      await page.until("the ask shows", card("one"));
      await page.until("the foot shows", isShown("session"));
      assert.equal(await page.get(isShown("news")), false, "it is told twice");

      await enterOutside();
      await page.until("the next one is told", isShown("news"));
      await press(page, "news-sign-out");
      await page.until("nobody is left", `${said("signed-in")} === "No browser is signed in at the outside door"`);
      assert.equal(await page.get(isShown("news")), false, "it goes on telling of one that is out");
      assert.equal(await page.get(card("one") + ".querySelectorAll('input').length > 0"), true, "home is out too");
      assert.equal(page.requests.filter(({ url }) => /device-code|seen/.test(url)).length, 0);
      return page;
    },

    async "a website in the owner's browser gets nothing from home, by any way it has"() {
      const base = await fresh({ home: "alone" });
      const blob = await board("blob", { type: "image/gif", bytes: [...Buffer.from("R0lGODlhAQABAAAAACwAAAAAAQABAAA=", "base64")] });
      await push("one", { files: [{ name: "Before", url: blob }] });
      const answer = JSON.stringify({ choice: "a", for: T1, askVersion: 1 });
      // Another port of the same address, and another site.
      for (const from of [thief.address, thief.address.replace("127.0.0.1", "localhost")]) {
        const site = await browser.open(from);
        await site.send("Page.navigate", { url: from });
        await site.until("the website is there", `document.title === "Another service"`);
        for (const [what, source] of Object.entries(TRIES)) {
          const given = `const at = ${JSON.stringify(base)}, blob = ${JSON.stringify(blob)}, answer = ${JSON.stringify(answer)};`;
          const expression = `(async () => { ${given} try { return await ${source}; } catch { return ""; } })()`;
          const { result } = await site.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
          assert.equal(result.value, "", `${what}, from ${from}`);
        }
        await seconds(0.3);
        assert.equal(await answerTo("one"), null, `it answered, from ${from}`);
        await site.close();
      }
      // Its own name, pointed at this computer. The outside door knows this one.
      const rebound = await browser.open(base.replace("127.0.0.1", HTTPS_NAME));
      await rebound.send("Page.navigate", { url: rebound.url });
      await rebound.until("the board refuses", `document.body.innerText.startsWith("host not allowed")`);
      await rebound.close();
      // The same picture, where it belongs: the checks above can fail.
      const page = await browser.open(base);
      await page.load();
      await page.until("the ask shows", card("one"));
      const { result } = await page.send("Runtime.evaluate", { expression: `fetch(${JSON.stringify(blob)}).then((r) => r.status)`, awaitPromise: true });
      assert.equal(result.value, 200);
      return page;
    },
  };
}
