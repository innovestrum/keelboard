"use strict";

// The page's side of a template (ADR-0017). It runs in a frame that has no origin (src/api/frame.rs), so all it
// can do is send messages, and nothing in them is trusted: a message can mark an answer while the owner is in
// the frame, and none can send one. Whether the owner is there and has pressed something, the browser says.

/** Only what the board gives as the address of a frame becomes one. */
const FRAME_URL = /^\/_frame\/[0-9a-f]{32}\/$/;
const TALLEST = 20_000;
/** A frame is asked for a sign of life so often, and stopped after so many without an answer. */
const PING = 1_500;
const MOST_SILENT = 3;
/** Between two of these. A slider that is dragged sends a hundred. */
const MOST_HEARD = 1_000;
/** So many problems of one template are told to its agent, which is as many as the board keeps. */
const MOST_TOLD = 5;
/** So long after a press in the frame another option can still be chosen there, as with a long drag. */
const PRESS_LASTS = 30_000;
/** No browser counts a press as fresh for longer. */
const FRESH = 5_200;
/** So often in 5 s a template without `onchange` is loaded anew. An owner who presses again and again is slower. */
const MOST_RESTARTS = 10;
/** What a frame sent before it heard that the owner had left. */
const ON_ITS_WAY = 300;

const stages = new Set();

window.addEventListener("message", ({ source, data, userActivation }) => {
  if (data?.keelboard !== 1) return;
  for (const stage of stages) if (stage.frame && stage.frame.contentWindow === source) stage.hear(data, userActivation);
});

// ---- whether a press was in a frame ----

/** Chrome says with a message whether its frame was pressed. A template can leave that out, but not make it up. */
const TELLS = "userActivation" in MessageEvent.prototype;

/**
 * Another browser tells the page only that there was a press, here or in some frame. `fresh` is on while the
 * last one on the page itself would explain that.
 */
const ownPress = { at: -Infinity, fresh: false };
/** The stages that were in sight while the last press was fresh: a finger can only have been on one of them. */
const suspects = new Set();

for (const sign of ["pointerdown", "pointerup", "touchend", "keydown"]) {
  window.addEventListener(sign, ({ isTrusted }) => {
    if (!isTrusted) return;
    Object.assign(ownPress, { at: performance.now(), fresh: true });
    leaveStages();
  }, { capture: true, passive: true });
}
// Out of a frame by Tab the page sees no key.
let lastFocused = null;
window.addEventListener("focusin", ({ target }) => {
  if (target.matches(".stage .frame")) return;
  lastFocused = target;
  leaveStages();
});
// A template that took the focus back before it heard that the owner had left.
window.addEventListener("blur", () => setTimeout(() => {
  const isTaken = ({ leftAt }) => ownPress.at <= leftAt && performance.now() - leftAt < ON_ITS_WAY;
  if ([...stages].some((stage) => stage.isInside() && isTaken(stage))) lastFocused?.focus({ preventScroll: true });
}));

/**
 * The owner is back on the page. For some seconds after a press in it a template could still take the focus to
 * itself and choose. To hand a right over uses that up in every frame, and nobody takes the right.
 */
function leaveStages() {
  const pressed = [...stages].filter(({ pressedAt }) => pressedAt > -Infinity);
  if (!pressed.length) return;
  const now = performance.now();
  for (const stage of pressed) Object.assign(stage, { pressedAt: -Infinity, leftAt: now });
  Object.assign(ownPress, { at: now, fresh: true });
  try {
    window.postMessage(null, { targetOrigin: location.origin, delegate: "fullscreen" });
  } catch {
    // Nothing is left to use up.
  }
}

function isSomeFramePressed() {
  const active = navigator.userActivation.isActive;
  if (!active || performance.now() - ownPress.at > FRESH) ownPress.fresh = false;
  if (!active) suspects.clear();
  else for (const stage of stages) if (stage.isInSight()) suspects.add(stage);
  return active && !ownPress.fresh;
}

/** The end of a press has to be seen, or the next one would pass for it. */
if (!TELLS) setInterval(isSomeFramePressed, 200);

