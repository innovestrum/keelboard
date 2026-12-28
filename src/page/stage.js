"use strict";

// The page's side of a template (ADR-0017). It runs in a frame that has no origin (src/api/frame.rs), so all it
// can do is send messages, and nothing in them is trusted: a message can mark an answer while the owner is in
// the frame, and none can send one. Whether the owner has pressed something there, the browser says (press.js).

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
/** So soon a template answers to a key that the page has told it of. */
const KEY_LASTS = 1_000;
/** So often a template without `onchange` is loaded anew, with no press in it and no change of the marks on the page in between. */
const MOST_RESTARTS = 30;
/** So often it may take the focus from the page, counted like the restarts. Between two of them a key of the owner's could go astray. */
const MOST_GRABS = 5;

/** Whether the browser refuses a frame without an origin every request, as the pane of the Claude desktop app does (#147).
 *  Null until one has been tried without a template in it. */
let isCutOff = null;

/** The files that the frame for `ask` may load, by their ids. From the ask itself: nothing in a frame can name one. */
function filesIn(ask, files) {
  const urls = files ? ask.files.filter(isShown).map(({ url }) => url) : (JSON.stringify(ask.data ?? null).match(/"\/_blob\/[0-9a-f]{32}"/g) ?? []);
  return [...new Set(urls.map((url) => /[0-9a-f]{32}/.exec(url)[0]))];
}

/** The stage that a message counts for, if any: a template can put frames of its own into its frame, and these reach the page too. */
function senderOf({ source, origin }) {
  for (let from = source; from; from = from.parent) {
    const stage = [...stages].find(({ frame }) => frame?.contentWindow === from);
    if (stage) return stage;
    // The page itself, a window that has opened it, or a frame that an extension has put into it.
    if (from.parent === from) return null;
  }
  // Such a frame may be gone by now, and nobody says whose it was. What a template that was stopped has left behind
  // looks the same, so this counts only where it can't be that: it comes before the next one has begun.
  return (origin === "null" && [...stages].find(({ begun, isOnlyOne }) => begun && isOnlyOne)) || null;
}

window.addEventListener("message", (event) => {
  const stage = senderOf(event);
  // Each one costs the page time, so each is counted, also one that the page then takes for nothing.
  if (!stage || stage.isFlooded() || stage.frame.contentWindow !== event.source) return;
  if (event.data?.keelboard === 1) stage.hear(event.data, event.userActivation);
});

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

// ---- the full window of one ----

const fullStage = () => [...stages].find((stage) => stage.giveBack);
window.addEventListener("popstate", () => {
  const stage = fullStage();
  if (!stage) return;
  // The page sees no press for it, and the last one in the frame may still count.
  leaveStages();
  stage.shrink();
});
window.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || !fullStage()) return;
  event.preventDefault();
  fullStage().bar.lastChild.click();
});
const closeFull = () => fullStage()?.bar.lastChild.click();
onRightClick(() => Boolean(fullStage()), closeFull);

/** As the page draws its other icons (index.html): a mouse with its right button filled. */
function rightButton() {
  const NS = "http://www.w3.org/2000/svg";
  const icon = document.createElementNS(NS, "svg");
  icon.setAttribute("viewBox", "0 0 24 24");
  icon.setAttribute("class", "icon");
  for (const [name, d] of [["", "M12 2a7 7 0 0 1 7 7v6a7 7 0 0 1-14 0V9a7 7 0 0 1 7-7M5 10h14M12 2v8"], ["pressed", "M12 2a7 7 0 0 1 7 7v1h-7z"]]) {
    const path = document.createElementNS(NS, "path");
    path.setAttribute("class", name);
    path.setAttribute("d", d);
    icon.append(path);
  }
  const hint = el("span", { className: "right-click", ariaHidden: "true" }, icon);
  hint.dataset.name = t("window.right");
  return hint;
}

// ---- one frame ----


