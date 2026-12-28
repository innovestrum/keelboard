"use strict";

// Sending (ADR-0009): one button for all that is prepared, and, if the owner wants it, sending by itself
// once they have been away for a while.

/** Where this browser keeps whether to send by itself. */
const BY_ITSELF = "keelboard.send-by-itself";
const TICK = 1_000;
/** A browser runs the timers of a hidden tab once a minute at worst. */
const LONGEST_TICK = { shown: 10_000, hidden: 70_000 };
/** So far the two clocks may part between two ticks before it means that the computer has slept. */
const LONGEST_DRIFT = 2_000;

/** How long the owner has to be away. The board says it with every reading. */
let quietTime = 180_000;
let wanted = storedWish();
/** The last sign of the owner, by this device's clock, and what both of its clocks said at the last tick. */
let quietSince = Date.now();
let ticked = clocks();
/** The time that is left has been said once. */
let warned = false;
/** "sending" while it is on its way, "reading" while the board is read before that. */
let busy = "";
/**
 * What came of the last sending, until the owner goes on: `all` has a `{ card, saved }`, `{ card, why }` or
 * `{ card, lost }` for each, and `at` the time if it went by itself.
 */
let outcome = null;
/** The board's other tabs in this browser: the owner is there, or here. */
const tabs = new BroadcastChannel("keelboard.owner-is-here");
let toldTabs = 0;

const allPrepared = () => [...cards.values()].filter((card) => card.prepared);
/** In one column the archive of a project stands in place of the list. */
const isListInSight = () => !isShared || !place().archive || wide.matches;
/** What the list shows, and nothing else goes: an answer for another project waits until the owner is there. */
const preparedCards = () => (isListInSight() ? allPrepared().filter(isListed) : []);
const preparedElsewhere = () => (isListInSight() ? allPrepared().filter((card) => !isListed(card)) : []);
/** What is prepared and stays here: the question has changed, or what the template added can't go like this. */
const uncheckedCards = () => [...cards.values()].filter((card) => card.draft && (card.old.length || card.blocked));

// ---- together, with one call ----

/** Sends what is prepared on these cards. Each one gets its own word from the board. */
async function deliver(these, byItself = false) {
  const letters = these.map((card) => card.leaveWith());
  const from = opened;
  busy = "sending";
  outcome = null;
  renderSending();
  const results = await sendTogether(letters);
  busy = "";
  const all = letters.map((letter, at) => ({ ...letter, ...results[at], before: letter.card.answer?.at }));
  // The cards of a sign-in that has ended are no longer on the page. What was saved leaves the drafts all the same.
  inPlace(() => {
    for (const { card, ...result } of all) card.arrive(result);
    if (!signIn) return;
    outcome = { all, at: byItself ? new Date() : null };
    count();
    showSent();
  });
  if (!signIn) return;
  if (opened === from) {
    // By itself it leads to no other ask: the owner may be reading.
    if (!byItself) goOnFrom(all);
    goToEnd(all.map(({ card }) => card));
  } else if (!byItself) tidy(); // They have gone to another one meanwhile, and stay there.
  announce(outcomeWords());
  readAgain();
}

/** One result for each letter, as `change` gives it. */
async function sendTogether(letters) {
  const answers = Object.fromEntries(letters.map(({ card, body }) => [card.ask.id, body]));
  const taken = ({ status, data }) => status === 200 && data?.saved && data.refused && data;
  const { saved: reply, ...failed } = await change("answers", { answers }, taken, t("answer.notSaved"));
  if (reply) return letters.map((letter) => resultOf(letter, reply));
  // One long text must not hold up the others.
  if (failed.code !== "too_big" || letters.length === 1) return letters.map(() => failed);
  const half = Math.ceil(letters.length / 2);
  return [...(await sendTogether(letters.slice(0, half))), ...(await sendTogether(letters.slice(half)))];
}

