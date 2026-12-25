"use strict";

// Whose asks the list shows, and in which order (ADR-0009): a filter by role, and asks about one topic next to
// each other. The filter hides no ask that is open or holds something the owner hasn't sent, so the button that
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

const isOfRole = (card) => !onlyRole || card.ask.role === onlyRole;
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
}

/** The owner has come back, and the role has nothing here any more: an empty list would hide what waits. */
function leaveEmptyRole() {
  if (![...cards.values()].some(isOfRole)) keepRole("");
}

// ---- the order ----

const topicOf = ({ ask }) => ask.refs?.topic ?? null;

/** As they arrived, and those about one topic with the first of them, whatever has become of each. */
function ordered() {
  const all = [...cards.values()];
  const places = new Map();
  all.forEach((card, at) => {
    const topic = topicOf(card);
    if (topic !== null && !places.has(topic)) places.set(topic, at);
  });
  const placeOf = new Map(all.map((card, at) => [card, places.get(topicOf(card)) ?? at]));
  return all.sort((a, b) => placeOf.get(a) - placeOf.get(b));
}

/** Rows of one topic beside each other are tied together, and the first one says what they are about. */
function tie(group) {
  const isSame = (a, b) => Boolean(a && b) && topicOf(a) !== null && topicOf(a) === topicOf(b);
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

/** With one role there is nothing to choose, and its name says nothing new in a row. */
function renderRoles() {
  const all = [...cards.values()];
  const inList = new Set([...all.map(({ ask }) => ask.role), ...(onlyRole ? [onlyRole] : []), ...leftRoles]);
  const inArchive = [...(latest?.values() ?? [])].map(({ ask }) => ask.role);
  document.body.classList.toggle("roles", new Set([...inList, ...inArchive]).size > 1);
  const box = byId("roles");
  box.hidden = !signIn || inList.size < 2;
  const waiting = (role) => all.filter((card) => card.waiting && (!role || card.ask.role === role)).length;
  const roles = box.hidden ? [] : ["", ...[...inList].sort()];
  // The same buttons, or one would lose the focus with each update.
  const known = new Map([...box.children].map((chip) => [chip.dataset.role, chip]));
  const chips = roles.map((role) => {
    const chip = known.get(role) ?? chipOf(role);
    chip.ariaPressed = String(role === onlyRole);
    chip.lastChild.textContent = waiting(role) || "";
    return chip;
  });
  if (chips.length === box.children.length && chips.every((chip, at) => chip === box.children[at])) return;
  const focused = document.activeElement;
  box.replaceChildren(...chips);
  if (chips.includes(focused)) focused.focus({ preventScroll: true });
}

function chipOf(role) {
  const chip = el("button", { type: "button" }, role ? quoted(role) : t("roles.all"), " ", el("span", {}));
  chip.dataset.role = role;
  chip.addEventListener("click", () => showOnly(role));
  return chip;
}
