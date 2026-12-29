"use strict";

// One ask: its row in the list, its columns with the question and the answer, and the text the owner hasn't
// sent.

/** A change to what a draft holds that this page can't read takes the next number: older ones are then left alone. */
const DRAFTS = "keelboard.drafts.1";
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

/**
 * What is chosen is one text here: the key of an option or, where the ask takes several, the keys of all of them, each
 * one letter. Then "" is "None of these", and null is no word yet, as with "later".
 */
const chosenIn = (answer) => answer?.choices?.join("") ?? (answer?.choice === "later" ? null : (answer?.choice ?? null));
const sentChoice = ({ several }, choice) => (several && choice !== null ? { choice: null, choices: [...choice] } : { choice });
/** Whether the option `key` is chosen, or with "" none of them. */
const isChosen = ({ several }, key, choice) => (several && key && choice ? choice.includes(key) : key === choice);
/** After a press on `key`: that one is on or off, in the order of the ask, and "None of these" stands alone. */
function toggled({ options }, choice, key) {
  if (key === "") return choice === "" ? null : "";
  const isOn = (one) => (choice ?? "").includes(one) !== (one === key);
  return options.map((option) => option.key).filter(isOn).join("") || null;
}

/**
 * An answer that says no more than that the owner doesn't understand the question, with their note behind the
 * sentence. One from a program is shown as it came.
 */
const isRequest = (answer) => Boolean(answer) && !isDirect(answer) && chosenIn(answer) === null && answer.note.startsWith(t("explain.words"));

/** What is left of it in the ask as it stands. */
function stillThere({ options = [], several }, choice) {
  const left = options.filter(({ key }) => isChosen({ several }, key, choice)).map(({ key }) => key).join("");
  return several && choice === "" ? "" : left || null;
}

/** What it says, or null once the ask doesn't have all of it. */
function labelOf({ options, several }, choice) {
  const label = (one) => options?.find(({ key }) => key === one)?.label ?? null;
  if (!several || choice === null || choice === undefined) return label(choice);
  if (choice === "") return t("options.noneOfThese");
  const labels = [...choice].map(label);
  return labels.includes(null) ? null : labels.join(", ");
}

/** All of it was made for the ask as it stands. The option's text of now is what the owner chose. */
const madeNow = (ask, { choice }) => ({ choice: ask.version, label: labelOf(ask, choice), note: ask.version, extra: ask.version });

/**
 * The same for a draft that a page from before versions left: it holds the ask as it was. TODO(#96): goes when
 * the number in `DRAFTS` goes up.
 */
function madeThen({ ask, choice }, now) {
  const same = JSON.stringify(ask) === JSON.stringify({ ...now, version: undefined });
  return { ...madeNow(ask, { choice }), ...(same && { choice: now.version, note: now.version }) };
}

// ---- one ask ----

const same = (a, b) => a.choice === b.choice && a.note.trim() === b.note.trim() && sameExtra(a.extra ?? null, b.extra ?? null);
const isBlank = ({ choice, note, extra }) => choice === null && !note.trim() && !extra;

const severalLine = (now, then) => (now === null ? (then ? "changed.severalThenGone" : "changed.severalGone") : then && then !== now ? "changed.severalThen" : "changed.several");

/** One old option: what it says now and, where that is known and another text, what it said then. */
function optionLine(now, then, several) {
  const name = several ? severalLine(now, then) : now === null ? (then ? "changed.optionThenGone" : "changed.optionGone") : !then ? "changed.optionNow" : then === now ? "changed.option" : "changed.optionThen";
  return tParts(name, { now: quoted(now ?? ""), then: quoted(then ?? "") });
}

/** The ask whose button asks once more before it removes. Its row may move meanwhile: the next press counts for this ask or for none. */
let asking = null;
window.addEventListener("pointerdown", ({ target }) => {
  if (!asking?.part.remove.contains(target)) asking?.arm(false);
}, true);
window.addEventListener("keydown", ({ key }) => {
  if (key === "Escape") asking?.arm(false);
}, true);
// The press was in the frame of a template, or in another window.
window.addEventListener("blur", () => asking?.arm(false));

class Card {
  static count = 0;

  constructor(ask) {
    this.key = keyOf(ask);
    this.draft = drafts.get(this.key) ?? null;
    /** For which version each part was made, and what the option said; null: as the answer says. */
    this.at = this.draft && (this.draft.at ?? madeThen(this.draft, ask));
    /** What the button in `by` took away, "all", "back" or "words", until the owner goes on. */
    this.undo = null;
    this.answer = null;
    /** The ask is no longer on the board; the card stays for the text the owner hasn't sent. */
    this.gone = false;
    /** The board's refusal, when it was one of `FINAL`. */
    this.refusal = "";
    /** The part of the list in which its row stands. */
    this.placedIn = "";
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
    /** The template at work, while the card is open. */
    this.stage = null;
    /** The same for the files of the ask. */
    this.gallery = null;
    /** The last one that was: how high it was, and whether all options could be chosen in it. */
    this.before = null;
    /** It has come since the owner is here, and they haven't opened it. */
    this.isNew = false;
    /** The button with the mark of its project, once the board has several. */
    this.mark = null;
    /** The owner has the whole list in sight, and it stays until the card is folded. */
    this.unfolded = false;
    const { root, part } = copyOf("card");
    const row = copyOf("item");
    /** `item` is its row in the list, and `root` the two columns, which show while it is the open one. */
    Object.assign(this, { root, item: row.root, part: { ...part, ...row.part } });
    this.name = `ask-${++Card.count}`;
    this.nameParts();
    this.listen();
    this.show(ask, null, "");
  }

  /** Ids are the page's own count, never the ask's text. */
  nameParts() {
    const { heading, answer, question, options, note, noteLabel, problem, hint, next } = this.part;
    for (const [part, node] of Object.entries({ heading, question, note, problem, hint })) node.id = `${this.name}-${part}`;
    this.root.setAttribute("aria-labelledby", heading.id);
    answer.setAttribute("aria-labelledby", question.id);
    options.setAttribute("aria-labelledby", question.id);
    options.setAttribute("aria-describedby", problem.id);
    noteLabel.htmlFor = note.id;
    note.setAttribute("aria-describedby", `${problem.id} ${hint.id}`);
    next.setAttribute("aria-describedby", hint.id);
  }

