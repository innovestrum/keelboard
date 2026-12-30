"use strict";

// Stands in for the owner's page around one template, in the file that `keelboard manage-templates try` writes (ADR-0017).
// The template runs in the same sandboxed frame, behind the same script. What becomes of an answer follows
// src/page/card.js and src/page/made.js: words belong to an option, and what was made before a correction is old.

const { given, corrected, before, after } = JSON.parse(document.getElementById("trial").textContent);
const { ask, limits } = given;
const part = (id) => document.getElementById(id);
const stage = part("stage");

/** What the owner has marked, and for which version of the ask. */
let held = { choice: null, extra: null };
let made = { choice: ask.version, extra: ask.version };
let frame = null;
let isReady = false;
/** What the template knows of `held`. */
let seen = "";
let covers = [];

const labelOf = (key) => ask.options.find((option) => option.key === key)?.label ?? null;
const bytesIn = (data) => new TextEncoder().encode(JSON.stringify(data)).length;

// ---- the answer ----

function marks() {
  const { extra } = held;
  const choice = labelOf(held.choice) === null ? null : held.choice;
  return { choice, words: extra?.words ?? "", data: extra?.data ?? null, askVersion: extra ? made.extra : ask.version };
}

const isOld = () => (held.choice !== null && made.choice < ask.version) || (held.extra !== null && made.extra < ask.version);

function whyNot() {
  const { choice, extra } = held;
  if (extra) {
    const [letters, bytes] = [[...extra.words].length, extra.data ? bytesIn(extra.data) : 0];
    if (letters > limits.words) return `words has ${letters} characters, at most ${limits.words} go. Nothing is cut`;
    if (bytes > limits.data) return `data takes ${bytes} bytes, at most ${limits.data} go. Nothing is cut`;
    if (extra.wordsFor !== null && extra.wordsFor !== choice) return `the template made its words for option ${extra.wordsFor}, and ${choice === null ? "none" : choice} is chosen`;
  }
  return isOld() ? "the ask was corrected after this was marked, so the owner has to check it first" : "";
}

/** As the agent finds it in its inbox, with a line for each field. */
function answer() {
  const { choice, extra } = held;
  const kind = choice === null ? "own_words" : extra ? "choice_with_note" : "choice";
  const fields = { kind, ...(choice !== null && { choice, label: labelOf(choice) }), ...(extra?.words && { words: extra.words }), ...(extra?.data && { data: extra.data }) };
  return `{${Object.entries(fields).map(([name, value]) => `"${name}": ${JSON.stringify(value)}`).join(",\n ")}}`;
}

/** Out of the template: only the parts that it names. */
function take({ choice, words, data }) {
  if (choice !== undefined) {
    held.choice = choice;
    made.choice = ask.version;
  }
  if (words === undefined) return;
  const wasOld = held.extra !== null && made.extra < ask.version;
  const isSome = words !== "" || data !== null;
  held.extra = isSome ? { words, data, wordsFor: choice ?? null } : null;
  if (!wasOld || !isSome) made.extra = ask.version;
}

// ---- the frame ----

function tell(message) {
  frame.contentWindow.postMessage({ keelboard: 1, ...message }, "*");
}

function open() {
  close();
  frame?.remove();
  isReady = false;
  covers = [];
  seen = JSON.stringify(marks());
  part("failed").hidden = true;
  frame = document.createElement("iframe");
  frame.setAttribute("sandbox", "allow-scripts allow-forms");
  frame.title = "The template";
  frame.srcdoc = before + JSON.stringify({ ...given, marks: marks() }).replaceAll("<", "\\u003c") + after;
  stage.append(frame);
  draw();
}

/** The owner has changed something outside the template. */
function sync() {
  const now = JSON.stringify(marks());
  if (isReady && now !== seen) tell({ current: marks() });
  seen = now;
  draw();
}

function close() {
  if (!stage.classList.contains("full")) return;
  stage.classList.remove("full");
  tell({ full: false });
}

function say(text) {
  if ([...part("told").children].some((line) => line.textContent === text)) return;
  part("told").append(Object.assign(document.createElement("li"), { textContent: text }));
}

