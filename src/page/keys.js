"use strict";

// The page without a mouse (ADR-0009): a key for each thing the owner does in a sitting. Keys go by their place on
// the keyboard, so they are the same in a Cyrillic layout. None does more than a press on the page would, and what is
// prepared goes only by the button itself.

/**
 * To the previous and the next ask, and to the previous and the next project. The arrows alone scroll, and go through
 * the options.
 */
const ASK_KEYS = ["Alt+ArrowUp", "Alt+ArrowDown", "Shift+Alt+ArrowUp", "Shift+Alt+ArrowDown"];
/**
 * With Alt, for a letter alone would send a question back when the owner starts to write and isn't in the note yet.
 * Chrome on Windows and Linux opens its menu with it, but asks the page first.
 */
const EXPLAIN_KEY = "Alt+KeyE";
/** The same: it leads out of the browser. */
const SESSION_KEY = "Alt+KeyO";
/** Where this browser keeps that the owner has turned them off. */
const KEYS_OFF = "keelboard.keys-off";
/** After such a pause in typing a key is meant for the page. */
const PAUSE = 1_000;
/** An ask that has been there for less wasn't read: a second L was meant for the one before. */
const UNREAD = 500;

const legend = byId("keys");
const withMouse = matchMedia("(hover: hover) and (pointer: fine)");
let keysOn = storedKeys();
/** A tablet has a keyboard once such a key was pressed on it. */
let keySeen = false;

const hasKeyboard = () => withMouse.matches || keySeen;
const showsKeys = () => keysOn && hasKeyboard();

function storedKeys() {
  try {
    return localStorage.getItem(KEYS_OFF) !== "yes";
  } catch {
    return true;
  }
}

function turnKeys(on) {
  keysOn = on;
  // Else a tablet that starts with the keys off would lose the legend with the press that turns them on.
  keySeen = true;
  try {
    if (on) localStorage.removeItem(KEYS_OFF);
    else localStorage.setItem(KEYS_OFF, "yes");
  } catch {
    // Storage is off: it lasts until the page is reloaded.
  }
  keysChanged();
}

/** What a frame has to know: whether the keys are on, and which of its own to pass on for another ask. */
const keysForFrame = () => ({ keys: showsKeys(), askKeys: ASK_KEYS });

function keysChanged() {
  renderKeys();
  for (const stage of stages) stage.tellKeys();
}

// ---- what each does ----

/** The open ask, if it can be answered. */
const askInHand = () => (opened && !place().archive && !opened.closed && !opened.gone ? opened : null);

/** The one `by` places on, and round again at the end. */
const along = (all, from, by) => all.at(from < 0 && by < 0 ? -1 : (from + by) % all.length);

/** In the order of the list, or of the archive. */
function goAlong(by) {
  if (!place().archive) {
    // What was put off is a list of its own, and the way in is its row.
    const inList = GROUPS.flatMap(cardsIn).filter((card) => card.postponed === Boolean(opened?.postponed));
    if (inList.length) goToCard(along(inList, inList.indexOf(opened), by));
    return;
  }
  const all = [...rows.values()].filter(isInSight);
  if (!all.length) return;
  if (place().id !== null) goTo(archiveAddress(along(all, all.indexOf(single), by).ask.id));
  else along(all, all.findIndex(({ root }) => root.contains(document.activeElement)), by).part.title.focus();
}

function toArchiveAndBack() {
  if (!place().archive) {
    goTo(archiveHome());
    return;
  }
  goTo("");
  opened?.part.heading.focus({ preventScroll: true });
}

/** After a key for this ask, Enter leads on, and presses no link, row or button where the focus was. */
function focusAsk(card) {
  if (!card.root.contains(document.activeElement) || document.activeElement.matches("a, button, summary")) card.part.heading.focus({ preventScroll: true });
}

/**
 * The option of a number or, where several can be chosen, with 0 the last row of the list: "None of these". 0 comes
 * after 9 on the keyboard too.
 */
function optionAt(card, code) {
  const number = NUMBER.exec(code)?.[1];
  if (number === "0") return card?.ask.several ? { key: "" } : undefined;
  return card?.ask.options?.[Number(number) - 1];
}

