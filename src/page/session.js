"use strict";

// The way from an ask to its session in Claude's desktop app (ADR-0031): wherever the page names a session, its name is
// the link, and in the group "Waits in the chat" the whole row: waits.js.

/** In front of the app's id for a session. The app keeps it to itself, and may change it. */
const IN_APP = "claude://claude.ai/epitaxy/";
/** So long after a press on such a link a page that is left is only that. */
const LEAVES = 1_000;
let ledToAppAt = -Infinity;

/**
 * Makes a link of `link`, or only text without a session. The id is the board's word, which has looked at its form, and
 * never a text of an agent. The name can be one.
 */
function leadTo(link, appSession, name) {
  const says = { href: IN_APP + appSession, title: t("session.open.how"), "aria-label": name && t("session.open.named", { name }) };
  for (const [what, value] of Object.entries(says)) {
    if (appSession && value) link.setAttribute(what, value);
    else link.removeAttribute(what);
  }
}

function linkTo(appSession, name) {
  const link = el("a", { className: "way" }, quoted(name || t("session.open")));
  leadTo(link, appSession, name);
  link.dataset.part = "session";
  // It stands on the line of the last word.
  link.append("\u00a0", el("span", { textContent: "\u2197\ufe0e", ariaHidden: "true" }));
  return link;
}

/**
 * Writes a line that names the session of this ask: `said` makes it from the name, if there is anything to say, and from
 * the age. It is drawn again only if something else than the age changes, which `about` has to name: a link that is drawn
 * anew each minute would lose the focus.
 */
function nameSession(line, { appSession }, name, about, said, age = "") {
  const drawn = JSON.stringify([appSession, name, about]);
  if (line.drawn !== drawn) {
    const hadFocus = line.contains(document.activeElement);
    Object.assign(line, { drawn, age: el("span") });
    const named = appSession ? linkTo(appSession, name) : name && quoted(name);
    line.replaceChildren(...said(named ? [named] : [], line.age));
    if (hadFocus) sessionIn(line)?.focus({ preventScroll: true });
  }
  if (line.age.textContent !== age) line.age.textContent = age;
}

const sessionIn = (line) => line.querySelector("[data-part=session]");

/** To a browser it is an address like any other, to which it leaves the page, though the page stays. */
const isLeavingForApp = () => performance.now() - ledToAppAt < LEAVES;

window.addEventListener("click", ({ target, defaultPrevented }) => {
  if (!defaultPrevented && target.closest?.("[data-part=session][href]")) ledToAppAt = performance.now();
});
