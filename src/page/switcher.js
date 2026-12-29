"use strict";

// From one project to another, once the board has several (ADR-0025): the name at the top with the list behind it,
// the row of marks below, the keys, and the archive of each. Whatever leads to a project leaves what was marked and
// written in the others as it is.

/** The width of a mark in the row with the room after it, and that of the key at the end. */
const MARK = 27;
const KEY = 28;
/** From this width of the list on the line with the number has room for whole words and what waits elsewhere. */
const ROOMY = 260;
/** With more projects than this a field to look for one stands above the list. */
const FEW = 7;
/** The parts of the picture for each. */
const ICONS = {
  one: "M3 7a2 2 0 0 1 2-2h4l2 2.5h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  all: "M7 6a2 2 0 0 1 2-2h3l2 2h5a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2zM3 9v9a2 2 0 0 0 2 2h12",
  archive: "M3 5h18v4H3zM5 9v10h14V9M10 13h4",
};

const chooser = byId("chooser");
/** Why the page isn't up to date, or nothing. */
let trouble = "";
/** The project of the archive in which the owner was last. */
let archiveOf = null;

function icon(name) {
  const node = byId("icon").content.firstElementChild.cloneNode(true);
  node.firstElementChild.setAttribute("d", ICONS[name]);
  return node;
}

// ---- moving ----

/** To this project, or with null to all of them. In the archive it is the archive of that one. */
function goProject(key) {
  closeChooser();
  if (place().archive) {
    if (key !== null) goTo(archiveHome(key));
    return;
  }
  keepProject(key);
  const card = key === null && opened ? opened : firstOf(key);
  if (card) goToCard(card);
  else openNothing();
  showNothing();
  count();
  showRow();
}

/** The project has nothing to show, and its place says so. */
function openNothing(takesFocus = true, byItself = false) {
  openCard(null, byItself);
  nameAsk(null);
  if (takesFocus) byId("nothing").focus({ preventScroll: true });
}

function stepProject(by) {
  const active = activeProjects();
  const inArchive = place().archive;
  const all = inArchive ? [...active, ...idleProjects()] : [null, ...active];
  const now = inArchive ? archiveProject() : onlyProject;
  if (!all.includes(now)) all.push(now);
  goProject(all.at((all.indexOf(now) + by) % all.length));
}

/** The address of the archive: with several projects each has its own. */
const archiveHome = (key = here()) => (isShared ? `#archive/${key}:` : "#archive");

/** What is chosen goes along into the archive of another project. An address without one is that of the project at hand. */
function followArchive() {
  const { archive, project, id } = place();
  if (!isShared || !archive) return;
  if (project === null && id === null) history.replaceState(history.state, "", archiveHome());
  archiveOf = archiveProject();
  if (onlyProject !== null) keepProject(archiveOf);
}

/** Out of the archive into the open asks of the same project. */
function leaveArchive() {
  const from = archiveOf;
  archiveOf = null;
  if (!isShared || from === null || (opened && projectOf(opened.ask) === from)) return;
  const card = firstOf(from);
  if (card || onlyProject !== null) openCard(card);
}

// ---- the top of the list ----

/** The list has several projects beside each other: then each row has the mark of its own. */
const isAllShown = () => isShared && shownProject() === null;

/** With several projects: the one that shows, or all, and what stands below that. */
function renderHead() {
  document.body.classList.toggle("all", isAllShown());
  byId("marks").hidden = !signIn || !isShared;
  if (!signIn) return;
  if (!isShared) {
    resetHead();
    return;
  }
  renderSwitch();
  renderMarks();
  renderCount();
  renderArchiveLink();
  const isLong = longInRow();
  for (const card of cards.values()) card.renderMark(isLong);
  if (chooser.open) renderChooser();
}

/** As the page is written, for a board with one project. */
function resetHead() {
  closeChooser();
  for (const card of cards.values()) card.mark?.remove();
  if (byId("name").contains(switcher)) byId("name").textContent = pageName;
  byId("archive-word").textContent = t("archive.name");
  byId("archive-whose").hidden = true;
  byId("archive-link").href = "#archive";
  byId("archive-link").title = "";
}

const switcher = el("button", { type: "button", id: "switch", ariaHasPopup: "dialog" });
switcher.addEventListener("click", openChooser);

