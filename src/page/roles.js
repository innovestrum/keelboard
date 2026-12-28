"use strict";

// Whose asks the list shows, and in which order (ADR-0009): a filter by role, or by project once there are several
// (ADR-0025), and asks about one topic next to each other. A role hides no ask that is open or holds something the
// owner hasn't sent. A project hides all of the others, so what the list doesn't have isn't sent either (sending.js).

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

const isInView = (card) => (isShared ? isOfShown(card) : !onlyRole || card.ask.role === onlyRole);
const isListed = (card) => isInView(card) || (!isShared && (card === opened || card.isUnsent));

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
  if (!opened || !isInView(opened)) {
    const those = ordered().filter(isInView);
    const first = those.find(isUntouched) ?? those.find((card) => card.needsOwner || (opened && !card.done && !card.postponed));
    openCard(first ?? null);
    showNothing();
  }
  count();
  showRow();
}

/** The owner has come back, and the role has nothing here any more: an empty list would hide what waits. */
function leaveEmptyRole() {
  if (![...cards.values()].some(isInView)) keepRole("");
}

// ---- the order ----

const topicOf = ({ ask }) => ask.refs?.topic ?? null;
/** In two projects the same text is about two things. */
const thingOf = (card) => (topicOf(card) === null ? null : JSON.stringify([card.ask.project, topicOf(card)]));

/**
 * As they arrived, and those about one topic with the first of them, whatever has become of each. The asks of one
 * project stand beside each other, and the projects always in the same order.
 */
function ordered() {
  const all = [...cards.values()];
  const places = new Map();
  all.forEach((card, at) => {
    const topic = thingOf(card);
    if (topic !== null && !places.has(topic)) places.set(topic, at);
  });
  const placeOf = new Map(all.map((card, at) => [card, places.get(thingOf(card)) ?? at]));
  const projectAt = new Map(all.map((card) => [card, isShared ? projectKeys.indexOf(projectOf(card.ask)) : 0]));
  return all.sort((a, b) => projectAt.get(a) - projectAt.get(b) || placeOf.get(a) - placeOf.get(b));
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

/** What a button of the filter stands for: a project, or in one alone the role. A role's name has no `:`. */
const sourceOf = (ask) => (isShared ? `${projectOf(ask)}:` : ask.role);
/** Those whose last ask has left the list by itself. Without their buttons the others would move under the owner's eyes. */
const leftSources = new Set();

function dropLeftSources() {
  if (!leftSources.size) return;
  leftSources.clear();
  renderFilter();
}

/** The one that there is something to choose from: projects, roles, or none. */
function renderFilter() {
  renderHead();
  renderRoles();
}

/** With roles to choose from there is one project. */
const roleLabel = (role) => roleName(projectOf([...cards.values()][0]?.ask ?? {}), role);

/** With one there is nothing to choose, and its name says nothing new in a row. */
function renderRoles() {
  const all = isShared ? [] : [...cards.values()];
  const inArchive = isShared ? [] : [...(latest?.values() ?? [])].map(({ ask }) => ask.role);
  const kept = [...leftSources].filter((source) => !source.endsWith(":"));
  const inList = new Set([...all.map(({ ask }) => ask.role), ...(onlyRole ? [onlyRole] : []), ...kept]);
  // With several projects a role shows only where it says something: `roleIn`.
  const names = new Set(all.map(({ ask }) => roleIn(ask)));
  document.body.classList.toggle("roles", isShared || names.size > 1 || new Set([...inList, ...inArchive]).size > 1);
  const box = byId("roles");
  box.hidden = !signIn || isShared || inList.size < 2;
  const waiting = (role) => all.filter((card) => card.waiting && (!role || card.ask.role === role)).length;
  const roles = box.hidden ? [] : ["", ...[...inList].sort()];
  // The same buttons, or one would lose the focus with each update.
  const known = new Map([...box.children].map((button) => [button.dataset.role, button]));
  const buttons = roles.map((role) => {
    const button = known.get(role) ?? roleButton(role);
    button.ariaPressed = String(role === onlyRole);
    button.lastChild.textContent = waiting(role) || "";
    return button;
  });
  inPlaceOf(box, buttons);
}

function roleButton(role) {
  const button = el("button", { type: "button" }, role ? quoted(roleLabel(role)) : t("roles.all"), " ", el("span", {}));
  button.dataset.role = role;
  button.addEventListener("click", () => showOnly(role));
  return button;
}

/** Puts these nodes into the box, and only if they aren't there: what has the focus keeps it. */
function inPlaceOf(box, nodes) {
  if (nodes.length === box.children.length && nodes.every((node, at) => node === box.children[at])) return;
  const focused = document.activeElement;
  box.replaceChildren(...nodes);
  if (focused !== document.activeElement && box.contains(focused)) focused.focus({ preventScroll: true });
}
