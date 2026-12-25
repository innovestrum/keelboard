"use strict";

// Whether the owner has pressed something in the frame of a template, in another one or on the page (ADR-0017).
// A template is code of an agent, so nothing here waits for what a frame says.

const stages = new Set();

/** Chrome says with a message whether its frame was pressed. A template can leave that out, but not make it up. */
const TELLS = "userActivation" in MessageEvent.prototype;
/** No browser counts a press as fresh for longer. */
const FRESH = 5_200;
/** So long after the owner has left a frame may not have heard of it. */
const ON_ITS_WAY = 100;
/** So long after a key or a press on the page the owner is still at work there. */
const AT_WORK = 1_000;
/** With one of these held a screen reader takes its own keys, which the page never sees. */
const MODIFIERS = ["Control", "Alt", "Shift", "Meta", "CapsLock"];

/**
 * A browser that doesn't say it tells the page only that there was a press, here or in some frame. `fresh` is on
 * while the last one on the page itself would explain that.
 */
const ownPress = { at: -Infinity, fresh: false };
/** When the page first saw the last press that counts now. */
let activeAt = -Infinity;
let wasActive = false;
/** The stages that were in sight while the last press was fresh: a finger can only have been on one of them. */
const suspects = new Set();

function isSomeFramePressed() {
  const active = navigator.userActivation.isActive;
  if (!active || performance.now() - ownPress.at > FRESH) ownPress.fresh = false;
  if (active && !wasActive) activeAt = performance.now();
  wasActive = active;
  if (!active) suspects.clear();
  // The files of an ask say themselves when they were pressed.
  else for (const stage of stages) if (!stage.isOurGallery && stage.isInSight()) suspects.add(stage);
  return active && performance.now() > unclearUntil();
}

/** Until then a press may have been on the page, or on the files of an ask, whose word for it is on its way. */
function unclearUntil() {
  if (ownPress.fresh) return ownPress.at + FRESH;
  const isOnFiles = [...stages].some((stage) => stage.isOurGallery && stage.isInSight());
  return isOnFiles ? activeAt + ON_ITS_WAY : -Infinity;
}

/** The end of a press has to be seen, or the next one would pass for it. */
if (!TELLS) setInterval(isSomeFramePressed, 200);

// ---- the owner is back on the page ----

/** Set while a link or a button is being pressed: it needs what the browser grants for that until it has acted. */
let acting = null;
/** What loses the focus right now, if anything had it. */
let losing = null;
/** The owner has pressed Tab, or the page itself moves the focus, and it hasn't come to anything on the page since. */
let isLed = false;
/** The last key or press on the page itself, or the one that led out of a frame. */
let signAt = -Infinity;
/** The page has used up its own press, so from then on a fresh one is one in a frame. Safari and Firefox can't. */
let isSpent = false;

/**
 * For some seconds after a press in it a template could still take the focus to itself and choose. So every press
 * on the page ends that for all of them. So does one on the files of an ask, which are keelboard's own: `pressed`.
 */
function leaveStages(pressed = null) {
  const now = performance.now();
  // With no template running too: the press that opens an ask is still fresh when its template is there.
  Object.assign(ownPress, { at: now, fresh: true });
  if (!stages.size) return;
  for (const stage of stages) {
    if (stage === pressed) continue;
    Object.assign(stage, { pressedAt: -Infinity, leftAt: acting ? Infinity : now });
    stage.letGo();
  }
  if (!acting) useUp();
}

/** To hand a right over uses up in every frame what is left of a press, and nobody takes the right. */
function useUp() {
  try {
    window.postMessage(null, { targetOrigin: location.origin, delegate: "fullscreen" });
  } catch {
    // Nothing is left.
  }
  isSpent = !navigator.userActivation.isActive;
}

/** The press that has opened the ask isn't one in its template. With a second one there it could be the first one's. */
function endOpening() {
  if (!acting) useUp();
}

function actFor(milliseconds) {
  clearTimeout(acting);
  acting = setTimeout(() => {
    acting = null;
    leaveStages();
  }, milliseconds);
}

const isActed = ({ type, key, target }) =>
  (type === "pointerdown" || key === "Enter" || key === " ") && Boolean(target.closest?.("a, button"));

// The last one is for text without a key, as from dictation: for the browser that is a press as well.
for (const sign of ["pointerdown", "pointerup", "touchend", "keydown", "input"]) {
  window.addEventListener(sign, (event) => {
    if (!event.isTrusted) return;
    if (event.key === "Tab") isLed = true;
    else if (sign === "pointerdown") isLed = false;
    if (!MODIFIERS.includes(event.key)) signAt = performance.now();
    if (isActed(event)) actFor(FRESH);
    leaveStages();
  }, { capture: true, passive: true });
}
// The click comes a moment after these, or not at all.
for (const end of ["pointerup", "pointercancel", "keyup"]) window.addEventListener(end, () => acting && actFor(400), true);
window.addEventListener("click", () => acting && actFor(0), true);

// Out of a frame by Tab the page sees no key.
window.addEventListener("focusin", ({ target }) => {
  // A browser tells of this one only when the page itself has put the focus there.
  isLed = target.matches(".stage .frame");
  if (isLed) return;
  // Tab out of a frame is a key that only the browser tells of. A screen reader's way out isn't one.
  if (navigator.userActivation.isActive) signAt = performance.now();
  leaveStages();
});
window.addEventListener("focusout", ({ target }) => {
  losing = target;
  setTimeout(() => (losing = null));
});

/**
 * A template that took the focus back: up to Chromium 157 it can at any time, and in a newer one after a press in it
 * until the browser has heard from the page that the owner has left, which on a slow computer takes a while.
 * The owner goes in by Tab or by a press, of which the browser tells the page before the focus moves, however slow all
 * of it is. A screen reader goes in by neither, and looks just like a template that waited: so this ends soon after
 * what the owner did last on the page.
 */
window.addEventListener("blur", () => {
  const from = losing;
  setTimeout(() => {
    const isOwners = isLed;
    isLed = false;
    const stage = [...stages].find((one) => one.isInside());
    if (!stage || isOwners || (isSpent && !acting && navigator.userActivation.isActive)) return;
    const now = performance.now();
    const isAtWork = isSpent && now - signAt < AT_WORK;
    if (!isAtWork && now - stage.leftAt >= ON_ITS_WAY) return;
    if (from?.isConnected) from.focus({ preventScroll: true });
    // Nothing had it, or what had it can't have it any more.
    if (stage.isInside()) stage.frame.blur();
    // While a button is waited for it may have been a press in there.
    if (!acting) stage.noteGrab();
  });
});
