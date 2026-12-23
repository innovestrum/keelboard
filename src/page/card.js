"use strict";

// One open ask: its card and the text the owner hasn't sent.

/** A change to what a draft holds that this page can't read takes the next number: older ones are then left alone. */
const DRAFTS = "keelboard.drafts.1";
const REOPENED = "You have reopened this ask. The answer below no longer counts: send it again or give another one. What the agent has done already isn't undone.";
/** Whether an agent listens, before the owner answers and once they have. */
const BEFORE = {
  yes: "An agent is listening for your answer.",
  no: "No agent is listening right now. The board keeps your answer until one asks for it.",
  unknown: "The board has just started and doesn't know yet whether an agent is listening.",
};
const AFTER = {
  yes: "Sent. An agent is listening.",
  no: "Sent. No agent is listening, so your answer waits here. Tell your agent to read the board.",
  unknown: "Sent. The board has just started and doesn't know yet whether an agent is listening.",
};

const CHANGED = "The question has changed since you marked this. Check that it still fits:";
/** Nothing has to be done: the agent is told `corrected` with that answer. */
const CHANGED_AFTER = "The question has changed since your answer. The agent sees that it is for an older one. To answer the new one, check:";
const UNCHECKED = "Sending is off until you have checked what you marked.";

// ---- unsent text, kept in the tab: a phone may reload one it had in the background ----

/** Another board at this address, a restored one say, can hold another question under the id: another card. */
const keyOf = (ask) => `${ask.id} ${ask.createdAt}`;

const drafts = readDrafts();

/** Storage that isn't what `keepDraft` writes holds no drafts, and must not stop the page. */
function readDrafts() {
  try {
    const kept = JSON.parse(sessionStorage.getItem(DRAFTS)) ?? [];
    return new Map(kept.filter(([key, { ask, note }]) => key === keyOf(ask) && typeof note === "string"));
  } catch {
    return new Map();
  }
}

function keepDraft(key, draft) {
  if (draft) drafts.set(key, draft);
  else if (!drafts.delete(key)) return;
  try {
    sessionStorage.setItem(DRAFTS, JSON.stringify([...drafts]));
  } catch {
    // Storage is off or full: the text still lives in the field.
  }
}

// ---- which version of the ask it was made for ----

/** What an option says, or null once the ask doesn't have it. */
const labelOf = ({ options }, choice) => options?.find(({ key }) => key === choice)?.label ?? null;

/** All of it was made for the ask as it stands. The option's text of now is what the owner chose. */
const madeNow = (ask, { choice }) => ({ choice: ask.version, label: labelOf(ask, choice), note: ask.version });

/**
 * The same for a draft that a page from before versions left: it holds the ask as it was. TODO(#96): goes when
 * the number in `DRAFTS` goes up.
 */
function madeThen({ ask, choice }, now) {
  const same = JSON.stringify(ask) === JSON.stringify({ ...now, version: undefined });
  return { ...madeNow(ask, { choice }), ...(same && { choice: now.version, note: now.version }) };
}

// ---- one ask ----

const same = (a, b) => a.choice === b.choice && a.note.trim() === b.note.trim();

/** One old option: what it says now and, where that is known and another text, what it said then. */
function optionLine(now, then) {
  const option = (words, label) => [`${words} \u201C`, quoted(label), "\u201D"];
  if (now === null) return [...(then ? option("the option", then) : ["the option you chose"]), " is no longer there: choose another one"];
  if (!then) return option("the option you chose, which now says", now);
  return [...option("the option", now), ...(then === now ? [] : option("; when you chose it, it said", then))];
}

class Card {
  static count = 0;

  constructor(ask) {
    this.key = keyOf(ask);
    this.draft = drafts.get(this.key) ?? null;
    /** For which version the option and the note were made, and what the option said; null: as the answer says. */
    this.at = this.draft && (this.draft.at ?? madeThen(this.draft, ask));
    /** What "Remove all" took away, until the owner goes on. */
    this.undo = null;
    this.answer = null;
    /** The ask is no longer on the board; the card stays for the text the owner hasn't sent. */
    this.gone = false;
    /** The board's refusal, when it was one of `FINAL`. */
    this.refusal = "";
    /** The write that is on its way: "answer", "remove" or none. */
    this.sending = "";
    /** What the line under the form is about: a write, "late" for a text that wasn't sent, or nothing. */
    this.told = "";
    /** Whether an agent of its role listens: "yes", "no", "unknown", or "" before the board has said it. */
    this.heard = "";
    /** The owner has just sent an answer and hasn't been told yet who listens. */
    this.untold = false;
    this.armed = false;
    Object.assign(this, copyOf("card"));
    this.name = `ask-${++Card.count}`;
    this.nameParts();
    this.listen();
    this.show(ask, null, "");
  }

