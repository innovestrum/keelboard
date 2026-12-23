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
const UNCHECKED = "It isn't sent until you have checked what you marked.";
const EMPTY = "Nothing is marked, so your earlier answer still counts.";
const NOT_SENT = "Not sent. Your text is kept. Send it again.";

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
const isBlank = ({ choice, note }) => choice === null && !note.trim();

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
    /** What "Remove all" or "Take back" took away, until the owner goes on. */
    this.undo = null;
    this.answer = null;
    /** The ask is no longer on the board; the card stays for the text the owner hasn't sent. */
    this.gone = false;
    /** The board's refusal, when it was one of `FINAL`. */
    this.refusal = "";
    /** The write that is on its way: "answer", "remove" or none. */
    this.sending = "";
    /** The answer that went last and got no word yet: `{ form, body, stays }`. */
    this.letter = null;
    /**
     * What the line under the form is about: a write, "corrected" or "lost" for how it ended, "late" for a
     * text that wasn't sent, or nothing.
     */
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
    const { head, body, question, options, note, noteLabel, problem, hint, next } = this.part;
    for (const [part, node] of Object.entries({ body, question, note, problem, hint })) node.id = `${this.name}-${part}`;
    head.setAttribute("aria-controls", body.id);
    options.setAttribute("aria-labelledby", question.id);
    options.setAttribute("aria-describedby", problem.id);
    noteLabel.htmlFor = note.id;
    note.setAttribute("aria-describedby", problem.id);
    next.setAttribute("aria-describedby", hint.id);
  }

  listen() {
    const { head, options, clear, note, again, next, back, later, dismiss, remove, keep, removeAll, undo } = this.part;
    head.addEventListener("click", () => this.toggle(!this.expanded));
    options.addEventListener("change", () => this.choose(this.form().choice));
    note.addEventListener("input", () => this.type(note.value));
    keep.addEventListener("click", () => this.keep());
    removeAll.addEventListener("click", () => this.removeAll());
    undo.addEventListener("click", () => this.bringBack());
    clear.addEventListener("click", () => {
      this.fill({ choice: null, note: note.value });
      this.choose(null);
      options.querySelector("input")?.focus();
    });
    again.addEventListener("click", () => this.useAgain());
    next.addEventListener("click", () => this.next());
    back.addEventListener("click", () => (this.undo ? this.bringBack() : this.takeBack()));
    later.addEventListener("click", () => this.postpone());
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

  /** For which version each part of `held` was made. An answer from before `askVersion` existed can't tell. */
  get made() {
    const { version } = this.ask;
    const answered = isOlder(this.answer, this.ask) ? this.answer.askVersion : version;
    return this.at ?? { choice: answered, label: null, note: answered };
  }

  /** The parts of `held` that were made for another text than the ask has now: they don't go out unchecked. */
  get old() {
    if (this.closed || this.gone) return [];
    const { held, made } = this;
    const filled = { choice: held.choice !== null, note: Boolean(held.note.trim()) };
    return ["choice", "note"].filter((part) => filled[part] && made[part] !== this.ask.version);
  }

  /** Something is chosen or written, and it isn't what the agent has already: it goes with the one button. */
  get prepared() {
    if (!this.draft || this.closed || this.gone || this.sending) return false;
    return !isBlank(this.draft) && !this.old.length;
  }

  /** Prepared before another answer came, from another device say. Sending would replace that one. */
  get crossed() {
    return this.prepared && (this.draft.over ?? null) !== (this.answer?.at ?? null);
  }

  /** The owner needn't look at it once more, so it may go while they are away. */
  get goesByItself() {
    return this.prepared && !this.crossed && !this.draft.waits && !this.ask.sensitive;
  }

  /** What the owner prepared and can no longer send from here: the option as they saw it, then the note. */
  get stranded() {
    if (!this.draft || !(this.gone || this.closed)) return "";
    const { choice, note } = this.draft;
    const label = choice === null ? "" : (this.made.label ?? labelOf(this.ask, choice) ?? "");
    return [label, note.trim()].filter(Boolean).join("\n");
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

  /**
   * From a write until the owner goes on: what the board didn't take, or didn't say so, waits for a press.
   * That holds over a reload.
   */
  holdBack() {
    if (!this.draft) return;
    this.draft.waits = true;
    this.storeDraft();
  }

  storeDraft() {
    keepDraft(this.key, this.draft && { ...this.draft, ask: this.ask, at: this.at });
  }

  /** `again`: it goes out although the board has the same already, because the owner said so. `over`: the answer it was begun after. */
  setDraft(form, at = form && this.made, again = false) {
    const over = this.draft ? this.draft.over : (this.answer?.at ?? null);
    this.draft = form && (again || !same(form, this.saved)) ? { ...form, again, over } : null;
    this.at = at;
    this.storeDraft();
  }

  /** An option chosen now is for the ask as it stands. The note stays as old as it was. */
  choose(choice) {
    const { held, made, ask } = this;
    // Chosen on a reopened ask it is an answer, also if it is the old one, for as long as it is chosen.
    const again = this.draft?.again === true || (this.reopened && choice !== null && "chosen");
    this.edited({ ...held, choice }, { ...madeNow(ask, { choice }), note: made.note }, again);
  }

  /** Writing on doesn't mean that the owner has seen a change: it may have come in the middle of a word. */
  type(note) {
    const { held, made, ask } = this;
    this.edited({ ...held, note }, { ...made, note: held.note.trim() ? made.note : ask.version }, this.draft?.again);
  }

  /** The owner has checked it: from now on it is for the ask as it stands. */
  keep() {
    const { held, ask } = this;
    const kept = { ...held, choice: labelOf(ask, held.choice) === null ? null : held.choice };
    this.edited(kept, madeNow(ask, kept), true);
    this.part.next.focus();
    this.tell("Kept, and not sent yet.");
    announce("Kept, and not sent yet.");
  }

  /** What the board has already is what the owner wants to send: after a reopening, or a "later" with a note. */
  useAgain() {
    const { held, ask } = this;
    this.edited(held, madeNow(ask, held), true);
    this.part.next.focus();
  }

  removeAll() {
    const undo = { ...this.draft, ...this.held, at: this.made };
    const nothing = { choice: null, note: "" };
    this.edited(nothing, madeNow(this.ask, nothing));
    this.fill(nothing);
    this.undo = undo;
    this.render();
    this.part.undo.focus();
  }

  /** Back to what the agent has, or to nothing. The same button then brings it back. */
  takeBack() {
    const undo = { ...this.draft, at: this.at, inPlace: true };
    this.edited(null, null);
    this.fill(this.held);
    this.undo = undo;
    this.render();
    announce("Taken back.");
  }

  bringBack() {
    const { choice, note, at, again, over, waits, inPlace: stays } = this.undo;
    this.edited({ choice, note }, at, again);
    // Nobody has looked at it anew: what kept it from going by itself still does.
    if (this.draft && over !== undefined) {
      Object.assign(this.draft, { over, waits });
      this.storeDraft();
      count();
    }
    this.fill(this.held);
    this.render();
    if (!stays) (this.old.length ? this.part.removeAll : this.part.next).focus();
  }

  edited(held, at, again = false) {
    const was = this.prepared;
    this.setDraft(held, at, again);
    this.undo = null;
    this.refusal = "";
    this.tell("");
    this.arm(false);
    this.render();
    goneOnWith(this, true);
    count();
    if (this.prepared !== was) announce(this.prepared ? "Ready to send." : "Not marked any more.");
  }

  /** Folds this one, and goes on to an ask that still has nothing prepared. */
  next() {
    this.toggle(false);
    openNext(this);
  }

  /** The board's latest word on this ask. The owner's unsent text wins over it. */
  show(ask, answer, heard) {
    const text = JSON.stringify(ask);
    const wasClosed = this.ask ? this.closed : false;
    const answered = answer?.at !== this.answer?.at;
    const { letter } = this;
    this.letter = null;
    // Saved after all, though its reply was lost.
    if (answered && letter && answer.choice === letter.body.choice && answer.note === letter.body.note.trim()) {
      this.accepted(answer, letter);
    }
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
    this.fill(this.closed ? { ...this.saved, ...(isOlder(answer, ask) && { choice: null }) } : this.held);
    // The same from elsewhere, or from here before a reload. `over` is the answer that the draft was begun after.
    if (answered && (!this.draft || (same(this.draft, this.saved) && this.draft.over !== answer?.at))) {
      this.setDraft(null);
      if (["answer", "corrected", "lost"].includes(this.told)) this.tell("");
    }
    // Left by a page of an older build, which didn't note the answer it was begun after: nobody knows now.
    if (heard && this.draft && this.draft.over === undefined) {
      this.draft.over = answer?.at ?? null;
      this.holdBack();
    }
    if (this.told === "lost") this.tell(answered ? "" : NOT_SENT, answered ? "" : "answer");
    if (this.closed && !wasClosed) this.freeze();
    // The card says the rest beside what is old.
    if (this.told === "corrected" && this.old.length) this.tell("Your answer was not saved.", "answer");
    this.render();
  }

  /** It stays where it is and as open as it is: the owner may be reading it. */
  freeze() {
    this.arm(false);
    if (this.stranded) {
      const { removedAt, settledAt } = this.ask;
      const [happened, next = ""] = settledAt && !removedAt
        ? ["The agent has taken your earlier answer on.", "To send it, reopen the ask in the archive."]
        : [endingOf(this.ask)];
      this.tell(this.refusal || `${happened} ${this.lateWords} ${next}`.trim(), "late");
      return;
    }
    this.setDraft(null);
    if (!this.refusal) this.tell("");
  }

  get lateWords() {
    return `Your ${this.draft.note.trim() ? "text" : "choice"} was not sent.`;
  }

  /** The ask left the board. True while the card has something the owner must still see. */
  leave(replaced) {
    this.gone = true;
    if (!this.stranded && !this.refusal) return false;
    if (!this.refusal) {
      const [happened] = replaced ? REFUSALS.stale : REFUSALS.not_found;
      this.tell(`${happened} ${this.lateWords}`);
    }
    this.toggle(true);
    this.render();
    return true;
  }

  /** What was made for an older text of the ask, and the ways out. */
  renderOld() {
    const { corrected, correctedText, oldParts, keep, undone } = this.part;
    const { old, held, made, ask } = this;
    undone.hidden = !this.undo || this.undo.inPlace || this.closed || this.gone;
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
    const { draft, undo } = this;
    for (const input of part.options.querySelectorAll("input")) input.disabled = frozen;
    part.form.hidden = gone;
    // On an ask without a note or an earlier answer "Take back" does the same.
    const more = this.held.note.trim() || this.saved.choice !== null;
    part.clear.hidden = frozen || this.form().choice === null || !more;
    part.note.readOnly = frozen;
    part.note.hidden = part.noteLabel.hidden = frozen && !this.saved.note;
    part.problem.hidden = frozen && !part.problem.textContent;
    part.unsent.textContent = stranded;
    part.unsent.hidden = !stranded;
    part.next.hidden = part.later.hidden = frozen;
    part.again.hidden = frozen || Boolean(draft) || unchecked || isBlank(this.saved) || !(this.reopened || this.postponed);
    part.again.textContent = this.reopened ? "Same answer again" : "This is my answer";
    part.back.hidden = frozen || unchecked || !(draft || undo?.inPlace);
    part.back.textContent = undo ? "Put it back" : "Take back";
    part.dismiss.hidden = !gone && !stranded;
    const emptied = Boolean(draft) && isBlank(draft) && this.answered;
    part.hint.textContent = (unchecked && UNCHECKED) || (emptied && EMPTY) || (BEFORE[this.heard] ?? "");
    part.hint.hidden = frozen || (!unchecked && !emptied && (this.answered || this.postponed));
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
    if (this.crossed) return "Not sent yet. You have answered this somewhere else meanwhile, and sending replaces that.";
    if (this.reopened) return this.prepared ? "Reopened: your new answer isn't sent yet" : "Reopened: waits for your new answer";
    if (!this.answered) return "";
    if (this.prepared) return "Not sent yet. Until then your earlier answer counts.";
    const { fetchedAt } = this.answer;
    if (fetchedAt) return `Sent. An agent fetched it ${ago(fetchedAt)} and hasn't taken it on yet.`;
    return AFTER[this.heard] ?? "Sent.";
  }

  /** Its colour, then what it says. */
  tag() {
    if (this.gone) return ["", "Off the board"];
    if (this.ask.removedAt) return ["", "Removed"];
    if (this.ask.withdrawnAt) return ["", this.ask.replacedBy ? "Replaced" : "Withdrawn"];
    if (this.sending === "answer") return ["ready", "Sending…"];
    if (this.prepared) return this.readyTag();
    if (this.draft && this.old.length && !this.postponed) return ["warning", "Check it first"];
    if (!this.answer) return this.closed ? ["", "Ended"] : ["waiting", "Waiting"];
    const { choice } = this.answer;
    if (this.reopened) return ["warning", "Reopened"];
    if (choice === "later") return ["warning", "Later"];
    const tone = this.closed ? "" : "success";
    if (!choice) return [tone, "Answered in your own words"];
    if (isOlder(this.answer, this.ask)) return [this.closed ? "" : "warning", ANSWERED_BEFORE];
    return [tone, "Answered: ", chosenText(this.ask, choice)];
  }

  /** Open, the card shows the choice itself, and a longer tag would push it down. */
  readyTag() {
    const { choice } = this.draft;
    if (this.expanded) return ["ready", "Ready"];
    return choice === null ? ["ready", "Ready: in your own words"] : ["ready", "Ready: ", chosenText(this.ask, choice)];
  }

  /** "Later" is stored as an answer, but to the owner it isn't one. */
  get answered() {
    return Boolean(this.answer) && this.answer.choice !== "later" && !this.reopened;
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
    this.render();
  }

  arm(armed) {
    if (this.armed === armed) return;
    this.armed = armed;
    this.render();
    announce(armed ? "Press again to remove the ask. Escape cancels." : "");
  }

  /** What the button takes along, and from now on it is on its way. */
  leaveWith() {
    const { createdAt, version } = this.ask;
    const form = this.form();
    this.arm(false);
    this.begin("answer");
    this.letter = { form, body: { ...form, for: createdAt, askVersion: version }, stays: false };
    return { card: this, ...this.letter };
  }

  /** The board's word on what `leaveWith` gave. */
  arrive({ saved, ...refused }) {
    const { letter } = this;
    this.end("answer", refused);
    if (saved) this.accepted(saved, letter);
    this.render();
  }

  /** At once, by itself: there is nothing in it for an agent to start on. */
  async postpone() {
    if (this.sending) return;
    this.arm(false);
    const { old } = this;
    const form = this.form();
    const { createdAt, version } = this.ask;
    const taken = ({ status, data }) => status === 200 && data?.for === createdAt && data;
    // What is old stays here, for when the owner comes back to it.
    const note = old.includes("note") ? "" : form.note;
    const body = { choice: "later", note, for: createdAt, askVersion: version };
    const letter = (this.letter = { form, body, stays: old.length > 0 });
    const { saved } = await this.write("answer", body, taken, "Your answer was not saved.");
    if (saved) announce("Put off until later.");
    if (saved && !this.accepted(saved, letter)) {
      this.toggle(false);
      tidy();
      if (!focusElsewhere([this])) this.part.head.focus();
    }
    this.render();
    count();
    readAgain();
  }

  /** The board has it. True if the owner has gone on writing meanwhile. */
  accepted(answer, { form, stays }) {
    const { held, made } = this;
    // The owner may have gone on typing while the answer was on its way.
    const edited = !same(this.form(), form);
    this.answer = answer;
    this.undo = null;
    // The board is read again now, and that says who listens.
    this.heard = "";
    this.untold = this.answered;
    // With what was sent, the option's text of now is kept: a correction may change it.
    this.draft = null;
    this.setDraft(edited || stays ? held : null, made);
    if (!edited) this.fill(this.held);
    return edited;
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
    this.begin(action);
    const path = `asks/${encodeURIComponent(this.ask.id)}/${action}`;
    const result = await change(path, body, taken, notSaved, lost);
    this.end(action, result);
    return result;
  }

  begin(action) {
    this.sending = action;
    this.holdBack();
    this.tell("");
    this.refusal = "";
    this.render();
  }

  end(action, { code, text, lost }) {
    this.sending = "";
    if (!lost) this.letter = null;
    if (FINAL.has(code)) this.refusal = text;
    if (!text) return;
    this.holdBack();
    if (lost && action === "answer") this.tell(text, "lost");
    else this.tell(text, code === "ask_corrected" ? "corrected" : action);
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
    goneOnWith(this, false);
    if (held) (near?.querySelector("button") ?? byId("name")).focus();
    count();
  }
}