function broke(error, line) {
  const text = `Error${line > 0 ? ` in line ${line}` : ""}: ${error}`;
  say(text);
  if (isReady) return;
  frame.remove();
  part("failed").hidden = false;
  part("failed").textContent = `${text}. While it loads, an error ends the template: on the board a box like this stands in its place.`;
}

addEventListener("message", ({ source, data }) => {
  if (source !== frame.contentWindow || data?.keelboard !== 1) return;
  const { ready, height, error, blocked, refused, line, deaf, full } = data;
  if (ready) {
    isReady = true;
    // The numbers of `kb-key` show, as for an owner with a keyboard.
    tell({ keys: true });
    sync();
  }
  if (Array.isArray(data.covers)) covers = data.covers;
  if (height > 0) frame.style.height = `${height}px`;
  if (error) broke(error, line);
  if (blocked) say(`Refused: it wanted ${blocked}, and nothing comes from the internet`);
  if (refused) say(`Refused: ${refused}`);
  if (full) stage.classList.add("full");
  if (full) tell({ full: true });
  if (full === false) close();
  if (data.answer) {
    take(data.answer);
    seen = JSON.stringify(marks());
  }
  if (deaf) {
    say("It has no ask.onchange, so it was loaded anew to show the change, as on the board");
    open();
  }
  draw();
});

// ---- the bar ----

function button(text, press, isOn = null) {
  const node = Object.assign(document.createElement("button"), { type: "button", textContent: text });
  if (isOn !== null) node.setAttribute("aria-pressed", isOn);
  node.addEventListener("click", press);
  return node;
}

/** Made anew only when they differ: the one that was pressed keeps the focus. */
function fill(id, wanted) {
  const shown = JSON.stringify(wanted.map(([text, , isOn]) => [text, isOn]));
  if (part(id).dataset.shown === shown) return;
  part(id).dataset.shown = shown;
  const focused = [...part(id).children].indexOf(document.activeElement);
  part(id).replaceChildren(...wanted.map((one) => button(...one)));
  if (focused >= 0) part(id).children[Math.min(focused, wanted.length - 1)]?.focus();
}

function choose(choice) {
  held.choice = choice;
  made.choice = ask.version;
  sync();
}

function dropWords() {
  held.extra = null;
  made.extra = ask.version;
  sync();
}

function check() {
  if (labelOf(held.choice) === null) held.choice = null;
  made = { choice: ask.version, extra: ask.version };
  sync();
}

/** The second ask of the file takes the place of the first. Without one the text stays, and only the version moves. */
function correct() {
  const version = ask.version + 1;
  if (corrected) {
    for (const name of Object.keys(ask)) delete ask[name];
    Object.assign(ask, corrected);
  }
  ask.version = version;
  open();
}

function draw() {
  part("title").textContent = ask.title ?? "";
  part("question").textContent = ask.question ?? "";
  const isSome = held.choice !== null || held.extra !== null;
  const why = isSome ? whyNot() : "";
  fill("options", ask.options.map(({ key, label }) => [`${key}: ${label}`, () => choose(held.choice === key ? null : key), held.choice === key]));
  fill("acts", [
    ...(held.extra ? [["Take the words and data away", dropWords]] : []),
    ...(isOld() ? [["Checked, keep it", check]] : []),
    ["Open the ask again", open],
    ["The agent corrects the ask", correct],
    ["Phone width", () => (stage.classList.toggle("phone"), draw()), stage.classList.contains("phone")],
  ]);
  part("state").textContent = why ? `Can't be sent: ${why}` : isSome ? "Would be sent, as the agent gets it:" : "Nothing is marked yet";
  part("state").classList.toggle("wrong", why !== "");
  part("sent").textContent = isSome ? answer() : "";
  const all = ask.options.length > 0 && ask.options.every(({ key }) => covers.includes(key));
  const notes = [
    `The ask is at version ${ask.version}.`,
    held.extra?.data && `data takes ${bytesIn(held.extra.data)} of ${limits.data} bytes.`,
    all && "All options can be chosen in the template, so the page folds its own list.",
  ];
  part("note").textContent = notes.filter(Boolean).join(" ");
}

part("full").firstElementChild.textContent = "The full window";
part("full").lastElementChild.addEventListener("click", close);
addEventListener("keydown", ({ key }) => key === "Escape" && close());
open();