/** No number chooses what the owner doesn't see: if the template shows none, the page's own list comes out first. */
function chooseNumber({ key }) {
  const card = askInHand();
  if (!fullStage()) focusAsk(card);
  if (card.part.options.hidden && !card.stage?.numbers.includes(key)) {
    card.unfold();
    announce(t("options.pressAgain"));
  } else {
    // Pressed again it changes nothing, like a click: what has to be checked first isn't checked by that. A box goes
    // on and off, also like a click.
    if (card.ask.several) card.pick(toggled(card.ask, card.held.choice, key));
    else if (card.held.choice !== key) card.pick(key);
    announce(`${card.held.choice === null ? t("options.none") : t("options.chosen", { option: labelOf(card.ask, card.held.choice) })}. ${card.prepared ? t("answer.ready") : ""}`.trim());
  }
  if (!fullStage()) card.showOption(key);
}

function putOff({ timeStamp }) {
  const card = askInHand();
  if (!card || timeStamp - openedAt < UNREAD) return;
  focusAsk(card);
  card.postpone();
}

/** The ask in hand, if "Next ask" stands out on it: it is prepared, and another one waits. */
function withNextOut() {
  const card = askInHand();
  return card?.prepared && nextAfter(card) ? card : null;
}

/** When Space has led on last. Pressed twice, it must not scroll or flip what has just opened. */
let ledOnAt = -Infinity;

function goOn({ timeStamp }) {
  if (timeStamp - openedAt < UNREAD) return;
  ledOnAt = timeStamp;
  withNextOut().next();
}

function sendBack({ timeStamp }) {
  const card = askInHand();
  if (!card || timeStamp - openedAt < UNREAD) return;
  focusAsk(card);
  card.sendBack();
}

/** The link to the session of the ask that shows, also of one that has ended. */
function sessionLink() {
  const line = place().archive ? byId("archive-about") : opened?.part.meta;
  const link = line && sessionIn(line);
  return link?.checkVisibility() ? link : null;
}

/** Only as far as the button: the next Enter is a press on it. */
function toSending() {
  const button = byId("send-all");
  if (button.ariaDisabled === "true") announce(byId("send-note").textContent);
  else button.focus({ preventScroll: true });
}

/** Out of the full window too: the note is behind it. */
function toNote() {
  const card = askInHand();
  if (!card) return;
  closeFull();
  card.part.note.focus();
}

/** The ask in hand, if its button takes something back or brings it back. */
function withBack() {
  const card = askInHand();
  return card?.canTurnBack ? card : null;
}

function turnBack({ timeStamp }) {
  if (timeStamp - openedAt < UNREAD) return;
  const card = withBack();
  if (!fullStage()) focusAsk(card);
  card.turnBack();
}

const MOVES = [[ASK_KEYS[0], () => goAlong(-1)], [ASK_KEYS[1], () => goAlong(1)], ["KeyA", toArchiveAndBack], ["KeyH", goHome]];
/** With one project there is nowhere to go. */
const PROJECT_MOVES = new Map([[ASK_KEYS[2], () => stepProject(-1)], [ASK_KEYS[3], () => stepProject(1)], ["KeyP", openChooser]]);
const IN_ARCHIVE = new Map(MOVES);
const AT_ASKS = new Map([...MOVES, ["KeyN", toNote], ["KeyL", putOff], [EXPLAIN_KEY, sendBack], ["Enter", toSending], ["NumpadEnter", toSending]]);
/** What they do in a frame, by what the frame says that it can. */
const PICTURES = new Map([["ArrowLeft", ["step"]], ["ArrowRight", ["step"]], ["Space", ["flip", "play"]], ["KeyS", ["side"]], ["KeyF", ["full"]]]);
const IN_WINDOW = /^(Arrow(Left|Right|Up|Down)|Space|Key[SF]|Equal|Minus|Digit0|NumpadAdd|NumpadSubtract)$/;
const NUMBER = /^Digit([0-9])$/;

const isBefore = (a, b) => a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING;
/** Those on the screen, in the order in which they stand there: the template before the files. */
const stagesShown = () => [...stages].filter(({ root }) => root.offsetParent).sort((a, b) => (isBefore(a.root, b.root) ? -1 : 1));

