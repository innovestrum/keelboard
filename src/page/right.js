"use strict";

// The right button as a way out of the full window, on the page and in the frame of a template (src/templates/document.rs):
// each sees only what is pressed in itself.

/**
 * Calls `leave` for a right click while `isOn`, and keeps the browser's menu away; Shift asks for that menu. A Mac says
 * it when the button goes down, others when it comes up: it ends here only once it is up, so that its release meets
 * nothing below. A finger that rests on the screen, and the menu key, are no right click.
 */
function onRightClick(isOn, leave) {
  let isPointer = false;
  let isOver = false;
  addEventListener("pointerdown", ({ pointerType, button }) => {
    isPointer = pointerType === "mouse" || (pointerType === "pen" && button === 2);
    isOver = false;
  }, true);
  addEventListener("keydown", () => (isPointer = isOver = false), true);
  addEventListener("contextmenu", (event) => {
    if (!event.isTrusted || !isPointer || event.shiftKey || !isOn()) return;
    event.preventDefault();
    if (isOver) return;
    isOver = true;
    const end = () => setTimeout(() => isOn() && leave());
    if (event.buttons) addEventListener("pointerup", end, { once: true, capture: true });
    else end();
  }, true);
  // With Ctrl on a Mac it is the left button, and some browsers then send a click as well.
  addEventListener("click", (event) => {
    if (!isOver || !event.isTrusted) return;
    event.preventDefault();
    event.stopImmediatePropagation();
  }, true);
}
