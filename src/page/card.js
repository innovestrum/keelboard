"use strict";

// One ask: its card, the files it shows and the text the owner hasn't sent.

/** An address comes from an ask, so only a stored file's ever becomes `src` or `href`. */
const FILE_URL = /^\/_blob\/[0-9a-f]{32}$/;
/** A change to what a draft holds, the ask in it included, takes the next number: older ones are then left alone. */
const DRAFTS = "keelboard.drafts.1";
const REPLACED = "The agent has replaced this ask with a newer one.";
const WITHDRAWN = "The agent has withdrawn this ask.";
/** `settle` says no more than this: what the agent does with the answer, the board never hears. */
const TAKEN_ON = "The agent has taken your answer on, and that locks it. To change it, reopen the ask. The board doesn't hear when the work is done.";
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

// ---- one ask ----

const same = (a, b) => a.choice === b.choice && a.note.trim() === b.note.trim();

class Card {
  static count = 0;

  constructor(ask) {
    this.key = keyOf(ask);
    this.draft = drafts.get(this.key) ?? null;
    this.answer = null;
    /** The ask is no longer on the board; the card stays for the text the owner hasn't sent. */
    this.gone = false;
    /** The board's refusal, when it was one of `FINAL`. */
    this.refusal = "";
    /** The write that is on its way: "answer", "remove", "reopen" or none. */
    this.sending = "";
    /**
     * What the line under the form is about: a write, "late" for a text that wasn't sent, "lost" for a write
     * without a reply, "undone" once the board has shown that it did nothing, or something else.
     */
    this.told = "";
    /** Whether an agent of its role listens: "yes", "no", "unknown", or "" before the board has said it. */
    this.heard = "";
    /** The owner has just sent an answer and hasn't been told yet who listens. */
    this.untold = false;
    /** The owner has just reopened it, and the page hasn't read the board since. */
    this.returning = false;
    /** What the owner is asked before something that isn't undone. */
    this.question = null;
    this.armed = false;
    this.root = byId("card").content.firstElementChild.cloneNode(true);
    this.part = {};
    for (const node of this.root.querySelectorAll("[data-part]")) this.part[node.dataset.part] = node;
    this.name = `ask-${++Card.count}`;
    this.nameParts();
    this.listen();
    this.show(ask, null, "");
  }

  /** Ids are the page's own count, never the ask's text. */
  nameParts() {
    const { head, body, question, options, note, noteLabel, problem, hint, send, confirm } = this.part;
    for (const [part, node] of Object.entries({ body, question, note, problem, hint, confirm })) node.id = `${this.name}-${part}`;
    head.setAttribute("aria-controls", body.id);
    options.setAttribute("aria-labelledby", question.id);
    options.setAttribute("aria-describedby", problem.id);
    noteLabel.htmlFor = note.id;
    note.setAttribute("aria-describedby", problem.id);
    send.setAttribute("aria-describedby", hint.id);
  }