// ---- templates that froze the page ----

/**
 * In a browser that gives a frame no process of its own, a template that hangs takes the page along. So the
 * page writes down what runs, again and again, and takes the note away when it stops. One that is left and is
 * old was left by a page that froze.
 */
const running = {
  key: "keelboard.running",
  all() {
    try {
      return JSON.parse(localStorage.getItem(this.key)) ?? {};
    } catch {
      return {};
    }
  },
  keep(all) {
    try {
      localStorage.setItem(this.key, JSON.stringify(all));
    } catch {
      // Storage is off: a frozen page can't be told from a new one.
    }
  },
  note(name) {
    this.keep({ ...this.all(), [name]: Date.now() });
  },
  forget(name) {
    const { [name]: _, ...rest } = this.all();
    this.keep(rest);
  },
  froze(name) {
    return Date.now() - this.all()[name] > 2 * PING;
  },
};

function forgetRunning() {
  for (const stage of stages) running.forget(stage.name);
}
window.addEventListener("pagehide", forgetRunning);
document.addEventListener("visibilitychange", () => {
  if (document.hidden) forgetRunning();
});

// ---- one frame ----

const WITHOUT = "You can answer without it.";
const HUNG = "The template of this ask hangs, so the board has stopped it.";
const FLOODS = "The template of this ask never stops talking to the page, so the board has stopped it.";
const FROZE = "The last time, this page stopped while the template of this ask was running, so it wasn't started again.";
const NOT_THERE = "The template of this ask didn't load.";
const NOT_ADDED = "What you have just marked was not added to your answer: there is a mistake in the template. The agent is told.";

/** The template of `ask` in the element `root`. `owner` has `marks()`, and `take(parts, sure)` where it can be answered. */
class Stage {
  constructor(root, ask, owner) {
    this.root = root;
    this.ask = ask;
    this.owner = owner;
    this.name = `${keyOf(ask)} ${ask.version}`;
    this.told = new Set();
    this.pressedAt = -Infinity;
    this.leftAt = -Infinity;
    this.restarts = [];
    /** The options that it says can be chosen in it, and whether these are all, once it is drawn. */
    this.covers = [];
    this.coversAll = false;
    if (running.froze(this.name)) this.fail(FROZE, { again: true });
    else this.start();
  }

  /** `turn` tells this start from one after it. */
  async start() {
    const turn = (this.turn = {});
    const { id, createdAt, version, title } = this.ask;
    const taken = ({ status, data }) => status === 200 && FRAME_URL.test(data?.url) && data.url;
    const path = `asks/${encodeURIComponent(id)}/frame`;
    const got = await change(path, { for: createdAt, askVersion: version }, taken, "The template can't be shown.", "No reply from the board, so the template can't be shown.");
    if (this.turn !== turn) return;
    if (!got.saved) {
      this.fail(got.text, { again: true });
      return;
    }
    const marks = JSON.stringify(this.owner.marks());
    const frame = el("iframe", { title: `Shown by the agent: ${title}` });
    frame.setAttribute("sandbox", "allow-scripts allow-forms");
    // Behind the `#`, so that they are there before its first line, and no server gets them.
    frame.src = `${got.saved}#${encodeURIComponent(marks)}`;
    Object.assign(frame.style, { display: "block", width: "100%", height: `${this.height || 80}px`, border: "0", borderRadius: "4px", outline: "none" });
    Object.assign(this, { frame, seen: marks, begun: false, ready: false, silent: 0, asked: 0, heard: 0, heardNow: 0 });
    this.lines = el("div", { className: "problems", role: "status" });
    // Out of `parent.frames`: from there another template could move the focus into this one.
    const place = el("div", { className: "frame" });
    this.shadow = place.attachShadow({ mode: "closed" });
    this.shadow.append(frame);
    this.root.replaceChildren(place, this.lines);
    this.root.hidden = false;
    stages.add(this);
    running.note(this.name);
    this.timer = setInterval(() => this.ping(), PING);
  }