/** What the full window hides is out of reach for a keyboard and a screen reader too. */
function hideAround(node) {
  const hidden = [];
  for (let inner = node; inner !== document.body && inner.parentElement; inner = inner.parentElement) {
    hidden.push(...[...inner.parentElement.children].filter((other) => other !== inner && !other.inert));
  }
  for (const other of hidden) other.inert = true;
  // An ask can arrive meanwhile.
  const arrivals = new MutationObserver((changes) => {
    for (const other of changes.flatMap(({ addedNodes }) => [...addedNodes])) {
      if (!(other instanceof HTMLElement) || other.contains(node) || other.inert) continue;
      other.inert = true;
      hidden.push(other);
    }
  });
  for (let outer = node.parentElement; outer; outer = outer.parentElement) arrivals.observe(outer, { childList: true });
  return () => {
    arrivals.disconnect();
    hidden.forEach((other) => (other.inert = false));
  };
}

/** Our gallery, and no other template or gallery with it: then its pictures are what the ask is about. */
const isGalleryAlone = (ask, files) => (files ? !ask.template : ask.template === "gallery" && !hasShown(ask));

/**
 * The template of `ask` in the element `root`, or with `files` its files, drawn by our gallery. `owner` has
 * `marks()`, `chosen()` for what the owner has chosen in words, and `take(parts, sure)` where it can be answered.
 */
class Stage {
  constructor(root, ask, owner, files = false) {
    this.root = root;
    this.ask = ask;
    this.owner = owner;
    this.files = files;
    this.name = `${keyOf(ask)} ${ask.version}${files ? " files" : ""}`;
    /** Gives the page back, while this one has the whole window. */
    this.giveBack = null;
    /** Its code is keelboard's own, and asks for the window only when the owner has pressed something in it. */
    this.ours = false;
    /** No other one of an agent has run since it was started. */
    this.isOnlyOne = false;
    this.told = new Set();
    this.pressedAt = -Infinity;
    this.leftAt = -Infinity;
    this.restarts = 0;
    this.grabs = 0;
    this.waiting = null;
    /** It has been told that the browser refuses its frame every request, which a template can say too. */
    this.seemsCutOff = false;
    /** The files that the page has fetched for it, by their ids. */
    this.fetched = {};
    /** The options that it says can be chosen in it, and whether these are all, once it is drawn. */
    this.covers = [];
    this.coversAll = false;
    /** What our keys can do in it, and the options whose number it shows, as it says. */
    this.can = [];
    this.numbers = [];
    /** The last key of the page that it was told of. */
    this.keyed = { code: "", at: -Infinity };
    this.placement = null;
    if (running.froze(this.name)) this.fail(t("stage.froze"), { again: true });
    else this.start();
  }

  /** Shows the files of its ask by code of keelboard's own, so its word on a press can be taken. */
  get isOurGallery() {
    return this.files && this.ours;
  }

  /** It shows a template that the owner is asked about, and nothing in it is an answer. */
  get isExample() {
    return Boolean(this.ask.proposes);
  }

  /** The numbers of the options are those of the ask beside an example. */
  tellKeys() {
    this.tell({ ...keysForFrame(), ...(this.isExample && { numbers: false }) });
  }