/** Held down, these go on. */
const GOES_ON = /^(Arrow|Equal|Minus|Numpad)/;

/** `code` with "Alt+" before it, if that was held. `control` has the focus. */
function actionOf(code, control) {
  const full = fullStage();
  const option = optionAt(askInHand(), code);
  if (full) {
    if (IN_WINDOW.test(code)) return () => full.press(code);
    if (code === "KeyN" && askInHand()) return toNote;
    if (code === "Backspace" && withBack()) return turnBack;
    return option && full.numbers.includes(option.key) ? () => chooseNumber(option) : null;
  }
  if (option) return () => chooseNumber(option);
  if (code === "Backspace") return withBack() ? turnBack : null;
  if (code === SESSION_KEY) return sessionLink() && (() => sessionLink().click());
  // On the button that sends Space stays with the pictures.
  if (code === "Space" && control !== byId("send-all") && withNextOut()) return goOn;
  const shown = stagesShown().find(({ can }) => PICTURES.get(code)?.some((use) => can.includes(use)));
  if (shown) return () => shown.press(code);
  if (isShared && PROJECT_MOVES.has(code)) return PROJECT_MOVES.get(code);
  return (place().archive ? IN_ARCHIVE : AT_ASKS).get(code) ?? null;
}

// ---- whether a key is meant for the page ----

/** The last key of a text that the owner hasn't ended by themselves: the rest of it may arrive here. */
let typedAt = -Infinity;
/** The focus is in the frame of a template, where the page sees no key. */
let isInFrame = false;
/** Where a template has put the focus, while it is still there. */
let ledTo = null;
/** The last key or press on the page: a template that answers to one before it comes too late. */
let actedAt = -Infinity;
/** The owner has gone to the button that sends by Tab, as to any other. */
let isTabbed = false;

/** By when the key was pressed: a busy page can hear of it a second later. */
const isTyping = ({ timeStamp }) => timeStamp - typedAt < PAUSE;
const isText = (node) => node.matches?.("textarea, select, [contenteditable], input:not([type=checkbox], [type=radio])");

/** The page can't tell what the owner was doing in there, so it takes it for typing. */
function noteReturn() {
  if (!isInFrame || document.activeElement.matches(".stage .frame")) return;
  isInFrame = false;
  typedAt = performance.now();
}

function ownDoing() {
  actedAt = performance.now();
  typedAt = -Infinity;
  isInFrame = false;
  ledTo = null;
}

/** At once, or a busy page hears first what a template says. And later, as not every browser has moved the focus by then. */
function noteFrame() {
  if (document.activeElement?.matches(".stage .frame")) isInFrame = true;
}
window.addEventListener("blur", () => {
  noteFrame();
  setTimeout(noteFrame);
});
window.addEventListener("focusin", noteReturn);
window.addEventListener("pointerdown", () => {
  ownDoing();
  isTabbed = false;
}, true);
const nameOf = ({ altKey, shiftKey, code }) => `${shiftKey ? "Shift+" : ""}${altKey ? "Alt+" : ""}${code}`;

/**
 * Where a template has put the focus, the rest of what the owner types must press and choose nothing, by the browser's
 * own keys either. Space never presses the button that sends: in the template it belongs to a picture.
 */
function isMeantForTemplate(event) {
  if (!ledTo || event.metaKey || event.ctrlKey || isText(event.target) || ASK_KEYS.includes(nameOf(event))) return false;
  return isTyping(event) || (event.code === "Space" && event.target === ledTo && ledTo === byId("send-all"));
}

window.addEventListener("keydown", (event) => {
  const { key, target, isComposing } = event;
  noteReturn();
  if (!event.repeat) actedAt = performance.now();
  if (target !== byId("send-all") || key === "Tab") isTabbed = key === "Tab";
  if (!isComposing && (key === "Tab" || key === "Escape")) {
    ownDoing();
    return;
  }
  if (isMeantForTemplate(event)) event.preventDefault();
  else if (!isTyping(event) && document.activeElement !== ledTo) ledTo = null;
  if (isText(target) || isTyping(event)) typedAt = event.timeStamp;
}, true);

const isEnter = (code) => code === "Enter" || code === "NumpadEnter";

