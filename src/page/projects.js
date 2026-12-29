"use strict";

// The projects of the board (ADR-0025): how each is called, its mark, and which of them the page shows. With asks of
// one alone nothing of them shows: an ask is then its role's.

/** Kept in the tab only: a new one shows every project, so no ask stays out of sight for days. */
const ONLY_PROJECT = "keelboard.only-project";
/** So many colours a mark can have. After them they come again: the letters tell two projects apart. */
const COLOURS = 8;

/** Each by its key, as the board gives them: `{ name, refLinks, seen, letters }`. */
let projects = {};
/** Their keys, in the order in which the board has first seen them. */
let projectKeys = [];
/** Whether there are asks of more than one, the archive's included. */
let isShared = false;
/** The projects whose asks come from more than one role. */
let mixed = new Set();
/** How agents have said their roles (ADR-0026), by project and role: "Engineering". */
const saidRoles = new Map();
/** The names that more than one of them has. */
let twins = new Set();
/** The one that the owner has chosen, or null for all of them. */
let onlyProject = storedProject();
/** The ask that the owner had open in each, by its card's key. */
const leftAt = new Map();

function storedProject() {
  try {
    return sessionStorage.getItem(ONLY_PROJECT);
  } catch {
    return null;
  }
}

function keepProject(key) {
  // What is still to be played was done where the owner was: board.js.
  if (key !== onlyProject) playsNext = false;
  onlyProject = key;
  try {
    if (key === null) sessionStorage.removeItem(ONLY_PROJECT);
    else sessionStorage.setItem(ONLY_PROJECT, key);
  } catch {
    // Storage is off: it lasts until the page is reloaded.
  }
}

/** Text kept in the browser may be for an ask from before there were projects: that was the board's own. */
const projectOf = ({ project = "" }) => project;
const knownOf = (key) => (Object.hasOwn(projects, key) ? projects[key] : {});
const linksOf = (ask) => knownOf(projectOf(ask)).refLinks ?? {};

/** Of two with one name each has its key behind it: an answer for the wrong one would be worse than a long name. */
function projectName(key) {
  const { name } = knownOf(key);
  if (!name) return key || t("project.none");
  return twins.has(name) ? `${name} (${key})` : name;
}

const roleName = (project, role) => saidRoles.get(`${project}:${role}`) ?? role;

/**
 * Who asks: the role as the agent has said it, or else the title of its session. Beside a project another role shows
 * only where it says more than that. Without any of them it is the name that a role gets from its project.
 */
function roleIn(ask) {
  if (ask.who) return ask.who;
  const isPlain = ask.noRole || ask.role === projectOf(ask) || !mixed.has(projectOf(ask));
  return isShared && isPlain ? "" : roleName(projectOf(ask), ask.role);
}
/** Whose ask it is, in a word. */
const whose = (ask) => (isShared ? [projectName(projectOf(ask)), roleIn(ask)].filter(Boolean).join(" · ") : roleIn(ask));

/** What agents have said of themselves, also in the answers that they have relayed. */
function takeNames({ asks, answers }) {
  for (const ask of asks) if (ask.who && !ask.noRole) saidRoles.set(`${projectOf(ask)}:${ask.role}`, ask.who);
  for (const ask of asks) {
    const answer = Object.hasOwn(answers, ask.id) ? answers[ask.id] : null;
    if (isRelayed(answer)) answer.via.role = ask.who ?? roleName(projectOf(ask), answer.via.role);
  }
}