  /** `turn` tells this start from one after it. */
  async start() {
    const turn = (this.turn = {});
    // Until the board says whose it is, by the name. Anew after a failure, which gave the place up.
    if (!isGalleryAlone(this.ask, this.files)) Placement.clear(this.root);
    else this.placement ??= new Placement(this);
    const { id, createdAt, version, title } = this.ask;
    const taken = ({ status, data }) => status === 200 && FRAME_URL.test(data?.url) && data;
    const path = `asks/${encodeURIComponent(id)}/frame`;
    const what = `stage.${this.files ? "files" : "template"}`;
    const body = { for: createdAt, askVersion: version, ...(this.files && { files: true }) };
    const got = await change(path, body, taken, t(`${what}Not`), t(`${what}Lost`));
    if (this.turn !== turn) return;
    if (!got.saved) {
      this.fail(got.text, { again: true });
      return;
    }
    const marks = JSON.stringify(this.owner.marks());
    const frame = el("iframe", { title: t(this.files ? "stage.filesFrom" : "stage.shownBy", { title }) });
    frame.setAttribute("sandbox", "allow-scripts allow-forms");
    // Else Chrome lets a clip play only after a press in here. Not for an agent's code, which could begin by itself.
    if (got.saved.ours === true) frame.allow = "autoplay";
    const isAtGate = isCutOff ?? this.seemsCutOff;
    // Behind the `#`, so that they are there before its first line, and no server gets them.
    frame.src = `${got.saved.url}${isAtGate ? "gate" : ""}#${encodeURIComponent(marks)}`;
    Object.assign(frame.style, { display: "block", width: "100%", height: `${this.height || 80}px`, border: "0", borderRadius: "4px", outline: "none" });
    Object.assign(this, { frame, isAtGate, url: got.saved.url, ours: got.saved.ours === true, seen: marks, begun: false, ready: false, silent: 0, asked: 0, heard: 0, heardNow: 0 });
    this.lines = el("div", { className: "problems", role: "status" });
    // Out of `parent.frames`: from there another template could move the focus into this one.
    const place = el("div", { className: "frame" });
    this.shadow = place.attachShadow({ mode: "closed" });
    this.shadow.append(frame);
    this.bar = this.barOf();
    this.window = el("div", { className: "window" }, this.bar, place);
    this.root.replaceChildren(this.window, this.lines);
    this.root.hidden = false;
    if (!this.ours) this.dropPlacement();
    this.placement?.watch();
    stages.add(this);
    if (!this.ours) {
      const ofAgents = [...stages].filter(({ ours }) => !ours);
      for (const stage of ofAgents) stage.isOnlyOne = ofAgents.length === 1;
    }
    if (stages.size === 1) endOpening();
    running.note(this.name);
    this.timer = setInterval(() => this.ping(), PING);
  }

  stop() {
    this.turn = null;
    this.fetching?.abort();
    // The page may keep this one for its height, and a clip can be large.
    this.fetched = {};
    this.drop();
    clearInterval(this.timer);
    this.placement?.stop();
    suspects.delete(this);
    if (!stages.delete(this)) return;
    this.shrink();
    running.forget(this.name);
    this.shadow.host.remove();
    Object.assign(this, { frame: null, ready: false });
  }

  dropPlacement() {
    this.placement?.drop();
    this.placement = null;
    Placement.clear(this.root);
  }

  /** The files that it has got stay with it. */
  restart() {
    const { fetched } = this;
    this.stop();
    this.fetched = fetched;
    this.start();
  }

  /** Its frame says whether the browser refuses it everything. Only the gate is believed: no code of an agent is in there. */
  hearCut(isCut) {
    if (this.isAtGate) {
      this.isAtGate = false;
      isCutOff = isCut;
      if (isCut) this.handOver();
      else this.restart();
    } else if (isCut && isCutOff !== false) {
      // Another frame may have found it out first. Or the template has loaded itself anew, which leads back to the gate.
      this.seemsCutOff = true;
      this.startOver();
    }
  }

  /** Gives the frame what it can't fetch: its document, and the files of this ask that its own key opens. */
  async handOver() {
    const { url, ask, files, frame } = this;
    const loading = (this.fetching = new AbortController());
    let idle;
    /** A large clip may take its time. When nothing at all has come for so long, nothing will. */
    const goesOn = () => {
      clearTimeout(idle);
      idle = setTimeout(() => loading.abort(), SEND_LIMIT);
    };
    const read = async (path, how) => {
      const { ok, body, headers } = await fetch(url + path, { signal: loading.signal });
      const seen = new TransformStream({ transform: (part, on) => (goesOn(), on.enqueue(part)) });
      return ok ? new Response(body.pipeThrough(seen), { headers })[how]() : null;
    };
    goesOn();
    const missing = filesIn(ask, files).filter((id) => !this.fetched[id]);
    // One that is gone stays out, and its place says so, as in a frame that fetches for itself.
    const got = await Promise.all([read("", "text"), ...missing.map(async (id) => [id, await read(id, "blob").catch(() => null)])]).catch(() => []);
    clearTimeout(idle);
    if (this.frame !== frame) return;
    const [html, ...blobs] = got;
    for (const [id, blob] of blobs) if (blob) this.fetched[id] = blob;
    if (html) this.tell({ html, files: this.fetched });
    else this.fail(t("stage.notThere"), { again: true });
  }

