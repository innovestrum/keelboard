"use strict";

// The way home (ADR-0009, #317): from the archive, or an ask that was sent or put off, back to what waits. The house
// stands before the name at the top of the list, in one place wherever the owner is.

const home = byId("home");
/** The keys of the cards that were opened, the last one at the end. */
const openedKeys = new Set();

/** The ask at home, or null for the empty place. A chosen project or role stays chosen. */
function homeCard() {
  const those = ordered().filter((card) => isInView(card) && card.needsOwner && !card.sending);
  const waiting = those.filter((card) => card.waiting);
  const last = [...openedKeys].reverse().map((key) => cards.get(key)).find((card) => waiting.includes(card));
  // What wasn't sent opens by itself in the empty place, so there is no way past it.
  return last ?? waiting[0] ?? those[0] ?? null;
}

function noteOrder({ key }) {
  openedKeys.delete(key);
  openedKeys.add(key);
}

/** An ask that is being sent is still home, until its reply leads on. */
const isAtHome = () => !place().archive && Boolean(opened?.waiting || opened === homeCard());

function goHome() {
  // The archive of a project isn't the choice of one, so what is home shows only outside.
  if (place().archive) goTo("", true);
  const card = homeCard();
  if (card) goToCard(card);
  else openNothing();
}

function renderHome() {
  home.hidden = !signIn;
  home.ariaCurrent = isAtHome() ? "page" : null;
  nameHome();
}

/** For a pointer, with its key as the keyboard has it. */
function nameHome() {
  home.title = showsKeys() ? `${t("home")} (${letterOf("KeyH")})` : t("home");
}

home.addEventListener("click", goHome);