  listen() {
    const { head, options, clear, note, again, next, back, later, explain, dismiss, remove, keep, removeAll, undo } = this.part;
    const { extraBack, extraDrop, extraRemove, extraUndo, showAll } = this.part;
    head.addEventListener("click", () => goToCard(this));
    options.addEventListener("change", ({ target }) => {
      this.unfolded = true;
      this.pick(this.ask.several ? toggled(this.ask, this.held.choice, target.value) : target.value);
    });
    showAll.addEventListener("click", () => {
      this.unfold();
      (options.querySelector("input:checked") ?? options.querySelector("input")).focus();
    });
    note.addEventListener("input", () => this.type(note.value));
    keep.addEventListener("click", () => this.keep());
    removeAll.addEventListener("click", () => this.removeAll());
    undo.addEventListener("click", () => this.bringBack());
    clear.addEventListener("click", () => {
      this.pick(null);
      (options.hidden ? showAll : options.querySelector("input"))?.focus();
    });
    extraBack.addEventListener("click", () => {
      this.pick(this.held.extra.wordsFor);
      this.focusOn();
    });
    for (const button of [extraDrop, extraRemove]) button.addEventListener("click", () => this.dropExtra());
    extraUndo.addEventListener("click", () => this.bringBack());
    again.addEventListener("click", () => this.useAgain());
    next.addEventListener("click", () => this.next());
    back.addEventListener("click", () => {
      this.turnBack();
      // It was off for a moment, and that takes the focus.
      back.focus();
    });
    // The second click of a double click meets the next ask, which the owner hasn't read.
    later.addEventListener("click", (event) => {
      if (event.detail <= 1) this.postpone();
    });
    explain.addEventListener("click", (event) => {
      if (event.detail <= 1) this.sendBack();
    });
    dismiss.addEventListener("click", () => this.dismiss());
    // The second click of a double click must not confirm what the first one asked.
    remove.addEventListener("click", (event) => {
      if (event.detail <= 1) this.remove();
    });
    // Of an ask that isn't open it takes no focus, or Enter would press it later, when the owner is back at the open one.
    remove.addEventListener("mousedown", (event) => {
      if (remove.tabIndex === 0) return;
      event.preventDefault();
      // From in there the page wouldn't hear of Escape.
      if (!document.activeElement.matches(".stage .frame")) return;
      const title = place().archive ? byId("archive-title") : opened.part.heading;
      title.focus({ preventScroll: true });
    });
    // Held down, a key presses a button again and again.
    remove.addEventListener("keydown", (event) => {
      if (event.repeat && event.key !== "Tab") event.preventDefault();
    });
  }

  /** It is the one that is open. */
  get expanded() {
    return !this.root.hidden;
  }

  holds(node) {
    return this.root.contains(node) || this.item.contains(node);
  }

  /** Something of the owner's in it hasn't got to the board, so nothing hides it. */
  get isUnsent() {
    return Boolean(this.sending || this.refusal || (this.draft && !isBlank(this.draft)));
  }

  /** Where it stands in the list. */
  get group() {
    if (!isInView(this)) return "others";
    if (this.closed || this.gone) return (holdsEnded && this.placedIn) || "ended";
    if (this.postponed) return "later";
    return this.waiting ? "waiting" : "sent";
  }

  get closed() {
    return this.ask.status !== "open";
  }

  /** It has ended or left the board, and nothing in it still has to be seen. */
  get done() {
    return (this.closed || this.gone) && !this.stranded && !this.refusal && !this.sending;
  }

  /** The owner took the lock off: the old answer shows, and doesn't count. */
  get reopened() {
    return !this.closed && Boolean(this.answer?.reopened);
  }

  /**
   * The answer as far as the owner has given it here. After a reopening nothing marks what an agent relayed, or a
   * "later" of a program, so neither may stand there as their own words. Nor may what an agent quotes with a "later".
   */
  get own() {
    if (this.isPutOffForThem) return null;
    if (!this.takenBackRelay) return this.answer;
    const { later = null } = this.answer;
    return isDirect(later) ? null : later;
  }

  /** They have put it off elsewhere, says an agent. */
  get isPutOffForThem() {
    return this.postponed && isRelayed(this.answer);
  }

  get takenBackRelay() {
    return this.reopened && isRelayed(this.answer);
  }

  /**
   * There is still something for them to do in it: to answer, to send, to check, or what didn't go. What they have put
   * off can wait, also when its text changes meanwhile.
   */
  get needsOwner() {
    if (this.done) return false;
    const isOpen = this.waiting || (!this.postponed && this.old.length > 0);
    return isOpen || this.isUnsent || this.told !== "" || this.isByProgram;
  }

  /** For an answer, also where the agent has changed the question since: what was answered was another one. */
  get waiting() {
    return !this.gone && !this.closed && !this.postponed && (!this.answered || isOlder(this.answer, this.ask));
  }

  get postponed() {
    return !this.gone && !this.closed && this.answer?.choice === "later";
  }

  /**
   * What the form holds when the owner has changed nothing. The sentence of a question that was sent back isn't in
   * it: with whatever the owner answers then an agent would still read that the question wasn't clear.
   */
  get saved() {
    const { note: whole = "", wordsFor = null } = this.own ?? {};
    const note = !this.closed && isRequest(this.own) ? whole.slice(t("explain.words").length).trimStart() : whole;
    const choice = this.own?.choice === "later" ? wordsFor : chosenIn(this.own);
    return { choice, note, extra: extraOf(this.own ?? {}) };
  }

  /** What stands in the form, also an option that the ask no longer has. */
  get held() {
    const { choice, note, extra = null } = this.draft ?? this.saved;
    return { choice, note, extra };
  }

  /** For which version each part of `held` was made. An answer from before `askVersion` existed can't tell. */
  get made() {
    const { version } = this.ask;
    const answered = isOlder(this.own, this.ask) ? this.own.askVersion : version;
    return this.at ?? { choice: answered, label: null, note: answered, extra: answered };
  }