  ping() {
    if (!this.root.isConnected) {
      this.stop();
      return;
    }
    this.heardNow = 0;
    if (document.hidden) return;
    running.note(this.name);
    if (this.asked > this.heard && ++this.silent >= MOST_SILENT) {
      if (!this.begun) this.fail(t("stage.notThere"), { again: true });
      else this.fail(t("stage.hung"), { again: true, what: "it hung, and was stopped. A loop without an end?" });
      return;
    }
    this.tell({ ping: ++this.asked });
  }

  /** It has no origin that could be named. Only a document of this board ever gets into the frame. */
  tell(message) {
    this.frame?.contentWindow?.postMessage({ keelboard: 1, ...message }, "*");
  }

  /** A key on the page, for what this one shows. The focus stays on the page. F in the full window closes it, and asks for nothing. */
  press(code) {
    this.keyed = { code: this.giveBack && code === "KeyF" ? "" : code, at: performance.now() };
    this.tell({ key: code });
  }

  isKeyed() {
    return performance.now() - this.keyed.at < KEY_LASTS;
  }

  /**
   * What the key asks for the template gets once: a hostile one would take the window again when the owner closes it.
   * And not once the owner has pressed something else.
   */
  takeKey(code) {
    if (this.keyed.code !== code || !this.isKeyed() || actedAt > this.keyed.at) return false;
    this.keyed.code = "";
    return true;
  }

  /** Something was changed on the page, and the template has to show it. */
  sync() {
    if (this.giveBack) this.renderBar();
    if (!this.ready) return;
    const current = this.owner.marks();
    const now = JSON.stringify(current);
    if (now === this.seen) return;
    this.seen = now;
    // What the template itself has just marked it needn't hear of.
    if (this.taking) return;
    if (this.drop()?.full) this.tell({ full: false });
    this.restarts = 0;
    this.grabs = 0;
    this.tell({ current });
  }

  // ---- what comes out of it ----

  /** Counts one more message of it, and stops it when that is one too many. */
  isFlooded() {
    if (++this.heardNow <= MOST_HEARD) return false;
    this.fail(t("stage.floods"), { again: true, what: "it sent the page more than 1,000 messages in a second and a half, and was stopped. A loop between onchange and answer?" });
    return true;
  }

  /** `activation`: whether there was a press in this very frame, in a browser that tells. */
  hear(message, activation) {
    this.act(message, this.notePress(activation));
  }

  notePress(activation) {
    const isPressed = this.isPressed(activation);
    if (isPressed) Object.assign(this, { pressedAt: performance.now(), restarts: 0, grabs: 0 });
    return isPressed;
  }

