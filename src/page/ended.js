"use strict";

// Asks that have ended (ADR-0012): folded together under the open ones, reopened and deleted.

/** The board takes 64 KiB at once, and an id with its time takes at most 100 bytes of that. */
const MOST_AT_ONCE = 500;
const STAYS_IN_BACKUPS = "This can't be undone. The board's own backups keep them for up to 8 more days as a rule. What the agent wrote down elsewhere stays.";

/** The one that ended last comes first. */
const foldedCards = () => [...cards.values()].filter((card) => card.isFolded).sort((a, b) => (a.endedAt < b.endedAt ? 1 : -1));

// ---- the fold ----

/**
 * Moves the asks that have ended to the others below. Only when the owner has just come to the list or
 * changed it: by itself nothing moves under their finger.
 */
function tidy() {
  const ready = [...cards.values()].filter((card) => card.canFold && !card.isFolded);
  const held = ready.find((card) => card.root.contains(document.activeElement));
  const next = held && nearest(held.root, ready.map(({ root }) => root));
  for (const card of ready) fold(card);
  showEnded();
  if (held) focusOn(next);
}

/** The owner has gone on to something else. */
function goOn() {
  tellFold("");
  tidy();
}

function fold(card) {
  card.toggle(false);
  const older = foldedCards().find((other) => other !== card && other.endedAt < card.endedAt);
  if (older) older.root.before(card.root);
  else byId("fold-list").append(card.root);
}

function showEnded() {
  const count = foldedCards().length;
  byId("fold").hidden = !count;
  byId("fold-count").textContent = count;
  // One alone has its own button.
  byId("fold-delete").hidden = count < 2 || Boolean(allQuestion);
  byId("fold-delete").textContent = `Delete all ${count}`;
  if (!count) closeAllQuestion();
}

function toggleEnded(open) {
  byId("fold-body").hidden = !open;
  byId("fold-head").setAttribute("aria-expanded", String(open));
  if (!open) closeAllQuestion();
}

function clearEnded() {
  toggleEnded(false);
  byId("fold-list").replaceChildren();
  tellFold("");
  showEnded();
}

/** The board has been read since, so it is known now what a deletion without a reply did. */
function settleDoubt() {
  if (!unsure.length) return;
  const left = unsure.filter(({ id, endedAt }) => foldedCards().some((card) => card.ask.id === id && card.endedAt === endedAt));
  const text = left.length ? `Not deleted: ${left.length}. Try again.` : "";
  // Written once: a screen reader would say it again with each reading of the board.
  if (byId("fold-problem").textContent !== text) tellFold(text);
  unsure = left;
}

/** The card that is closest to this one and isn't about to `leave` too, the next ones first. */
function nearest(root, leave = []) {
  for (const way of ["nextElementSibling", "previousElementSibling"]) {
    let node = root[way];
    while (leave.includes(node)) node = node[way];
    if (node) return node;
  }
  return null;
}

/** Where the keyboard goes on once its card has left: a card beside it, the fold, or the top. */
function focusOn(root) {
  const fallback = byId("fold").hidden ? byId("name") : byId("fold-head");
  (root?.querySelector("button") ?? fallback).focus();
}

// ---- a question before something that isn't undone ----

/** Shows it in `place` and moves the focus there. `run` is what "yes" does; the page closes it after that. */
function openQuestion(place, { title, text, yes, danger = false }, run, closed) {
  const box = byId("question").content.firstElementChild.cloneNode(true);
  const part = (name) => box.querySelector(`[data-question=${name}]`);
  // Only one is asked at a time in each place, so the place's own name will do.
  for (const [name, attribute] of [["title", "aria-labelledby"], ["text", "aria-describedby"]]) {
    part(name).id = `${place.id}-${name}`;
    box.setAttribute(attribute, part(name).id);
  }
  part("title").textContent = title;
  part("text").textContent = text;
  part("yes").textContent = yes;
  part("yes").classList.toggle("danger", danger);
  const question = {
    close() {
      box.remove();
      closed();
    },
  };
  // The second click of a double click must not answer what the first one asked.
  part("yes").addEventListener("click", async (event) => {
    if (event.detail > 1) return;
    for (const button of box.querySelectorAll("button")) button.disabled = true;
    await run();
    if (box.isConnected) question.close();
  });
  part("no").addEventListener("click", () => question.close());
  box.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !part("no").disabled) question.close();
  });
  place.replaceChildren(box);
  box.focus();
  return question;
}

// ---- deleting ----

/** The open question about all of them. */
let allQuestion = null;
/** The asks of a deletion that got no reply, as long as they are still here. */
let unsure = [];

/** The line beside the fold. What it says holds until the owner goes on. */
function tellFold(text) {
  byId("fold-problem").textContent = text;
  unsure = [];
}

function closeAllQuestion() {
  allQuestion?.close();
}

/** "All" are the ones that are listed now: another one that ends while the question is open stays. */
function askToDeleteAll() {
  const shown = foldedCards().map(({ ask, endedAt }) => ({ id: ask.id, endedAt }));
  tellFold("");
  const words = {
    title: `Delete these ${shown.length} asks for good?`,
    text: `Their texts, your answers and their files leave the board now. ${STAYS_IN_BACKUPS}`,
    yes: `Delete all ${shown.length}`,
    danger: true,
  };
  const run = async () => {
    const { text, lost } = await deleteEnded(shown);
    // The sign-in has ended meanwhile, and the form says so.
    if (!signIn) return;
    tellFold(text);
    if (lost) unsure = shown;
  };
  allQuestion = openQuestion(byId("fold-question"), words, run, () => {
    allQuestion = null;
    showEnded();
    const button = byId("fold-delete");
    if (byId("fold").hidden) byId("name").focus();
    else if (!byId("fold-body").hidden) (button.hidden ? byId("fold-head") : button).focus();
  });
  showEnded();
}

/** Deletes `asks`, each with the end the owner saw. Gives back what is left to say, and whether no reply came. */
async function deleteEnded(asks) {
  const kept = [];
  let gone = 0;
  tellFold("");
  for (let from = 0; from < asks.length; from += MOST_AT_ONCE) {
    const part = asks.slice(from, from + MOST_AT_ONCE);
    const body = { asks: Object.fromEntries(part.map(({ id, endedAt }) => [id, endedAt])) };
    const taken = ({ status, data }) => status === 200 && Array.isArray(data?.kept) && data.kept;
    const notDeleted = gone ? "Not all were deleted." : "Nothing was deleted.";
    const { saved, text, code, lost } = await change("asks/delete", body, taken, notDeleted);
    if (!saved) {
      readAgain();
      // If another tab has signed in again, no form comes up: trying again is enough.
      return { text: code === "signed_out" ? `${notDeleted} Try again.` : text, lost };
    }
    const stay = new Set(saved);
    const deleted = part.filter(({ id }) => !stay.has(id));
    for (const { id, endedAt } of deleted) {
      [...cards.values()].find((card) => card.ask.id === id && card.endedAt === endedAt)?.discard();
    }
    gone += deleted.length;
    kept.push(...saved);
  }
  readAgain();
  if (gone) announce(gone === 1 ? "Ask deleted." : `${gone} asks deleted.`);
  if (!kept.length) return { text: "" };
  return {
    text: kept.length === 1
      ? "One ask has been reopened since, so it was not deleted."
      : `${kept.length} asks have been reopened since, so they were not deleted.`,
  };
}

byId("fold-head").addEventListener("click", () => toggleEnded(byId("fold-body").hidden));
byId("fold-delete").addEventListener("click", askToDeleteAll);
