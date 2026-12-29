"use strict";

// The sessions that wait in their chats (ADR-0032), below the asks that wait: lower.js. They are none: a press
// on one leads to its session where the app shows it. Where no ask is open they have that place too.

/** What a line is, by the board's word for it. One of which this page knows nothing is a question. */
const SIGNS = {
  permission: "M12 15.5a4.5 4.5 0 1 1-9 0 4.5 4.5 0 0 1 9 0M10.7 12.3 20 3M16 7l3.5 3.5",
  step: "M13.5 10H20a1.75 1.75 0 0 0 0-3.5H9.5L6 9H3v9h3c1.2 1.4 2.6 2 4.5 2h3a1.7 1.7 0 0 0 1.6-2.2 1.7 1.7 0 0 0 .7-2.8 1.7 1.7 0 0 0 0-2.7A1.7 1.7 0 0 0 14.5 10",
  question: "M5 3.5h14a2.5 2.5 0 0 1 2.5 2.5v9a2.5 2.5 0 0 1-2.5 2.5h-6.5L7 21.5v-4H5A2.5 2.5 0 0 1 2.5 15V6A2.5 2.5 0 0 1 5 3.5z",
};
/** So long a mouse rests on a line before its text unfolds, and is away from the list before it folds. */
const UNFOLDS = 400;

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
  for (const known of [chatRows, chatRowsHere]) {
    for (const [id, { root }] of known) {
      if (ids.has(id)) continue;
      known.delete(id);
      // Those below it would move under the mouse, and a press meet another one.
      root.inert = isPointedAt && root.isConnected && waits.contains(root) && !root.matches(".off-now");
    }
  }
}

/** After a sign-out none of their texts stays on the page. The list is drawn anew by itself. */
function clearWaits() {
  takeWaits({});
  for (const row of waits.querySelectorAll("[inert]")) row.inert = false;
  showWaitsHere();
}

/** In the order in which they came. */
function showWaits() {
  const shown = shownWaits();
  const box = byId("list-waits");
  const rows = shown.map((one) => rowOfWait(one, chatRows));
  // They came in this order, so one that has just gone has its place among them.
  if (isPointedAt) for (const [at, row] of [...box.children].entries()) if (row.inert) rows.splice(at, 0, row);
  waits.hidden = !rows.length || !isLowerInSight();
  byId("title-waits").textContent = `${t("chat.name")} · ${shown.length}`;
  inPlaceOf(box, rows);
}

let unfolding;
let folding;
let restsOn = null;

/** The whole text of a line shows while the mouse rests on it. One that only passes opens nothing, and from under one at the
 * button that would get away. */
waits.addEventListener("pointerover", ({ target, pointerType }) => {
  const row = target.closest(".off") ? null : target.closest(".wait");
  if (pointerType === "touch" || row === restsOn) return;
  clearTimeout(unfolding);
  restsOn = row;
  if (row) unfolding = setTimeout(() => unfold(row), UNFOLDS);
});
waits.addEventListener("pointerleave", () => {
  clearTimeout(unfolding);
  restsOn = null;
});
waits.addEventListener("focusin", ({ target }) => {
  if (target.matches(":focus-visible")) unfold(target.closest(".wait"));
});

function unfold(row) {
  row?.classList.add("whole");
  row?.scrollIntoView({ block: "nearest" });
}

/** But for the one with the keyboard. While the mouse is at the list nothing folds: what is below would come up under it. */
function foldWaits() {
  clearTimeout(folding);
  folding = setTimeout(() => {
    if (isPointedAt) return;
    for (const row of waits.querySelectorAll(".whole")) if (!row.querySelector(":focus-visible")) row.classList.remove("whole");
  }, UNFOLDS);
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
  const { question } = one;
  const kind = Object.hasOwn(SIGNS, one.kind) ? one.kind : "question";
  part.question.textContent = question;
  part.sign.firstElementChild.setAttribute("d", SIGNS[kind]);
  root.dataset.kind = kind;
  const sort = t({ permission: "chat.permission.any", step: "chat.step", question: "chat.question" }[kind]);
  part.kind.textContent = sort === question ? "" : sort;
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
  leadTo(part.session, one.appSession, [part.kind.textContent, question, isMarked && projectName(project), name].filter(Boolean).join(", "));
  part.whose.title = [one.who, one.folder].filter(Boolean).join(" · ");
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
    // The owner sees to it that it goes, so nothing is held for them.
    row.root.classList.add("off-now");
    const path = `asks/${encodeURIComponent(id)}/remove`;
    const { saved, text } = await change(path, { for: createdAt }, isDone, t("answer.notRemoved"), t("answer.removeLost"));
    row.part.problem.textContent = saved ? "" : text;
    row.root.classList.toggle("off-now", saved);
    if (saved) announce(t("chat.removed"));
    readAgain();
  });
  return row;
}
