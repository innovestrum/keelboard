"use strict";

// The board's default page (ADR-0009): the list of asks, kept up to date. The scripts beside this one are
// loaded before it, and it starts them.

const list = byId("list");
const cards = new Map();
let cursor = null;
/** Where everything on the board but its asks stood when this page last read it. */
let beside = null;
let started = false;
/** The last reading of the board has come through. */
let connected = false;
/** The owner has just come to the page: what has ended can leave the open asks, and new rows can come in. */
let arrived = true;
/** Ends the poll or the pause that is running. */
let round = new AbortController();

// ---- the list ----

function add(ask) {
  const card = new Card(ask);
  cards.set(card.key, card);
  list.append(card.root);
  return card;
}

const isUntouched = (card) => card.waiting && !card.draft;

/** Opens the next ask that nothing is prepared for, after `from` and then from the top. Without one the focus goes to the button that sends. */
function openNext(from) {
  const all = [...cards.values()];
  const at = all.indexOf(from);
  const next = [...all.slice(at + 1), ...all.slice(0, at)].find(isUntouched);
  if (!next) {
    byId("send-all").focus();
    return;
  }
  next.toggle(true);
  next.part.head.focus();
  next.root.scrollIntoView({ block: "nearest" });
}

/** Whether the owner is at something else than these cards: then the focus stays there. */
function focusElsewhere(these) {
  const { activeElement: focused, body } = document;
  return focused !== body && !these.some(({ root }) => root.contains(focused));
}

/** After every change to what waits, is put off or is prepared. */
function count() {
  const all = [...cards.values()];
  const waiting = all.filter((card) => card.waiting).length;
  const later = all.filter((card) => card.postponed).length;
  let text = `${waiting} asks wait for you`;
  if (waiting === 0) text = "Nothing waits for you";
  if (waiting === 1) text = "1 ask waits for you";
  byId("count").textContent = later ? `${text} · ${later} for later` : text;
  const untouched = all.filter(isUntouched);
  for (const card of all) card.part.next.textContent = untouched.some((other) => other !== card) ? "Next ask" : "Done";
  renderSending();
}

function showBoard(board) {
  const focused = document.activeElement;
  const owner = [...cards.values()].find((card) => card.root.contains(focused));
  byId("name").textContent = board.name ?? "Board";
  clockAhead = Date.parse(board.now) - Date.now();
  inPlace(() => showAsks(board), owner && focused);
  if (board.autoSendSecs) quietTime = board.autoSendSecs * 1_000;
  settleSending();
  started = true;
  showArchive(board);
  arrived = false;
  count();
  if (board.signIns) {
    showSignIns(board.signIns);
    showNews(board.signIns);
    checkHandout(board.signIns.code);
  }
  showBackups(board.backups);
  if (offered) leaveCode();
  keepFocus(focused, owner);
}

function showAsks({ asks, answers, listening = {} }) {
  const fresh = [];
  for (const ask of asks) {
    const known = cards.get(keyOf(ask));
    // Its own reply says more than this board, which may be older than the answer.
    if (known?.sending) continue;
    // What ended before is in the archive, unless text for it wasn't sent.
    if (!known && ask.status !== "open" && !drafts.has(keyOf(ask))) continue;
    if (!known && ask.status === "open") fresh.push(ask.title);
    // `constructor` is a valid id, and every object inherits something under that name.
    const answer = Object.hasOwn(answers, ask.id) ? answers[ask.id] : null;
    const heard = Object.hasOwn(listening, ask.role) ? listening[ask.role] : "unknown";
    (known ?? add(ask)).show(ask, answer, heard);
  }
  dropGone(asks);
  tellWhoListens();
  if (!started) openFirst(asks);
  else if (fresh.length) announce(`New ask: ${fresh.join(", ")}`);
  if (arrived) tidy();
}

