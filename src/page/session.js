"use strict";

// The way from an ask to its session in Claude's desktop app (ADR-0031). It is a slot of its own in `index.html`, for
// each place that names a session.

/** In front of the app's id for a session. The app keeps it to itself, and may change it. */
const IN_APP = "claude://claude.ai/epitaxy/";
/** So long after a press on such a link a page that is left is only that. */
const LEAVES = 1_000;
let ledToAppAt = -Infinity;

/** The id is the board's word, which has looked at its form, and never a text of an agent. */
function showSession(link, { appSession }) {
  link.hidden = !appSession;
  if (appSession) link.href = IN_APP + appSession;
  else link.removeAttribute("href");
}

/** To a browser it is an address like any other, to which it leaves the page, though the page stays. */
const isLeavingForApp = () => performance.now() - ledToAppAt < LEAVES;

window.addEventListener("click", ({ target, defaultPrevented }) => {
  if (!defaultPrevented && target.closest?.("[data-part=session]")) ledToAppAt = performance.now();
});