  /** The parts of `held` that were made for another text than the ask has now: they don't go out unchecked. */
  get old() {
    if (this.closed || this.gone) return [];
    const { held, made } = this;
    const filled = { choice: held.choice !== null, note: Boolean(held.note.trim()), extra: Boolean(held.extra) };
    return ["choice", "note", "extra"].filter((part) => filled[part] && made[part] !== this.ask.version);
  }

  /** Why what the template added can't go: "long", or "other" if it was made for another option. */
  get blocked() {
    const { choice, extra } = this.held;
    if (!this.draft || !extra || this.closed || this.gone) return "";
    if (overIn(extra)) return "long";
    return !this.ask.several && extra.wordsFor !== null && extra.wordsFor !== choice ? "other" : "";
  }

  /** Something is chosen or written, and it isn't what the agent has already: it goes with the one button. */
  get prepared() {
    if (!this.draft || this.closed || this.gone || this.sending) return false;
    return !isBlank(this.draft) && !this.old.length && !this.blocked;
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
    const { choice, note, extra } = this.held;
    const label = choice === null ? "" : (this.made.label ?? labelOf(this.ask, choice) ?? "");
    const added = extra && inSight(extra.words || JSON.stringify(extra.data));
    return [label, added, note.trim()].filter(Boolean).join("\n");
  }

  form() {
    const chosen = [...this.part.options.querySelectorAll("input:checked")].map(({ value }) => value);
    const choice = chosen.length ? chosen.join("") : null;
    return { choice, note: this.part.note.value, extra: this.held.extra };
  }

  fill({ choice, note }) {
    for (const input of this.part.options.querySelectorAll("input")) input.checked = isChosen(this.ask, input.value, choice);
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
    const { held, made, ask, old } = this;
    // Boxes marked for an older text may still be among them, and the owner has to check these first.
    // One that was marked, or turned off, since this text came is for it. After another correction all are old again.
    const were = made.markedAt === ask.version ? made.marked : (held.choice ?? "");
    const marked = [...were].filter((key) => choice?.includes(key)).join("");
    const at = ask.several && old.includes("choice") && marked ? { ...made, marked, markedAt: ask.version } : madeNow(ask, { choice });
    // Chosen on a reopened ask it is an answer, also if it is the old one, for as long as it is chosen.
    const again = this.draft?.again === true || (this.reopened && choice !== null && "chosen");
    this.edited({ ...held, choice }, { ...at, note: made.note, extra: made.extra }, again);
  }

  /** The same, by one of the card's own buttons. */
  pick(choice) {
    this.fill({ ...this.held, choice });
    this.choose(choice);
  }

  /**
   * The owner has marked something in the template. What it adds to marks for an older text stays as old as
   * they are. Unless the browser vouches for the press, it waits for the button.
   */
  take({ choice, extra }, isSure) {
    if (this.closed || this.gone) return;
    const { held, made, ask, old } = this;
    const next = { ...held, ...(choice !== undefined && { choice }), ...(extra !== undefined && { extra }) };
    const at = {
      ...made,
      ...(choice !== undefined && { choice: ask.version, label: labelOf(ask, choice) }),
      ...(extra !== undefined && !old.includes("extra") && { extra: ask.version }),
    };
    const again = this.draft?.again === true || (this.reopened && !isBlank(next) && "chosen");
    this.edited(next, at, again);
    if (!isSure) this.holdBack();
    this.fill(this.held);
  }

  /** What the template shows as marked. */
  marks() {
    const { ask, held, made } = this;
    const { choice, extra } = held;
    return {
      choice: ask.several || this.chosenLabel() === null ? null : choice,
      words: extra?.words ?? "",
      data: extra?.data ?? null,
      askVersion: extra ? made.extra : ask.version,
    };
  }

  /** The same in words, for the page's own line in the full window. */
  chosenLabel() {
    return this.isOverruled ? null : labelOf(this.ask, this.held.choice);
  }

  /** The words and the data of the template go, together. */
  dropExtra() {
    const undo = { ...this.draft, ...this.held, at: this.made, by: "words" };
    this.edited({ ...this.held, extra: null }, this.made, this.draft?.again);
    this.undo = undo;
    this.render();
    this.part.extraUndo.focus();
    announce(t("extra.removed"));
  }

  /** Writing on doesn't mean that the owner has seen a change: it may have come in the middle of a word. */
  type(note) {
    const { held, made, ask } = this;
    this.edited({ ...held, note }, { ...made, note: held.note.trim() ? made.note : ask.version }, this.draft?.again);
  }

  /** The owner has checked it: from now on it is for the ask as it stands. */
  keep() {
    const { held, ask } = this;
    const kept = { ...held, choice: stillThere(ask, held.choice) };
    this.edited(kept, madeNow(ask, kept), true);
    this.focusOn();
    this.tell(t("changed.kept"));
    announce(t("changed.kept"));
  }

  /** What the board has already is what the owner wants to send: after a reopening, or a "later" with a note. */
  useAgain() {
    const { held, ask } = this;
    this.edited(held, madeNow(ask, held), true);
    this.focusOn();
  }

  removeAll() {
    const undo = { ...this.draft, ...this.held, at: this.made, by: "all" };
    const nothing = { choice: null, note: "", extra: null };
    this.edited(nothing, madeNow(this.ask, nothing));
    this.fill(nothing);
    this.undo = undo;
    this.render();
    this.part.undo.focus();
  }

  /** Back to what the agent has, or to nothing. The same button then brings it back. */
  takeBack() {
    const undo = { ...this.draft, at: this.at, by: "back" };
    this.edited(null, null);
    this.fill(this.held);
    this.undo = undo;
    this.render();
    announce(t("answer.takenBack"));
  }

  /** One button for both. */
  turnBack() {
    if (this.isTakenBack) this.bringBack();
    else this.takeBack();
  }

  get canTurnBack() {
    return !this.closed && !this.gone && !this.old.length && Boolean(this.draft || this.isTakenBack);
  }