  /** Ids are the page's own count, never the ask's text. */
  nameParts() {
    const { head, body, question, options, note, noteLabel, problem, hint, send } = this.part;
    for (const [part, node] of Object.entries({ body, question, note, problem, hint })) node.id = `${this.name}-${part}`;
    head.setAttribute("aria-controls", body.id);
    options.setAttribute("aria-labelledby", question.id);
    options.setAttribute("aria-describedby", problem.id);
    noteLabel.htmlFor = note.id;
    note.setAttribute("aria-describedby", problem.id);
    send.setAttribute("aria-describedby", hint.id);
  }

  listen() {
    const { head, options, clear, note, send, later, dismiss, remove, keep, removeAll, undo } = this.part;
    head.addEventListener("click", () => this.toggle(!this.expanded));
    options.addEventListener("change", () => this.choose(this.form().choice));
    note.addEventListener("input", () => this.type(note.value));
    keep.addEventListener("click", () => this.keep());
    removeAll.addEventListener("click", () => this.removeAll());
    undo.addEventListener("click", () => this.takeBack());
    clear.addEventListener("click", () => {
      this.fill({ choice: null, note: note.value });
      this.choose(null);
      options.querySelector("input")?.focus();
    });
    send.addEventListener("click", () => this.send(this.form().choice));
    later.addEventListener("click", () => this.send("later"));
    dismiss.addEventListener("click", () => this.dismiss());
    // The second click of a double click must not confirm what the first one asked.
    remove.addEventListener("click", (event) => {
      if (event.detail <= 1) this.remove();
    });
    this.root.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && this.armed) this.arm(false);
    });
  }

  get expanded() {
    return !this.part.body.hidden;
  }

  get closed() {
    return this.ask.status !== "open";
  }

  /** It has ended, and nothing in it still has to be seen: the archive has it. */
  get done() {
    return this.closed && !this.gone && !this.stranded && !this.refusal && !this.sending;
  }

  /** The owner took the lock off: the old answer shows, and doesn't count. */
  get reopened() {
    return !this.closed && Boolean(this.answer?.reopened);
  }

  get waiting() {
    return !this.gone && !this.closed && (!this.answer || this.reopened);
  }

  get postponed() {
    return !this.gone && !this.closed && this.answer?.choice === "later";
  }

  /** What the form holds when the owner has changed nothing. */
  get saved() {
    const { choice = null, note = "" } = this.answer ?? {};
    return { choice: choice === "later" ? null : choice, note };
  }

  /** What stands in the form, also an option that the ask no longer has. */
  get held() {
    const { choice, note } = this.draft ?? this.saved;
    return { choice, note };
  }

  /** The ask was corrected after the answer that the board has. */
  get outdated() {
    return this.answer?.askVersion < this.ask.version;
  }

  /** For which version each part of `held` was made. An answer from before `askVersion` existed can't tell. */
  get made() {
    const { version } = this.ask;
    const answered = this.outdated ? this.answer.askVersion : version;
    return this.at ?? { choice: answered, label: null, note: answered };
  }

  /** The parts of `held` that were made for another text than the ask has now: they don't go out unchecked. */
  get old() {
    if (this.closed || this.gone) return [];
    const { held, made } = this;
    const filled = { choice: held.choice !== null, note: Boolean(held.note.trim()) };
    return ["choice", "note"].filter((part) => filled[part] && made[part] !== this.ask.version);
  }

  /** Text the owner wrote and can no longer send from here. */
  get stranded() {
    return this.gone || this.closed ? (this.draft?.note.trim() ?? "") : "";
  }

  form() {
    const choice = this.part.options.querySelector("input:checked")?.value ?? null;
    return { choice, note: this.part.note.value };
  }

  fill({ choice, note }) {
    for (const input of this.part.options.querySelectorAll("input")) input.checked = input.value === choice;
    // Setting an equal value would still move the caret.
    if (this.part.note.value !== note) this.part.note.value = note;
  }

  setDraft(form, at = form && this.made) {
    this.draft = form && !same(form, this.saved) ? form : null;
    this.at = at;
    keepDraft(this.key, this.draft && { ask: this.ask, ...form, at });
  }

  /** An option chosen now is for the ask as it stands. The note stays as old as it was. */
  choose(choice) {
    const { held, made, ask } = this;
    this.edited({ ...held, choice }, { ...madeNow(ask, { choice }), note: made.note });
  }

  /** Writing on doesn't mean that the owner has seen a change: it may have come in the middle of a word. */
  type(note) {
    const { held, made, ask } = this;
    this.edited({ ...held, note }, { ...made, note: held.note.trim() ? made.note : ask.version });
  }

  /** The owner has checked it: from now on it is for the ask as it stands. */
  keep() {
    const { held, ask } = this;
    const kept = { ...held, choice: labelOf(ask, held.choice) === null ? null : held.choice };
    this.edited(kept, madeNow(ask, kept));
    this.part.send.focus();
    this.tell("Kept, and not sent yet.");
    announce("Kept, and not sent yet.");
  }

  removeAll() {
    const { held, made, ask } = this;
    const nothing = { choice: null, note: "" };
    this.edited(nothing, madeNow(ask, nothing));
    this.fill(nothing);
    this.undo = { held, made };
    this.render();
    this.part.undo.focus();
  }

  takeBack() {
    const { held, made } = this.undo;
    this.edited(held, made);
    this.fill(held);
    this.render();
    (this.old.length ? this.part.removeAll : this.part.send).focus();
  }

  edited(held, at) {
    this.setDraft(held, at);
    this.undo = null;
    this.refusal = "";
    this.tell("");
    this.arm(false);
    this.render();
  }

  /** The board's latest word on this ask. The owner's unsent text wins over it. */
  show(ask, answer, heard) {
    const text = JSON.stringify(ask);
    const wasClosed = this.ask ? this.closed : false;
    const answered = answer?.at !== this.answer?.at;
    this.ask = ask;
    this.answer = answer;
    this.heard = heard;
    // It was about the lock, and that is off.
    if (wasClosed && !this.closed && ["late", "answer"].includes(this.told)) {
      this.refusal = "";
      this.tell("");
    }
    if (text !== this.shown) {
      this.shown = text;
      this.part.title.textContent = ask.title;
      this.part.toArchive.href = archiveAddress(ask.id);
      showTexts(this.part, ask, this.name);
    }
    this.fill(this.closed ? this.saved : this.held);
    // Saved after all, though its reply was lost.
    if (answered && (!this.draft || same(this.draft, this.saved))) {
      this.setDraft(null);
      if (this.told === "answer") this.tell("");
    }
    if (this.closed && !wasClosed) this.freeze();
    // The card says the rest beside what is old.
    if (this.told === "corrected" && this.old.length) this.tell("Your answer was not saved.", "answer");
    this.render();
    if (this.untold && heard) announce(this.fate());
    if (heard) this.untold = false;
  }

  /** It stays where it is and as open as it is: the owner may be reading it. */
  freeze() {
    this.arm(false);
    if (this.stranded) {
      const { removedAt, settledAt } = this.ask;
      const [happened, next = ""] = settledAt && !removedAt
        ? ["The agent has taken your earlier answer on.", "To send it, reopen the ask in the archive."]
        : [endingOf(this.ask)];
      this.tell(this.refusal || `${happened} Your text was not sent. ${next}`.trim(), "late");
      return;
    }
    this.setDraft(null);
    if (!this.refusal) this.tell("");
  }

  /** The ask left the board. True while the card has something the owner must still see. */
  leave(replaced) {
    this.gone = true;
    if (!this.stranded && !this.refusal) return false;
    if (!this.refusal) {
      const [happened] = replaced ? REFUSALS.stale : REFUSALS.not_found;
      this.tell(`${happened} Your text was not sent.`);
    }
    this.toggle(true);
    this.render();
    return true;
  }

  /** What was made for an older text of the ask, and the ways out. */
  renderOld() {
    const { corrected, correctedText, oldParts, keep, undone } = this.part;
    const { old, held, made, ask } = this;
    undone.hidden = !this.undo || this.closed || this.gone;
    corrected.hidden = !old.length;
    if (corrected.hidden) return;
    const label = labelOf(ask, held.choice);
    const lost = old.includes("choice") && label === null;
    keep.hidden = lost && !held.note.trim();
    keep.textContent = lost ? "Checked, keep only the note" : "Checked, keep it";
    const lines = old.map((part) => (part === "note" ? ["your note"] : optionLine(label, made.label)));
    const shown = JSON.stringify([this.answered && !this.draft, old, label, made.label]);
    // Filled anew, a screen reader would read it out at each update.
    if (oldParts.dataset.shown === shown) return;
    oldParts.dataset.shown = shown;
    correctedText.textContent = this.answered && !this.draft ? CHANGED_AFTER : CHANGED;
    oldParts.replaceChildren(...lines.map((line) => el("li", {}, ...line)));
  }

  renderOutcome() {
    const { outcome, ending, record, toArchive } = this.part;
    outcome.hidden = this.gone || !(this.closed || this.reopened);
    if (outcome.hidden) return;
    ending.textContent = this.reopened ? REOPENED : endingOf(this.ask);
    showRecord(record, this.answer?.record);
    toArchive.hidden = !this.closed;
  }

  render() {
    const { part, closed, gone, stranded } = this;
    const frozen = closed || gone;
    const [tone, ...words] = this.tag();
    part.tag.replaceChildren(...words);
    part.tag.className = `tag ${tone}`;
    this.renderOutcome();
    this.renderOld();
    this.renderAge();
    const unchecked = this.old.length > 0;
    for (const input of part.options.querySelectorAll("input")) input.disabled = frozen;
    part.form.hidden = gone;
    part.clear.hidden = frozen || this.form().choice === null;
    part.note.readOnly = frozen;
    part.note.hidden = part.noteLabel.hidden = frozen && !this.saved.note;
    part.problem.hidden = frozen && !part.problem.textContent;
    part.unsent.textContent = stranded;
    part.unsent.hidden = !stranded;
    part.send.hidden = part.later.hidden = frozen;
    part.send.textContent = this.sendText();
    part.send.disabled = unchecked;
    part.dismiss.hidden = !gone && !stranded;
    part.hint.textContent = unchecked ? UNCHECKED : (BEFORE[this.heard] ?? "");
    part.hint.hidden = frozen || (!unchecked && (this.answered || this.postponed));
    part.remove.hidden = frozen;
    part.remove.textContent = this.removeText();
    part.remove.classList.toggle("armed", this.armed);
  }

  renderAge() {
    this.part.meta.textContent = `From ${this.ask.role}, ${ago(this.ask.createdAt)}`;
    const fate = this.fate();
    this.part.fate.textContent = fate;
    this.part.fate.hidden = !fate;
  }

  /** What has become of it, in a line under the title. No more than the board knows. */
  fate() {
    const { removedAt, settledAt, withdrawnAt, replacedBy } = this.ask;
    if (this.gone) return "";
    if (removedAt) return `Removed by you ${ago(removedAt)}`;
    if (this.closed && settledAt) return `Taken on by the agent ${ago(settledAt)}`;
    if (this.closed) return `${replacedBy ? "Replaced" : "Withdrawn"} by the agent ${ago(withdrawnAt)}`;
    if (this.reopened) return "Reopened: waits for your new answer";
    if (!this.answered) return "";
    const { fetchedAt } = this.answer;
    if (fetchedAt) return `Sent. An agent fetched it ${ago(fetchedAt)} and hasn't taken it on yet.`;
    return AFTER[this.heard] ?? "Sent.";
  }

  /** Its colour, then what it says. */
  tag() {
    if (this.gone) return ["", "Off the board"];
    if (this.ask.removedAt) return ["", "Removed"];
    if (this.ask.withdrawnAt) return ["", this.ask.replacedBy ? "Replaced" : "Withdrawn"];
    if (!this.answer) return ["", this.closed ? "Ended" : "Waiting"];
    const { choice } = this.answer;
    if (this.reopened) return ["warning", "Reopened"];
    if (choice === "later") return ["warning", "Later"];
    const tone = this.closed ? "" : "success";
    if (!choice) return [tone, "Answered in your own words"];
    // The option may say something else now than what the owner chose.
    if (this.outdated) return [this.closed ? "" : "warning", "Answered before the question changed"];
    return [tone, "Answered: ", chosenText(this.ask, choice)];
  }

  /** "Later" is stored as an answer, but to the owner it isn't one. */
  get answered() {
    return Boolean(this.answer) && this.answer.choice !== "later" && !this.reopened;
  }

  sendText() {
    if (this.sending === "answer") return "Sending…";
    return this.answered ? "Change answer" : "Send answer";
  }

  removeText() {
    if (!this.armed) return "Remove ask";
    return this.answered ? "Remove with its answer?" : "Remove without answering?";
  }

  /** The line under the form; an empty one clears it. */
  tell(text, about = "") {
    this.told = about;
    this.part.problem.textContent = text;
  }

  toggle(open) {
    this.part.body.hidden = !open;
    this.part.head.setAttribute("aria-expanded", String(open));
    if (!open) this.arm(false);
  }

  arm(armed) {
    if (this.armed === armed) return;
    this.armed = armed;
    this.render();
    announce(armed ? "Press again to remove the ask. Escape cancels." : "");
  }

  async send(choice) {
    const { old } = this;
    if (this.sending || (old.length && choice !== "later")) return;
    const form = this.form();
    this.arm(false);
    if (choice === null && !form.note.trim()) {
      this.tell("Choose an option or write an answer.");
      return;
    }
    const { createdAt, version } = this.ask;
    const taken = ({ status, data }) => status === 200 && data?.for === createdAt && data;
    // With "later" what is old stays here, for when the owner comes back to it.
    const note = old.includes("note") ? "" : form.note;
    const body = { choice, note, for: createdAt, askVersion: version };
    const lost = "Not sent. Your text is kept. Try again.";
    const { saved } = await this.write("answer", body, taken, "Your answer was not saved.", lost);
    if (saved) this.accepted(saved, form, old.length > 0);
    this.render();
    count();
    readAgain();
  }

  accepted(answer, sent, stays) {
    const { held, made } = this;
    this.answer = answer;
    this.undo = null;
    // The board is read again now, and that says who listens.
    this.heard = "";
    this.untold = this.answered;
    announce("Answer saved.");
    // The owner may have gone on typing while the answer was on its way.
    const edited = !same(this.form(), sent);
    // With what was sent, the option's text of now is kept: a correction may change it.
    this.setDraft(edited || stays ? held : null, made);
    if (edited) return;
    // Hiding the pressed button leaves the focus nowhere, unless the owner has moved on to another ask.
    const moved = !this.root.contains(document.activeElement) && document.activeElement !== document.body;
    this.fill(this.held);
    this.toggle(false);
    tidy();
    if (moved) return;
    if (answer.choice === "later") this.part.head.focus();
    else openNext(this);
  }

  async remove() {
    if (this.sending) return;
    if (!this.armed) {
      this.arm(true);
      return;
    }
    const body = { for: this.ask.createdAt };
    const { saved, code } = await this.write("remove", body, isDone, "Nothing was removed.", "Not removed. Try again.");
    this.arm(false);
    if (saved || code === "not_found") {
      this.discard();
      announce("Ask removed.");
    }
    this.render();
    readAgain();
  }

  /** The owner has reopened it in the archive. Another browser may have been faster, and have answered it. */
  returned() {
    this.toggle(true);
    this.part.head.focus();
    this.root.scrollIntoView();
    announce(this.reopened ? "Ask reopened. It waits for your new answer." : "This ask was open already.");
  }

  async write(action, body, taken, notSaved, lost) {
    this.sending = action;
    this.tell("");
    this.refusal = "";
    this.render();
    const path = `asks/${encodeURIComponent(this.ask.id)}/${action}`;
    const result = await change(path, body, taken, notSaved, lost);
    this.sending = "";
    if (FINAL.has(result.code)) this.refusal = result.text;
    if (result.text) this.tell(result.text, result.code === "ask_corrected" ? "corrected" : action);
    return result;
  }

  /** The owner has seen what the card was kept for. A closed ask itself stays on the board. */
  dismiss() {
    if (this.gone) {
      this.discard();
      return;
    }
    this.setDraft(null);
    this.refusal = "";
    this.tell("");
    this.toggle(false);
    this.render();
    this.part.head.focus();
    tidy();
  }

  /** Takes the card off the page; a focus it held goes to the nearest one left. */
  discard() {
    const near = this.root.nextElementSibling ?? this.root.previousElementSibling;
    const held = this.root.contains(document.activeElement);
    keepDraft(this.key, null);
    cards.delete(this.key);
    this.root.remove();
    if (held) (near?.querySelector("button") ?? byId("name")).focus();
    count();
  }
}
