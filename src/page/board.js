"use strict";

// The board's default page (ADR-0009): the list of asks with the open one beside it, kept up to date. The scripts
// beside this one are loaded before it, and it starts them.

const list = byId("list");
const cards = new Map();
/** The one whose question and answer show, or null. */
let opened = null;
/** The last ask was answered here, and the page has seen nothing come since. It holds while the owner looks at one that is done. */
let hasAnswered = false;
/** The place without an open ask plays its picture when it shows next: the open ask is done, or the page has just loaded. */
let playsNext = false;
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
  byId("open").append(card.root);
  return card;
}

/** Shows this ask in place of the one before, which keeps all that was marked. `byItself`: the owner had no hand in it. */
function openCard(card, byItself = false) {
  const before = opened;
  asking?.arm(false);
  if (before === card) {
    // The owner may come back to it out of the archive of another project.
    if (card && isShared && noteOpened(card, before)) count();
    return;
  }
  opened = card;
  over = null;
  if (!byItself) [ledFrom, ledAt] = [null, -Infinity];
  showLed();
  before?.toggle(false);
  card?.toggle(true);
  if (card) noteOpened(card, before);
  // It stayed only because the owner looked at it.
  if (before?.done) restList();
  // It is in the list for as long as it is open, and not folded away with what was put off or sent.
  if (onlyRole || isShared || [before, card].some((one) => one?.postponed || one?.answered)) count();
  if (place().ask !== null) nameAsk(card);
  showNothing();
  if (!byItself || !isAtList()) showRow();
  renderWay();
  renderKeys();
}

/** Its project shows now, and it is the one to come back to there. True if another one was chosen before. */
function noteOpened(card, before) {
  noteOrder(card);
  const key = projectOf(card.ask);
  leftAt.set(key, card.key);
  const isAnother = isShared && onlyProject !== null && onlyProject !== key;
  if (isAnother) keepProject(key);
  card.part.meta.classList.toggle("moved", isShared && Boolean(before) && projectOf(before.ask) !== key);
  if (card.isNew) {
    card.isNew = false;
    card.render();
  }
  return isAnother;
}

const laterOnes = () => lastFirst(ordered().filter((card) => isListed(card) && card.postponed));

/** Whether an ask waits for the owner, is put off, or was sent back and only waits for its agent. */
const isAnyLeft = () => [...cards.values()].some((card) => card.needsOwner || (!card.done && (card.postponed || card.isSentBack)));

/**
 * Without an open ask its place names the sessions that wait in their chats, or else says that nothing does. It leads on
 * to a project where an ask waits, or a session, and names what was put off.
 */
function showNothing() {
  // For good: what comes and is withdrawn again wasn't answered.
  hasAnswered &&= !isAnyLeft();
  byId("nothing").hidden = !signIn || !started || place().archive || Boolean(opened);
  if (byId("nothing").hidden) {
    // What was done beside the archive is still to be played after it.
    playsNext &&= place().archive && !opened;
    calm.stop();
    return;
  }
  const hasSessions = showWaitsHere();
  for (const id of ["nothing-picture", "nothing-text"]) byId(id).toggleAttribute("hidden", hasSessions);
  // What isn't seen yet is played once nothing waits any more.
  if (hasSessions) calm.stop();
  else if (playsNext) calm.play();
  else calm.show();
  playsNext &&= hasSessions;
  const isOne = isShared && onlyProject !== null;
  byId("nothing-whose").hidden = !isOne;
  byId("nothing-whose").replaceChildren(...(isOne ? [chip(onlyProject), ...tParts("ask.fromProject", { project: el("bdi", { className: "project", textContent: projectName(onlyProject) }) })] : []));
  const empty = () => (!isShared && onlyRole ? t("list.emptyRole", { role: roleLabel(onlyRole) }) : t("list.empty"));
  byId("nothing-text").textContent = hasAnswered && !inChat.length ? t("list.answered") : isOne ? t("list.emptyProject") : empty();
  byId("nothing-more").textContent = t(hasSessions ? "list.answeredAsks" : hasAnswered || isOne ? "list.newAsk" : "list.newOne");
  byId("nothing-more").hidden = hasSessions && !hasAnswered;
  const later = laterOnes().length;
  byId("nothing-later").hidden = !later;
  byId("nothing-later").textContent = later ? t("list.countLater", { n: later }) : "";
  const next = isOne ? (projectKeys.find((key) => waitingIn(key)) ?? inChat.map(projectOf).find((key) => key !== onlyProject)) : undefined;
  byId("nothing-next").hidden = next === undefined;
  if (next === undefined) return;
  byId("nothing-next").dataset.key = next;
  byId("nothing-next").textContent = t(waitingIn(next) ? "project.next" : "project.nextChat", { name: projectName(next), n: waitingIn(next) });
}