/** The control with the focus uses this key itself. */
function isOfControl(control, code) {
  // Where there are pictures, left and right are theirs, and choose no other option.
  // The option that is chosen has nothing more to say to Space, which then leads on.
  if (control?.matches(".option input")) return code === "Space" && !(control.type === "radio" && control.checked && withNextOut());
  // A key has led to the button that sends, and Space still means the picture. Only Enter sends from there.
  if (control === byId("send-all") && code === "Space" && !isTabbed && actionOf(code, control)) return false;
  return Boolean(control) && (code === "Space" || isEnter(code));
}

function pressed(event) {
  const { code, target } = event;
  if (event.defaultPrevented || !keysOn || !signIn || byId("question").open || chooser.open) return;
  const name = nameOf(event);
  if (event.metaKey || event.ctrlKey || (event.shiftKey && !ASK_KEYS.includes(name)) || event.isComposing) return;
  if (isText(target)) {
    if (name !== "Escape" || !opened?.root.contains(target)) return;
    event.preventDefault();
    opened.part.heading.focus({ preventScroll: true });
    return;
  }
  if (event.timeStamp - ledAt < UNREAD && !ASK_KEYS.includes(name)) {
    event.preventDefault();
    return;
  }
  // Held down, or pressed twice, it doesn't go on where it has led.
  if (code === "Space" && (event.repeat ? isSpaceHeldBack : event.timeStamp - ledOnAt < UNREAD)) {
    event.preventDefault();
    return;
  }
  const control = target.closest?.("a, button, summary, input");
  if (isOfControl(control, code)) return;
  const act = actionOf(name, control);
  if (!act) return;
  event.preventDefault();
  if (!keySeen) {
    keySeen = true;
    if (!withMouse.matches) keysChanged();
  }
  // To hold a key goes on only where it moves an enlarged picture.
  if (event.repeat && !(fullStage() && GOES_ON.test(code))) return;
  // To another ask, a key may lead at any time: nothing is marked by that.
  if (isTyping(event) && !ASK_KEYS.includes(name)) return;
  if (control === byId("send-all") && opened && !place().archive) opened.part.heading.focus({ preventScroll: true });
  act(event);
}
window.addEventListener("keydown", pressed);

// The same with a mouse or a finger: what lay under it has given way to another ask.
window.addEventListener("click", (event) => {
  if (!event.isTrusted || event.timeStamp - ledAt >= UNREAD || !opened?.root.contains(event.target)) return;
  event.preventDefault();
  event.stopPropagation();
}, true);

/**
 * A browser may press a button only when Space comes up again. So that does nothing if it was held back on its way
 * down, or if that was in a frame, where the page saw none of it.
 */
let isSpaceHeldBack = false;
window.addEventListener("keydown", ({ code, defaultPrevented, repeat }) => {
  if (code === "Space" && !repeat) isSpaceHeldBack = defaultPrevented;
});
window.addEventListener("keyup", (event) => {
  if (event.code === "Space" && isSpaceHeldBack) event.preventDefault();
}, true);
window.addEventListener("blur", () => {
  isSpaceHeldBack = true;
});

/**
 * A key that was pressed in a template, which may have made it up: so it marks, writes and sends nothing. It opens
 * another ask or moves the focus, and what is pressed there is the page's own.
 */
function keyFromFrame(code) {
  // In the full window the page has only these two, and both lead out of it.
  if (!keysOn || chooser.open || (fullStage() && !["KeyN", "Backspace"].includes(code))) return;
  isInFrame = true;
  if (code === "Backspace") {
    const { back } = withBack()?.part ?? {};
    if (!back) return;
    closeFull();
    back.focus();
    ledTo = back;
    return;
  }
  const card = askInHand();
  const option = optionAt(card, code);
  if (option) {
    card.unfold();
    card.showOption(option.key).focus({ preventScroll: true });
  } else if (code === "KeyL") card?.part.later.focus();
  else if (code === EXPLAIN_KEY) card?.part.explain.focus();
  else if (code === SESSION_KEY) sessionLink()?.focus();
  else if (isShared && PROJECT_MOVES.has(code)) PROJECT_MOVES.get(code)();
  else (place().archive ? IN_ARCHIVE : AT_ASKS).get(code)?.();
  ledTo = document.activeElement;
}