function resultOf({ card, body }, { saved, refused }) {
  const { id } = card.ask;
  if (Object.hasOwn(saved, id) && saved[id].for === body.for) return { saved: saved[id] };
  return refusal((Object.hasOwn(refused, id) && refused[id].code) || "unknown", t("answer.notSaved"));
}

/**
 * The open ask is done with if it went, and the next one takes its place, or what else needs the owner: one that was
 * refused, say. One that the owner writes on already stays.
 */
function goOnFrom(all) {
  const from = opened;
  const isDone = all.some(({ card, saved }) => card === from && saved && !card.draft);
  // From the archive too it can be sent, and the owner stays there.
  const next = isDone && !place().archive && (nextAfter(from) ?? leftAfter(from));
  const goes = !focusElsewhere(isDone ? [from] : []);
  if (next) showCard(next.key);
  tidy();
  // The next answers may go with the same button.
  if (goes || next) byId("send-all").focus({ preventScroll: true });
}

// ---- what came of it ----

/** Without a reply nobody knows. Once the board has been read, the cards do. */
function settleSending() {
  if (!outcome?.all.some(({ lost }) => lost)) return;
  outcome.all = outcome.all.map(({ card, form, before, ...result }) => {
    if (!result.lost) return { card, ...result };
    const { answer } = card;
    const there = answer && answer.at !== before && answer.choice !== "later" && chosenIn(answer) === form.choice && same(card.saved, form);
    return { card, ...(there ? { saved: answer } : { why: card.closed || card.gone ? card.part.problem.textContent : t("send.again") }) };
  });
  showSent();
  announce(outcomeWords());
}

const isRefused = ({ saved, lost }) => !saved && !lost;

/** All of it, for a screen reader. On the screen each row says that its answer went, and the ask who listens. */
function outcomeWords() {
  const { all } = outcome;
  const sent = all.filter(({ saved }) => saved).map(({ card }) => card.ask.title);
  const lost = all.filter((letter) => letter.lost).length;
  return [
    sent.length && t(outcome.at ? "send.sentTitlesByItself" : "send.sentTitles", { n: sent.length, titles: sent.join(", ") }),
    lost && unconfirmed(lost),
    ...all.filter(isRefused).map(({ card, why }) => t("send.notSentTitle", { title: card.ask.title, why })),
  ].filter(Boolean).join(" ");
}

const unconfirmed = (many) => t("send.unconfirmed", { n: many });

/** What the owner has to see: what no reply came for, and what was refused. */
function showSent() {
  const lost = outcome.all.filter((letter) => letter.lost).length;
  const not = outcome.all.filter(isRefused);
  byId("sent-text").textContent = lost ? unconfirmed(lost) : not.length ? t("send.notSent") : "";
  byId("sent-not").replaceChildren(...not.map(notSent));
  renderSending();
}

/** Its title leads to the card, which keeps what was prepared and says the rest. */
function notSent({ card, why }) {
  const show = el("button", { type: "button" }, quoted(card.ask.title));
  show.addEventListener("click", () => showCard(card.key));
  return el("li", {}, show, el("span", { className: "muted", textContent: why }));
}

function showCard(key) {
  const card = cards.get(key);
  if (card) goToCard(card);
}

/** This card has been `edited` or has left, so what was said of it is over. The rest stays until all of it is. */
function goneOnWith(card, edited) {
  if (!outcome || outcome.all.some(({ lost }) => lost)) return;
  const rest = outcome.all.filter((letter) => letter.saved || letter.card !== card);
  if (rest.length === outcome.all.length && !edited) return;
  outcome.all = rest;
  if (rest.every(({ saved }) => saved)) outcome = null;
  else showSent();
}

// ---- the control ----