  stop() {
    this.turn = null;
    clearInterval(this.timer);
    if (!stages.delete(this)) return;
    running.forget(this.name);
    this.shadow.host.remove();
    Object.assign(this, { frame: null, ready: false });
  }

  restart() {
    this.stop();
    this.start();
  }

  ping() {
    if (!this.root.isConnected) {
      this.stop();
      return;
    }
    if (document.hidden) return;
    this.heardNow = 0;
    running.note(this.name);
    if (this.asked > this.heard && ++this.silent >= MOST_SILENT) {
      if (!this.begun) this.fail(NOT_THERE, { again: true });
      else this.fail(HUNG, { again: true, what: "it hung, and was stopped. A loop without an end?" });
      return;
    }
    this.tell({ ping: ++this.asked });
  }

  /** It has no origin that could be named. Only a document of this board ever gets into the frame. */
  tell(message) {
    this.frame?.contentWindow?.postMessage({ keelboard: 1, ...message }, "*");
  }

  /** Something was changed on the page, and the template has to show it. */
  sync() {
    if (!this.ready) return;
    const current = this.owner.marks();
    const now = JSON.stringify(current);
    if (now === this.seen) return;
    this.seen = now;
    // What the template itself has just marked it needn't hear of.
    if (this.taking) return;
    this.tell({ current });
  }

  // ---- what comes out of it ----

  /** `activation`: whether there was a press in this very frame, in a browser that tells. */
  hear(message, activation) {
    if (++this.heardNow > MOST_HEARD) {
      this.fail(FLOODS, { again: true, what: "it sent the page more than 1,000 messages in a second and a half, and was stopped. A loop between onchange and answer?" });
      return;
    }
    const isPressed = this.isPressed(activation);
    if (isPressed) this.pressedAt = performance.now();
    this.act(message, isPressed);
  }

  act({ pong, begun, ready, height, error, blocked, refused, lost, line, deaf, here, show, answer, covers }, isPressed) {
    if (pong && pong === this.asked) Object.assign(this, { heard: pong, silent: 0 });
    if (begun) this.begun = true;
    if (ready) {
      this.ready = true;
      this.sync();
    }
    if (Array.isArray(covers)) this.covers = covers;
    if (this.ready) this.settleCovers(this.covers);
    if (height > 0) this.grow(height);
    if (typeof error === "string") this.broke(error, line);
    if (typeof blocked === "string") {
      this.report(`wanted ${blocked}, and nothing comes from the internet`, line);
      this.say(`The template wanted something from another address, and the board doesn't allow that: ${blocked.slice(0, 200)}`);
    }
    if (typeof refused === "string") {
      this.report(refused, 0);
      if (lost) this.say(NOT_ADDED);
    }
    if (deaf && this.ready) this.startOver();
    // Stopped by now, so the rest comes from nobody.
    if (!this.frame) return;
    if (here) isHere();
    if (Array.isArray(show) && show.every(Number.isFinite) && this.isInside()) this.scrollTo(show);
    if (isObject(answer)) this.answer(answer, isPressed);
  }

  startOver() {
    const now = performance.now();
    this.restarts = [...this.restarts.filter((at) => now - at < 5_000), now];
    if (this.restarts.length <= MOST_RESTARTS) this.restart();
    else this.fail(FLOODS, { again: true, what: `it had itself loaded anew more than ${MOST_RESTARTS} times in 5 s, and was stopped` });
  }

  settleCovers(covers) {
    const { options } = this.ask;
    const all = Boolean(options?.length) && options.every(({ key }) => covers.includes(key));
    if (all === this.coversAll) return;
    this.coversAll = all;
    this.owner.hasChanged?.();
  }

  /** What the owner is writing below stays where it is. */
  grow(height) {
    this.height = Math.min(height, TALLEST);
    inPlace(() => (this.frame.style.height = `${this.height}px`));
  }

  broke(error, line) {
    this.report(error, line);
    const text = `${error}${line > 0 ? ` (line ${line})` : ""}`.slice(0, 300);
    if (this.ready) this.say(`Error in the template: ${text}`);
    else this.fail(`The template of this ask is broken: ${text}.`);
  }