  act({ pong, begun, cut, ready, height, error, says, blocked, refused, lost, line, deaf, here, pressed, show, answer, covers, full, can, numbers, key, enter, layout }, isPressed) {
    if (pong && pong === this.asked) Object.assign(this, { heard: pong, silent: 0 });
    if (begun) {
      this.begun = true;
      this.tellKeys();
      this.placement?.offer(true);
    }
    if (typeof cut === "boolean") this.hearCut(cut);
    if (Array.isArray(can) && Array.isArray(numbers)) {
      // Only the page knows which numbers stand for what, and a proposed template could claim that of the owner's yes.
      Object.assign(this, { can, numbers: this.isExample ? [] : numbers });
      renderKeys();
    }
    if (ready) {
      this.ready = true;
      this.sync();
    }
    if (Array.isArray(covers)) this.covers = covers;
    if (this.ready) this.settleCovers(this.covers);
    if (typeof layout === "string") this.placement?.take(layout);
    if (height > 0 && !this.placement?.holds(height)) this.grow(height);
    if (typeof error === "string") this.broke(error, line, says);
    if (typeof blocked === "string") {
      this.report(`wanted ${blocked}, and nothing comes from the internet`, line);
      this.say(t("stage.elsewhere", { address: blocked.slice(0, 200) }));
    }
    if (typeof refused === "string") {
      this.report(refused, 0);
      if (lost) this.say(t("stage.notAdded"));
    }
    if (deaf && this.ready) this.startOver();
    // Stopped by now, so the rest comes from nobody.
    if (!this.frame) return;
    if (here) isHere();
    if (pressed && this.isOurGallery) leaveStages(this);
    if (full === true) this.enlarge(isPressed, this.takeKey("KeyF"));
    if (full === false && this.giveBack) {
      // The press that closed it is as good as one on "Close": no reason to open it again or to choose. Where the
      // browser doesn't say whose press it was, that holds up the next one too, so not for our own code.
      if (TELLS || !this.ours) leaveStages();
      this.shrink();
    }
    if (Array.isArray(show) && show.every(Number.isFinite) && (this.isInside() || this.isKeyed())) this.scrollTo(show);
    if (isObject(answer)) this.answer([answer], isPressed);
    // The browser plays a clip only for a press in there: the next one is, and it counts only once `ON_ITS_WAY` is over.
    if (enter && this.takeKey("Space")) {
      const { at } = this.keyed;
      setTimeout(() => actedAt <= at && this.frame?.focus(), 2 * ON_ITS_WAY);
    }
    if (typeof key === "string" && this.isInside() && (TELLS ? isPressed : navigator.userActivation.isActive)) keyFromFrame(key);
  }

  startOver() {
    if (++this.restarts <= MOST_RESTARTS) this.restart();
    else this.fail(t("stage.floods"), { again: true, what: `it had itself loaded anew more than ${MOST_RESTARTS} times in a row, and was stopped` });
  }

  /** It took the focus with no press of the owner's, and the page has it back. */
  noteGrab() {
    if (++this.grabs > MOST_GRABS) this.fail(t("stage.grabs"), { again: true, what: `it took the focus from the page more than ${MOST_GRABS} times in a row with no press of the owner's in it, and was stopped` });
  }

  settleCovers(covers) {
    const { options, several } = this.ask;
    const all = !several && Boolean(options?.length) && options.every(({ key }) => covers.includes(key));
    if (all === this.coversAll) return;
    this.coversAll = all;
    this.owner.hasChanged?.();
  }

  /** What the owner is writing below stays where it is. */
  grow(height) {
    this.height = Math.min(height, TALLEST);
    // Then it is as high as the window.
    if (this.giveBack) return;
    inPlace(() => (this.frame.style.height = `${this.height}px`));
  }

  /** `says` is the same for the owner, if it is ours and not the template's. */
  broke(error, line, says) {
    this.report(error, line);
    const text = `${typeof says === "string" ? says : error}${line > 0 ? t("stage.line", { n: line }) : ""}`.slice(0, 300);
    if (this.ready) this.say(t("stage.error", { text }));
    else this.fail(t("stage.broken", { text }));
  }

  /** Whether the owner has just pressed something in here. A press on the page or in another frame isn't one. */
  isPressed(activation) {
    if (performance.now() - this.leftAt < ON_ITS_WAY) return false;
    // A frame that is busy goes on saying so for seconds after the page has used that press up. The page itself doesn't,
    // but it uses up each press in our gallery as well, and that one makes nothing up.
    if (TELLS) return activation?.isActive === true && (this.isOurGallery || navigator.userActivation.isActive);
    if (!isSomeFramePressed()) return false;
    if (this.isByFinger()) {
      // A finger moves no focus in WebKit, so the page does, if it can only have been on this one.
      if (suspects.size !== 1 || !suspects.has(this)) return false;
      if (!this.owner.take) return true;
      if (!this.isInside()) this.frame.focus();
    }
    return this.isInside();
  }