  /** What the owner has just taken back can still be brought back. */
  get isTakenBack() {
    return this.undo?.by === "back";
  }

  bringBack() {
    const { choice, note, extra = null, at, again, over, waits, by } = this.undo;
    this.edited({ choice, note, extra }, at, again);
    // Nobody has looked at it anew: what kept it from going by itself still does.
    if (this.draft && over !== undefined) {
      Object.assign(this.draft, { over, waits });
      this.storeDraft();
      count();
    }
    this.fill(this.held);
    this.render();
    if (by === "words") this.part.extraRemove.focus();
    if (by === "all") {
      if (this.old.length) this.part.removeAll.focus();
      else this.focusOn();
    }
  }

  edited(held, at, again = false) {
    this.goOnHere();
    const was = this.prepared;
    this.setDraft(held, at, again);
    this.undo = null;
    this.refusal = "";
    this.tell("");
    this.arm(false);
    this.render();
    goneOnWith(this, true);
    count();
    if (this.prepared !== was) announce(this.prepared ? t("answer.ready") : this.blocked ? this.whyBlocked() : t("answer.unmarked"));
  }

  /** Goes on to an ask that still has nothing prepared. */
  next() {
    const next = nextAfter(this);
    if (next) goToCard(next);
  }

  /** After a button that goes with its press. "Send" would be too far: a second Enter would send everything. */
  focusOn() {
    const { next, back, heading } = this.part;
    [next, back, heading].find((node) => !node.hidden && !node.disabled).focus();
  }

  /** The board's latest word on this ask. The owner's unsent text wins over it. */
  show(ask, answer, heard) {
    const text = JSON.stringify([ask, linksOf(ask)]);
    const wasClosed = this.ask ? this.closed : false;
    const answered = answer?.at !== this.answer?.at;
    const { letter } = this;
    this.letter = null;
    // Saved after all, though its reply was lost.
    if (answered && letter && answer?.choice === letter.body.choice && chosenIn(answer) === chosenIn(letter.body) && answer.note === letter.body.note.trim() && sameExtra(extraOf(answer), extraOf(letter.body))) {
      this.accepted(answer, letter);
    }
    this.ask = ask;
    this.answer = answer;
    this.heard = heard;
    // From another device: a mark that still waits was made before it.
    if (answered) this.stage?.letGo();
    // It was about the lock, and that is off.
    if (wasClosed && !this.closed && ["late", "answer"].includes(this.told)) {
      this.refusal = "";
      this.tell("");
    }
    // The owner was asked about it as it stood.
    if (text !== this.shown || answered) this.arm(false);
    if (text !== this.shown) {
      this.shown = text;
      this.part.title.textContent = this.part.heading.textContent = ask.title;
      this.part.toArchive.href = archiveAddress(ask.id);
      showTexts(this.part, ask, this.name);
    }
    // Another project's first ask changes what is said of this one.
    this.part.from.textContent = roleIn(ask);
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
    if (this.told === "lost") this.tell(answered ? "" : t("answer.notSent"), answered ? "" : "answer");
    if (this.closed && !wasClosed) this.freeze();
    // The card says the rest beside what is old.
    if (this.told === "corrected" && this.old.length) this.tell(t("answer.notSaved"), "answer");
    this.render();
  }

  /** It stays where it is and as open as it is: the owner may be reading it. */
  freeze() {
    this.arm(false);
    restList();
    if (this.stranded) {
      const { removedAt, settledAt } = this.ask;
      const [happened, next = ""] = settledAt && !removedAt
        ? [this.lateAnswer(), t("late.answered.next")]
        : [endingOf(this.ask, this.answer)];
      this.tell(this.refusal || `${happened} ${this.lateWords} ${next}`.trim(), "late");
      this.sayUnseen();
      return;
    }
    this.setDraft(null);
    if (!this.refusal) this.tell("");
  }

  /** What the agent has gone by, while the owner had something unsent. */
  lateAnswer() {
    if (isRelayed(this.answer)) return t("late.relayed", this.answer.via);
    return saidInChat(this.ask, this.answer) ? endingOf(this.ask, this.answer) : t("late.answered");
  }

  get lateWords() {
    const { note, extra } = this.draft;
    return t(note.trim() || extra?.words ? "late.text" : extra ? "late.answer" : "late.choice");
  }

  /**
   * The ask left the board. True if the card has something the owner must still see, or while they look at it:
   * another ask in its place would come under their hand. Its row leaves like that of any other that has ended.
   */
  leave(replaced) {
    this.gone = true;
    const isNeeded = Boolean(this.stranded || this.refusal || this.expanded);
    if (!this.refusal) {
      const [happened] = refused(replaced ? "stale" : "not_found");
      this.tell(`${happened} ${this.stranded && this.lateWords}`.trim());
      if (isNeeded) this.sayUnseen();
    }
    this.render();
    restList();
    return isNeeded;
  }

  /** A screen reader says the line under the form only while that is on the screen. */
  sayUnseen() {
    if (!this.expanded) announce(`${this.ask.title}: ${this.part.problem.textContent}`);
  }

  /** What was made for an older text of the ask, and the ways out. */
  renderOld() {
    const { corrected, correctedText, oldParts, keep, undone } = this.part;
    const { old, held, made, ask } = this;
    undone.hidden = this.undo?.by !== "all" || this.closed || this.gone;
    corrected.hidden = !old.length;
    if (corrected.hidden) return;
    const label = labelOf(ask, held.choice);
    const lost = old.includes("choice") && label === null;
    const isLeft = stillThere(ask, held.choice) !== null;
    keep.hidden = lost && !isLeft && !held.note.trim() && !held.extra;
    keep.textContent = t(!lost ? "changed.keep" : held.extra || isLeft ? "changed.keepRest" : "changed.keepNote");
    const names = { note: [t("changed.note")], extra: [t("changed.extra")] };
    const lines = old.map((part) => names[part] ?? optionLine(label, made.label, ask.several));
    const shown = JSON.stringify([this.answered && !this.draft, old, label, made.label]);
    // Filled anew, a screen reader would read it out at each update.
    if (oldParts.dataset.shown === shown) return;
    oldParts.dataset.shown = shown;
    correctedText.textContent = this.answered && !this.draft ? t("changed.after") : t("changed.before");
    oldParts.replaceChildren(...lines.map((line) => el("li", {}, ...line)));
  }

