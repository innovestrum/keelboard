"use strict";

// The question before something that can't be undone. One at a time, over the page.

/** The one that is open now. */
let current = null;

/**
 * Asks, and on "yes" runs `run` before the question closes, and after that what `run` gave back. `items` are
 * texts of asks. The focus starts on "Cancel", so that pressing Enter twice does nothing.
 */
function askFirst({ title, items = [], text, yes, busy, danger = false }, run) {
  const [accept, cancel] = [byId("question-yes"), byId("question-no")];
  const mine = (current = {});
  byId("question-title").textContent = title;
  byId("question-items").replaceChildren(...items.map((item) => el("li", {}, quoted(item))));
  byId("question-items").hidden = !items.length;
  byId("question-text").textContent = text;
  accept.textContent = yes;
  accept.classList.toggle("danger", danger);
  accept.disabled = cancel.disabled = false;
  accept.onclick = async (event) => {
    // The second click of a double click must not answer what the first one asked.
    if (event.detail > 1) return;
    accept.disabled = cancel.disabled = true;
    accept.textContent = busy;
    const after = await run();
    if (current === mine) closeQuestion();
    after?.();
  };
  byId("question").showModal();
  cancel.focus();
}

/** Also when the sign-in has ended: what is on its way goes on, and its question is over. */
function closeQuestion() {
  current = null;
  byId("question-items").replaceChildren();
  byId("question").close();
}

byId("question-no").addEventListener("click", closeQuestion);
/** Until the reply is there, the question stays. */
function stayWhileBusy(event) {
  if (byId("question").open && byId("question-no").disabled) event.preventDefault();
}

byId("question").addEventListener("cancel", stayWhileBusy);
// A browser may close a dialog on Escape without asking; the key itself can always be stopped. The focus is
// on neither button then, so the key doesn't pass the dialog.
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") stayWhileBusy(event);
});