/** Of what has just been sent: whether an agent listens, once for all if they fare the same. */
function tellWhoListens() {
  const told = [...cards.values()].filter((card) => card.untold && card.heard && !card.sending);
  if (!told.length) return;
  const fates = new Set(told.map((card) => card.fate()));
  const words = fates.size === 1 ? [...fates] : told.map((card) => `${card.ask.title}: ${card.fate()}`);
  // Said a moment ago and not read out yet.
  if (outcome) words.unshift(outcomeWords());
  announce(words.join(" "));
  for (const card of told) card.untold = false;
}

/** Takes away the cards of asks that have ended. Never by itself while the owner looks at them. */
function tidy() {
  for (const card of [...cards.values()]) if (card.done) card.discard();
}

function dropGone(asks) {
  const keys = new Set(asks.map(keyOf));
  const ids = new Set(asks.map((ask) => ask.id));
  for (const card of [...cards.values()]) {
    if (keys.has(card.key) || card.gone || card.sending) continue;
    if (!card.leave(ids.has(card.ask.id))) card.discard();
  }
}

/** The first time: text kept over a reload shows again, also when its ask has left meanwhile. */
function openFirst(asks) {
  const ids = new Set(asks.map((ask) => ask.id));
  for (const [key, { ask }] of [...drafts]) {
    if (cards.has(key)) continue;
    const card = add(ask);
    if (!card.leave(ids.has(ask.id))) card.discard();
  }
  const all = [...cards.values()];
  // What is prepared is folded, as the owner left it, and says so.
  const unfinished = all.filter((card) => card.draft && !card.prepared);
  const open = unfinished.length ? unfinished : all.filter(isUntouched).slice(0, 1);
  for (const card of open) card.toggle(true);
}

/** An update must not throw the keyboard back to the top of the page. */
function keepFocus(focused, owner) {
  if (!owner?.root.isConnected) return;
  if (document.activeElement === focused && !focused.closest("[hidden]") && !focused.disabled) return;
  const options = [...owner.part.options.querySelectorAll("input:enabled")];
  const option = focused.type === "radio" && options.find((input) => input.value === focused.value);
  // The frame of a template is loaded anew with a corrected ask. The owner stays where they are looking.
  (option || owner.part.head).focus({ preventScroll: focused.matches(".stage .frame") });
}

// ---- live updates ----

function link(problem) {
  connected = !problem;
  byId("link").classList.toggle("lost", Boolean(problem));
  const text = problem || "Updates by itself";
  if (byId("link-text").textContent !== text) byId("link-text").textContent = text;
  renderTime();
}

/** Reads the whole board now: after a write, a poll already on its way may carry the state before it. */
function readAgain() {
  cursor = null;
  round.abort();
}

function pause(ms, signal) {
  return new Promise((done) => {
    const timer = setTimeout(done, ms);
    signal.addEventListener("abort", () => (clearTimeout(timer), done()), { once: true });
  });
}

/** A hidden tab holds no connection. */
async function visible() {
  while (document.hidden) {
    await new Promise((done) => document.addEventListener("visibilitychange", done, { once: true }));
  }
}

async function watch() {
  let failures = 0;
  for (;;) {
    await visible();
    if (!signIn) {
      await new Promise((done) => (entered = done));
      continue;
    }
    round = new AbortController();
    const { signal } = round;
    const since = cursor;
    const asked = performance.now();
    try {
      const board = await readBoard(signal);
      if (signal.aborted) continue;
      showBoard(board);
      cursor = board.cursor;
      beside = board.beside;
      failures = 0;
      link("");
      // The board waits before it says "nothing new". A proxy that doesn't must not make this a busy loop.
      if (cursor === since && performance.now() - asked < 1_000) await pause(PAUSES[0], signal);
    } catch (cause) {
      if (signal.aborted) continue;
      // Once it is back, it says so at once and not after a wait.
      cursor = null;
      if (!(cause instanceof Unreadable)) console.error(cause);
      link(cause instanceof Unreadable ? cause.message : "This page has failed. Reload it.");
      await pause(PAUSES[Math.min(failures++, PAUSES.length - 1)], signal);
    }
  }
}

document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    round.abort();
    return;
  }
  arrived = true;
  readAgain();
});
window.addEventListener("online", () => round.abort());
if (signIn) showDoor(false);
else askForKey();
watchOwner();
watch();