/** The owner goes to this ask, and the keyboard and a screen reader go along: its question is next, then its answer. */
function goToCard(card, byItself) {
  if (place().archive) {
    // It has ended since the owner went there, and with this it goes from the open ones.
    if (card.done) {
      goTo(card.closed && !card.gone ? archiveAddress(card.ask.id) : "");
      return;
    }
    goTo("", true);
  }
  openCard(card, byItself);
  nameAsk(card);
  // In one column the page may stand anywhere.
  const { top } = card.root.getBoundingClientRect();
  if (top < 0 || top > innerHeight / 2) card.root.scrollIntoView();
  card.part.heading.focus({ preventScroll: true });
}

const isUntouched = (card) => card.waiting && !card.draft;

/** Those behind `from`, and those before it. */
function around(from) {
  const all = ordered();
  const at = all.indexOf(from);
  return [all.slice(at + 1), all.slice(0, at)];
}

/** The next ask that nothing is prepared for, after `from` and then from the top, if there is one. */
const nextAfter = (from) => around(from).flat().find((card) => isListed(card) && isUntouched(card));

/** With none of these: what still needs the owner in another way. Not what is on its way. */
const leftAfter = (from) => around(from).flat().find((card) => isListed(card) && card.needsOwner && !card.sending) ?? null;

/**
 * The last answer has gone, one of `these`: the place that says so takes the place of the open ask. Not over a picture
 * in the full window, in the archive, or while the owner writes in another field.
 */
function goToEnd(these) {
  if (!opened || opened.needsOwner || leftAfter(opened)) return;
  // Also if the page can't go there yet: the agent may end the ask before it can.
  hasAnswered = opened.answered && !isAnyLeft();
  if (place().archive || fullStage()) return;
  if (isText(document.activeElement) && focusElsewhere(these)) return;
  // To come back to its project isn't to come back to it.
  leftAt.delete(projectOf(opened.ask));
  playsNext = true;
  openNothing();
}

/** Whether the owner is at the page, or may be in the chat or at another tab. */
const isInFront = () => !document.hidden && document.hasFocus();

/** When the page has led on by itself last: a press on its way was meant for the ask before. */
let ledAt = -Infinity;

/**
 * The open ask was there to be answered and isn't any more, though nobody has answered it here: to the one that
 * replaces it, or else as after sending. It waits while the owner is in a text, a template, the full window or the
 * archive, or is about to remove an ask. `focused` had the focus before the board was read. `wasLost`: the answer from here has arrived after all.
 */
function leadOn({ wasLost }, focused) {
  if (wasLost) hasAnswered = opened.answered && !opened.isSentBack && !isAnyLeft();
  if (place().archive) return false;
  if (fullStage() || (isInFront() && !arrived && (asking || isText(focused) || focused.matches(".stage .frame")))) return false;
  const from = opened;
  const newer = [...cards.values()].find((card) => card.ask.id === from.ask.replacedBy && isListed(card) && card.needsOwner);
  const next = newer ?? nextAfter(from) ?? leftAfter(from);
  // Not at its row: there the list keeps the keyboard, and what ended stays under it.
  const isAtIt = focused === document.body || from.root.contains(focused);
  ledFrom = wasLost ? null : from;
  ledAt = performance.now();
  if (!next) {
    playsNext = true;
    openNothing(isAtIt, true);
  } else if (isAtIt) goToCard(next, true);
  else {
    openCard(next, true);
    nameAsk(next);
  }
  // In one column it stands above the ask.
  if (isAtIt) byId("led").scrollIntoView({ block: "nearest" });
  return true;
}