function renderSwitch() {
  const key = shownProject();
  const text = key === null ? t("project.all") : projectName(key);
  const isMark = !wide.matches && key !== null;
  const drawn = JSON.stringify([text, place().archive, isMark && lettersOf(key)]);
  switcher.ariaExpanded = String(chooser.open);
  if (switcher.dataset.drawn !== drawn) {
    switcher.dataset.drawn = drawn;
    const sign = isMark ? chip(key) : icon(place().archive ? "archive" : key === null ? "all" : "one");
    switcher.replaceChildren(sign, el("bdi", { textContent: text }), byId("chevron").content.cloneNode(true));
    switcher.title = text;
  }
  if (!byId("name").contains(switcher)) byId("name").replaceChildren(switcher);
}

/** So many marks have room in the row, "All" and the last button left out. */
function roomForMarks() {
  const { width } = byId("list").getBoundingClientRect();
  return Math.max(1, Math.floor((width - 24 - KEY + 3) / MARK) - 1);
}

/** Those with something in the list, as far as there is room. The rest stands behind a number, which opens the list. */
function renderMarks() {
  const box = byId("marks");
  if (!wide.matches) return;
  const now = shownProject();
  const all = activeProjects();
  if (now !== null && !all.includes(now)) all.push(now);
  const room = roomForMarks();
  const isCut = all.length < projectKeys.length || all.length > room;
  const those = all.slice(0, isCut ? Math.max(1, room - 1) : room);
  if (now !== null && !those.includes(now)) those[those.length - 1] = now;
  const known = new Map([...box.children].map((node) => [node.dataset.key, node]));
  const nodes = [known.get("all") ?? markOfAll(), ...those.map((key) => known.get(`${key}:`) ?? markIn(key))];
  nodes[0].ariaPressed = String(now === null);
  nodes[0].disabled = place().archive;
  for (const [at, key] of those.entries()) {
    const node = nodes[at + 1];
    const [button, name] = node.children;
    paint(node, key).style.setProperty("--at", at + 1);
    button.firstChild.data = lettersOf(key);
    button.ariaPressed = String(key === now);
    button.ariaLabel = t(hasNews(key) ? "project.markNew" : "project.mark", { name: projectName(key), n: waitingIn(key) });
    button.classList.toggle("new", hasNews(key) && key !== now);
    name.lastChild.textContent = projectName(key);
  }
  const rest = projectKeys.length - those.length;
  if (rest) {
    const more = known.get("more") ?? restOfMarks();
    more.textContent = `+${rest}`;
    more.ariaLabel = t("project.more", { n: rest });
    more.classList.toggle("new", all.some((key) => hasNews(key) && !those.includes(key)));
    nodes.push(more);
  }
  inPlaceOf(box, nodes);
}

function markOfAll() {
  const button = el("button", { type: "button", className: "plain", textContent: t("roles.all"), ariaLabel: t("project.all") });
  button.dataset.key = "all";
  button.addEventListener("click", () => goProject(null));
  return button;
}

function restOfMarks() {
  const button = el("button", { type: "button", className: "plain" });
  button.dataset.key = "more";
  button.addEventListener("click", openChooser);
  return button;
}

/** The name hangs below the mark, so that nothing in the row moves for it. */
function markIn(key) {
  const button = el("button", { type: "button" }, "?");
  const node = el("span", {}, button, el("span", { className: "hang", ariaHidden: "true" }, el("i", {}), el("b", {})));
  node.dataset.key = `${key}:`;
  button.addEventListener("click", () => goProject(key));
  return node;
}

/** In the line with the number: the way to what waits elsewhere. */
const elsewhere = el("button", { type: "button", id: "elsewhere" });
elsewhere.addEventListener("click", () => {
  const card = cards.get(elsewhere.dataset.card);
  if (card) goToCard(card);
  else openChooser();
});