function renderSending() {
  const many = preparedCards().length;
  // One that has just been refused for it is named above already.
  const unchecked = uncheckedCards().filter((card) => !outcome?.all.some((letter) => !letter.saved && letter.card === card));
  const open = [...cards.values()].some((card) => !card.closed && !card.gone);
  // In the archive it stands only for what is still to be sent.
  const needed = many || (isShared && preparedElsewhere().length) || busy === "sending" || outcome || (!place().archive && open);
  byId("sending").hidden = !signIn || !needed || !isListInSight();
  if (byId("sending").hidden) openHow("");
  byId("send-both").classList.toggle("idle", !many || busy === "sending");
  byId("send-both").classList.toggle("fills", wanted);
  const button = byId("send-all");
  // Not `disabled`: that would throw the keyboard out of it.
  button.ariaDisabled = String(!many || busy === "sending");
  const words = sendWords(many);
  if (button.textContent !== words) button.textContent = words;
  renderNotice(unchecked);
  renderElsewhere();
  renderWay();
  byId("send-auto").hidden = !wanted;
  byId("send-self-name").textContent = t(wanted ? "send.byItselfOn" : "send.byItselfOff");
  byId("by-itself").checked = wanted;
  byId("by-itself-text").textContent = t("send.byItselfAfter", { time: timeWords(quietTime) });
  renderTime();
}

/** With nothing prepared it says what went last, until the owner goes on. */
function sendWords(many) {
  if (busy === "sending") return t("send.busy");
  if (many) return t("send.answers", { n: many });
  const sent = outcome?.all.filter(({ saved }) => saved).length;
  if (!sent) return t("send.idle");
  return outcome.at ? t("send.sentAt", { n: sent, time: clockTime(outcome.at) }) : t("send.sent", { n: sent });
}

/** Beside the button, and only while there is something to do or to know. */
function renderNotice(unchecked) {
  const told = Boolean(outcome?.all.some(({ saved }) => !saved));
  byId("sent-text").hidden = byId("sent-not").hidden = byId("sent-close").hidden = !told;
  byId("send-unchecked").hidden = !unchecked.length;
  const why = unchecked.every((card) => card.old.length) ? "send.changed" : "send.check";
  byId("send-unchecked").textContent = t(why, { n: unchecked.length });
  byId("sent").hidden = !told && !unchecked.length;
  renderTrouble(unchecked);
}

/** What is ready in other projects stays, and this says so and leads there. */
function renderElsewhere() {
  const those = isShared ? preparedElsewhere() : [];
  const line = byId("send-elsewhere");
  line.hidden = !those.length;
  if (!those.length) return;
  const isOne = new Set(those.map(({ ask }) => projectOf(ask))).size === 1;
  line.textContent = t(isOne ? "send.elsewhere" : "send.elsewhereMany", { n: those.length });
}

/** What keeps answers here, in words so short that they and the longest button share one row at 320 px. */
function renderTrouble(unchecked) {
  const all = outcome?.all ?? [];
  const kinds = [
    ["send.few.lost", all.filter(({ lost }) => lost)],
    ["send.few.refused", all.filter(isRefused)],
    ["send.few.check", unchecked],
  ].filter(([, some]) => some.length);
  const many = kinds.reduce((sum, [, some]) => sum + some.length, 0);
  byId("send-trouble").textContent = many ? t(kinds.length === 1 ? kinds[0][0] : "send.few.check", { n: many }) : "";
}

/** These cards in the order of the list. */
function troubled() {
  const told = outcome?.all.filter(({ saved }) => !saved).map(({ card }) => card) ?? [];
  const follows = (a, b) => (a.item.compareDocumentPosition(b.item) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1);
  return [...new Set([...told, ...uncheckedCards()])].sort(follows);
}

const timeWords = (ms) => (ms % 60_000 ? t("time.forSeconds", { n: ms / 1_000 }) : t("time.forMinutes", { n: ms / 60_000 }));

/** Quiet: by the minute, and in the last one by ten seconds. */
const timeLeft = (ms) => (ms > 60_000 ? t("time.leftMinutes", { n: Math.ceil(ms / 60_000) }) : t("time.leftSeconds", { n: Math.max(1, Math.ceil(ms / 10_000)) * 10 }));