  /** What the template adds, all of it, and why it can't go like this, if it can't. */
  renderExtra() {
    const { extra, extraTitle, extraWhy, extraWhyText, extraBack, extraWhat, extraRemove, extraGone } = this.part;
    const { held, blocked, draft, ask } = this;
    const frozen = this.closed || this.gone;
    extraGone.hidden = this.undo?.by !== "words" || frozen;
    extra.hidden = !held.extra || this.gone || Boolean(this.stranded);
    if (extra.hidden) return;
    extra.classList.toggle("wrong", Boolean(blocked));
    extraWhy.hidden = !blocked;
    const why = blocked ? this.whyBlocked() : "";
    if (extraWhyText.textContent !== why) extraWhyText.textContent = why;
    const { wordsFor } = held.extra;
    const back = blocked === "other" ? labelOf(ask, wordsFor) : null;
    extraBack.hidden = back === null;
    extraBack.replaceChildren(...tParts("extra.back", { option: quoted(back ?? "") }));
    if (draft) extraTitle.textContent = blocked || this.old.length ? t("extra.adds") : t("extra.goes");
    else extraTitle.textContent = this.answered || this.closed ? t("extra.went") : t("extra.kept");
    // Beside the button that says the same in words.
    extraRemove.hidden = frozen || Boolean(blocked);
    const shown = JSON.stringify([held.extra.words, held.extra.data]);
    // Filled anew, the data would fold while the owner reads it.
    if (extraWhat.shown === shown) return;
    extraWhat.shown = shown;
    extraWhat.replaceChildren(...extraView(held.extra));
  }

  /**
   * The page's own list, or one line of it with what is chosen, when all of it can be chosen in the template.
   * The line is the page's too: no template can draw or hide it.
   */
  foldOptions() {
    const { options, chosen, chosenTexts, showAll } = this.part;
    const all = this.ask.options ?? [];
    const covered = Boolean(this.stage?.coversAll) && !this.ask.proposes && !this.closed && !this.gone;
    // Then the owner needs all of it. Under their hand it doesn't fold again by itself.
    if (covered && (this.old.length || this.blocked || options.contains(document.activeElement))) this.unfolded = true;
    const folds = covered && !this.unfolded;
    options.hidden = !all.length || folds || this.isOverruled;
    chosen.hidden = !folds;
    if (!folds) return;
    const { choice } = this.held;
    chosen.classList.toggle("some", choice !== null);
    showAll.textContent = t("options.show", { n: all.length });
    // Each of them takes its room, so that the line is as high with any.
    const texts = [{ key: null, label: t("options.none") }, ...all];
    chosenTexts.replaceChildren(...texts.map(({ key, label }) => {
      const text = el("span", {}, ...(key === null ? [label] : [el("span", { className: "unseen", textContent: t("options.chosen", { option: "" }) }), quoted(label)]));
      text.classList.toggle("on", key === choice);
      return text;
    }));
  }

  unfold() {
    this.unfolded = true;
    this.render();
  }

  /** Brings it into sight, or the line that stands for all of them, and gives its button. */
  showOption(choice) {
    const { options, chosen } = this.part;
    const button = [...options.querySelectorAll("input")].find(({ value }) => value === choice);
    (options.hidden ? chosen : button.closest(".option")).scrollIntoView({ block: "nearest" });
    return button;
  }

  whyBlocked() {
    const { choice, extra } = this.held;
    if (this.blocked === "long") return t("extra.tooLong", { why: overIn(extra) });
    const [tied, chosen] = [labelOf(this.ask, extra.wordsFor), labelOf(this.ask, choice)];
    return t(`extra.other${tied === null ? "Gone" : ""}${chosen === null ? "None" : ""}`, { tied, chosen });
  }

  /** It runs only while the card is open: `marks` is all that it has to find again. */
  setStage() {
    const { ask, stage } = this;
    const runs = Boolean(ask.template) && this.expanded && !this.gone;
    if (stage && (!runs || stage.ask.version !== ask.version)) {
      stage.stop();
      this.before = stage;
      this.stage = null;
    }
    this.part.stage.hidden = !runs;
    if (!runs) return;
    const shown = ask.proposes ? exampleOf(ask) : ask;
    if (!this.stage) {
      this.stage = new Stage(this.part.stage, shown, ask.proposes ? ownerOfExample(ask) : {
        marks: () => this.marks(),
        chosen: () => this.chosenLabel(),
        take: (parts, isSure) => this.take(parts, isSure),
        hasChanged: () => inPlace(() => this.render()),
        isTakenBack: () => this.isTakenBack,
      });
      // As it was the last time, until the new one says: what stands below then moves less.
      if (this.stage.turn) Object.assign(this.stage, { height: this.before?.height, coversAll: Boolean(this.before?.coversAll) });
    }
    this.stage.ask = shown;
    this.stage.sync();
  }

  /** Our gallery shows them, and nothing can be marked in it. */
  setGallery() {
    const { ask, gallery } = this;
    const runs = hasShown(ask) && this.expanded && !this.gone;
    if (gallery && (!runs || gallery.ask.version !== ask.version)) {
      gallery.stop();
      this.gallery = null;
    }
    this.part.gallery.hidden = !runs;
    if (!runs) return;
    const marks = () => ({ ...this.marks(), words: "", data: null });
    this.gallery ??= new Stage(this.part.gallery, ask, { marks, chosen: () => this.chosenLabel(), isTakenBack: () => this.isTakenBack }, true);
    this.gallery.ask = ask;
    this.gallery.sync();
  }

  renderOutcome() {
    const { outcome, ending, record, toArchive } = this.part;
    outcome.hidden = this.gone || !(this.closed || this.reopened);
    if (outcome.hidden) return;
    if (this.takenBackRelay) ending.replaceChildren(...tParts("answer.reopenedRelayed", { role: this.answer.via.role, said: this.relayedText() }));
    else ending.textContent = this.reopened ? t("answer.reopened") : endingOf(this.ask, this.answer);
    showRecord(record, recordOf(this.ask, this.answer));
    toArchive.hidden = !this.closed;
  }