function takeProjects({ asks, projects: known = {} }) {
  projects = known;
  const names = Object.values(known).map(({ name }) => name).filter(Boolean);
  twins = new Set(names.filter((name, at) => names.indexOf(name) !== at));
  const roles = new Map();
  for (const ask of asks) roles.set(projectOf(ask), (roles.get(projectOf(ask)) ?? new Set()).add(ask.role));
  mixed = new Set([...roles.keys()].filter((key) => roles.get(key).size > 1));
  // One without a place is from a board that didn't give any. It comes last, and the rest goes on.
  const placeOf = (key) => knownOf(key).seen ?? Infinity;
  // The board's own has no key as long as it has no name, and counts only with an ask in it.
  const all = new Set([...Object.keys(known).filter(Boolean), ...roles.keys()]);
  projectKeys = [...all].sort((a, b) => (placeOf(a) === placeOf(b) ? (a < b ? -1 : 1) : placeOf(a) - placeOf(b)));
  if (isShared !== roles.size > 1) {
    isShared = roles.size > 1;
    // The filter was about something else. At the start it is the one from before the page was loaded again.
    if (isShared) keepRole("");
    if (started) keepProject(null);
  }
  document.body.classList.toggle("shared", isShared);
}

/** What the page is called: with one project after that. */
let pageName = byId("name").textContent;
function boardName(asks) {
  if (isShared) return t("board.name");
  const named = Object.keys(projects).filter((key) => projects[key].name);
  const [key] = asks.length ? [projectOf(asks[0])] : named.length === 1 ? named : [];
  return (key !== undefined && knownOf(key).name) || key || t("board.name");
}

// ---- which one the page shows ----

/** Where the owner is: in the project of the archive, in the chosen one, or in that of the open ask. */
const here = () => (place().archive ? archiveProject() : projectAtHand());
const projectAtHand = () => onlyProject ?? (opened ? projectOf(opened.ask) : (projectKeys[0] ?? ""));

function archiveProject() {
  const { project, id } = place();
  if (project !== null) return project;
  const [, inId] = /^([^:]+):/.exec(id ?? "") ?? [];
  return inId ?? (single ? projectOf(single.ask) : projectAtHand());
}

/** The one whose asks the list shows, or null for all of them. Beside an archive it has those of the same project. */
const shownProject = () => (place().archive ? archiveProject() : onlyProject);
const isOfShown = ({ ask }) => shownProject() === null || projectOf(ask) === shownProject();

/** With something in the list, in the order of the board. The others come behind them. */
function activeProjects() {
  const those = new Set([...cards.values()].filter((card) => !card.done).map(({ ask }) => projectOf(ask)));
  return projectKeys.filter((key) => those.has(key) || leftSources.has(`${key}:`));
}
const idleProjects = () => {
  const active = activeProjects();
  return projectKeys.filter((key) => !active.includes(key));
};

const cardsOf = (key) => [...cards.values()].filter(({ ask }) => key === null || projectOf(ask) === key);
const waitingIn = (key) => cardsOf(key).filter((card) => card.waiting).length;
const readyIn = (key) => cardsOf(key).filter((card) => card.prepared).length;
const hasNews = (key) => cardsOf(key).some((card) => card.isNew);
const endedIn = (key) => [...(latest?.values() ?? [])].filter(({ ask }) => projectOf(ask) === key).length;

/** The ask that opens with a project: where the owner has left it, or else the next one that needs them. None that was put off. */
function firstOf(key) {
  const those = ordered().filter((card) => (key === null || projectOf(card.ask) === key) && !card.done);
  const left = those.find((card) => card.key === leftAt.get(key));
  if (left && (left.waiting || left.isUnsent)) return left;
  return those.find(isUntouched) ?? (left?.postponed ? null : left) ?? those.find((card) => card.needsOwner) ?? null;
}

// ---- its mark ----

/** Two letters, given by the board. From one that gives none it is the start of the name. */
function lettersOf(key) {
  // The board's own as long as it has no name. No other one has a single sign.
  if (!key) return "?";
  const letters = [...projectName(key)].filter((letter) => /[\p{L}\p{N}]/u.test(letter));
  return knownOf(key).letters ?? letters.slice(0, 2).join("").toUpperCase();
}

function paint(node, key) {
  const at = (knownOf(key).seen ?? projectKeys.indexOf(key)) % COLOURS;
  node.style.setProperty("--colour", `var(--project-${Math.max(0, at)})`);
  return node;
}

/** Beside the name, or with the name for a screen reader: the letters alone say nothing to it. */
const chip = (key) => paint(el("span", { className: "chip", textContent: lettersOf(key), ariaHidden: "true" }), key);
