"use strict";

// The archive (ADR-0009): the asks that have ended, in a table and one by one, to be read, reopened and
// deleted.

/** Far under what the board takes at once: an id with its time takes at most 100 bytes. */
const MOST_AT_ONCE = 500;
/** So many titles are named in a question or a message; the rest is a number. */
const MOST_NAMED = 5;
const ABOUT = "Asks that have ended. Each one leaves the board by itself after 7 days; one that you removed, 7 days after an agent has seen that. If the agent has taken your answer on, you can reopen the ask.";

const OLDER = "given before the question changed. The board doesn't have what the option said then.";
/** What the board has now, by `endKey`: `{ key, ask, answer, gone }`. Null until it has been read. */
let latest = null;
/** The ids on the board, and whether each is open. */
let onBoard = new Map();
/** The rows the owner sees, by `endKey`. While they look, none comes in and none leaves by itself. */
let rows = new Map();
const picked = new Set();
/** The row whose ask is shown with its texts. */
let single = null;
/** A deletion of which a part got no reply: `{ asks, deleted, kept }`. The next reading of the board tells. */
let unsure = null;
/** The ask that is being reopened, until the board has been read again. */
let returning = null;

const endTime = ({ removedAt, settledAt, withdrawnAt }) => removedAt ?? settledAt ?? withdrawnAt;
/** A reopened ask that ends again is another row. A removal that an agent has seen since is the same one. */
const endKey = (ask) => `${ask.id} ${ask.createdAt} ${endTime(ask)}`;
/** The end that the board compares. None while no agent has seen a removal: until then the ask stays (ADR-0012). */
const boardEnd = ({ settledAt, withdrawnAt }) => settledAt ?? withdrawnAt;
const canDelete = (row) => !row.gone && Boolean(boardEnd(row.ask));

// ---- addresses ----

const archiveAddress = (id) => `#archive/${id}`;