  /** What the agent had put here, to be read only. */
  relayedText() {
    const { note } = this.answer;
    const choice = chosenIn(this.answer);
    const option = choice !== null && (isOlder(this.answer, this.ask) ? quoted(choice) : chosenText(this.ask, choice));
    return [option, option && note && ", ", note && quoted(t("archive.quoted", { note }))].filter(Boolean);
  }

  render() {
    const { part, closed, gone, stranded } = this;
    const frozen = closed || gone;
    const [tone, ...words] = this.tag();
    part.tag.replaceChildren(...words);
    part.tag.className = `tag ${tone}`;
    this.renderOutcome();
    this.renderOld();
    this.renderExtra();
    this.renderAge();
    this.renderPlace();
    this.setStage();
    this.setGallery();
    this.foldOptions();
    const unchecked = this.old.length > 0;
    const { draft } = this;
    for (const input of part.options.querySelectorAll("input")) input.disabled = frozen;
    part.form.hidden = gone;
    // On an ask without a note or an earlier answer "Take back" does the same.
    const more = this.held.note.trim() || this.saved.choice !== null;
    part.clear.hidden = frozen || this.form().choice === null || !more;
    part.note.readOnly = frozen;
    part.note.hidden = part.noteLabel.hidden = frozen && (!this.saved.note || this.isOverruled);
    const isQuote = closed && isRelayed(this.answer);
    const isOnlyWords = !frozen && !this.ask.options?.length && !this.held.extra;
    part.noteLabel.firstElementChild.textContent = isQuote ? t("archive.quote", this.answer.via) : t(isOnlyWords ? "answer.write" : "answer.note");
    part.problem.hidden = frozen && !part.problem.textContent;
    part.unsent.textContent = stranded;
    part.unsent.hidden = !stranded;
    part.later.hidden = part.explain.hidden = frozen;
    // Not `disabled`: that would throw the keyboard out of it.
    part.explain.ariaDisabled = String(this.isSentBack);
    part.explainWord.textContent = t(this.isSentBack ? "explain.asked" : "explain.do");
    part.explain.title = t(this.isSentBack ? "explain.asked.how" : "explain.do.how");
    part.again.hidden = frozen || Boolean(draft) || unchecked || isBlank(this.saved) || !(this.reopened || this.postponed || this.isByProgram);
    part.again.textContent = t(this.reopened && !this.takenBackRelay ? "answer.again" : "answer.mine");
    part.next.classList.toggle("go", this.prepared);
    part.back.hidden = frozen;
    part.back.disabled = !this.canTurnBack;
    part.back.textContent = t(this.isTakenBack ? "answer.putBack" : "answer.back");
    part.dismiss.hidden = !frozen;
    const emptied = Boolean(draft) && isBlank(draft) && this.answered;
    part.hint.textContent = (unchecked && t("answer.unchecked")) || (this.blocked && t("answer.blocked")) || (emptied && t("answer.empty")) || "";
    if (!part.hint.textContent && this.heard) part.hint.replaceChildren(...withCommands(this.wakeText("before") || t(`heard.before.${this.heard}`)));
    part.hint.dataset.heard = unchecked || this.blocked || emptied ? "" : { asleep: "yes", cannot: "no" }[this.ask.wake?.state] ?? this.heard;
    part.hint.hidden = frozen || (!unchecked && !emptied && !this.blocked && (this.answered || this.postponed));
    // A screen reader reads it with the note, also while it is hidden.
    if (part.hint.hidden) part.hint.textContent = "";
    this.renderRemove();
  }

  /** Which row of the list is the one on the screen. In the archive none is. */
  renderPlace() {
    const isOpen = this.expanded && !place().archive;
    this.part.head.ariaCurrent = isOpen ? "true" : null;
    // By keyboard one ask can be removed, the open one.
    this.part.remove.tabIndex = isOpen ? 0 : -1;
  }

  /** The button in its row. It asks in its own place, and opens nothing. */
  renderRemove() {
    const { remove, removeWord } = this.part;
    remove.hidden = this.closed || this.gone;
    if (remove.hidden && this.armed) asking = null;
    const { armed } = this;
    const words = t(!armed ? "answer.remove" : this.answered ? "answer.removeAnswered" : "answer.removeUnanswered");
    removeWord.textContent = armed ? words : "";
    remove.title = armed ? "" : words;
    remove.ariaLabel = `${words} ${this.ask.title}`;
    remove.classList.toggle("armed", armed);
  }

  renderAge() {
    this.renderMeta();
    const fate = this.fate();
    this.part.fate.replaceChildren(...withCommands(fate));
    this.part.fate.hidden = !fate;
    this.part.fate.classList.toggle("crossed", this.crossed || this.isByProgram);
  }

  /** Whose it is and how old. With several projects first the project, so that no answer goes to the wrong one. */
  renderMeta() {
    const { part, ask } = this;
    const age = ago(ask.createdAt);
    if (!isShared) {
      nameSession(part.meta, ask, roleIn(ask), null, (role, ago) => tParts("ask.from", { role, ago }), age);
      return;
    }
    const key = projectOf(ask);
    const name = projectName(key);
    nameSession(part.meta, ask, roleIn(ask), [name, lettersOf(key)], (who, ago) => {
      const project = el("bdi", { className: "project", textContent: name });
      return [chip(key), ...tParts("ask.fromProject", { project }), ...[...who, ago].flatMap((one) => [" · ", one])];
    }, age);
  }

  /** The mark of its project in the row, and the name for a screen reader. Both show beside the asks of others only. */
  renderMark(isLong) {
    const key = projectOf(this.ask);
    this.mark ??= this.newMark();
    if (!this.mark.isConnected) this.part.head.after(this.mark);
    const { mark } = this;
    const name = projectName(key);
    const [letters, full] = paint(mark, key).children;
    letters.textContent = lettersOf(key);
    full.firstElementChild.textContent = name;
    mark.classList.toggle("long", isLong(name));
    mark.ariaLabel = t("project.toIt", { name });
    this.part.whose.textContent = t("ask.fromProject", { project: name });
  }

