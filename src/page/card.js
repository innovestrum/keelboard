"use strict";

// One ask: its card, the files it shows and the text the owner hasn't sent.

/** An address comes from an ask, so only a stored file's ever becomes `src` or `href`. */
const FILE_URL = /^\/_blob\/[0-9a-f]{32}$/;
/** A change to what a draft holds, the ask in it included, takes the next number: older ones are then left alone. */
const DRAFTS = "keelboard.drafts.1";
const REPLACED = "The agent has replaced this ask with a newer one.";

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
    /** The write that is on its way: "answer", "remove" or none. */
    this.sending = "";
    this.armed = false;
    this.root = byId("card").content.firstElementChild.cloneNode(true);
    this.part = {};
    for (const node of this.root.querySelectorAll("[data-part]")) this.part[node.dataset.part] = node;
    this.name = `ask-${++Card.count}`;
    this.nameParts();
    this.listen();
    this.show(ask, null);
  }

  /** Ids are the page's own count, never the ask's text. */
  nameParts() {
    const { head, body, question, options, note, noteLabel, problem } = this.part;
    for (const [part, node] of Object.entries({ body, question, note, problem })) node.id = `${this.name}-${part}`;
    head.setAttribute("aria-controls", body.id);
    options.setAttribute("aria-labelledby", question.id);
    options.setAttribute("aria-describedby", problem.id);
    noteLabel.htmlFor = note.id;
    note.setAttribute("aria-describedby", problem.id);
  }

  listen() {
    const { head, options, clear, note, send, later, dismiss, remove } = this.part;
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

  get waiting() {
    return !this.gone && !this.closed && !this.answer;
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
  show(ask, answer) {
    const text = JSON.stringify(ask);
    const wasClosed = this.ask ? this.closed : false;
    const answered = answer?.at !== this.answer?.at;
    this.ask = ask;
    this.answer = answer;
    if (text !== this.shown) {
      this.shown = text;
      this.renderAsk();
    }
    this.fill(this.closed ? this.saved : (this.draft ?? this.saved));
    // Saved after all, though its reply was lost.
    if (answered && (!this.draft || same(this.draft, this.saved))) {
      this.setDraft(null);
      this.tell("");
    }
    if (this.closed && !wasClosed) this.freeze();
    this.render();
  }

  freeze() {
    if (this.stranded) {
      const happened = this.ask.replacedBy ? REPLACED : REFUSALS.closed[0];
      this.tell(this.refusal || `${happened} Your text was not sent.`);
      return;
    }
    this.setDraft(null);
    if (this.refusal) return;
    this.tell("");
    this.toggle(false);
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

  renderAsk() {
    const { title, question, frozen, context, files, project, options } = this.part;
    title.textContent = this.ask.title;
    question.textContent = this.ask.question;
    frozen.textContent = this.ask.replacedBy ? REPLACED : "Closed by the agent. The answer can't be changed.";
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

  render() {
    const { part, closed, gone, stranded } = this;
    const frozen = closed || gone;
    const [tone, ...words] = this.tag();
    part.tag.replaceChildren(...words);
    part.tag.className = `tag ${tone}`;
    part.frozen.hidden = !closed || gone;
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
    part.remove.hidden = frozen;
    part.remove.textContent = this.removeText();
    part.remove.classList.toggle("armed", this.armed);
  }

  renderAge() {
    this.part.meta.textContent = `From ${this.ask.role}, ${ago(this.ask.createdAt)}`;
  }

  /** Its colour, then what it says. */
  tag() {
    if (this.gone) return ["", "Off the board"];
    if (this.closed) return ["", "Closed"];
    if (!this.answer) return ["", "Waiting"];
    const { choice } = this.answer;
    if (choice === "later") return ["warning", "Later"];
    if (!choice) return ["success", "Answered in your own words"];
    // The agent may have taken the option out of the ask since.
    const chosen = this.ask.options?.find(({ key }) => key === choice);
    return ["success", "Answered: ", quoted(chosen?.label ?? choice)];
  }

  /** "Later" is stored as an answer, but to the owner it isn't one. */
  get answered() {
    return Boolean(this.answer) && this.answer.choice !== "later";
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
  tell(text) {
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
    const { saved } = await this.write("answer", { choice, note: form.note }, "Your answer was not saved.");
    if (saved) this.accepted(saved, form);
    this.render();
    count();
    readAgain();
  }

  accepted(answer, sent) {
    this.answer = answer;
    announce("Answer saved.");
    // The owner may have gone on typing while the answer was on its way.
    const edited = !same(this.form(), sent);
    this.setDraft(edited ? this.form() : null);
    if (edited) return;
    // Hiding the pressed button leaves the focus nowhere, unless the owner has moved on to another ask.
    const moved = !this.root.contains(document.activeElement) && document.activeElement !== document.body;
    this.fill(this.saved);
    this.toggle(false);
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
    const { saved, code } = await this.write("remove", {}, "Nothing was removed.");
    this.arm(false);
    if (saved || code === "not_found") {
      this.discard();
      announce("Ask removed.");
    }
    this.render();
    readAgain();
  }

  async write(action, fields, notSaved) {
    this.sending = action;
    this.tell("");
    this.refusal = "";
    this.render();
    const result = await write(this.ask, action, fields, notSaved);
    this.sending = "";
    if (FINAL.has(result.code)) this.refusal = result.text;
    if (result.text) this.tell(result.text);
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
