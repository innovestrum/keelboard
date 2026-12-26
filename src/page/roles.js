"use strict";

// Whose asks the list shows, and in which order (ADR-0009): a filter by role, or by project once there are several
// (ADR-0025), and asks about one topic next to each other. The filter hides no ask that is open or holds something the owner hasn't sent, so the button that
// sends counts nothing out of sight.

/** Kept in the tab only: a new one shows every role, so no ask stays out of sight for days. */
const ONLY_ROLE = "keelboard.only-role";
let onlyRole = storedRole();

function storedRole() {
  try {
    return sessionStorage.getItem(ONLY_ROLE) ?? "";
  } catch {
    return "";
  }
}

const isOfRole = ({ ask }) => !onlyRole || sourceOf(ask) === onlyRole;
const isListed = (card) => isOfRole(card) || card === opened || card.isUnsent;

function keepRole(role) {
  onlyRole = role;
  try {
    sessionStorage.setItem(ONLY_ROLE, role);
  } catch {
    // Storage is off: it lasts until the page is reloaded.
  }
}

/** With no role, or with the one that is shown already, all of them. */
function showOnly(role) {
  keepRole(role === onlyRole ? "" : role);
  if (!opened || !isOfRole(opened)) {
    const those = ordered().filter(isOfRole);
    const first = those.find(isUntouched) ?? those.find((card) => !card.done);
    if (first) openCard(first);
    showNothing();
  }
  count();
  showRow();
  renderArchive();
}

/** The board has asks of a second project now, or of one alone: the filter was about something else. */
function keepSource() {
  if (onlyRole && onlyRole.endsWith(":") !== isShared) keepRole("");
}

/** The owner has come back, and the role has nothing here any more: an empty list would hide what waits. */
function leaveEmptyRole() {
  const those = [...cards.values(), ...(isShared && place().archive ? (latest?.values() ?? []) : [])];
  if (!those.some(isOfRole)) keepRole("");
}

// ---- the order ----

const topicOf = ({ ask }) => ask.refs?.topic ?? null;
/** In two projects the same text is about two things. */
const thingOf = (card) => (topicOf(card) === null ? null : JSON.stringify([card.ask.project, topicOf(card)]));

/** As they arrived, and those about one topic with the first of them, whatever has become of each. */
function ordered() {
  const all = [...cards.values()];
  const places = new Map();
  all.forEach((card, at) => {
    const topic = thingOf(card);
    if (topic !== null && !places.has(topic)) places.set(topic, at);
  });
  const placeOf = new Map(all.map((card, at) => [card, places.get(thingOf(card)) ?? at]));
  return all.sort((a, b) => placeOf.get(a) - placeOf.get(b));
}

/** Rows of one topic beside each other are tied together, and the first one says what they are about. */
function tie(group) {
  const isSame = (a, b) => Boolean(a && b) && thingOf(a) !== null && thingOf(a) === thingOf(b);
  group.forEach((card, at) => {
    const [before, after] = [isSame(group[at - 1], card), isSame(card, group[at + 1])];
    card.item.classList.toggle("tied", before || after);
    card.item.classList.toggle("on", after);
    card.part.topic.hidden = before || !after;
    card.part.topic.textContent = before || !after ? "" : topicOf(card);
  });
}

// ---- the filter ----

/** Roles whose last ask has left the list by itself. Without their buttons all below would move under the owner's eyes. */
const leftRoles = new Set();
function keepRoleButton(role) {
  if (!byId("roles").hidden) leftRoles.add(role);
}

function dropLeftRoles() {
  if (!leftRoles.size) return;
  leftRoles.clear();
  renderRoles();
}

/** With one there is nothing to choose, and its name says nothing new in a row. */
function renderRoles() {
  const all = [...cards.values()];
  const kept = [...leftRoles].filter((source) => source.endsWith(":") === isShared);
  const inArchive = [...(latest?.values() ?? [])].map(({ ask }) => sourceOf(ask));
  const inList = new Set([...all.map(({ ask }) => sourceOf(ask)), ...(onlyRole ? [onlyRole] : []), ...kept]);
  // There the buttons are for its rows too.
  if (isShared && place().archive) for (const source of inArchive) inList.add(source);
  document.body.classList.toggle("roles", new Set([...inList, ...inArchive]).size > 1);
  const box = byId("roles");
  box.hidden = !signIn || inList.size < 2;
  const waiting = (source) => all.filter((card) => card.waiting && (!source || sourceOf(card.ask) === source)).length;
  const byName = (a, b) => sourceName(a).localeCompare(sourceName(b));
  const sources = box.hidden ? [] : ["", ...[...inList].sort(byName)];
  // The same buttons, or one would lose the focus with each update.
  const known = new Map([...box.children].map((chip) => [chip.dataset.source, chip]));
  const chips = sources.map((source) => {
    const chip = known.get(source) ?? chipOf(source);
    if (source) chip.firstChild.textContent = sourceName(source);
    chip.ariaPressed = String(source === onlyRole);
    chip.lastChild.textContent = waiting(source) || "";
    return chip;
  });
  if (chips.length === box.children.length && chips.every((chip, at) => chip === box.children[at])) return;
  const focused = document.activeElement;
  box.replaceChildren(...chips);
  if (chips.includes(focused)) focused.focus({ preventScroll: true });
}

function chipOf(source) {
  const chip = el("button", { type: "button" }, source ? quoted(sourceName(source)) : t("roles.all"), " ", el("span", {}));
  chip.dataset.source = source;
  chip.addEventListener("click", () => showOnly(source));
  return chip;
}