/** What waits here and elsewhere. Without a connection it is out of date, and its place says that. */
function renderCount() {
  const { archive } = place();
  const [text, more, card] = trouble ? [trouble, ""] : archive ? [archiveWords(), ""] : countWords();
  const box = byId("count");
  box.classList.toggle("lost", Boolean(trouble));
  box.title = trouble;
  elsewhere.dataset.card = card?.key ?? "";
  elsewhere.classList.toggle("new", Boolean(card));
  elsewhere.title = card ? `${more}: ${card.ask.title}` : "";
  const drawn = JSON.stringify([text, more]);
  if (box.dataset.drawn === drawn) return;
  box.dataset.drawn = drawn;
  const hadFocus = document.activeElement === elsewhere;
  elsewhere.replaceChildren(quoted(more));
  box.replaceChildren(el("span", { textContent: text }), ...(more ? [" · ", elsewhere] : []));
  if (hadFocus) (more ? elsewhere : byId("name")).focus({ preventScroll: true });
}

function archiveWords() {
  const key = archiveProject();
  return wide.matches ? t("list.stillOpen", { n: waitingIn(key) }) : t("archive.count", { n: endedIn(key) });
}

/** The number, and beside it what is new in another project, or how much waits there. */
function countWords() {
  const waiting = waitingIn(onlyProject);
  const fresh = onlyProject === null ? undefined : [...cards.values()].find((card) => card.isNew && !isOfShown(card));
  const isRoomy = wide.matches && (onlyProject === null || (!fresh && byId("list").getBoundingClientRect().width >= ROOMY));
  const text = waiting ? t(isRoomy ? "list.waitingAll" : "list.waitingShort", { n: waiting }) : t(hasWaits() ? "project.idle" : "list.nothingShort");
  if (onlyProject === null) return [text, ""];
  if (fresh) return [text, t("list.newIn", { name: projectName(projectOf(fresh.ask)) }), fresh];
  // With nothing here the page leads on by itself: `showNothing`.
  const others = waiting && waitingIn(null) - waiting;
  return [text, others ? t("list.elsewhere", { n: others }) : ""];
}

/** To the archive of the project at hand, which it names, and from there back. */
function renderArchiveLink() {
  const { archive } = place();
  const key = here();
  const link = byId("archive-link");
  link.href = archive ? "#" : archiveHome(key);
  byId("archive-word").textContent = archive ? t(wide.matches ? "archive.open" : "archive.openShort") : t("archive.name");
  // The name stands above it already, where there is no room for it twice.
  const isNamed = !archive && (wide.matches || onlyProject === null);
  byId("archive-whose").hidden = !isNamed;
  byId("archive-whose").textContent = isNamed ? projectName(key) : "";
  link.title = isNamed ? `${t("archive.name")}: ${projectName(key)}` : "";
  byId("archive-count").textContent = archive ? waitingIn(onlyProject === null ? null : key) : latest ? endedIn(key) : "";
}

// ---- the list of all projects ----

function openChooser() {
  if (chooser.open) return;
  byId("chooser-find").value = "";
  byId("chooser-find").hidden = projectKeys.length <= FEW || !wide.matches;
  // From an ask with the focus Enter leads to its project: now only this one.
  const [row] = [...cards.values()].filter(({ part }) => part.head === document.activeElement);
  const first = row ? projectOf(row.ask) : here();
  chooser.showModal();
  renderChooser();
  const button = [...chooser.querySelectorAll(".go")].find(({ dataset }) => dataset.key === `${first}:`);
  button?.focus();
  button?.scrollIntoView({ block: "nearest" });
  switcher.ariaExpanded = "true";
}

/** What the owner has written in the field ends with this: the next key is for the page. */
function closeChooser() {
  if (!chooser.open) return;
  chooser.close();
  switcher.ariaExpanded = "false";
  ownDoing();
}

const goButtons = () => [...chooser.querySelectorAll(".go")];

/** All rows that fit what is written in the field: first all projects together, last those with nothing open. */
function renderChooser() {
  const sought = byId("chooser-find").value.trim().toLowerCase();
  const fits = (key) => projectName(key).toLowerCase().includes(sought);
  const [active, idle] = [activeProjects(), idleProjects()].map((those) => those.filter(fits));
  const together = !sought && !place().archive ? [null] : [];
  const rows = [...[...together, ...active].map((key) => chooserRow(key, false)), ...idle.map((key) => chooserRow(key, true))];
  if (idle.length) rows.splice(-idle.length, 0, el("p", { className: "cap muted", textContent: t("project.idle") }));
  if (!rows.length) rows.push(el("p", { className: "cap muted", textContent: t("project.notFound") }));
  const box = byId("chooser-rows");
  const drawn = rows.map(({ outerHTML }) => outerHTML).join("");
  if (box.drawn !== drawn) {
    box.drawn = drawn;
    const { key, act } = chooser.contains(document.activeElement) ? document.activeElement.dataset : {};
    box.replaceChildren(...rows);
    if (key) [...box.querySelectorAll("button")].find(({ dataset }) => dataset.key === key && dataset.act === act)?.focus({ preventScroll: true });
  }
  markFirst();
}