function renderTime() {
  const many = preparedCards().length;
  const going = many ? goingByItself().length : 0;
  const gone = Date.now() - quietSince;
  let note = "";
  if (!many && !busy) note = t("send.nothing");
  else if (wanted && many && !connected && !document.hidden) note = t("send.noLink");
  else if (wanted && many && !going) note = t("send.press");
  else if (wanted && going) note = t(going < many ? "send.someIn" : "send.in", { n: going, many, time: timeLeft(quietTime - gone) });
  if (byId("send-note").textContent !== note) byId("send-note").textContent = note;
  const filled = isCounting() ? Math.min(1, Math.max(0, gone / quietTime)) : 0;
  byId("send-both").style.setProperty("--filled", filled.toFixed(4));
}

// ---- the time without activity ----

function storedWish() {
  try {
    return localStorage.getItem(BY_ITSELF) === "yes";
  } catch {
    return false;
  }
}

function wish(yes) {
  wanted = yes;
  try {
    if (yes) localStorage.setItem(BY_ITSELF, "yes");
    else localStorage.removeItem(BY_ITSELF);
  } catch {
    // Storage is off: it lasts until the page is reloaded.
  }
  startAgain();
}

/**
 * What the list showed when the owner was last here. If it shows other projects now and they had no hand in that,
 * nothing goes by itself until they are back: they haven't seen what it would be. A template that says they are at
 * work doesn't count for that, nor does a page that has just been hidden.
 */
let listSeen = null;
const listNow = () => (isShared ? shownProject() : null);
const seesList = () => (listSeen = listNow());
const goingByItself = () => (listSeen === listNow() ? preparedCards().filter((card) => card.goesByItself) : []);
/** A hidden tab doesn't read the board, so it can't tell whether that is there: it tries when the time is over. */
const isCounting = () => Boolean(wanted && signIn && busy !== "sending" && (connected || document.hidden) && goingByItself().length);

function clocks() {
  return { wall: Date.now(), steady: performance.now() };
}

/**
 * The time since the last tick isn't the owner's quiet time: the computer slept, or its clock was set. On most
 * systems the steady clock stands still in a sleep. Where it doesn't, the tick comes too late.
 */
function hasSlept(now) {
  const passed = now.wall - ticked.wall;
  const drift = Math.abs(passed - (now.steady - ticked.steady));
  return drift > LONGEST_DRIFT || passed > LONGEST_TICK[document.hidden ? "hidden" : "shown"];
}

function startAgain() {
  quietSince = Date.now();
  warned = false;
  renderSending();
}

function tick() {
  if (busy === "reading") return;
  const now = clocks();
  const slept = hasSlept(now);
  ticked = now;
  if (slept || !isCounting()) {
    quietSince = now.wall;
    warned = false;
  }
  renderTime();
  if (!isCounting()) return;
  const left = quietTime - (now.wall - quietSince);
  if (left <= 0) sendByItself();
  else if (left <= quietTime / 6 && !warned) {
    warned = true;
    announce(t("send.soon", { n: goingByItself().length, time: timeLeft(left) }));
  }
}

/**
 * One tab after the other: their times end together, and each has to see what the one before has sent. Over
 * plain HTTP a browser offers this only on the board's own computer.
 */
function inTurn(run) {
  if (!navigator.locks) return run();
  return navigator.locks.request("keelboard.send-by-itself", { signal: AbortSignal.timeout(2 * SEND_LIMIT) }, run);
}

async function sendByItself() {
  const [since, by] = [quietSince, signIn];
  busy = "reading";
  try {
    // The owner has come back meanwhile, has pressed the button or signed out.
    await inTurn(() => readAndSend(() => quietSince !== since || busy !== "reading" || signIn !== by || !wanted));
  } catch (cause) {
    if (!(cause instanceof Unreadable) && cause?.name !== "TimeoutError") console.error(cause);
    // The time starts again, and so does the try.
    if (busy === "reading") quietSince = Date.now();
  } finally {
    // The owner may have pressed the button meanwhile.
    if (busy === "reading") busy = "";
  }
}

