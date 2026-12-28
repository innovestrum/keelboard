"use strict";

// The sessions that an answer has woken and that stand still where they need the owner (ADR-0029), also once their asks
// are settled. Each has a row above the list, whatever the owner is at. Where no ask is open its place says what to do,
// in place of the picture that all is done.

/** As the board gives them, the longest waiting first, each `of` its ask. */
let stops = [];
/** The owner has gone to their place while asks wait: none opens there by itself. */
let isAtStops = false;

const stopKey = ({ session, since }) => `${session} ${since}`;

function takeStops({ asks, stopped = [] }) {
  const known = new Set(stops.map(stopKey));
  stops = stopped.map((one) => {
    const [, project = "", id = one.ask] = /^([^:]*):(.*)/.exec(one.ask) ?? [];
    // The owner may have deleted it from the archive.
    return { ...one, of: asks.find(({ id }) => id === one.ask) ?? { id: one.ask, project, title: one.name ?? id, noRole: true } };
  });
  if (!stops.length) isAtStops = false;
  const fresh = stops.filter((one) => !known.has(stopKey(one)));
  if (fresh.length) byId("stopped-spoken").textContent = fresh.map(({ of }) => t("stopped.spoken", { title: of.title })).join(" ");
}

/** The nodes for `stops` in the box, each made once: what has the focus keeps it. */
function renderEach(box, make, update) {
  const known = new Map([...box.children].map((node) => [node.dataset.key, node]));
  inPlaceOf(box, stops.map((one) => {
    const node = known.get(stopKey(one)) ?? make(one);
    node.dataset.key = stopKey(one);
    update(node, one);
    return node;
  }));
}

function renderStops() {
  byId("stopped").hidden = !signIn || !stops.length;
  renderEach(byId("stopped"), newStopRow, (row, { of }) => {
    row.querySelector(".title").textContent = of.title;
    row.querySelector(".chip")?.remove();
    if (isShared) row.querySelector(".sub").prepend(chip(projectOf(of)), el("span", { className: "unseen", textContent: projectName(projectOf(of)) }));
  });
}

function newStopRow() {
  const row = byId("stop-row").content.firstElementChild.cloneNode(true);
  row.firstElementChild.addEventListener("click", goToStops);
  return row;
}

/** What stands in the place without an open ask. */
function renderStands() {
  renderEach(byId("stands"), newStand, (node, one) => {
    const whom = [whose(one.of), one.name !== one.of.who && one.name].filter(Boolean).join(" · ");
    node.querySelector(".whom").replaceChildren(...(isShared ? [chip(projectOf(one.of))] : []), quoted(whom));
    node.querySelector(".whom").hidden = !whom;
    node.querySelector(".after").replaceChildren(...tParts("stopped.after", { title: quoted(one.of.title), ago: ago(one.since) }));
    const todo = t(one.app ? "stopped.app" : "stopped.terminal", { id: one.session.slice(0, 8) });
    const said = node.querySelector(".todo");
    if (said.dataset.said !== todo) said.replaceChildren(...withCommands(todo));
    said.dataset.said = todo;
  });
}

function newStand(one) {
  const node = byId("stand").content.firstElementChild.cloneNode(true);
  node.querySelector("button").addEventListener("click", () => putAway(one, node));
  return node;
}

/** The owner goes there from an ask or from the archive. */
function goToStops() {
  if (place().archive) goTo("", true);
  isAtStops = true;
  openNothing();
  showNothing();
  byId("nothing").scrollIntoView({ block: "nearest" });
}

/** They need no reminder of it any more. If it stops once more, the board says so. */
async function putAway(one, node) {
  const problem = node.querySelector(".problem");
  problem.textContent = "";
  const { saved, text } = await change("stopped/seen", { session: one.session, since: one.since }, isDone, t("stopped.notHidden"));
  problem.textContent = saved ? "" : text;
  if (saved) readAgain();
}
