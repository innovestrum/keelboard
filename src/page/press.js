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
let lastFocused = null;
let tabbedAt = -Infinity;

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

for (const sign of ["pointerdown", "pointerup", "touchend", "keydown"]) {
  window.addEventListener(sign, (event) => {
    if (!event.isTrusted) return;
    if (event.key === "Tab") tabbedAt = performance.now();
    if (isActed(event)) actFor(FRESH);
    leaveStages();
  }, { capture: true, passive: true });
}
// The click comes a moment after these, or not at all.
for (const end of ["pointerup", "pointercancel", "keyup"]) window.addEventListener(end, () => acting && actFor(400), true);
window.addEventListener("click", () => acting && actFor(0), true);

// Out of a frame by Tab the page sees no key.
window.addEventListener("focusin", ({ target }) => {
  if (target.matches(".stage .frame")) return;
  lastFocused = target;
  leaveStages();
});

/** A template that took the focus back before it heard that the owner had left. With Tab the owner goes in. */
window.addEventListener("blur", () => setTimeout(() => {
  const isJust = (at) => performance.now() - at < ON_ITS_WAY;
  if (isJust(tabbedAt) || ![...stages].some((stage) => stage.isInside() && isJust(stage.leftAt))) return;
  lastFocused?.focus({ preventScroll: true });
}));