/** The board is read before, for this tab may be hidden: what was corrected, ended or answered elsewhere stays here. */
async function readAndSend(isOver) {
  const board = await readBoard(AbortSignal.timeout(SEND_LIMIT), true);
  if (hasSlept(clocks())) startAgain();
  if (isOver()) return;
  showBoard(board);
  const these = goingByItself();
  if (these.length) await deliver(these, true);
}

/** The owner is here, and the other tabs hear of it. */
function isHere() {
  const now = Date.now();
  quietSince = now;
  warned = false;
  renderTime();
  if (now - toldTabs < TICK && now >= toldTabs) return;
  toldTabs = now;
  tabs.postMessage(null);
}

/** Where the pointer was. A browser also reports a move when the page has moved under a pointer at rest. */
let pointer = "";
function hasMoved({ screenX, screenY }) {
  const at = `${screenX} ${screenY}`;
  if (at !== pointer) {
    isHere();
    seesList();
  }
  pointer = at;
}

/** Once every script is there. */
function watchOwner() {
  // `click` alone comes from a voice or a screen reader. Not `scroll`: the page scrolls by itself too, to keep
  // a text in its place.
  for (const sign of ["pointerdown", "wheel", "touchstart", "touchmove", "keydown", "input", "click"]) {
    window.addEventListener(sign, isHere, { capture: true, passive: true });
    // Behind what it does on the page: that may have led to another project.
    window.addEventListener(sign, seesList, { passive: true });
  }
  window.addEventListener("pointermove", hasMoved, { capture: true, passive: true });
  document.addEventListener("visibilitychange", () => {
    isHere();
    if (!document.hidden) seesList();
  });
  tabs.addEventListener("message", startAgain);
  window.addEventListener("storage", ({ key }) => {
    if (key !== BY_ITSELF && key !== null) return;
    wanted = storedWish();
    startAgain();
  });
  setInterval(tick, TICK);
}

// ---- its controls ----

byId("send-all").addEventListener("click", () => {
  const these = preparedCards();
  if (these.length && busy !== "sending") deliver(these);
  else if (!busy) announce(byId("send-note").textContent);
});
// A key that is held down goes on where it has led: from the × of what was sent to here, say.
byId("send-all").addEventListener("keydown", (event) => {
  if (event.repeat) event.preventDefault();
});
byId("by-itself").addEventListener("change", ({ target }) => wish(target.checked));
byId("send-unchecked").addEventListener("click", () => {
  const [card] = uncheckedCards();
  if (!card) return;
  showCard(card.key);
  const { keep, removeAll, extraDrop } = card.part;
  [...(card.old.length ? [keep, removeAll] : []), extraDrop].find((button) => !button.hidden).focus({ preventScroll: true });
});
byId("send-elsewhere").addEventListener("click", () => {
  const [card] = preparedElsewhere();
  if (card) goToCard(card);
});
byId("sent-close").addEventListener("click", () => {
  outcome = null;
  renderSending();
  byId(byId("sending").hidden ? "name" : "send-all").focus({ preventScroll: true });
});

/** The card that was shown last, so that the next press leads to the next one. */
let shown = null;
byId("send-trouble").addEventListener("click", () => {
  const all = troubled();
  shown = all[(all.indexOf(shown) + 1) % all.length] ?? null;
  if (shown) showCard(shown.key);
});

// ---- the way to the answer, in one column ----

const answerIn = ({ part }) => [part.options, part.chosen, part.note].find((node) => !node.hidden);

/** The open ask, if its answer is still below the screen. */
function cardAbove() {
  if (wide.matches || byId("sending").hidden || place().archive || !opened || opened.closed || opened.gone) return null;
  const end = innerHeight - byId("sending").offsetHeight;
  return answerIn(opened).getBoundingClientRect().top > end - 44 ? opened : null;
}