  isByFinger() {
    return matchMedia("(pointer: coarse)").matches;
  }

  isInSight() {
    const full = fullStage();
    if (full) return full === this;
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
    // The page has only just led here by itself: the press was meant for the ask before.
    if (performance.now() - ledAt < UNREAD) {
      this.tell({ current: this.owner.marks() });
      return;
    }
    const parts = this.owner.take && this.isInside() ? this.partsIn([...(this.waiting?.answers ?? []), ...sent]) : null;
    const chooses = parts?.choice !== undefined && parts.choice !== this.owner.marks().choice;
    const since = performance.now() - this.pressedAt;
    if (!parts || since === Infinity || (chooses && since > PRESS_LASTS)) {
      if (!TELLS && unclearUntil() > performance.now() && this.owner.take && (this.isInside() || this.isByFinger())) this.hold({ answers: sent });
      else this.tell({ current: this.owner.marks() });
      return;
    }
    if (this.waiting?.full) delete this.waiting.answers;
    else this.drop();
    this.taking = true;
    this.owner.take(parts, isPressed);
    this.sync();
    this.taking = false;
  }

  /** Each by itself, in order: words stay with the option that they came with. One that is no answer spoils no other. */
  partsIn(sent) {
    const all = sent.map((one) => partsOf(one, this.ask)).filter(Boolean);
    return all.length ? Object.assign({}, ...all) : null;
  }

  /**
   * The press on the page that opened the ask, or a Tab into the frame, can hide the one that made this. If the
   * browser still counts a press when that one must be over, there was another.
   */
  hold({ answers, full }) {
    const held = this.drop();
    this.waiting = { ...held, ...(answers && { answers: answers.reduce(withNext, held?.answers ?? []) }), ...(full && { full }) };
    this.holding = setTimeout(() => this.release(), unclearUntil() + 10 - performance.now());
  }

  release() {
    const { answers, full } = this.drop();
    const isPressed = this.notePress();
    if (full) this.enlarge(isPressed);
    if (answers) this.answer(answers, isPressed);
  }

  /** What was held, if anything. */
  drop() {
    clearTimeout(this.holding);
    const held = this.waiting;
    this.waiting = null;
    return held;
  }

  /** The owner has gone on on the page, and what they do there counts. */
  letGo() {
    const held = this.drop();
    if (held?.answers) this.tell({ current: this.owner.marks() });
    if (held?.full) this.tell({ full: false });
  }

  /** What has the focus in there, clear of the zone at the bottom of the screen. */
  scrollTo([top, bottom]) {
    if (this.giveBack) return;
    const scroller = scrollerOf(this.root);
    const isPage = scroller === document.documentElement;
    const from = this.frame.getBoundingClientRect().top - (isPage ? 0 : scroller.getBoundingClientRect().top);
    const end = scroller.clientHeight - (parseFloat(getComputedStyle(scroller).scrollPaddingBottom) || 0);
    if (from + top < 0) scroller.scrollBy(0, from + top - 12 - this.stayed(scroller));
    else if (from + bottom > end) scroller.scrollBy(0, Math.min(from + bottom - end + 12, from + top));
  }

  /** How far the column has scrolled on without it, beside a longer text. Up again, it goes along only once that is taken back. */
  stayed(column) {
    const side = this.root.parentElement;
    if (getComputedStyle(side).position !== "sticky") return 0;
    const start = column.getBoundingClientRect().top + parseFloat(getComputedStyle(column).paddingTop) - column.scrollTop;
    return side.getBoundingClientRect().top - start;
  }

  // ---- the full window ----