  newMark() {
    const mark = byId("at-ask").content.firstElementChild.cloneNode(true);
    mark.addEventListener("click", () => goProject(projectOf(this.ask)));
    return mark;
  }

  /** What has become of it, in a line at the end of the answer. No more than the board knows. */
  fate() {
    const { removedAt, settledAt, withdrawnAt, replacedBy } = this.ask;
    if (this.gone) return "";
    if (removedAt) return t("fate.removed", { ago: ago(removedAt) });
    if (settledAt && isRelayed(this.answer)) return t("fate.relayed", { ...this.answer.via, ago: ago(settledAt) });
    if (this.closed && saidInChat(this.ask, this.answer)) return t("fate.inChat", { ago: ago(settledAt ?? withdrawnAt) });
    if (this.closed && settledAt) return t("fate.settled", { ago: ago(settledAt) });
    if (this.closed) return t(replacedBy ? "fate.replaced" : "fate.withdrawn", { ago: ago(withdrawnAt) });
    if (this.crossed) return t("fate.crossed");
    if (this.reopened) return t(this.prepared ? "fate.reopenedReady" : "fate.reopened");
    if (this.isPutOffForThem) {
      const { at, note, via } = this.answer;
      const said = [note && t("archive.quoted", { note }), via.link && inSight(via.link)].filter(Boolean);
      return `${t("fate.relayed", { ...via, ago: ago(at) })}: ${said.join(" · ")}`;
    }
    if (this.isByProgram) return t(this.postponed ? "fate.directLater" : "fate.direct", { ago: ago(this.answer.at) });
    if (!this.answered) return "";
    if (this.prepared) return t("fate.unsent");
    const { fetchedAt } = this.answer;
    // Another agent may have taken what its own session didn't wake for.
    const isTaken = fetchedAt && this.ask.wake?.state === "cannot";
    const wake = this.heard && !isTaken && this.wakeText("after");
    if (wake) return wake;
    if (fetchedAt) return t("fate.fetched", { ago: ago(fetchedAt) });
    return this.heard ? t(`heard.after.${this.heard}`) : t("fate.sent");
  }

  /** Of the session that has asked and is closed: whether the answer wakes it, or what has come of that. */
  wakeText(when) {
    const { wake } = this.ask;
    if (!wake) return "";
    const { state, why, session } = wake;
    if (when === "before" && !["asleep", "cannot"].includes(state)) return "";
    // The board says that an answer will, and there is one.
    const now = when === "after" && state === "asleep" ? "waking" : state;
    return t(`wake.${when}.${now}`, { id: session.slice(0, 8), why: why && t(`wake.why.${why}`, { session }) });
  }

  /** Its colour, then what it says. */
  tag() {
    if (this.stranded) return ["warning", t("tag.notSent")];
    if (this.gone) return ["", t("tag.off")];
    if (this.ask.removedAt) return ["", t("tag.removed")];
    if (saidInChat(this.ask) || this.isOverruled) return ["", t("archive.inChat")];
    if (this.ask.withdrawnAt) return ["", t(this.ask.replacedBy ? "tag.replaced" : "tag.withdrawn")];
    if (this.sending === "answer") return ["ready", t("tag.sending")];
    // The reason stands in the ask.
    if (this.told === "remove" && !this.closed && !this.expanded) return ["warning", t("tag.notRemoved")];
    if (this.crossed) return ["warning", t("tag.crossed")];
    if (this.prepared) return this.readyTag();
    if (this.draft && this.old.length && !this.postponed) return ["warning", t("tag.check")];
    if (this.blocked) return ["warning", t(this.blocked === "long" ? "tag.long" : "tag.check")];
    if (!this.answer && this.isNew && !this.closed) return ["ready", t("tag.new")];
    if (!this.answer) return this.closed ? ["", t("tag.ended")] : ["waiting", t("tag.waiting")];
    if (this.reopened) return ["warning", t("tag.reopened")];
    if (this.isByProgram) return ["warning", t(this.postponed ? "tag.directLater" : "tag.direct")];
    if (this.answer.choice === "later") return ["warning later", t("tag.later")];
    const choice = chosenIn(this.answer);
    const tone = this.closed ? "" : "success";
    if (choice === null) return [tone, t(this.answer.note ? "tag.answeredWords" : "tag.answeredTemplate")];
    if (isOlder(this.answer, this.ask)) return [this.closed ? "" : "warning", t("tag.answeredBefore")];
    return [tone, ...tParts("tag.answered", { option: chosenText(this.ask, choice) })];
  }

  /** Open, the ask shows the choice itself. */
  readyTag() {
    const { choice, note } = this.draft;
    if (this.expanded) return ["ready", t("tag.ready")];
    return choice === null ? ["ready", t(note.trim() ? "tag.readyWords" : "tag.readyTemplate")] : ["ready", ...tParts("tag.readyOption", { option: chosenText(this.ask, choice) })];
  }

  /** The agent has gone by another answer, from the chat: then the one here isn't shown as chosen. */
  get isOverruled() {
    return this.closed && Boolean(notCounted(this.ask, this.answer));
  }

  /** "Later" is stored as an answer, but to the owner it isn't one. */
  get answered() {
    return Boolean(this.answer) && this.answer.choice !== "later" && !this.reopened;
  }

  /** The agent has it already that the question isn't clear as it stands, and the owner has added nothing since. */
  get isSentBack() {
    const hasMore = this.prepared || (this.held.note.trim() !== this.saved.note.trim() && !this.old.includes("note"));
    return this.answered && !hasMore && isRequest(this.answer) && !isOlder(this.answer, this.ask);
  }

  /** What counts now was given without the page, and the owner can still change it. */
  get isByProgram() {
    return isDirect(this.answer) && !this.reopened && !this.prepared && !this.closed && !this.gone;
  }

  /** The line under the form; an empty one clears it. */
  tell(text, about = "") {
    this.told = about;
    this.part.problem.textContent = text;
  }