/** While the owner writes in the field, Enter takes the first one. */
function markFirst() {
  const isWriting = document.activeElement === byId("chooser-find");
  goButtons().forEach((button, at) => button.parentElement.classList.toggle("on", isWriting && at === 0));
}

function chooserRow(key, isIdle) {
  const now = shownProject();
  const go = el("button", { type: "button", className: "go" }, key === null ? icon("all") : chip(key), el("bdi", { className: "names", textContent: key === null ? t("project.together") : projectName(key) }));
  if (key !== null && hasNews(key)) go.append(el("span", { className: "tag ready", textContent: t("tag.new") }));
  if (key !== null && readyIn(key)) go.append(el("span", { className: "tag ready", textContent: t("project.ready", { n: readyIn(key) }) }));
  go.append(el("span", { className: "n", textContent: isIdle ? "" : waitingIn(key) }));
  if (key === now) go.ariaCurrent = "true";
  Object.assign(go.dataset, { key: key === null ? "all" : `${key}:`, act: "go" });
  const archive = el("button", { type: "button", className: "arch" }, icon("archive"), el("span", { textContent: t("archive.name") }), ` ${key === null ? "" : endedIn(key)}`);
  Object.assign(archive.dataset, { key: `${key}:`, act: "archive" });
  archive.ariaLabel = t("project.archive", { name: projectName(key ?? ""), n: endedIn(key) });
  return el("div", { className: isIdle ? "row idle" : "row" }, go, key === null ? el("span", { className: "arch" }) : archive);
}

chooser.addEventListener("click", ({ target }) => {
  // The dialog itself is only what lies around its content.
  if (target === chooser) closeChooser();
  const { key, act } = target.closest("button")?.dataset ?? {};
  if (!key) return;
  const project = key === "all" ? null : key.slice(0, -1);
  if (act === "go") {
    goProject(project);
    return;
  }
  closeChooser();
  goTo(archiveHome(project));
});
// The browser closes it too, with Esc.
chooser.addEventListener("close", () => (switcher.ariaExpanded = "false"));
chooser.addEventListener("focusin", markFirst);
byId("chooser-find").addEventListener("input", () => {
  renderChooser();
  byId("chooser-rows").scrollTop = 0;
});
chooser.addEventListener("keydown", (event) => {
  const { code, key, target } = event;
  if (event.metaKey || event.ctrlKey || event.altKey || event.isComposing) return;
  const find = byId("chooser-find");
  const all = goButtons();
  if (code === "ArrowDown" || code === "ArrowUp") {
    event.preventDefault();
    const now = all.indexOf(target.closest(".row")?.querySelector(".go"));
    // From the field, where the first one is marked, the next is the second.
    const from = target === find ? 0 : now;
    all[along([...all.keys()], from, code === "ArrowDown" ? 1 : -1)]?.focus();
  } else if (target === find) {
    if (code !== "Enter" && code !== "NumpadEnter") return;
    event.preventDefault();
    all[0]?.click();
  } else if (!find.hidden && key.length === 1 && key !== " ") find.focus();
  else if (code === "KeyP" && !event.repeat) {
    event.preventDefault();
    closeChooser();
  }
});

// ---- a mark that unfolds in a row ----

const ruler = document.createElement("canvas").getContext("2d");
/** Says of a name whether one line beside the mark has no room for it. Then it takes two, at the row's lower edge. */
function longInRow() {
  ruler.font = `500 12px ${getComputedStyle(document.body).fontFamily}`;
  const { width } = byId("list").getBoundingClientRect();
  return (name) => wide.matches && ruler.measureText(name).width > width - 24 - 16 - 31;
}

/** How many marks and words have room goes by the width of the list. */
let widthThen = 0;
new ResizeObserver(([{ contentRect: { width } }]) => {
  if (Math.abs(width - widthThen) < 1) return;
  widthThen = width;
  if (isShared) renderHead();
}).observe(byId("list"));