  barOf() {
    const close = el("button", { type: "button", className: "window-close", title: t("window.rightButton") }, t("close"), rightButton());
    close.addEventListener("click", () => {
      this.shrink();
      // Later than a template could take the focus by itself, see press.js.
      setTimeout(() => !this.from && document.activeElement === document.body && this.frame?.focus(), 2 * ON_ITS_WAY);
    });
    return el("div", { className: "window-bar", hidden: true }, el("p"), el("p", { className: "muted window-keys" }), close);
  }

  /** The page's own words: no template can draw or hide them. */
  renderBar() {
    const { options, title, status } = this.ask;
    const label = this.owner.chosen();
    const none = status === "open" && options?.length && !this.isExample ? t("options.none") : quoted(title);
    const chosen = label === null ? [none] : tParts("options.chosen", { option: quoted(label) });
    const isTakenBack = this.owner.isTakenBack?.();
    // Of an answer that the agent has already, the bar goes on to say what that is.
    this.bar.firstChild.replaceChildren(...(isTakenBack ? [t("answer.takenBack"), ...(label === null ? [] : [" ", ...chosen])] : chosen));
    this.bar.children[1].replaceChildren(...windowKeys(this));
  }

  /**
   * As large as the window, below a bar of the page, after a press in this very frame. A browser that doesn't say
   * whose press it was lets an agent's template wait, as with an answer, until it can't have been one on the page:
   * "Close", say.
   */
  enlarge(isPressed, isKeyed = false) {
    if (this.giveBack) return;
    // What is pressed in the files uses up the word of the browser for them too.
    if (!isPressed && !isKeyed && (TELLS ? !this.isOurGallery : !this.ours)) {
      if (!TELLS && unclearUntil() > performance.now() && (this.isInside() || this.isByFinger())) this.hold({ full: true });
      else this.tell({ full: false });
      return;
    }
    // A key on the page has opened it, and the focus stays there.
    this.from = isKeyed ? document.activeElement : null;
    // The page behind it keeps its place.
    this.root.style.height = `${this.root.offsetHeight}px`;
    this.window.classList.add("full");
    this.bar.hidden = false;
    this.frame.style.height = "100%";
    document.documentElement.classList.add("behind");
    const uncover = hideAround(this.window);
    this.giveBack = () => {
      uncover();
      document.documentElement.classList.remove("behind");
      this.bar.hidden = true;
      this.window.classList.remove("full");
      this.root.style.height = "";
      this.frame.style.height = `${this.height}px`;
    };
    this.renderBar();
    history.pushState({ full: true }, "");
    this.tell({ full: true });
  }

  shrink() {
    if (!this.giveBack) return;
    this.giveBack();
    this.giveBack = null;
    this.from?.focus({ preventScroll: true });
    this.tell({ full: false, onPage: Boolean(this.from) });
    this.placement?.offer();
    // "Back" on a phone has done this already.
    if (history.state?.full) history.back();
  }

  // ---- what went wrong ----

  /** For its agent, who can mend it. An ask that has ended helps nobody. */
  report(what, line) {
    const { id, createdAt, version, status } = this.ask;
    // Our own gallery: no agent can mend it.
    if (this.files) return;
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
    this.dropPlacement();
    const start = el("button", { type: "button", textContent: t("stage.again") });
    start.addEventListener("click", () => {
      this.root.replaceChildren();
      Object.assign(this, { restarts: 0, grabs: 0 });
      this.start();
    });
    const box = el("div", { className: "failed", role: "status", tabIndex: -1 }, el("p", { textContent: `${text} ${this.owner.take ? t("stage.without") : ""}`.trim() }));
    if (again) box.append(start);
    if (isObject(this.ask.data) && !this.files) box.append(dataView(t("stage.wanted"), this.ask.data));
    inPlace(() => this.root.replaceChildren(box));
    this.root.hidden = false;
    this.covers = [];
    this.settleCovers([]);
    if (wasInside) box.focus();
  }
}
