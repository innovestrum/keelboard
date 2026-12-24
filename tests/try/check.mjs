// Plays the owner and the agent in the files of `template try`: node check.mjs <seats> <throws> <refused>.

import assert from "node:assert/strict";
import { pathToFileURL } from "node:url";
import { Browser, until } from "../page/browser.mjs";

const [seats, throws, refused] = process.argv.slice(2).map((path) => pathToFileURL(path).href);
const browser = await Browser.start();

/** Runs `expression` in the template. Its frame is a process of its own or not, as Chrome likes. */
async function inFrame(page, expression) {
  const { targetInfos } = await browser.send("Target.getTargets");
  const own = targetInfos.find(({ type, browserContextId }) => type === "iframe" && browserContextId === page.browserContextId);
  if (own) {
    const { sessionId } = await browser.send("Target.attachToTarget", { targetId: own.targetId, flatten: true });
    const { result } = await browser.send("Runtime.evaluate", { expression, returnByValue: true }, sessionId);
    await browser.send("Target.detachFromTarget", { sessionId });
    return result.value;
  }
  const { frameTree } = await page.send("Page.getFrameTree");
  const { executionContextId: contextId } = await page.send("Page.createIsolatedWorld", { frameId: frameTree.childFrames[0].frame.id });
  return (await page.send("Runtime.evaluate", { expression, contextId, returnByValue: true })).result.value;
}

/** A press of the mouse: only that counts as the owner's in a template. */
async function click(page, element) {
  await inFrame(page, `${element}.scrollIntoView({ block: "center" })`);
  // A frame that has just moved lets no press through yet.
  await new Promise((done) => setTimeout(done, 300));
  const inner = await inFrame(page, `(({ x, y, width, height }) => [x + width / 2, y + height / 2])(${element}.getBoundingClientRect())`);
  const outer = await page.get(`(({ x, y }) => [x, y])(frame.getBoundingClientRect())`);
  const at = { x: outer[0] + inner[0], y: outer[1] + inner[1], button: "left", clickCount: 1 };
  for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, ...at });
}

const press = (page, text) => page.get(`[...document.querySelectorAll("#bar button")].find((one) => one.textContent.startsWith(${JSON.stringify(text)})).click()`);
const text = (page, id) => page.get(`document.getElementById("${id}").textContent`);
const sent = async (page) => JSON.parse(await text(page, "sent"));
const told = (page) => page.get(`[...document.querySelectorAll("#told li")].map((line) => line.textContent)`);
const box = (row) => `document.querySelector('[aria-label="${row} on sale"]')`;
const boxes = (page) => inFrame(page, `[...document.querySelectorAll("input")].map((one) => one.checked)`);

async function open(url, phone) {
  const page = await browser.open(url);
  const screen = phone ? { width: 375, height: 760 } : { width: 1100, height: 900 };
  await page.send("Emulation.setDeviceMetricsOverride", { ...screen, deviceScaleFactor: 1, mobile: phone });
  await page.load();
  return page;
}

/** Nothing leaves the file. */
function assertAlone(page) {
  assert.deepEqual(page.requests.map(({ url }) => url).filter((url) => !/^(file|blob|data|about):/.test(url)), []);
}

async function round(phone) {
  const page = await open(seats, phone);
  await page.until("the template is drawn", `isReady && frame.offsetHeight > 200`);
  assert.equal(await text(page, "state"), "Nothing is marked yet");
  assert.ok(await page.get(`document.documentElement.scrollWidth <= innerWidth`), "it is wider than the screen");
  await until("its picture is there", () => inFrame(page, `document.querySelector("kb-media img")?.naturalWidth > 0`));

  assert.equal(await inFrame(page, `document.documentElement.classList.contains("kb-keys")`), true, "the numbers of kb-key don't show");

  // The owner marks in the template and chooses outside it.
  await click(page, box("Row 1"));
  await page.until("the words are there", `document.getElementById("sent").textContent.includes("Row 1")`);
  await click(page, box("Row 3"));
  await page.until("both are", `document.getElementById("sent").textContent.includes("Row 3")`);
  await press(page, "b: Wait");
  const marked = await sent(page);
  assert.deepEqual([marked.kind, marked.choice, marked.label], ["choice_with_note", "b", "Wait a week"]);
  assert.deepEqual(marked.data.off.map(({ id }) => id), ["r1", "r3"]);

  // Opened again, it draws what was marked.
  await press(page, "Open the ask again");
  await page.until("it is drawn again", `isReady`);
  assert.deepEqual(await boxes(page), [false, true, false]);
  assert.deepEqual(await sent(page), marked);

  // The agent's second ask: other texts, options and data. Nothing goes until the owner has checked it.
  await press(page, "The agent corrects");
  await page.until("the corrected one is drawn", `isReady`);
  assert.equal(await text(page, "title"), "Friday concert, new plan");
  assert.match(await text(page, "options"), /a: Open the sale nowc: Ask the hall first/);
  assert.match(await inFrame(page, `document.body.innerText`), /Small hall/);
  assert.deepEqual(await boxes(page), [true, false]);
  assert.match(await text(page, "state"), /^Can't be sent: the ask was corrected/);
  await press(page, "Checked");
  assert.match(await text(page, "state"), /^Would be sent/);
  // Option b is gone, and the choice with it.
  const checked = await sent(page);
  assert.deepEqual([checked.kind, checked.choice], ["own_words", undefined]);

  // Taken away outside, the marks go from the template too.
  await press(page, "Take the words");
  assert.equal(await text(page, "state"), "Nothing is marked yet");
  await until("the template shows it", async () => (await boxes(page)).every(Boolean));

  await click(page, `document.querySelector("kb-media img")`);
  await page.until("the picture has the full window", `stage.classList.contains("full")`);
  await page.get(`document.querySelector("#full button").click()`);
  assert.equal(await page.get(`stage.classList.contains("full")`), false);
  assert.deepEqual(await told(page), []);
  assert.deepEqual(page.problems, []);
  assertAlone(page);
  await page.close();
}

async function broken() {
  const page = await open(throws, false);
  await page.until("it says so", `!document.getElementById("failed").hidden`);
  // The line of the file as the agent wrote it.
  assert.match(await text(page, "failed"), /^Error in line 5: .*nothere is not defined/);
  await page.close();
}

async function denied() {
  const page = await open(refused, false);
  await page.until("all of it is told", `document.querySelectorAll("#told li").length >= 4`);
  const lines = (await told(page)).join("\n");
  assert.match(lines, /nothing comes from the internet/);
  assert.match(lines, /word/);
  assert.match(lines, /click/);
  assert.equal(await text(page, "state"), "Nothing is marked yet");
  assertAlone(page);
  await page.close();
}

try {
  await Promise.all([round(false), round(true), broken(), denied()]);
} finally {
  await browser.stop();
}
