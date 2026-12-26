"use strict";

// The projects of the board (ADR-0025). With asks of one alone nothing of them shows: an ask is then its role's.

/** Each by its key, as the board gives them: `{ name, refLinks }`. */
let projects = {};
/** Whether there are asks of more than one, the archive's included. */
let isShared = false;
/** The projects whose asks come from more than one role. */
let mixed = new Set();

/** The names that more than one of them has. */
let twins = new Set();

/** Of two with one name each has its key behind it: an answer for the wrong one would be worse than a long name. */
function projectName(key) {
  const name = Object.hasOwn(projects, key) && projects[key].name;
  if (!name) return key || t("project.none");
  return twins.has(name) ? `${name} (${key})` : name;
}
/** Text kept in the browser may be for an ask from before there were projects: that was the board's own. */
const linksOf = ({ project = "" }) => (Object.hasOwn(projects, project) ? projects[project].refLinks : {});

/** What the filter goes by: the project, or in one alone the role. A role's name has no `:`. */
const sourceOf = ({ project = "", role }) => (isShared ? `${project}:` : role);
const sourceName = (source) => (source.endsWith(":") ? projectName(source.slice(0, -1)) : source);

/** Whose ask it is, in a word. The plugin names a role after its project, and that says nothing more. */
function whose({ project = "", role }) {
  if (!isShared) return role;
  return mixed.has(project) && role !== project ? `${projectName(project)} · ${role}` : projectName(project);
}

/** The text for asks of projects in place of the one for roles. */
const bySource = (key) => (isShared ? `${key}Project` : key);

function takeProjects({ asks, projects: known = {} }) {
  projects = known;
  const names = Object.values(known).map(({ name }) => name);
  twins = new Set(names.filter((name, at) => names.indexOf(name) !== at));
  const roles = new Map();
  for (const { project = "", role } of asks) roles.set(project, (roles.get(project) ?? new Set()).add(role));
  isShared = roles.size > 1;
  mixed = new Set([...roles.keys()].filter((key) => roles.get(key).size > 1));
  document.body.classList.toggle("shared", isShared);
}

/** What the page is called: after its project while it has only one. */
function boardName(asks) {
  if (isShared) return t("board.name");
  const named = Object.keys(projects).filter((key) => projects[key].name);
  const [key] = asks.length ? [asks[0].project ?? ""] : named.length === 1 ? named : [];
  return (key !== undefined && Object.hasOwn(projects, key) && projects[key].name) || key || t("board.name");
}
