"use strict";

// What stands below the asks that wait (ADR-0009): the sessions that wait in their chats, and at the bottom what was put
// off and what was sent. The asks have the room first, and where it isn't enough these give way. In one column they stand
// below the open ask.

/** So many rows of "For later" show until the owner opens the rest. */
const MOST_LATER = 4;

/** What the owner has to see, whatever else is folded: it is open, begun, not sent, or changed since. */
const isKept = (card) => card === opened || card.armed || card.needsOwner || isOlder(card.answer, card.ask);

/** A group with one line for each ask. It folds into its heading, which is then the button that opens it. */
class Lines {
  /** `folds`: whether it does now. `titleOf`: what a pointer that rests on a line is told. */
  constructor(group, part, { most = Infinity, folds, titleOf }) {
    Object.assign(this, { group, part, most, folds, titleOf, list: byId(`list-${group}`), title: byId(`title-${group}`) });
    /** The owner has opened all of it. */
    this.isOpen = false;
    this.fold = el("button", { type: "button", className: "fold" }, el("span"), byId("chevron").content.cloneNode(true));
    this.fold.setAttribute("aria-controls", this.list.id);
    this.fold.addEventListener("click", () => this.turn());
  }

  /**
   * Those that are kept take the place of the last ones, so the part stays as high while the owner goes through it. It
   * is asked before the rows come in. Nor may the keyboard, which was at `focused`, lose its row.
   */
  show(those, focused) {
    const before = those.filter(({ item }) => item.parentNode === this.list && item.matches(".kept"));
    const kept = new Set(those.filter((card) => isKept(card) || card.item.contains(focused)));
    // Under the owner's hand as many stay as there were, or the lines above would move.
    if (holdsEnded) for (const card of before) if (kept.size < before.length) kept.add(card);
    let room = this.most - kept.size;
    for (const card of those) {
      card.item.classList.toggle("kept", kept.has(card));
      card.item.classList.toggle("rest", !kept.has(card) && room-- <= 0);
    }
    this.part.hidden = !those.length || !isLowerInSight();
    this.part.classList.toggle("open", this.isOpen);
    this.fold.ariaExpanded = String(this.isOpen);
  }

  /** The heading. It is the button while a press on it opens or folds something. */
  name() {
    const rows = [...this.list.children];
    const { title, fold } = this;
    const words = `${t(`list.${this.group}`)} · ${rows.length}`;
    const isButton = this.folds() && rows.some((row) => !row.matches(".kept"));
    const wasButton = title.contains(fold);
    if (title.textContent === words && wasButton === isButton) return;
    fold.firstChild.textContent = words;
    // Put in once more it would lose the focus.
    if (!isButton || !wasButton) title.replaceChildren(isButton ? fold : words);
  }

  turn() {
    this.isOpen = !this.isOpen;
    arrange();
    if (wide.matches) this.part.scrollIntoView({ block: "nearest" });
  }
}

const QUIET = {
  later: new Lines("later", byId("later"), { most: MOST_LATER, folds: () => list.matches(".folds"), titleOf: ({ ask }) => ask.title }),
  sent: new Lines("sent", byId("answered"), { folds: () => true, titleOf: ({ ask, part }) => `${ask.title} · ${part.tag.textContent}` }),
};
const laterRest = byId("later-rest");
const LOWER = [waits, QUIET.later.part, QUIET.sent.part];

function placeLower() {
  if (wide.matches) byId("list").append(...LOWER);
  else byId("archive-view").before(...LOWER);
}

/** In one column the archive has the page for itself. */
const isLowerInSight = () => Boolean(signIn) && (wide.matches || !place().archive);
const lowerHeight = () => LOWER.reduce((sum, { offsetHeight }) => sum + offsetHeight, 0);

/** By when they were put off or answered. One that has ended meanwhile, under the owner's pointer, keeps its place. */
function lastFirst(those) {
  for (const card of those) if (!card.closed && !card.gone) card.answeredAt = Date.parse(card.answer.at);
  return those.sort((a, b) => b.answeredAt - a.answeredAt);
}

/** The button for those of "For later" that have no room among the four. */
function showLaterRest() {
  const rest = QUIET.later.list.querySelectorAll(".rest").length;
  laterRest.hidden = !rest;
  laterRest.textContent = t(QUIET.later.isOpen ? "list.laterFewer" : "list.laterRest", { n: rest });
  laterRest.ariaExpanded = String(QUIET.later.isOpen);
}

// ---- as much of it as has room ----

/**
 * For which list it was measured last. That of another project or role is another one, and so is the first with rows, or
 * one in a window of another size.
 */
let fittedFor = "";
let fitsAgain;

/** Whether what moves now would move under the owner's hand. What they do in the frame of a template the page can't see. */
function isHandHere() {
  const { activeElement: focused } = document;
  return isAtList() || (isInFront() && (isText(focused) || focused.matches(".stage .frame") || performance.now() - actedAt < REST));
}

/** Whole, or "For later" as its heading, or the sessions as one line each too: the first that fits. */
function fitLower() {
  clearTimeout(fitsAgain);
  // Its line is counted in.
  nameLines();
  const shown = JSON.stringify([shownProject(), onlyRole, innerWidth, innerHeight, Boolean(list.querySelector("li"))]);
  if (shown === fittedFor && isHandHere()) {
    fitsAgain = setTimeout(arrange, REST);
    return;
  }
  fittedFor = shown;
  const { scrollTop } = list;
  // As it is before the owner opens the rest, and without what leaves in a moment.
  list.classList.add("fitting");
  for (const folds of [0, 1, 2]) {
    list.classList.toggle("folds", folds > 0);
    list.classList.toggle("folds-all", folds > 1);
    if (!wide.matches || list.scrollHeight <= list.clientHeight) break;
  }
  list.classList.remove("fitting");
  list.scrollTop = scrollTop;
  nameLines();
}

function nameLines() {
  for (const lines of Object.values(QUIET)) lines.name();
}

laterRest.addEventListener("click", () => QUIET.later.turn());
wide.addEventListener("change", () => {
  placeLower();
  arrange();
});
placeLower();