/** The open ask that is over, while the page can't lead on from it yet. */
let over = null;
/** The open ask as it stands before the board is read. */
const openedNow = () => opened && { card: opened, needsOwner: opened.needsOwner, postponed: opened.postponed, done: opened.done, wasLost: opened.told === "lost" };
/** It is over since, and the owner hasn't come to it when it was. What they have taken back they can still put back there. */
const isOver = ({ card, needsOwner, postponed, done }) => card === opened && !card.needsOwner && !(card.undo && !card.closed && !card.gone) && (card === over || needsOwner || (postponed && !card.postponed) || (!done && card.done));

/** What opens in place of `from` when none waits: the next that needs the owner in another way. */
function nearest(from) {
  const [behind, before] = around(from);
  return [...behind, ...before.reverse()].find((card) => isListed(card) && card.needsOwner) ?? null;
}

/** Whether the owner is at something else than these cards: then the focus stays there. */
function focusElsewhere(these) {
  const { activeElement: focused, body } = document;
  return focused !== body && !these.some((card) => card.holds(focused));
}

// ---- the rows ----

/** In the order in which they stand. */
const GROUPS = ["waiting", "others", "ended", "later", "sent"];
function cardsIn(group) {
  const those = ordered().filter((card) => card.group === group && isListed(card));
  return QUIET[group] ? lastFirst(those) : those;
}

/** Each row in its group. The open one stays where it is on the screen, whatever comes in before it. */
function arrange() {
  const focused = document.activeElement;
  const at = opened?.item.getBoundingClientRect();
  const wasInList = list.contains(opened?.item ?? null);
  const height = lowerHeight();
  showWaits();
  let moved = false;
  if (isAtList()) {
    holdsEnded = true;
    restList();
  }
  for (const group of GROUPS) {
    const those = cardsIn(group);
    const lines = QUIET[group];
    for (const card of those) {
      card.placedIn = group;
      card.part.title.title = lines?.titleOf(card) ?? "";
    }
    // Where each has one line, there is none for a topic.
    for (const together of lines ? those.map((card) => [card]) : [those]) tie(together);
    lines?.show(those, focused);
    const rows = those.map(({ item }) => item);
    const shown = byId(`list-${group}`);
    if (rows.length !== shown.children.length || rows.some((row, i) => row !== shown.children[i])) {
      shown.replaceChildren(...rows);
      moved = true;
    }
    if (!lines && group !== "waiting") byId(`title-${group}`).hidden = !rows.length;
  }
  showLaterRest();
  fitLower();
  moved ||= lowerHeight() !== height;
  if (asking && !asking.item.isConnected) asking.arm(false);
  if (!moved) return;
  if (focused !== document.activeElement) focused.focus({ preventScroll: true });
  if (!at?.width) {
    // Not under the pointer or the keyboard.
    if (!isAtList()) showRow();
    return;
  }
  const now = opened.item.getBoundingClientRect();
  // The list shows another project now.
  if (!now.width) return;
  // In one column the lower part isn't in the strip.
  if (wasInList && list.contains(opened.item)) list.scrollBy(now.left - at.left, now.top - at.top);
  else showRow();
}

/** Brings the row of the open ask into sight, in the list only: the page stays where it is. */
function showRow() {
  if (!opened?.item.offsetParent || !list.contains(opened.item)) return;
  const row = opened.item.getBoundingClientRect();
  const box = list.getBoundingClientRect();
  const over = (from, to, start, end) => (from < start ? from - start - 12 : Math.max(0, to - end + 12));
  list.scrollBy(over(row.left, row.right, box.left, box.right), over(row.top, row.bottom, box.top, box.bottom));
}

/** After every change to what waits, is put off or is prepared. */
function count() {
  const all = [...cards.values()];
  if (!isShared) countRoles(all);
  const untouched = all.filter((card) => isListed(card) && isUntouched(card));
  // A button that led nowhere else would look like the one that sends (#195).
  for (const card of all) card.part.next.hidden = card.closed || card.gone || !untouched.some((other) => other !== card);
  renderFilter();
  arrange();
  renderSending();
  renderKeys();
}