// ---- on the screen ----

/** When the open ask came there. */
let openedAt = -Infinity;
let openedLast = null;

/** The end of the column with the answer. */
function placeOfLegend() {
  // Once off, it stays to turn them on again, on a tablet too.
  if (!signIn || !(hasKeyboard() || !keysOn)) return null;
  if (place().archive) return byId("archive-entry").querySelector(".answer") ?? byId("archive-view");
  return opened?.part.answer ?? null;
}

/** The legend has the keys that do something here, and no others. */
function renderKeys() {
  renderHome();
  if (opened !== openedLast) [openedLast, openedAt] = [opened, performance.now()];
  document.body.classList.toggle("keys", showsKeys());
  const column = placeOfLegend();
  legend.hidden = !column;
  if (!column) return;
  if (legend.parentElement !== column) column.append(legend);
  legend.classList.toggle("off", !keysOn);
  byId("keys-title").textContent = t(keysOn ? "keys.name" : "keys.areOff");
  byId("keys-switch").textContent = t(keysOn ? "keys.turnOff" : "keys.turnOn");
  const shift = el("kbd", { textContent: "⇧", ariaLabel: "Shift" });
  byId("keys-project").replaceChildren(...(isShared ? ["; ", ...tParts(place().archive ? "keys.otherArchive" : "keys.otherProject", { shift })] : []));
  const numbers = askInHand()?.ask.options?.length ?? 0;
  byId("keys-numbers").textContent = (numbers > 1 ? `1–${numbers}` : "1") + (askInHand()?.ask.several ? ", 0" : "");
  const here = new Set(["asks", place().archive ? "ended" : "open", ...(isAtHome() ? [] : ["home"]), ...(askInHand() ? ["answer"] : []), ...(numbers ? ["options"] : []), ...(sessionLink() ? ["session"] : []), ...(askInHand() && nextAfter(askInHand()) ? ["next"] : []), ...stagesShown().flatMap(({ can }) => can)]);
  // Of two uses of Space the one that it has now. The other stays in its place, pale, or each choice would move the rest.
  const leads = Boolean(withNextOut());
  const isPale = { next: !leads, flip: leads, play: leads };
  for (const row of legend.querySelectorAll("[data-for]")) {
    row.hidden = !here.has(row.dataset.for);
    row.classList.toggle("pale", Boolean(isPale[row.dataset.for]));
    row.ariaHidden = isPale[row.dataset.for] ? "true" : null;
  }
}

/** What the keys do in the full window of this frame, for the page's bar above it. */
function windowKeys({ can }) {
  const uses = [["step", "← →", "step"], ["flip", t("keys.space"), "flip"], ["side", "S", "side"], ["full", "+ −", "zoom"]];
  return uses.filter(([use]) => can.includes(use)).map(([, key, does]) => el("span", {}, el("kbd", { textContent: key }), ` ${t(`keys.${does}`)}`));
}

/** What is printed on the key at this place, as far as the page knows. */
const letterOf = (code) => legend.querySelector(`[data-code=${code}]`).textContent;

/** What is printed on the keys at these places. Only Chrome says it, and there also for a Cyrillic layout. */
async function readLayout() {
  const layout = await navigator.keyboard?.getLayoutMap?.().catch(() => null);
  for (const node of legend.querySelectorAll("[data-code]")) {
    const letter = layout?.get(node.dataset.code)?.toUpperCase() ?? "";
    if (!/^[A-Z]$/.test(letter)) continue;
    node.textContent = letter;
    document.body.style.setProperty(`--${node.dataset.code}`, `"${letter}"`);
  }
  nameHome();
}

const isApple = /Mac|iP/.test(navigator.platform);
for (const cap of legend.querySelectorAll(".alt")) cap.textContent = isApple ? "⌥" : "Alt";
document.body.style.setProperty("--Alt", isApple ? '"⌥"' : '"Alt"');
byId("keys-switch").addEventListener("click", () => turnKeys(!keysOn));
withMouse.addEventListener("change", keysChanged);
window.addEventListener("storage", ({ key }) => {
  if (key !== KEYS_OFF && key !== null) return;
  keysOn = storedKeys();
  keysChanged();
});
readLayout();
