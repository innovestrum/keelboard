"use strict";

// What the template of an ask adds to the owner's answer (ADR-0017): words for the owner and data for the
// agent, which belong together. It comes out of a frame, so all of it is checked here, and the owner sees all
// of it before it goes. The page calls it `extra`: `{ words, data, wordsFor, madeFor, template }`, or null.

/** What the board takes; `the_page_knows_the_limits_of_an_answer` in src/page.rs holds them together. */
const MOST = { words: 4_000, data: 16_384 };
/** Below what the board can read, with room for what is around it. */
const DEEPEST = 64;
/** An emoji, which may need such letters, or a letter that can't be seen or turns the line around. */
const UNSEEN = /\p{RGI_Emoji}|([[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Default_Ignorable_Code_Point}]--[\n\t]])/gv;

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const charactersIn = (text) => [...text].length;
const bytesIn = (data) => new TextEncoder().encode(JSON.stringify(data)).length;
const kilobytes = (bytes) => (bytes / 1_024).toLocaleString(LOCALE, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const sizeWords = (bytes) => (bytes < 1_024 ? t("size.bytes", { n: bytes }) : t("size.kilobytes", { size: kilobytes(bytes) }));
const thousands = (many) => many.toLocaleString(LOCALE);

/** The one that an answer has, or that a page has sent. */
function extraOf({ words = "", data = null, wordsFor = null, madeFor = null, askVersion, template = null }) {
  const some = isObject(data) && Object.keys(data).length > 0;
  if (!words && !some) return null;
  return { words, data: some ? data : null, wordsFor, madeFor: madeFor ?? askVersion, template: template?.name ?? null };
}

/** As a call to the board has it. Settling and reopening move the version of an answer past that of its ask. */
function sentAs(extra, { version, several }) {
  if (!extra) return {};
  const { words, data, wordsFor, madeFor, template } = extra;
  // Made when the ask still took one option, they go with any boxes.
  return { words, data, wordsFor: several ? null : wordsFor, madeFor: Math.min(madeFor, version), template: template && { name: template } };
}

/** The board gives the fields of `data` back in another order. */
function inOrder(value) {
  if (Array.isArray(value)) return value.map(inOrder);
  if (!isObject(value)) return value;
  return Object.fromEntries(Object.keys(value).sort().map((name) => [name, inOrder(value[name])]));
}

function sameExtra(a, b) {
  const seen = (extra) => extra && JSON.stringify([extra.words, extra.wordsFor, inOrder(extra.data)]);
  return seen(a) === seen(b);
}

/** Half an emoji is JSON that the board can't read, and it would spoil the call for every other answer. */
function storable(value, levels = DEEPEST) {
  if (typeof value === "string") return value.toWellFormed();
  if (value === null || typeof value !== "object") return value;
  if (!levels) throw new RangeError("nested too deep");
  if (Array.isArray(value)) return value.map((item) => storable(item, levels - 1));
  return Object.fromEntries(Object.entries(value).map(([name, item]) => [name.toWellFormed(), storable(item, levels - 1)]));
}

/**
 * What a frame has sent as an answer to `ask`: `{ choice, extra }` with the parts that it names, or null if it
 * is none.
 */
function partsOf(sent, ask) {
  const { words, data } = sent;
  // Where several can be chosen that is done beside the template: to "take everything back" isn't about the boxes.
  const choice = ask.several && sent.choice === null ? undefined : sent.choice;
  const parts = {};
  if (choice !== undefined) {
    if (choice !== null && (ask.several || labelOf(ask, choice) === null)) return null;
    parts.choice = choice;
  }
  if (words === undefined && data === undefined) return parts;
  if (typeof words !== "string" || !(data === null || isObject(data))) return null;
  try {
    const made = { words: words.toWellFormed().trim(), data: data && storable(JSON.parse(JSON.stringify(data))) };
    parts.extra = extraOf({ ...made, wordsFor: choice ?? null, madeFor: ask.version, template: { name: ask.template } });
    return parts;
  } catch {
    return null;
  }
}

/** `next` behind those that wait, without the ones of which nothing would be left. */
function withNext(waiting, { choice, words, data }) {
  const next = Object.fromEntries(Object.entries({ choice, words, data }).filter(([, part]) => part !== undefined));
  return [...waiting.filter((one) => !Object.keys(one).every((name) => name in next)), next];
}

/** By how much it is over what the board takes, or nothing. */
function overIn({ words, data }) {
  const [letters, bytes] = [charactersIn(words), data ? bytesIn(data) : 0];
  if (letters > MOST.words) return t("extra.longWords", { n: letters, count: thousands(letters), most: thousands(MOST.words) });
  return bytes > MOST.data ? t("extra.longData", { size: sizeWords(bytes), most: sizeWords(MOST.data) }) : "";
}

/**
 * The ask that a proposed template is shown with, and what stands in for the owner's card there: what is pressed in
 * the example shows in it, and is no answer.
 */
const exampleOf = (ask) => ({ ...ask, recommended: null, several: false, ...ask.proposes });
function ownerOfExample({ version }) {
  let held = { choice: null, extra: null };
  return {
    marks: () => ({ choice: held.choice, words: held.extra?.words ?? "", data: held.extra?.data ?? null, askVersion: version }),
    chosen: () => null,
    take: (parts) => (held = { ...held, ...parts }),
  };
}

// ---- on the screen ----

/** What can't be seen stands as its number: the agent gets it, so the owner has to know. */
const inSight = (text) => text.replace(UNSEEN, (found, unseen) => (unseen ? numbersOf(unseen) : found));
const numbersOf = (letter) => letter.split("").map((unit) => `\\u${unit.charCodeAt(0).toString(16).padStart(4, "0")}`).join("");

/** Data as it is. */
function dataView(title, data, open = false) {
  const text = inSight(JSON.stringify(data, null, 2));
  const heading = el("summary", { textContent: `${title}, ${sizeWords(bytesIn(data))}` });
  return el("details", { className: "raw", open }, heading, el("pre", { textContent: text }));
}

/** Data that no words stand for is open at once: the owner sees all that goes. */
function extraView({ words, data }) {
  return [
    words && el("p", { className: "words", textContent: inSight(words) }),
    data && dataView(t("extra.data"), data, !words),
  ].filter(Boolean);
}