  /** Only `openCard` calls it, so that one is open at a time. */
  toggle(open) {
    this.root.hidden = !open;
    if (!open) {
      this.arm(false);
      if (this.told === "remove" && !this.refusal) this.tell("");
      this.unfolded = false;
    }
    this.render();
  }

  /** For a screen reader, which is at the open ask. */
  named(text) {
    return this.expanded ? text : `${this.ask.title}: ${text}`;
  }

  get armed() {
    return asking === this;
  }

  arm(armed) {
    if (this.armed === armed) return;
    const before = asking;
    asking = armed ? this : null;
    before?.renderRemove();
    this.renderRemove();
    announce(armed ? this.named(t("answer.removeAgain")) : "");
  }

  /** What the button takes along, and from now on it is on its way. */
  leaveWith() {
    const { createdAt, version } = this.ask;
    const form = this.form();
    this.arm(false);
    this.begin("answer");
    const { choice, note, extra } = form;
    const body = { ...sentChoice(this.ask, choice), note, for: createdAt, askVersion: version, ...sentAs(extra, this.ask) };
    this.letter = { form, body, stays: false };
    return { card: this, ...this.letter };
  }

  /** The board's word on what `leaveWith` gave. */
  arrive({ saved, ...refused }) {
    const { letter } = this;
    this.end("answer", refused);
    if (saved) this.accepted(saved, letter);
    this.render();
  }

  /** There is nothing in it for an agent to start on. */
  postpone() {
    return this.sendAtOnce("later", "", t("answer.putOff"));
  }

  /** The owner doesn't understand the question. The answer in words that says so waits for no other. */
  async sendBack() {
    if (!this.isSentBack) await this.sendAtOnce(null, t("explain.words"), t("explain.asked.how"));
  }

  /** By itself, and not with what is prepared. `words` go before the note, and `said` is for a screen reader. */
  async sendAtOnce(choice, words, said) {
    if (this.sending) return;
    this.arm(false);
    const { old } = this;
    const form = this.form();
    const { createdAt, version } = this.ask;
    const taken = ({ status, data }) => status === 200 && data?.for === createdAt && data;
    // What is old stays here, for when the owner comes back to it.
    const own = old.includes("note") ? "" : form.note;
    const note = [words, own].filter(Boolean).join("\n\n");
    // Neither does what the board wouldn't take: with "later" it takes the words for any option of the ask.
    const { extra } = form;
    const hasPlace = extra && (this.ask.several || extra.wordsFor === null || (choice === "later" && labelOf(this.ask, extra.wordsFor) !== null));
    const fits = hasPlace && !old.includes("extra") && !overIn(extra);
    const body = { choice, note, for: createdAt, askVersion: version, ...sentAs(fits ? extra : null, this.ask) };
    const letter = (this.letter = { form, body, stays: old.length > 0 || Boolean(extra && !fits), unmarks: choice === null });
    const { saved } = await this.write("answer", body, taken, t("answer.notSaved"));
    if (saved) announce(said);
    const went = saved && !this.accepted(saved, letter);
    this.render();
    count();
    if (went) {
      const next = nextAfter(this);
      if (next && this.expanded && !focusElsewhere([this])) goToCard(next);
      // It may have been the last one.
      else if (!next && this.expanded && !focusElsewhere([this])) goToEnd([this]);
      tidy();
    }
    readAgain();
  }

  /**
   * The board has it. True if the owner has gone on writing meanwhile. `unmarks`: an option that stayed chosen
   * would go with the next sending, in place of what has just gone.
   */
  accepted(answer, { form, stays, unmarks = false }) {
    const { made } = this;
    const held = unmarks && stillThere(this.ask, this.held.choice) === form.choice ? { ...this.held, choice: null } : this.held;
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
    if (!edited || unmarks) this.fill(this.held);
    return edited;
  }

  async remove() {
    if (this.sending) return;
    if (!this.armed) {
      this.arm(true);
      return;
    }
    const body = { for: this.ask.createdAt };
    const { saved, code, text } = await this.write("remove", body, isDone, t("answer.notRemoved"), t("answer.removeLost"));
    this.arm(false);
    if (saved || code === "not_found") {
      this.discard(true);
      announce(t("answer.removed"));
    } else if (!this.expanded) announce(this.named(text));
    this.render();
    readAgain();
  }

  /** The owner has reopened it in the archive. Another browser may have been faster, and have answered it. */
  returned() {
    goToCard(this);
    announce(t(this.reopened ? "answer.reopenedNow" : "answer.openAlready"));
  }

  async write(action, body, taken, notSaved, lost) {
    this.begin(action);
    const path = `asks/${encodeURIComponent(this.ask.id)}/${action}`;
    const result = await change(path, body, taken, notSaved, lost);
    this.end(action, result);
    return result;
  }

  /** The owner does something in it: the page no longer waits to lead away from here. */
  goOnHere() {
    if (over === this) over = null;
  }

  begin(action) {
    this.goOnHere();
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

  /** The owner has seen how it ended, and what the card was kept for. A closed ask itself stays on the board. */
  dismiss() {
    this.setDraft(null);
    this.refusal = "";
    this.tell("");
    this.render();
    this.part.heading.focus();
    this.goOnHere();
    if (this.done) this.discard(true);
    tidy();
  }

  /**
   * Takes the card off the page. If it was the open one, another opens in its place, and gets a focus it held.
   * `byOwner`: they are done with it, and the page isn't only tidying up.
   */
  discard(byOwner = false) {
    const near = nextAfter(this) ?? nearest(this);
    const held = this.holds(document.activeElement);
    this.stage?.stop();
    this.gallery?.stop();
    keepDraft(this.key, null);
    cards.delete(this.key);
    this.root.remove();
    this.item.remove();
    goneOnWith(this, false);
    if (opened === this) {
      playsNext = byOwner;
      openCard(near);
    }
    // An ask that has just come gets its row with this.
    count();
    const isShown = near === opened && !place().archive;
    if (held) (near?.part[isShown ? "heading" : "head"] ?? byId(byId("nothing").hidden ? "name" : "nothing")).focus();
  }
}
