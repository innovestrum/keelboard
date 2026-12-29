"use strict";

// The lower part of the list (ADR-0009): under a line the sessions that wait in their chats, and what was put off. The
// asks that wait have the room first, and where it isn't enough this part gives way. In one column it stands below the
// open ask.

/** So many rows of "For later" show until the owner opens the rest. */
const MOST_LATER = 4;

const laterPart = byId("later");
const laterRest = byId("later-rest");
const laterFold = el("button", { type: "button", id: "later-fold" }, el("span"), byId("chevron").content.cloneNode(true));
laterFold.setAttribute("aria-controls", "list-later");
/** The owner has opened all of "For later". */
let isLaterOpen = false;

function placeLower() {
  if (wide.matches) byId("list").append(waits, laterPart);
  else byId("archive-view").before(waits, laterPart);
}

/** In one column the archive has the page for itself. */
const isLowerInSight = () => Boolean(signIn) && (wide.matches || !place().archive);
const lowerHeight = () => waits.offsetHeight + laterPart.offsetHeight;

/** One that has ended meanwhile, under the owner's pointer, keeps its place. */
function lastPutOffFirst(those) {
  for (const card of those) if (card.postponed) card.putOffAt = Date.parse(card.answer.at);
  return those.sort((a, b) => b.putOffAt - a.putOffAt);
}

/** What the owner has to see, whatever else is folded: it is open, begun, not sent or changed since, or it has ended. */
const isKept = (card) => card === opened || card.armed || card.needsOwner || !card.postponed || isOlder(card.answer, card.ask);

/** Those that are kept take the place of the last ones, so the part stays as high while the owner goes through it. */
function showLater(those) {
  let room = MOST_LATER - those.filter(isKept).length;
  for (const card of those) {
    const kept = isKept(card);
    card.item.classList.toggle("kept", kept);
    card.item.classList.toggle("rest", !kept && room-- <= 0);
  }
  const rest = those.filter(({ item }) => item.matches(".rest")).length;
  laterPart.hidden = !those.length || !isLowerInSight();
  laterPart.classList.toggle("open", isLaterOpen);
  laterRest.hidden = !rest;
  laterRest.textContent = t(isLaterOpen ? "list.laterFewer" : "list.laterRest", { n: rest });
  laterRest.ariaExpanded = laterFold.ariaExpanded = String(isLaterOpen);
}

/** The heading of "For later". It is the button while nothing but it shows. */
function nameLater() {
  const rows = [...byId("list-later").children];
  const title = byId("title-later");
  const words = `${t("list.later")} · ${rows.length}`;
  const isButton = list.matches(".folds") && rows.some((row) => !row.matches(".kept"));
  const wasButton = title.contains(laterFold);
  if (title.textContent === words && wasButton === isButton) return;
  laterFold.firstChild.textContent = words;
  // Put in once more it would lose the focus.
  if (!isButton || !wasButton) title.replaceChildren(isButton ? laterFold : words);
}

function turnLater() {
  isLaterOpen = !isLaterOpen;
  arrange();
  if (wide.matches) laterPart.scrollIntoView({ block: "nearest" });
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
  nameLater();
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
  nameLater();
}

for (const button of [laterRest, laterFold]) button.addEventListener("click", turnLater);
wide.addEventListener("change", () => {
  placeLower();
  arrange();
});
placeLower();