/** The address says what the page shows: the open asks, one of them, `#<id>`, `#archive`, or one ask of it, `#archive/<id>`. */
function place() {
  const [archive, id] = /^#archive(?:\/(.*))?$/.exec(location.hash) ?? [];
  const [, ask] = (archive === undefined && /^#([a-z0-9][a-z0-9-]{0,63})$/.exec(location.hash)) || [];
  return { archive: archive !== undefined, id: id || null, ask: ask ?? null };
}

/**
 * The address follows the owner to an open ask, so a reload stays there and it can be copied. An ask with the id
 * `archive` has none.
 */
function nameAsk(card) {
  if (place().archive || history.state?.full) return;
  const address = card && !card.gone && card.ask.id !== "archive" ? `#${card.ask.id}` : "";
  history.replaceState({ followed: true }, "", address || location.pathname + location.search);
}

/**
 * Opens the ask that the address names. A link to one that isn't open leads into the archive, which says so if the
 * board doesn't have it. The address that only followed the owner leads nowhere then: what waits comes first.
 */
function openNamed() {
  const { ask: id } = place();
  if (id === null) return false;
  const card = [...cards.values()].find(({ ask, gone, done }) => ask.id === id && !gone && !done);
  const isFollowed = Boolean(history.state?.followed);
  // A page that is loaded again takes the focus nowhere.
  if (card && isFollowed && !started) openCard(card);
  else if (card) goToCard(card);
  else {
    history.replaceState(null, "", isFollowed ? location.pathname + location.search : archiveAddress(id));
    showPlace();
  }
  return Boolean(card);
}

/** Shows what the address names. Nothing of it stands beside the sign-in form. */
function showPlace() {
  const { archive, id } = place();
  byId("list").hidden = byId("archive-link").hidden = !signIn;
  byId("open").hidden = !signIn || archive;
  showNothing();
  byId("archive-view").hidden = !signIn || !archive;
  byId("archive-view").classList.toggle("one", id !== null);
  byId("archive-link").ariaCurrent = archive ? "page" : null;
  opened?.renderPlace();
  byId("archive-back").textContent = id === null ? "Back to the open asks" : "Back to the archive";
  byId("archive-back").href = id === null ? "#" : "#archive";
  refreshRows();
  renderArchive();
  renderSending();
  renderKeys();
}

/** The owner has gone to another address: what has ended leaves the open asks, and the keyboard goes along. */
function moved() {
  const from = single?.key;
  // It was about what stood behind it, unless its answer is on its way.
  if (!byId("question-no").disabled) closeQuestion();
  tellArchive("");
  const wasInArchive = !byId("archive-view").hidden;
  showPlace();
  const isNamed = Boolean(signIn) && started && openNamed();
  tidy();
  if (!signIn || isNamed) return;
  const { archive, id } = place();
  // Before the board has been read, a link still waits for its ask.
  if (wasInArchive && !archive && started) nameAsk(opened);
  scrollTo(0, 0);
  if (!archive) byId("archive-link").focus();
  else ((id === null && rows.get(from)?.part.title) || byId("archive-title")).focus();
}

function goTo(address) {
  history.pushState(null, "", address || location.pathname + location.search);
  moved();
}

function showTitle() {
  const name = byId("name").textContent;
  const parts = [!byId("news").hidden && "New sign-in", place().archive && signIn && "Archive", name];
  document.title = parts.filter(Boolean).join(" · ");
}

// ---- what the board says ----

function showArchive({ asks, answers }) {
  onBoard = new Map(asks.map((ask) => [ask.id, ask.status === "open"]));
  const ended = asks.filter(({ status }) => status !== "open").sort((a, b) => (endTime(a) < endTime(b) ? 1 : -1));
  latest = new Map(ended.map((ask) => {
    const key = endKey(ask);
    return [key, { key, ask, answer: Object.hasOwn(answers, ask.id) ? answers[ask.id] : null, gone: "" }];
  }));
  byId("archive-count").textContent = latest.size;
  // Nothing is shown yet of an ask whose address came before its end.
  if (arrived || (place().id !== null && !single)) refreshRows();
  else for (const row of rows.values()) Object.assign(row, latest.get(row.key) ?? { gone: whereNow(row.ask) });
  settleDoubt();
  renderArchive();
  if (returning) backToOpen();
}

/** What has become of an ask that isn't in the archive with this end any more. */
function whereNow({ id }) {
  if (!onBoard.has(id)) return "No longer on the board.";
  return onBoard.get(id) ? "Open again. It is with the open asks." : "Reopened since, and ended again.";
}

/** The owner has come to the archive, or asked for what is new. */
function refreshRows() {
  if (!latest) return;
  const { id } = place();
  const focused = document.activeElement;
  rows = new Map([...latest].map(([key, entry]) => [key, Object.assign(rows.get(key) ?? newRow(key), entry)]));
  for (const key of picked) if (!rows.has(key)) picked.delete(key);
  single = [...rows.values()].find(({ ask }) => ask.id === id) ?? null;
  byId("archive-rows").replaceChildren(...[...rows.values()].map(({ root }) => root));
  if (focused?.isConnected && focused !== document.activeElement) focused.focus();
}

/** After a sign-out nothing of it stays on the page. */
function clearArchive() {
  latest = single = null;
  onBoard = new Map();
  rows = new Map();
  picked.clear();
  byId("archive-rows").replaceChildren();
  byId("archive-count").textContent = "";
  tellArchive("");
  closeQuestion();
  renderEntry(false);
}

// ---- the table ----

function newRow(key) {
  const row = { key, gone: "", ...copyOf("row") };
  row.part.pick.addEventListener("change", () => {
    if (row.part.pick.checked) picked.add(key);
    else picked.delete(key);
    tellArchive("");
    renderArchive();
  });
  return row;
}

function renderRow(row) {
  const { root, part, ask, answer, gone } = row;
  if (!canDelete(row)) picked.delete(row.key);
  root.classList.toggle("gone", Boolean(gone));
  root.classList.toggle("picked", picked.has(row.key));
  part.pick.checked = picked.has(row.key);
  part.pick.disabled = !canDelete(row);
  part.pick.setAttribute("aria-label", `Select: ${ask.title}`);
  part.title.textContent = ask.title;
  part.title.href = archiveAddress(ask.id);
  part.from.textContent = ask.role;
  part.decision.replaceChildren(decisionOf(ask, answer));
  part.note.textContent = gone || noteOf(ask, answer);
  part.note.hidden = !part.note.textContent;
  part.when.dateTime = endTime(ask);
  part.when.textContent = dayAndTime(endTime(ask));
  showRecord(part.record, answer?.record);
  part.noRecord.hidden = Boolean(answer?.record);
}

function decisionOf(ask, answer) {
  if (ask.removedAt) return "Removed by you";
  if (!ask.settledAt) return ask.replacedBy ? "Replaced by the agent" : "Withdrawn by the agent";
  if (!answer?.choice) return answer && !answer.note ? "In the template" : "In your own words";
  return isOlder(answer, ask) ? ANSWERED_BEFORE : chosenText(ask, answer.choice);
}

function noteOf({ removedAt, settledAt, withdrawReason }, answer) {
  if (removedAt) return settledAt ? "" : "No agent has seen this yet. Until one does, it stays here.";
  if (!settledAt) return withdrawReason ?? "";
  return [answer?.words && inSight(answer.words), answer?.note].filter(Boolean).join("\n");
}

function renderArchive() {
  const { archive, id } = place();
  showTitle();
  if (!archive || !signIn) return;
  const one = id !== null;
  for (const row of rows.values()) renderRow(row);
  const more = [...(latest?.keys() ?? [])].filter((key) => !rows.has(key)).length;
  byId("archive-more").hidden = one || !more;
  byId("archive-more").textContent = `Show ${more} more`;
  byId("archive-table").hidden = one || !rows.size;
  byId("archive-empty").hidden = !latest || Boolean(one ? single : rows.size || more);
  byId("archive-empty").textContent = one ? notHere(id) : "Nothing here. An ask comes here once it has ended.";
  byId("archive-actions").hidden = one ? !single : !rows.size;
  renderAll();
  renderEntry(one);
  renderActions(one);
}

function renderAll() {
  const all = byId("archive-all");
  const able = [...rows.values()].filter(canDelete).length;
  all.disabled = !able;
  all.checked = able > 0 && picked.size === able;
  all.indeterminate = picked.size > 0 && !all.checked;
}

// ---- one ask with its texts ----

function notHere(id) {
  return onBoard.get(id)
    ? "This ask is open. It is with the open asks."
    : "This ask is not on the board. It was deleted, or it left by itself after it had ended.";
}

function renderEntry(one) {
  const shown = one ? single : null;
  const title = shown?.ask.title ?? (one && latest ? "Not in the archive" : "Archive");
  if (byId("archive-title").textContent !== title) byId("archive-title").textContent = title;
  byId("archive-about").hidden = one && !shown;
  byId("archive-about").textContent = shown
    ? `From ${shown.ask.role}, asked ${ago(shown.ask.createdAt)}. Ended: ${dayAndTime(endTime(shown.ask))}.`
    : ABOUT;
  const entry = byId("archive-entry");
  const drawn = shown ? JSON.stringify([shown.ask, shown.answer, refLinks]) : "";
  // Drawn once: a new reading of the board must not stop a sound or a video.
  if (entry.drawn === drawn) return;
  entry.drawn = drawn;
  entry.stage?.stop();
  entry.gallery?.stop();
  entry.stage = entry.gallery = null;
  const { root, part } = shown ? entryOf(shown) : {};
  entry.replaceChildren(...(root ? [root] : []));
  if (!shown) return;
  const owner = { marks: () => marksIn(shown) };
  if (shown.ask.template) entry.stage = new Stage(part.stage, shown.ask, owner);
  if (hasShown(shown.ask)) entry.gallery = new Stage(part.gallery, shown.ask, owner, true);
}

/** What the template showed as marked. After a correction an option may stand for something else. */
function marksIn({ ask, answer }) {
  const extra = extraOf(answer ?? {});
  const choice = isOlder(answer, ask) || labelOf(ask, answer?.choice) === null ? null : answer.choice;
  return { choice, words: extra?.words ?? "", data: extra?.data ?? null, askVersion: answer?.askVersion ?? ask.version };
}

function entryOf({ ask, answer }) {
  const { root, part } = copyOf("entry");
  part.ending.textContent = endingOf(ask);
  part.reason.hidden = !ask.withdrawReason;
  part.reasonText.textContent = ask.withdrawReason ?? "";
  part.decision.hidden = !ask.settledAt || !answer;
  const older = isOlder(answer, ask);
  part.decisionText.replaceChildren(older && answer.choice ? OLDER : decisionOf(ask, answer));
  showRecord(part.record, answer?.record);
  showTexts(part, ask, "entry");
  for (const input of part.options.querySelectorAll("input")) {
    input.checked = !older && input.value === answer?.choice;
    input.disabled = true;
  }
  part.note.hidden = !answer?.note;
  part.noteText.textContent = answer?.note ?? "";
  const extra = extraOf(answer ?? {});
  part.extra.hidden = !extra;
  part.extraWhat.replaceChildren(...(extra ? extraView(extra) : []));
  return { root, part };
}

// ---- reopening and deleting ----

/** What the buttons act on. */
function chosen() {
  if (place().id !== null) return single ? [single] : [];
  return [...rows.values()].filter(({ key }) => picked.has(key));
}

function renderActions(one) {
  const asks = chosen();
  const why = whyNotReopen(asks);
  byId("archive-reopen").disabled = Boolean(why);
  byId("archive-delete").disabled = !asks.length || !asks.every(canDelete);
  const count = one ? 0 : asks.length;
  byId("archive-delete").textContent = one ? "Delete" : `Delete selected${count ? ` (${count})` : ""}`;
  const text = `${count ? `${count} selected. ` : ""}${why}`.trim();
  // Written only when it changes: a screen reader would say it again.
  if (byId("archive-state").textContent !== text) byId("archive-state").textContent = text;
  byId("archive-state").hidden = byId("archive-actions").hidden || (one && !text);
}

/** Why "Reopen" is off, or nothing. */
function whyNotReopen([row, another]) {
  if (!row) return "Select the asks to delete, or one to reopen.";
  if (another) return "Only one ask at a time can be reopened.";
  if (row.gone) return row.gone;
  const { removedAt, settledAt } = row.ask;
  if (removedAt && !settledAt) return "You have removed this ask, and no agent has seen that yet. Until one does, it stays here.";
  if (settledAt && !removedAt) return "";
  return `${endingOf(row.ask).slice(0, -1)}, so it can't be reopened.`;
}

/** The titles of some asks, as texts of agents. */
function named(asks) {
  const shown = asks.slice(0, MOST_NAMED).flatMap(({ title }, at) => [at ? ", " : "", quoted(title)]);
  return asks.length > MOST_NAMED ? [...shown, ` and ${asks.length - MOST_NAMED} more`] : shown;
}

/** The line above the table. What it says, or still waits for, holds until the owner goes on. */
function tellArchive(...parts) {
  byId("archive-said").replaceChildren(...parts);
  unsure = returning = null;
}

/** For what the owner has to read, if they have gone to the open asks while a change was on its way. */
function backToArchive() {
  if (!place().archive) goTo("#archive");
}

function askToReopen() {
  const [{ key, ask }] = chosen();
  tellArchive("");
  askFirst({
    title: "Reopen this ask?",
    items: [ask.title],
    text: "Your answer then no longer counts, and the agent waits for a new one. What it has done with this answer already isn't undone, and it may be working on it now.",
    yes: "Reopen",
    busy: "Reopening…",
  }, async () => {
    const path = `asks/${encodeURIComponent(ask.id)}/reopen`;
    const { text, lost } = await change(path, { endedAt: boardEnd(ask) }, isDone, "It was not reopened.");
    // The sign-in has ended meanwhile, and the form says so.
    if (!signIn) return null;
    return () => {
      if (text) backToArchive();
      tellArchive(text ?? "");
      if (!text || lost) returning = { key, id: ask.id, lost };
      readAgain();
    };
  });
}

/** Once the board shows it as open, it is there to be answered. */
function backToOpen() {
  const { key, id, lost } = returning;
  returning = null;
  const card = [...cards.values()].find(({ ask, closed, gone }) => ask.id === id && !closed && !gone);
  if (card) {
    if (place().archive) goTo("");
    card.returned();
    return;
  }
  backToArchive();
  if (latest.has(key)) tellArchive("It was not reopened. Try again.");
  else if (!onBoard.has(id)) tellArchive(REFUSALS.not_found[0]);
  else tellArchive(lost ? REFUSALS.end_moved[0] : "It was reopened, and has ended again since.");
}

function askToDelete() {
  const asks = chosen().map(({ key, ask }) => ({ key, id: ask.id, title: ask.title, endedAt: boardEnd(ask) }));
  const several = asks.length > 1;
  const [leave, them] = several ? ["Their texts, your answers and their files leave", "them"] : ["Its text, your answer and its files leave", "it"];
  const rest = asks.length > MOST_NAMED ? `And ${asks.length - MOST_NAMED} more. ` : "";
  tellArchive("");
  askFirst({
    title: several ? `Delete these ${asks.length} asks for good?` : "Delete this ask for good?",
    items: asks.slice(0, MOST_NAMED).map(({ title }) => title),
    text: `${rest}${leave} the board now. This can't be undone. The board's own backups keep ${them} for up to 8 more days as a rule. What the agent wrote down elsewhere stays.`,
    yes: several ? `Delete ${asks.length}` : "Delete",
    busy: "Deleting…",
    danger: true,
  }, () => deleteAll(asks));
}

/** Gives back what is left to do once the question is closed. */
async function deleteAll(asks) {
  const [deleted, kept] = [[], []];
  let failed = null;
  for (let from = 0; from < asks.length && !failed; from += MOST_AT_ONCE) {
    const part = asks.slice(from, from + MOST_AT_ONCE);
    const body = { asks: Object.fromEntries(part.map(({ id, endedAt }) => [id, endedAt])) };
    const taken = ({ status, data }) => status === 200 && Array.isArray(data?.kept) && data.kept;
    const notDeleted = deleted.length ? "Not all were deleted." : "Nothing was deleted.";
    const { saved, ...rest } = await change("asks/delete", body, taken, notDeleted);
    if (saved) for (const ask of part) (saved.includes(ask.id) ? kept : deleted).push(ask);
    else failed = rest;
  }
  if (!signIn) return null;
  for (const { key } of deleted) {
    rows.get(key)?.root.remove();
    for (const known of [rows, latest, picked]) known?.delete(key);
  }
  return () => {
    // Its address names nothing any more.
    if (single && deleted.some(({ key }) => key === single.key)) history.replaceState(null, "", "#archive");
    if (failed || kept.length) backToArchive();
    showPlace();
    tellDeleted(deleted, kept, failed?.text ?? "");
    if (failed?.lost) unsure = { asks: asks.filter((ask) => !deleted.includes(ask) && !kept.includes(ask)), deleted, kept };
    byId(place().archive ? "archive-title" : "archive-link").focus();
    readAgain();
  };
}

function tellDeleted(deleted, kept, ...rest) {
  const parts = [];
  if (deleted.length) parts.push(deleted.length === 1 ? "1 ask deleted. " : `${deleted.length} asks deleted. `);
  if (kept.length) parts.push("Not deleted, because reopened since: ", ...named(kept), ". ");
  tellArchive(...parts, ...rest);
}

/** The board has been read since, so it is known now what a deletion without a reply did. */
function settleDoubt() {
  if (!unsure) return;
  const { asks, deleted, kept } = unsure;
  const stayed = asks.filter(({ key }) => latest.has(key));
  const reopened = asks.filter(({ key, id }) => !latest.has(key) && onBoard.has(id));
  const gone = asks.filter(({ id }) => !onBoard.has(id));
  tellDeleted([...deleted, ...gone], [...kept, ...reopened], ...(stayed.length ? ["Not deleted: ", ...named(stayed), ". Try again."] : []));
}

// ---- its controls ----

byId("archive-all").addEventListener("change", ({ target }) => {
  picked.clear();
  if (target.checked) for (const row of rows.values()) if (canDelete(row)) picked.add(row.key);
  tellArchive("");
  renderArchive();
});
byId("archive-more").addEventListener("click", () => {
  refreshRows();
  renderArchive();
  byId("archive-title").focus();
});
byId("archive-reopen").addEventListener("click", askToReopen);
byId("archive-delete").addEventListener("click", askToDelete);
// Loaded again in the full window of a picture, which is gone with the old document.
if (history.state?.full) history.replaceState({ followed: true }, "");
// The door's own listener comes first and takes a device's code out of the address.
window.addEventListener("hashchange", moved);