  /** Whether the owner has just pressed something in here. A press on the page or in another frame isn't one. */
  isPressed(activation) {
    if (performance.now() - this.leftAt < ON_ITS_WAY) return false;
    if (TELLS) return activation?.isActive === true;
    if (!isSomeFramePressed()) return false;
    if (matchMedia("(pointer: coarse)").matches) {
      // A finger moves no focus in WebKit, so the page does, if it can only have been on this one.
      if (suspects.size !== 1 || !suspects.has(this)) return false;
      if (!this.isInside() && this.owner.take) this.frame.focus();
    }
    return this.isInside();
  }

  isInSight() {
    const { top, bottom } = this.frame.getBoundingClientRect();
    return bottom > 0 && top < innerHeight;
  }

  /** The owner has put the focus there. */
  isInside() {
    return Boolean(this.frame) && this.shadow.activeElement === this.frame;
  }

  /**
   * The focus stays in the frame when the owner goes away, and sending by itself comes later. So another option
   * takes a press as well, and what came without a fresh one waits for the button. Some browsers let a frame
   * take the focus by itself, so with no press in it at all nothing counts.
   */
  answer(sent, isPressed) {
    const parts = this.owner.take && this.isInside() ? partsOf(sent, this.ask) : null;
    const chooses = parts?.choice !== undefined && parts.choice !== this.owner.marks().choice;
    const since = performance.now() - this.pressedAt;
    if (!parts || since === Infinity || (chooses && since > PRESS_LASTS)) {
      this.tell({ current: this.owner.marks() });
      return;
    }
    this.taking = true;
    this.owner.take(parts, isPressed);
    this.sync();
    this.taking = false;
  }

  /** What has the focus in there, clear of the zone at the bottom of the screen. */
  scrollTo([top, bottom]) {
    const from = this.frame.getBoundingClientRect().top;
    const end = innerHeight - (parseFloat(getComputedStyle(document.documentElement).scrollPaddingBottom) || 0);
    if (from + top < 0) scrollBy(0, from + top - 12);
    else if (from + bottom > end) scrollBy(0, Math.min(from + bottom - end + 12, from + top));
  }

  // ---- what went wrong ----

  /** For its agent, who can mend it. An ask that has ended helps nobody. */
  report(what, line) {
    const { id, createdAt, version, status } = this.ask;
    if (status !== "open" || this.told.has(what) || this.told.size >= MOST_TOLD) return;
    this.told.add(what);
    const problem = { what: what.slice(0, 1_000).toWellFormed(), when: this.ready ? "in use" : "while loading", ...(line > 0 && { line: Math.floor(line) }) };
    const path = `asks/${encodeURIComponent(id)}/problem`;
    request(path, SEND_LIMIT, post({ for: createdAt, askVersion: version, problem })).catch(() => {});
  }

  /** A line below the template, which goes on. */
  say(text) {
    const lines = [...this.lines.children];
    if (lines.length < MOST_TOLD && !lines.some((line) => line.textContent === text)) this.lines.append(el("p", { textContent: text }));
  }

  /** The question, the options and the note never depend on it. */
  fail(text, { again = false, what = "" } = {}) {
    if (what) this.report(what, 0);
    const wasInside = this.frame && this.isInside();
    this.stop();
    const start = el("button", { type: "button", textContent: "Start it again" });
    start.addEventListener("click", () => {
      this.root.replaceChildren();
      this.start();
    });
    const box = el("div", { className: "failed", role: "status", tabIndex: -1 }, el("p", { textContent: `${text} ${this.owner.take ? WITHOUT : ""}`.trim() }));
    if (again) box.append(start);
    if (isObject(this.ask.data)) box.append(dataView("What the agent wanted to show", this.ask.data));
    inPlace(() => this.root.replaceChildren(box));
    this.root.hidden = false;
    this.covers = [];
    this.settleCovers([]);
    if (wasInside) box.focus();
  }
}
