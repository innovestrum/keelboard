"use strict";

// Stands before the template of an ask in its frame (ADR-0017): gives it `ask`, and talks to the owner's page.
// The template could say all of this as well, so the page checks each word of it. What is left over at the end
// is for parts.js, which comes behind it.

const frame = (() => {
  const NOT_NOW = "it counts only while the owner clicks or types in the template, so nothing was prepared";
  /** For the agent. WebKit keeps the text of an error in such a frame to itself. */
  const MUTE = "an error that the owner's browser keeps to itself. Chrome would name it";
  /** Below what the board can read, with room for what is around it. */
  const DEEPEST = 64;
  const TOLD_EVERY = 1_000;
  /** As the page has it: so long after a press another option can still be chosen. */
  const PRESS_LASTS = 30_000;

  const source = document.getElementById("keelboard-given");
  const { ask: given, files, kinds, limits, tooNew, carried = {}, marks, language, lang, words } = JSON.parse(source.textContent);
  const { t } = speaker(language, words);
  document.documentElement.lang = lang;
  /** Lines above the template: an error names the one in the author's own file. */
  const ours = Number(source.dataset.lines);
  source.remove();

  /** A template may have a `parent` of its own. */
  const page = window.parent;
  /** What the parts need of this. They set the last four, for what the page says: `current` has changed, the
   *  full window is there or gone, the page has its keys on or off, and which one the owner has pressed there. */
  const parts = { ask: given, kinds, t, marked: null, full: null, keys: null, key: null };
  /** With each message Chrome says whether there was a press in here, which the template can't make up. */
  const tell = (message) => page.postMessage({ keelboard: 1, ...message }, { targetOrigin: "*", includeUserActivation: true });
  parts.tell = tell;
  /** What has a closed shadow root: from outside nobody can tell a field in there, so it keeps its keys. */
  parts.closed = new WeakSet();
  const attach = Element.prototype.attachShadow;
  Element.prototype.attachShadow = function attachShadow(how) {
    const root = attach.call(this, how);
    if (root.mode === "closed") parts.closed.add(this);
    return root;
  };
  /** Files that came in this document: that is how `keelboard manage-templates try` works without a board. */
  const unpacked = Object.entries(carried).map(([id, { type, base64 }]) => {
    const bytes = Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0));
    return [id, new Blob([bytes], { type })];
  });
  /** And those that the page has fetched, where the browser lets this frame fetch nothing (gate.js). */
  const { keelboardFiles: handed } = window;
  delete window.keelboardFiles;
  const own = [...unpacked, ...Object.entries(handed ?? {})].map(([id, file]) => [files + id, URL.createObjectURL(file)]);
  /** The board keeps a file under one address, and the one here goes with this frame. */
  const outside = (data) => {
    const text = own.reduce((text, [kept, here]) => text.replaceAll(here, kept), JSON.stringify(data));
    return JSON.parse(text.replaceAll(files, "/_blob/"));
  };
  const inside = (data) => {
    const text = JSON.stringify(data).replaceAll(/"\/_blob\/([0-9a-f]{32})"/g, `"${files}$1"`);
    return JSON.parse(own.reduce((text, [kept, here]) => text.replaceAll(`"${kept}"`, `"${here}"`), text));
  };
  given.data = inside(given.data);
  for (const [kept, here] of own) kinds[here] = kinds[kept];

  // ---- what the owner has marked ----

  const current = marks ?? JSON.parse(decodeURIComponent(location.hash.slice(1)));
  current.data = inside(current.data);
  /** The page has changed `current`, and the template is hearing of it. */
  let changing = false;
  /** The last sign of the owner in here, and whether a finger or a button is still down. */
  let touched = -Infinity;
  let down = false;
  /** Prepared by a finger before the page could see that the owner is in here. */
  let held = [];

  /** What is wrong with what the template gave to `answer`, or nothing. */
  function wrongIn(part) {
    if (part === null) return "";
    if (typeof part !== "object" || Array.isArray(part)) return "it takes {choice, words, data}, or null";
    const odd = Object.keys(part).filter((name) => !["choice", "words", "data"].includes(name));
    if (odd.length) return `it knows choice, words and data, not ${odd.join(", ")}`;
    const { choice, words, data } = part;
    if (choice != null && !given.options.some(({ key }) => key === choice)) return `the ask has no option ${JSON.stringify(choice)}`;
    if (words != null && typeof words !== "string") return "words has to be a text";
    if (data != null && (typeof data !== "object" || Array.isArray(data))) return "data has to be an object";
    return "";
  }

  /** As it can be stored: a date becomes text, and what JSON doesn't know goes. */
  function asJson(data) {
    const plain = JSON.parse(JSON.stringify(data));
    if (deeper(plain, DEEPEST)) throw new Error(`it is nested more than ${DEEPEST} levels deep`);
    return Object.keys(plain).length ? plain : null;
  }

  const deeper = (value, levels) =>
    value !== null && typeof value === "object" && (levels === 0 || Object.values(value).some((item) => deeper(item, levels - 1)));

  /** Prepares the answer. The owner sees it in the card, and only the page's own button sends it. */
  function answer(part) {
    const wrong = wrongIn(part);
    if (wrong) return refuse(`${wrong}. Nothing was prepared`, true);
    const next = {};
    if (part === null || part.choice !== undefined) next.choice = part?.choice ?? null;
    if (part === null || part.words !== undefined || part.data !== undefined) {
      next.words = outside(part?.words ?? "").trim();
      try {
        next.data = part?.data ? asJson(part.data) : null;
      } catch (cause) {
        return refuse(`data can't be made JSON: ${cause.message}. Nothing was prepared`, true);
      }
    }
    const quiet = performance.now() - touched;
    const here = document.hasFocus() || quiet < 1_000;
    // The focus stays when the owner goes away, so an option takes a press as well.
    const chooses = "choice" in next && next.choice !== current.choice;
    if (changing || !here || (chooses && quiet > PRESS_LASTS)) return refuse(NOT_NOW, false);
    take(next);
    const over = tooMuch(next);
    return over ? refuse(`${over}. The owner can't send it like this`, false) : { ok: true };
  }

  function take(next) {
    // What stands on marks for an older ask stays old until the owner has checked it.
    if ("words" in next && !next.words && !next.data) current.askVersion = given.version;
    Object.assign(current, next);
    parts.marked?.();
    const sent = { ...next, ...(next.data && { data: outside(next.data) }) };
    if (document.hasFocus()) {
      tell({ answer: sent });
      return;
    }
    // Each by itself, without the ones of which nothing would be left: words stay with the option they came with.
    held = [...held.filter((one) => !Object.keys(one).every((name) => name in sent)), sent];
    setTimeout(flush, 60);
  }

  function tooMuch({ words = "", data }) {
    const letters = [...words].length;
    const bytes = data ? new TextEncoder().encode(JSON.stringify(outside(data))).length : 0;
    if (letters > limits.words) return `words has ${letters} characters, at most ${limits.words} go`;
    return bytes > limits.data ? `data takes ${bytes} bytes as JSON, at most ${limits.data} go` : "";
  }

  /** `lost`: the owner has marked something, and it isn't in the answer. */
  function refuse(problem, lost) {
    console.error(`ask.answer: ${problem}`);
    tell({ refused: `ask.answer: ${problem}`, lost });
    return { ok: false, problem };
  }

  function flush() {
    if (down) return;
    for (const one of held) tell({ answer: one });
    held = [];
  }

  /** What our own templates say around an ask's texts, in the language of the owner's page. */
  const labels = {
    recommended: t("frame.recommended"),
    before: t("frame.before"),
    after: t("frame.after"),
    added: (caption) => (caption ? t("frame.newCaption", { caption }) : t("frame.new")),
    files: (n) => t("frame.files", { n }),
    all: t("frame.all"),
    enlarge: (caption) => t("frame.enlarge", { caption: caption || t("frame.picture") }),
    enlarged: (caption, n, all) => t("frame.enlarged", { caption: caption || t("frame.picture"), n, all }),
  };

  window.ask = Object.assign(given, { current, answer, labels, onchange: null });
  /** The options that can be chosen in here. With all of them the page folds its own list. May be left out. */
  Object.defineProperty(given, "covers", { set: (keys) => tell({ covers: keys }) });

  /** The owner has chosen, removed or brought something back on the page. */
  function change(next) {
    const marks = ({ words, data }) => JSON.stringify([words, data]);
    const moved = marks(next) !== marks(current);
    if (!moved && next.choice === current.choice && next.askVersion === current.askVersion) return;
    Object.assign(current, next);
    parts.marked?.();
    if (!given.onchange) {
      // It would go on showing what no longer counts. Loaded anew, it starts from what does.
      if (moved) tell({ deaf: true });
      return;
    }
    changing = true;
    try {
      given.onchange();
    } finally {
      changing = false;
    }
  }

  addEventListener("message", ({ source: from, data }) => {
    if (from !== page || data?.keelboard !== 1) return;
    if (data.ping) tell({ pong: data.ping });
    if (typeof data.full === "boolean") parts.full?.(data.full, data.onPage);
    if (typeof data.keys === "boolean") parts.keys?.(data.keys, data.askKeys, data.numbers);
    if (typeof data.key === "string") parts.key?.(data.key);
    if (Array.isArray(data.places)) offer(data);
    if (data.current) change({ ...data.current, data: inside(data.current.data) });
  });

  /**
   * For our gallery: where it can stand, how wide and how high each place is, and what it took before in a window of
   * this size. `take` says which one it takes now.
   */
  function offer({ places, kept }) {
    const take = (layout) => tell({ layout, height: heightNow() });
    const send = () => dispatchEvent(new CustomEvent("kb-places", { detail: { places, kept, take } }));
    // Its script may not have been read yet.
    if (document.readyState === "loading") addEventListener("DOMContentLoaded", send, { once: true });
    else send();
  }

  // ---- the owner in here ----

  let told = -Infinity;
  /** What a browser takes for a press. The page goes by it only for our gallery of an ask's files. */
  const PRESSES = ["pointerdown", "pointerup", "touchend", "keydown"];
  function isHere(sign) {
    const pressed = PRESSES.includes(sign);
    if (!pressed && performance.now() - told < TOLD_EVERY) return;
    told = performance.now();
    tell({ here: true, pressed });
  }
  for (const sign of [...PRESSES, "pointermove", "touchmove", "wheel", "input", "click"]) {
    addEventListener(sign, ({ isTrusted }) => {
      if (!isTrusted) return;
      if (!["pointermove", "wheel"].includes(sign)) touched = performance.now();
      isHere(sign);
    }, { capture: true, passive: true });
  }
  addEventListener("pointerdown", () => (down = true), true);
  for (const end of ["pointerup", "pointercancel", "touchend"]) {
    addEventListener(end, ({ isTrusted }) => {
      down = false;
      // The end of a swipe is no press, and with it the page would take the focus back.
      if (isTrusted && !document.hasFocus() && navigator.userActivation.isActive) focus();
      setTimeout(flush, 60);
    }, true);
  }
  // It reaches the frame a moment after the press that brings it.
  addEventListener("focus", ({ target }) => {
    if (target === window) flush();
  });
  // By keyboard only: a click must not move what is under it. The page scrolls, not the frame.
  addEventListener("focusin", ({ target }) => {
    if (!target.matches(":focus-visible")) return;
    const { top, bottom } = target.getBoundingClientRect();
    tell({ show: [top, bottom] });
  });

  // ---- height and errors ----

  // One that changes a size makes a browser report "ResizeObserver loop", which harms nothing, and WebKit doesn't
  // say that it is only this. A frame later there is no loop.
  window.ResizeObserver = class extends ResizeObserver {
    constructor(callback) {
      super((...seen) => requestAnimationFrame(() => callback(...seen)));
    }
  };
  let ready = false;
  const lineOf = (number) => (number > ours ? number - ours : 0);
  /** The last name is for a document that was written (gate.js). */
  const lineIn = (stack) => lineOf(Number(/(?:\/_frame\/|about:srcdoc|<anonymous>)[^\s)]*?:(\d+):\d+/.exec(stack ?? "")?.[1]));
  addEventListener("error", ({ message, lineno, error }) => {
    if (!message) return;
    const isMute = /^Script error\.?$/.test(message);
    const told = isMute ? { error: MUTE, says: t("frame.mute") } : { error: message.replace(/^Uncaught /, "") };
    tell({ ...told, line: lineOf(lineno) || lineIn(error?.stack), ready });
  });
  addEventListener("unhandledrejection", ({ reason }) => {
    tell({ error: String(reason?.message ?? reason), line: lineIn(reason?.stack), ready });
  });
  addEventListener("securitypolicyviolation", ({ blockedURI, lineNumber }) => {
    if (/^(http|ws)s?:/.test(blockedURI)) tell({ blocked: blockedURI, line: lineOf(lineNumber) });
  });
  const heightNow = () => {
    const { marginTop, marginBottom } = getComputedStyle(document.body);
    return Math.ceil(document.body.getBoundingClientRect().height + parseFloat(marginTop) + parseFloat(marginBottom));
  };
  const measure = () => tell({ height: heightNow() });
  addEventListener("load", () => {
    ready = true;
    new ResizeObserver(measure).observe(document.body);
    measure();
    tell({ ready: true });
  });
  // The page then knows that the frame is there, and that a silence is the template's.
  tell({ begun: true });
  // The pane of the Claude desktop app refuses a frame without an origin every request (#147). Asked before the template
  // asks for anything, so that the page hears of it first.
  if (Object.keys(kinds).length && !handed && files.startsWith("http")) fetch(`${files}gate`, { method: "HEAD" }).catch(() => tell({ cut: true }));
  if (tooNew) tell({ error: `it needs interface ${tooNew}, and this board is older: a person has to update it`, says: t("frame.tooNew", { n: tooNew }) });
  return parts;
})();