function countRoles(all) {
  const waiting = all.filter((card) => card.waiting && isInView(card)).length;
  const later = all.filter((card) => card.postponed && isInView(card)).length;
  const others = all.filter((card) => card.waiting && !isInView(card)).length;
  const text = waiting ? t("list.waiting", { n: waiting }) : t(hasWaits() ? "list.empty" : "list.nothing");
  const more = others ? [el("span", { textContent: ` · ${t("list.countOthers", { n: others })}` })] : [];
  const box = byId("count");
  box.classList.remove("lost");
  box.title = box.dataset.drawn = "";
  box.replaceChildren(later ? `${text} · ${t("list.countLater", { n: later })}` : text, ...more);
}

function showBoard(board) {
  const focused = document.activeElement;
  const owner = [...cards.values()].find((card) => card.holds(focused));
  takeNames(board);
  takeProjects(board);
  takeWaits(board);
  pageName = boardName(board.asks);
  if (!isShared) byId("name").textContent = pageName;
  clockAhead = Date.parse(board.now) - Date.now();
  inPlace(() => showAsks(board));
  if (board.autoSendSecs) quietTime = board.autoSendSecs * 1_000;
  settleSending();
  if (!started) seesList();
  if (!started) playsNext = !place().archive;
  started = true;
  followArchive();
  showArchive(board);
  arrived = false;
  showNothing();
  showLed();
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
  const before = openedNow();
  const focused = document.activeElement;
  for (const ask of asks) {
    const known = cards.get(keyOf(ask));
    // Its own reply says more than this board, which may be older than the answer.
    if (known?.sending) continue;
    // What ended before is in the archive, unless text for it wasn't sent.
    if (!known && ask.status !== "open" && !drafts.has(keyOf(ask))) continue;
    if (!known && ask.status === "open") fresh.push(isInView({ ask }) ? ask.title : t(isShared ? "list.notShownProject" : "list.notShown", { title: ask.title, role: whose(ask) }));
    // `constructor` is a valid id, and every object inherits something under that name.
    const answer = Object.hasOwn(answers, ask.id) ? answers[ask.id] : null;
    const [, project = ""] = /^([^:]*:)/.exec(ask.id) ?? [];
    const agent = `${project}${ask.role}`;
    // An ask of a session says it itself: another session of the role is told nothing of the answer.
    const heard = ask.listening ?? (Object.hasOwn(listening, agent) ? listening[agent] : "unknown");
    const card = known ?? add(ask);
    if (!known && isShared && started) card.isNew = true;
    card.show(ask, answer, heard);
  }
  dropGone(asks);
  tellWhoListens();
  if (!started) bringBackDrafts(asks);
  else {
    over = before && isOver(before) && !leadOn(before, focused) ? opened : null;
    const led = ledFrom && ledFrom === before?.card ? `${ledFrom.ask.title}: ${ledWords(ledFrom)}` : "";
    const news = [led, fresh.length && t("list.new", { titles: fresh.join(", ") })].filter(Boolean);
    if (news.length) announce(news.join(" "));
  }
  if (arrived) {
    tidy();
    leaveEmptyRole();
  }
  if (!opened && !openNamed()) openFirst();
}

/** Of what has just been sent: whether an agent listens, once for all if they fare the same. */
function tellWhoListens() {
  const told = [...cards.values()].filter((card) => card.untold && card.heard && !card.sending);
  if (!told.length) return;
  const fates = new Set(told.map((card) => card.fate()));
  const words = fates.size === 1 ? [...fates] : told.map((card) => `${card.ask.title}: ${card.fate()}`);
  // Said a moment ago and not read out yet.
  if (outcome) words.unshift(outcomeWords());
  announce(words.join(" ").replaceAll("`", ""));
  for (const card of told) card.untold = false;
}

/** The owner goes on: what has ended leaves, the open one too. */
function tidy() {
  if (over && over === opened) leadOn({}, document.activeElement);
  for (const card of [...cards.values()]) if (card.done && card !== over) card.discard();
  dropLeftSources();
}

/** So long the list rests before what has ended leaves it: after the end, and after the owner was last at the list. */
const REST = 5_000;
let resting;

/** The lower part is one of its own in one column, and else it is in the list. */
const LISTS = [list, ...LOWER];
/** A mouse over it, or a finger on it. Not `:hover`: that stays where a finger was last. */
let isPointedAt = false;
const isAtList = () => isPointedAt || LISTS.some((part) => part.contains(document.activeElement));
/** The owner is at the list or has just left it: an ended row keeps its place until the list has rested. */
let holdsEnded = false;

