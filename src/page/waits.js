"use strict";

// The sessions that wait in their chats (ADR-0032), below the asks that wait: lower.js. They are none: a press
// on one leads to its session where the app shows it. Where no ask is open they have that place too.

const waits = byId("waits");
/** What the board says of them. */
let inChat = [];
/** The row of each by its id: in the list, and where no ask is open. */
const [chatRows, chatRowsHere] = [new Map(), new Map()];

// Only there a row can have a way, now or in a moment. Its place at the end is kept, so that the button never comes there.
document.body.classList.toggle("at-home", AT_HOME);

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

/** Without the sign for the chat that it begins with, if anything else is said. */
const unsigned = (question) => question.replace(/^(\s*[\u2753\u2754][\ufe0e\ufe0f]?)+\s*/, "") || question;

function rowOfWait(one, known) {
  if (!known.has(one.id)) known.set(one.id, newWait(one));
  const { root, part } = known.get(one.id);
  const question = unsigned(one.question);
  part.question.textContent = question;
  const project = projectOf(one);
  const isMarked = isAllShown();
  // As in the row of an ask, the mark alone. Without a way there the folder helps to find it.
  const name = [...new Set([one.who, one.appSession ? "" : one.folder].filter(Boolean))].join(" · ");
  // The row is the link, so here the name is none.
  nameSession(part.whose, {}, name, isMarked && [projectName(project), lettersOf(project)], (who) => {
    const mark = isMarked ? [chip(project), el("span", { className: "unseen", textContent: `${projectName(project)} ` })] : [];
    return [...mark, ...who];
  });
  part.whose.hidden = !part.whose.childNodes.length;
  leadTo(part.session, one.appSession, [question, isMarked && projectName(project), name].filter(Boolean).join(", "));
  // Each of the two can be cut.
  part.question.title = [question, one.who, one.folder].filter(Boolean).join(" · ");
  part.off.ariaLabel = `${t("chat.remove")}: ${question}`;
  return root;
}

function newWait({ id, createdAt }) {
  const row = copyOf("wait");
  const { off } = row.part;
  // On a screen that is touched beside the mouse, the button comes under the finger only with its tap: that was for the row.
  let wasThere = true;
  row.root.addEventListener("pointerdown", () => (wasThere = off.offsetWidth > 0));
  off.addEventListener("click", async ({ detail }) => {
    if (detail && !wasThere) return;
    const path = `asks/${encodeURIComponent(id)}/remove`;
    const { saved, text } = await change(path, { for: createdAt }, isDone, t("answer.notRemoved"), t("answer.removeLost"));
    row.part.problem.textContent = saved ? "" : text;
    if (saved) announce(t("chat.removed"));
    readAgain();
  });
  return row;
}
