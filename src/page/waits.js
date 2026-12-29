"use strict";

// The sessions that wait in their chats (ADR-0032), below the asks that wait. They are none: each has the way to its
// session, or where the app doesn't show that, its name.

const waits = byId("waits");
/** What the board says of them, and the row of each by its id. */
let inChat = [];
const chatRows = new Map();

const shownWaits = () => inChat.filter((one) => !isShared || isOfShown({ ask: one }));
const hasWaits = () => shownWaits().length > 0;

function takeWaits(board) {
  inChat = board.inChat ?? [];
  const ids = new Set(inChat.map(({ id }) => id));
  for (const id of chatRows.keys()) if (!ids.has(id)) chatRows.delete(id);
}

/** Beside the open ask in the list, and in one column below it. */
function placeWaits() {
  if (wide.matches) byId("title-later").before(waits);
  else byId("archive-view").before(waits);
}

/** In the order in which they came. */
function showWaits() {
  const shown = shownWaits();
  // In one column the archive has the page for itself.
  waits.hidden = !signIn || !shown.length || (!wide.matches && place().archive);
  inPlaceOf(byId("list-waits"), shown.map(rowOfWait));
}

function rowOfWait(one) {
  if (!chatRows.has(one.id)) chatRows.set(one.id, newWait(one));
  const { root, part } = chatRows.get(one.id);
  part.question.textContent = one.question;
  const project = projectOf(one);
  const isOneProject = [...shownWaits(), ...[...cards.values()].filter(isListed).map(({ ask }) => ask)].every((other) => projectOf(other) === project);
  // As in the row of an ask, the mark alone. Without a way there the folder helps to find it.
  const mark = isOneProject ? [] : [chip(project), el("span", { className: "unseen", textContent: `${projectName(project)} ` })];
  const names = new Set([one.who, one.appSession ? "" : one.folder].filter(Boolean));
  const said = [...names].flatMap((name) => [" · ", quoted(name)]).slice(1);
  part.whose.replaceChildren(...mark, ...said);
  part.whose.hidden = !mark.length && !said.length;
  showSession(part.session, one);
  part.off.ariaLabel = `${t("chat.remove")}: ${one.question}`;
  return root;
}

function newWait({ id, createdAt }) {
  const row = copyOf("wait");
  row.part.off.addEventListener("click", async () => {
    const path = `asks/${encodeURIComponent(id)}/remove`;
    const { saved, text } = await change(path, { for: createdAt }, isDone, t("answer.notRemoved"), t("answer.removeLost"));
    row.part.problem.textContent = saved ? "" : text;
    if (saved) announce(t("chat.removed"));
    readAgain();
  });
  return row;
}

wide.addEventListener("change", () => {
  placeWaits();
  showWaits();
});
placeWaits();