function restList() {
  clearTimeout(resting);
  resting = setTimeout(clearList, REST);
}

/** By itself, so the open ask stays, and nothing moves under the pointer or loses the focus. */
function clearList() {
  if (isAtList()) {
    restList();
    return;
  }
  holdsEnded = false;
  for (const card of [...cards.values()]) {
    if (!card.done || card === opened) continue;
    if (isShared || !byId("roles").hidden) leftSources.add(sourceOf(card.ask));
    card.discard();
  }
  arrange();
  renderHead();
}

function dropGone(asks) {
  const keys = new Set(asks.map(keyOf));
  const ids = new Set(asks.map((ask) => ask.id));
  for (const card of [...cards.values()]) {
    if (keys.has(card.key) || card.gone || card.sending) continue;
    card.leave(ids.has(card.ask.id));
  }
}

/** Text kept over a reload shows again, also when its ask has left meanwhile. */
function bringBackDrafts(asks) {
  const ids = new Set(asks.map((ask) => ask.id));
  for (const [key, { ask }] of [...drafts]) {
    if (cards.has(key)) continue;
    const card = add(ask);
    if (!card.leave(ids.has(ask.id))) card.discard();
  }
}

/**
 * While nothing is open: what the owner has begun and can't send as it is, or else the first that waits. One that was
 * answered or put off doesn't open by itself, nor does one of another role than the chosen one.
 */
function openFirst() {
  const all = ordered().filter((card) => isInView(card) && !card.sending);
  const first = [(card) => card.draft && !card.prepared, isUntouched, (card) => card.needsOwner].map((is) => all.find(is)).find(Boolean);
  openCard(first ?? null, true);
}

/** An update must not throw the keyboard back to the top of the page. */
function keepFocus(focused, owner) {
  if (!owner?.root.isConnected) return;
  if (document.activeElement === focused && !focused.closest("[hidden]") && !focused.disabled) return;
  // What was drawn anew has given it on already: `nameSession`.
  if (document.activeElement !== focused && owner.holds(document.activeElement)) return;
  // The ask itself has gone to the background with its focus.
  if (!owner.expanded) return;
  const options = [...owner.part.options.querySelectorAll("input:enabled")];
  const option = focused.type === "radio" && options.find((input) => input.value === focused.value);
  // The frame of a template is loaded anew with a corrected ask. The owner stays where they are looking.
  (option || owner.part.heading).focus({ preventScroll: focused.matches(".stage .frame") });
}

// ---- live updates ----

function link(problem) {
  connected = !problem;
  trouble = problem;
  if (isShared && signIn) renderCount();
  byId("link").classList.toggle("lost", Boolean(problem));
  const text = problem || t("link.live");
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
      link(cause instanceof Unreadable ? cause.message : t("link.failed"));
      await pause(PAUSES[Math.min(failures++, PAUSES.length - 1)], signal);
    }
  }
}

// Of a finger that swipes the browser says that its pointer has left. Its touch goes on.
for (const part of LISTS) {
  const isInList = () => part !== list && list.contains(part);
  for (const [sign, isOn] of [["pointerenter", true], ["pointerleave", false], ["touchstart", true], ["touchend", false], ["touchcancel", false]]) {
    part.addEventListener(sign, ({ pointerType }) => {
      if (pointerType !== "touch" && !isInList()) isPointedAt = isOn;
    }, { passive: true });
  }
  for (const sign of ["pointerleave", "touchend", "touchcancel", "focusout"]) {
    part.addEventListener(sign, () => {
      if (isInList()) return;
      holdsEnded = true;
      restList();
      foldWaits();
    }, { passive: true });
  }
}
list.addEventListener("scroll", restList, { passive: true });
new ResizeObserver(fitLower).observe(list);
byId("nothing-later").addEventListener("click", () => {
  const [card] = laterOnes();
  if (card) goToCard(card);
});
byId("nothing-next").addEventListener("click", ({ currentTarget: { dataset: { key } } }) => {
  goProject(key);
  // To its sessions, and not to an ask that was sent and left open there.
  if (!waitingIn(key)) goHome();
});
wide.addEventListener("change", () => {
  renderHead();
  renderSending();
  showRow();
  renderWay();
});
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
