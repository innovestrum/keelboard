"use strict";

// The sessions that wait in their chats (ADR-0032), below the asks that wait: lower.js. They are none: each names its
// session, which is the way there where the app shows it. Where no ask is open they have that place too.

const waits = byId("waits");
/** What the board says of them. */
let inChat = [];
/** The row of each by its id: in the list, and where no ask is open. */
const [chatRows, chatRowsHere] = [new Map(), new Map()];

const shownWaits = () => inChat.filter((one) => !isShared || isOfShown({ ask: one }));
const hasWaits = () => shownWaits().length > 0;

function takeWaits(board) {
  inChat = board.inChat ?? [];
  const ids = new Set(inChat.map(({ id }) => id));
  for (const known of [chatRows, chatRowsHere]) for (const id of known.keys()) if (!ids.has(id)) known.delete(id);
}

/** After a sign-out none of their texts stays on the page. The list is drawn anew by itself. */
function clearWaits() {
  takeWaits({});
  showWaitsHere();
}

/** In the order in which they came. */
function showWaits() {
  const shown = shownWaits();
  waits.hidden = !shown.length || !isLowerInSight();
  byId("title-waits").textContent = `${t("chat.name")} · ${shown.length}`;
  inPlaceOf(byId("list-waits"), shown.map((one) => rowOfWait(one, chatRows)));
}

/** Where no ask is open. Gives back whether there are any. */
function showWaitsHere() {
  const shown = shownWaits();
  byId("nothing-waits").hidden = !shown.length;
  const count = t("chat.counts").split(" ")[shown.length - 1] ?? shown.length;
  byId("nothing-waits-title").textContent = shown.length ? t("chat.waiting", { n: shown.length, count }) : "";
  inPlaceOf(byId("nothing-waits-list"), shown.map((one) => rowOfWait(one, chatRowsHere)));
  return shown.length > 0;
}

function rowOfWait(one, known) {
  if (!known.has(one.id)) known.set(one.id, newWait(one));
  const { root, part } = known.get(one.id);
  part.question.textContent = one.question;
  const project = projectOf(one);
  const isMarked = isAllShown();
  // As in the row of an ask, the mark alone. Without a way there the folder helps to find it.
  const name = [...new Set([one.who, one.appSession ? "" : one.folder].filter(Boolean))].join(" · ");
  nameSession(part.whose, one, name, isMarked && [projectName(project), lettersOf(project)], (who) => {
    const mark = isMarked ? [chip(project), el("span", { className: "unseen", textContent: `${projectName(project)} ` })] : [];
    return [...mark, ...who];
  });
  part.whose.hidden = !part.whose.childNodes.length;
  // Each of the two can be cut.
  part.question.title = [one.question, one.who, one.folder].filter(Boolean).join(" · ");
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