  listen() {
    const { head, options, clear, note, send, later, dismiss, remove, reopen } = this.part;
    head.addEventListener("click", () => this.toggle(!this.expanded));
    options.addEventListener("change", () => this.edited());
    note.addEventListener("input", () => this.edited());
    clear.addEventListener("click", () => {
      this.fill({ choice: null, note: note.value });
      this.edited();
      options.querySelector("input")?.focus();
    });
    send.addEventListener("click", () => this.send(this.form().choice));
    later.addEventListener("click", () => this.send("later"));
    dismiss.addEventListener("click", () => this.dismiss());
    reopen.addEventListener("click", () => this.askToReopen());
    this.part.delete.addEventListener("click", () => this.askToDelete());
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

  /** The end the owner sees, for the board to compare. */
  get endedAt() {
    return this.ask.settledAt ?? this.ask.withdrawnAt;
  }

  get isFolded() {
    return this.root.parentElement === byId("fold-list");
  }

  /** It has ended, and nothing in it still has to be seen. */
  get canFold() {
    return this.closed && !this.gone && !this.stranded && !this.refusal && !this.sending && !this.question;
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

  setDraft(form) {
    this.draft = form && !same(form, this.saved) ? form : null;
    keepDraft(this.key, this.draft && { ask: this.ask, ...form });
  }

  edited() {
    this.setDraft(this.form());
    this.refusal = "";
    this.tell("");
    this.arm(false);
    this.render();
  }

  /** The board's latest word on this ask. The owner's unsent text wins over it. */
  show(ask, answer, heard) {
    const text = JSON.stringify(ask);
    const wasClosed = this.ask ? this.closed : false;
    const endedAt = this.ask && this.endedAt;
    const answered = answer?.at !== this.answer?.at;
    this.ask = ask;
    this.answer = answer;
    this.heard = heard;
    const moved = this.endedAt !== endedAt;
    if (moved) {
      // Both were about another end, or none.
      this.question?.close();
      if (this.told === "undone") this.tell("");
    }
    // It was about the lock, and that is off.
    if (wasClosed && !this.closed && ["late", "answer", "reopen"].includes(this.told)) {
      this.refusal = "";
      this.tell("");
    }
    if (this.told === "lost") this.tell(this.closed && !moved ? "It was not done. Try again." : "", "undone");
    if (!this.closed && this.isFolded) list.append(this.root);
    if (text !== this.shown) {
      this.shown = text;
      this.renderAsk();
    }
    this.fill(this.closed ? this.saved : (this.draft ?? this.saved));
    // Saved after all, though its reply was lost.
    if (answered && (!this.draft || same(this.draft, this.saved))) {
      this.setDraft(null);
      if (this.told === "answer") this.tell("");
    }
    if (this.closed && !wasClosed) this.freeze();
    this.render();
    if (this.untold && heard) announce(this.fate());
    if (heard) this.untold = false;
    if (this.returning) this.returned();
  }

  /** It stays where it is and as open as it is: the owner may be reading it. */
  freeze() {
    this.arm(false);
    if (this.stranded) {
      const [happened, next = ""] = this.ask.settledAt
        ? ["The agent has taken your earlier answer on.", "To send it, reopen the ask."]
        : [this.ask.replacedBy ? REPLACED : WITHDRAWN];
      this.tell(this.refusal || `${happened} Your text was not sent. ${next}`.trim(), "late");
      return;
    }
    this.setDraft(null);
    if (!this.refusal) this.tell("");
  }

  /** The ask left the board. True while the card has something the owner must still see. */
  leave(replaced) {
    this.question?.close();
    this.gone = true;
    if (!this.stranded && !this.refusal) return false;
    // It is no longer one of those that can be deleted.
    if (this.isFolded) list.append(this.root);
    if (!this.refusal) {
      const [happened] = replaced ? REFUSALS.stale : REFUSALS.not_found;
      this.tell(`${happened} Your text was not sent.`);
    }
    this.toggle(true);
    this.render();
    return true;
  }

  renderAsk() {
    const { title, question, context, files, project, options } = this.part;
    title.textContent = this.ask.title;
    question.textContent = this.ask.question;
    for (const name of ["why", "blocks"]) {
      this.part[name].hidden = !this.ask[name];
      this.part[name].querySelector("bdi").textContent = this.ask[name] ?? "";
    }
    context.replaceChildren(...(this.ask.context ?? []).map((text) => el("p", { textContent: text })));
    files.replaceChildren(...(this.ask.files ?? []).map(fileView));
    project.hidden = !this.ask.hasProject;
    options.hidden = !this.ask.options?.length;
    options.replaceChildren(...(this.ask.options ?? []).map((option) => this.optionView(option)));
  }

  optionView({ key, label, detail }) {
    const name = el("span", { className: "label" }, quoted(label));
    if (key === this.ask.recommended) {
      name.append(" ", el("span", { className: "tag success", textContent: "Recommended" }));
    }
    const text = el("span", {}, name);
    if (detail) text.append(el("span", { className: "muted", textContent: detail }));
    const input = el("input", { type: "radio", name: this.name, value: key });
    return el("label", { className: "option" }, input, text);
  }

  renderOutcome() {
    const { outcome, ending, record, recordText } = this.part;
    const { replacedBy, settledAt, withdrawReason } = this.ask;
    outcome.hidden = this.gone || !(this.closed || this.reopened);
    if (outcome.hidden) return;
    if (this.reopened) ending.textContent = "You have reopened this ask. The answer below no longer counts: send it again or give another one. What the agent has done already isn't undone.";
    else if (settledAt) ending.textContent = TAKEN_ON;
    else if (replacedBy || !withdrawReason) ending.textContent = replacedBy ? REPLACED : WITHDRAWN;
    else ending.replaceChildren(`${WITHDRAWN} Its reason: `, quoted(withdrawReason));
    const written = this.answer?.record;
    record.hidden = !written;
    // A new link on each update would take the focus from the old one.
    if (written && recordText.textContent !== (webAddress(written) ?? written)) recordText.replaceChildren(recordView(written));
  }

  render() {
    const { part, closed, gone, stranded } = this;
    const frozen = closed || gone;
    const settled = closed && Boolean(this.ask.settledAt);
    const [tone, ...words] = this.tag();
    part.tag.replaceChildren(...words);
    part.tag.className = `tag ${tone}`;
    this.renderOutcome();
    this.renderAge();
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
    part.dismiss.hidden = !gone && !stranded;
    part.reopen.hidden = !settled || gone;
    part.delete.hidden = !closed || gone || Boolean(stranded);
    part.actions.hidden = Boolean(this.question);
    part.hint.textContent = BEFORE[this.heard] ?? "";
    part.hint.hidden = frozen || this.answered || this.postponed;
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
    const { settledAt, withdrawnAt, replacedBy } = this.ask;
    if (this.gone) return "";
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
    if (this.ask.withdrawnAt) return ["", this.ask.replacedBy ? "Replaced" : "Withdrawn"];
    if (!this.answer) return ["", this.closed ? "Ended" : "Waiting"];
    const { choice } = this.answer;
    if (this.reopened) return ["warning", "Reopened"];
    if (choice === "later") return ["warning", "Later"];
    const tone = this.closed ? "" : "success";
    if (!choice) return [tone, "Answered in your own words"];
    // The agent may have taken the option out of the ask since.
    const chosen = this.ask.options?.find(({ key }) => key === choice);
    return [tone, "Answered: ", quoted(chosen?.label ?? choice)];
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
    if (this.sending) return;
    const form = this.form();
    this.arm(false);
    if (choice === null && !form.note.trim()) {
      this.tell("Choose an option or write an answer.");
      return;
    }
    const { createdAt } = this.ask;
    const taken = ({ status, data }) => status === 200 && data?.for === createdAt && data;
    const body = { choice, note: form.note, for: createdAt };
    const lost = "Not sent. Your text is kept. Try again.";
    const { saved } = await this.write("answer", body, taken, "Your answer was not saved.", lost);
    if (saved) this.accepted(saved, form);
    this.render();
    count();
    readAgain();
  }

  accepted(answer, sent) {
    this.answer = answer;
    // The board is read again now, and that says who listens.
    this.heard = "";
    this.untold = this.answered;
    announce("Answer saved.");
    // The owner may have gone on typing while the answer was on its way.
    const edited = !same(this.form(), sent);
    this.setDraft(edited ? this.form() : null);
    if (edited) return;
    // Hiding the pressed button leaves the focus nowhere, unless the owner has moved on to another ask.
    const moved = !this.root.contains(document.activeElement) && document.activeElement !== document.body;
    this.fill(this.saved);
    this.toggle(false);
    goOn();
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

  askToReopen() {
    this.confirm({
      title: "Reopen this ask?",
      text: "Your answer then no longer counts, and the agent waits for a new one. What it has done with this answer already isn't undone, and it may be working on it now.",
      yes: "Reopen",
    }, () => this.reopen());
  }

  async reopen() {
    const { saved, lost } = await this.write("reopen", { endedAt: this.endedAt }, isDone, "It was not reopened.");
    this.returning = Boolean(saved || lost);
    // Without a reply it may have to say why it is still here.
    if (saved) arrived = true;
    readAgain();
  }

  /** The board shows it as open. Another browser may have been faster, and have answered it since. */
  returned() {
    this.returning = false;
    if (this.closed) return;
    this.toggle(true);
    this.part.head.focus();
    announce(this.reopened ? "Ask reopened. It waits for your new answer." : "This ask was open already.");
  }

  askToDelete() {
    this.confirm({
      title: "Delete this ask for good?",
      text: `Its text, your answer and its files leave the board now. ${STAYS_IN_BACKUPS}`,
      yes: "Delete",
      danger: true,
    }, async () => {
      const { text, lost } = await deleteEnded([{ id: this.ask.id, endedAt: this.endedAt }]);
      this.tell(text, lost ? "lost" : "");
    });
  }

  confirm(words, run) {
    this.tell("");
    this.question = openQuestion(this.part.confirm, words, run, () => {
      const held = this.part.confirm.contains(document.activeElement) || document.activeElement === document.body;
      this.question = null;
      this.render();
      if (held && this.root.isConnected) this.part.head.focus();
    });
    this.render();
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
    if (result.text) this.tell(result.text, result.lost && action === "reopen" ? "lost" : action);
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
    goOn();
  }

  /** Takes the card off the page; a focus it held goes to the nearest one left. */
  discard() {
    const near = nearest(this.root);
    // A button that was pressed is disabled until its reply is there, and then nothing has the focus.
    const held = this.root.contains(document.activeElement) || Boolean(this.question);
    keepDraft(this.key, null);
    cards.delete(this.key);
    this.root.remove();
    this.question?.close();
    showEnded();
    if (held) focusOn(near);
    count();
  }
}

const isDone = ({ status }) => status === 204;

/**
 * The address in an agent's `record`, if the whole of it is one a click may open: `https`, no user name that
 * looks like another host, and not this board, which acts on some links to itself.
 */
function webAddress(text) {
  if (/\s/.test(text) || !URL.canParse(text)) return null;
  const { protocol, username, password, origin, href } = new URL(text);
  return protocol === "https:" && !username && !password && origin !== location.origin ? href : null;
}

/** A link shows the address that it opens, whole and as the browser reads it. */
function recordView(text) {
  const href = webAddress(text);
  return href ? el("a", { href, target: "_blank", rel: "noopener noreferrer", textContent: href }) : quoted(text);
}

/** Shown in place by its kind; a kind this page doesn't know becomes a download. */
function fileView({ name, url, kind }) {
  if (kind === "missing" || !FILE_URL.test(url)) {
    return el("p", { className: "muted" }, "File no longer on the board: ", quoted(name));
  }
  const download = el("a", { className: "file", href: url, download: name }, "Download: ", quoted(name));
  const players = {
    picture: () => ["Picture from the agent: ", el("img", { src: url, alt: name })],
    sound: () => ["Sound from the agent: ", el("audio", { src: url, controls: true, preload: "metadata" }), download],
    video: () => ["Video from the agent: ", el("video", { src: url, controls: true, preload: "metadata" }), download],
  };
  if (!Object.hasOwn(players, kind)) return el("p", {}, download);
  const [caption, ...shown] = players[kind]();
  return el("figure", {}, el("figcaption", { className: "muted" }, caption, quoted(name)), ...shown);
}