/** What is chosen, or why it can't go yet, in the ask's own text where it has one. */
function wayWords(card) {
  const { held: { choice, note, extra }, ask, old, blocked } = card;
  const told = outcome?.all.find((letter) => letter.card === card && !letter.saved);
  if (told) return [t(told.lost ? "way.lost" : "way.refused")];
  if (old.length) return [t("way.changed")];
  if (blocked) return [t(blocked === "long" ? "way.long" : "way.other")];
  const label = labelOf(ask, choice);
  if (label !== null) return tParts("options.chosen", { option: quoted(label) });
  if (note.trim()) return [t("way.words")];
  if (extra) return [t("way.template")];
  return [t(ask.options?.length ? "way.options" : "way.answer")];
}

/** Trouble in another ask comes first: that isn't on the screen at all. */
function renderWay() {
  const [way, trouble] = [byId("to-answer"), byId("send-trouble")];
  const card = trouble.textContent && troubled().some((other) => other !== opened) ? null : cardAbove();
  way.hidden = !card;
  trouble.hidden = !trouble.textContent || Boolean(card);
  if (!card) return;
  const words = el("span", {}, ...wayWords(card));
  if (way.textContent !== words.textContent) way.replaceChildren(words);
}

byId("to-answer").addEventListener("click", () => {
  const card = cardAbove();
  if (!card) return;
  const answer = answerIn(card);
  const first = answer.querySelector("input:checked") ?? answer.querySelector("input, button") ?? answer;
  first.focus({ preventScroll: true });
  // The chosen one is in sight also where the list is longer than the screen.
  for (const node of [answer, first.closest(".option") ?? first]) node.scrollIntoView({ block: "nearest" });
});
for (const sign of ["scroll", "resize"]) window.addEventListener(sign, renderWay, { passive: true });
// A picture has come, or an ask was opened.
new ResizeObserver(renderWay).observe(byId("open"));

// ---- the option, behind the small button ----

/** Long enough for the pointer to get from the button into what it has opened. */
const LEAVING = 400;
/** Why it is open: "pointer" and "focus" go with what brought them, "pressed" stays. Empty while it is closed. */
let how = "";
let leaving;

function openHow(why) {
  clearTimeout(leaving);
  how = why;
  byId("send-how").hidden = !why;
  byId("send-self").ariaExpanded = String(Boolean(why));
}

const inHow = (node) => byId("send-how").contains(node) || byId("send-self").contains(node);

byId("send-self").addEventListener("click", () => openHow(how === "pressed" ? "" : "pressed"));
byId("send-self").addEventListener("focus", ({ target }) => {
  if (!how && target.matches(":focus-visible")) openHow("focus");
});
// A finger also enters, and then presses.
byId("send-self").addEventListener("pointerenter", ({ pointerType }) => {
  if (!how && pointerType !== "touch") openHow("pointer");
});
// On its way from the small button the pointer may cross the other one.
for (const part of [byId("send-both"), byId("send-how")]) {
  part.addEventListener("pointerenter", () => clearTimeout(leaving));
  part.addEventListener("pointerleave", () => {
    if (how === "pointer") leaving = setTimeout(openHow, LEAVING, "");
  });
}
for (const part of [byId("send-self"), byId("send-how")]) {
  part.addEventListener("focusout", ({ relatedTarget }) => {
    if (how !== "pointer" && relatedTarget && !inHow(relatedTarget)) openHow("");
  });
}
document.addEventListener("pointerdown", ({ target }) => {
  if (how && !inHow(target)) openHow("");
});
document.addEventListener("keydown", ({ key }) => {
  if (key !== "Escape" || !how) return;
  if (byId("send-how").contains(document.activeElement)) byId("send-self").focus();
  openHow("");
});

/** After a sign-out nothing of it stays. What is prepared does, in `drafts`. */
function clearSending() {
  outcome = null;
  byId("sent-text").textContent = "";
  byId("sent-not").replaceChildren();
  renderSending();
}

/** A tab that is closed takes its texts along. A reload doesn't, but no browser says which of the two it is. */
window.addEventListener("beforeunload", (event) => {
  if (isLeavingForApp()) return;
  if (busy === "sending" || [...drafts.values()].some((draft) => !isBlank(draft))) event.preventDefault();
});
