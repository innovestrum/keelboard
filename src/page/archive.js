"use strict";

// The archive (ADR-0009): the asks that have ended, in a table and one by one, to be read, reopened and
// deleted.

/** Far under what the board takes at once: an id with its time takes at most 100 bytes. */
const MOST_AT_ONCE = 500;
/** So many titles are named in a question or a message; the rest is a number. */
const MOST_NAMED = 5;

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

/**
 * The address says what the page shows: the open asks, one of them, `#<id>`, `#archive`, that of one project,
 * `#archive/<project>:`, or one ask of it, `#archive/<id>`.
 */
function place() {
  const [archive, inIt] = /^#archive(?:\/(.*))?$/.exec(location.hash) ?? [];
  const [, project = null] = /^((?:[a-z][a-z0-9-]{0,31})?):$/.exec(inIt ?? "") ?? [];
  const id = project === null ? inIt : null;
  const [, ask] = (archive === undefined && /^#((?:[a-z][a-z0-9-]{0,31}:)?[a-z0-9][a-z0-9-]{0,63})$/.exec(location.hash)) || [];
  return { archive: archive !== undefined, id: id || null, ask: ask ?? null, project };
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
  followArchive();
  const { archive, id } = place();
  byId("list").hidden = byId("archive-link").hidden = !signIn;
  byId("open").hidden = !signIn || archive;
  showNothing();
  showLed();
  byId("archive-view").hidden = !signIn || !archive;
  byId("archive-view").classList.toggle("one", id !== null);
  byId("archive-link").ariaCurrent = archive && !isShared ? "page" : null;
  opened?.renderPlace();
  byId("archive-back").textContent = id === null ? t("archive.toOpen") : t("archive.toArchive");
  byId("archive-back").href = id === null ? "#" : archiveHome();
  refreshRows();
  renderArchive();
  renderFilter();
  arrange();
  renderSending();
  renderKeys();
}

/**
 * The owner has gone to another address: what has ended leaves the open asks, and the keyboard goes along. To one ask
 * they go by `goToCard`, which opens it.
 */
function moved(isToAsk = false) {
  const from = single?.key;
  // It was about what stood behind it, unless its answer is on its way.
  if (!byId("question-no").disabled) closeQuestion();
  tellArchive("");
  const wasInArchive = !byId("archive-view").hidden;
  showPlace();
  const isNamed = Boolean(signIn) && started && openNamed();
  if (wasInArchive && !place().archive && !isNamed && !isToAsk) leaveArchive();
  tidy();
  if (!signIn || isNamed) return;
  const { archive, id } = place();
  // Before the board has been read, a link still waits for its ask.
  if (wasInArchive && !archive && started) nameAsk(opened);
  scrollTo(0, 0);
  if (!archive) byId("archive-link").focus();
  else ((id === null && rows.get(from)?.part.title) || byId("archive-title")).focus();
}

function goTo(address, isToAsk) {
  history.pushState(null, "", address || location.pathname + location.search);
  moved(isToAsk);
}

function showTitle() {
  const name = isShared && shownProject() !== null ? projectName(shownProject()) : pageName;
  const parts = [!byId("news").hidden && t("news.short"), place().archive && signIn && t("archive.name"), name];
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
  // Nothing is shown yet of an ask whose address came before its end.
  if (arrived || (place().id !== null && !single)) refreshRows();
  else for (const row of rows.values()) Object.assign(row, latest.get(row.key) ?? { gone: whereNow(row.ask) });
  settleDoubt();
  renderArchive();
  if (returning) backToOpen();
}

/** What has become of an ask that isn't in the archive with this end any more. */
function whereNow({ id }) {
  if (!onBoard.has(id)) return t("archive.gone");
  return t(onBoard.get(id) ? "archive.openAgain" : "archive.endedAgain");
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

/** With several projects each has its own archive. */
const isInSight = ({ ask }) => !isShared || projectOf(ask) === here();

function renderRow(row) {
  const { root, part, ask, answer, gone } = row;
  if (!canDelete(row) || !isInSight(row)) picked.delete(row.key);
  root.classList.toggle("gone", Boolean(gone));
  root.classList.toggle("picked", picked.has(row.key));
  part.pick.checked = picked.has(row.key);
  part.pick.disabled = !canDelete(row);
  part.pick.setAttribute("aria-label", t("archive.select", ask));
  part.title.textContent = ask.title;
  part.title.href = archiveAddress(ask.id);
  part.from.textContent = roleIn(ask);
  root.hidden = !isInSight(row);
  part.decision.replaceChildren(decisionOf(ask, answer));
  part.note.textContent = gone || noteOf(ask, answer);
  part.note.hidden = !part.note.textContent;
  showTrace(part.trace, tracedIn(row));
  showOrigin(part.origin, tracedIn(row));
  part.when.dateTime = endTime(ask);
  part.when.textContent = dayAndTime(endTime(ask));
  showRecord(part.record, recordOf(ask, answer));
  part.noRecord.hidden = Boolean(recordOf(ask, answer));
}

function decisionOf(ask, answer) {
  if (ask.removedAt) return t("archive.removed");
  if ((!ask.settledAt && saidInChat(ask)) || notCounted(ask, answer)) return t("archive.inChat");
  if (!ask.settledAt) return t(ask.replacedBy ? "archive.replaced" : "archive.withdrawn");
  if (chosenIn(answer) === null) return t(answer && !answer.note ? "archive.inTemplate" : "archive.ownWords");
  return isOlder(answer, ask) ? t("tag.answeredBefore") : chosenText(ask, chosenIn(answer));
}

/** The answer whose trace shows: where a decision of the owner's stands. */
const tracedIn = ({ ask, answer }) => (ask.settledAt && !ask.removedAt ? answer : null);

function noteOf(ask, answer) {
  const { removedAt, settledAt, withdrawReason } = ask;
  if (removedAt) return settledAt ? "" : t("archive.unseen");
  if (!settledAt) return saidInChat(ask) || (withdrawReason ?? "");
  if (notCounted(ask, answer)) return endingOf(ask, answer);
  const inChat = saidInChat(ask, answer) && endingOf(ask, answer);
  // In quotation marks: the owner hasn't typed it here.
  const note = answer?.note && isRelayed(answer) ? t("archive.quoted", answer) : answer?.note;
  return [answer?.words && inSight(answer.words), note, inChat].filter(Boolean).join("\n");
}

function renderArchive() {
  const { archive, id } = place();
  showTitle();
  if (latest && !isShared) byId("archive-count").textContent = latest.size;
  if (!archive || !signIn) return;
  const one = id !== null;
  for (const row of rows.values()) renderRow(row);
  const shown = [...rows.values()].filter(isInSight).length;
  const more = [...(latest?.values() ?? [])].filter((row) => !rows.has(row.key) && isInSight(row)).length;
  byId("archive-more").hidden = one || !more;
  byId("archive-more").textContent = t("archive.more", { n: more });
  byId("archive-table").hidden = one || !shown;
  byId("archive-empty").hidden = !latest || Boolean(one ? single : shown || more);
  byId("archive-empty").textContent = one ? notHere(id) : t("archive.empty");
  byId("archive-actions").hidden = one ? !single : !shown;
  renderAll();
  renderEntry(one);
  renderActions(one);
}

function renderAll() {
  const all = byId("archive-all");
  const able = [...rows.values()].filter((row) => canDelete(row) && isInSight(row)).length;
  all.disabled = !able;
  all.checked = able > 0 && picked.size === able;
  all.indeterminate = picked.size > 0 && !all.checked;
}

// ---- one ask with its texts ----

function notHere(id) {
  return t(onBoard.get(id) ? "archive.isOpen" : "archive.notOnBoard");
}

/** The title of an ask or, without one, that this is the archive, and with several projects whose. */
function renderTitle(text) {
  const heading = byId("archive-title");
  const key = !text && isShared ? archiveProject() : null;
  const drawn = JSON.stringify([text, key, key !== null && [projectName(key), lettersOf(key)]]);
  if (heading.dataset.drawn === drawn) return;
  heading.dataset.drawn = drawn;
  heading.classList.toggle("whose", key !== null);
  if (key === null) heading.textContent = text || t("archive.name");
  else heading.replaceChildren(icon("archive"), el("span", { textContent: `${t("archive.name")}:` }), " ", chip(key), quoted(projectName(key)));
}

/** Below the title: whose the ask is, or what the archive is. */
function renderAbout(ask) {
  const line = byId("archive-about");
  if (!ask) {
    line.drawn = null;
    line.textContent = t(isShared ? "archive.aboutProject" : "archive.about");
    return;
  }
  const [project, at] = [isShared && projectName(projectOf(ask)), dayAndTime(endTime(ask))];
  nameSession(line, ask, roleIn(ask), [project, at], (who, ago) => {
    const role = project ? [quoted(project), ...who.flatMap((one) => [" · ", one])] : who;
    return tParts(project ? "archive.oneProject" : "archive.one", { role, ago, at });
  }, ago(ask.createdAt));
}

function renderEntry(one) {
  const shown = one ? single : null;
  renderTitle(shown?.ask.title ?? (one && latest ? t("archive.notHere") : ""));
  byId("archive-about").hidden = one && !shown;
  renderAbout(shown?.ask);
  const entry = byId("archive-entry");
  const drawn = shown ? JSON.stringify([shown.ask, shown.answer, linksOf(shown.ask)]) : "";
  // Drawn once: a new reading of the board must not stop a sound or a video.
  if (entry.drawn === drawn) return;
  entry.drawn = drawn;
  entry.stage?.stop();
  entry.gallery?.stop();
  entry.stage = entry.gallery = null;
  const { root, part } = shown ? entryOf(shown) : {};
  entry.replaceChildren(...(root ? [root] : []));
  if (!shown) return;
  const owner = { marks: () => marksIn(shown), chosen: () => labelOf(shown.ask, countedIn(shown)) };
  const { ask } = shown;
  if (ask.template) entry.stage = ask.proposes ? new Stage(part.stage, exampleOf(ask), ownerOfExample(ask)) : new Stage(part.stage, ask, owner);
  if (hasShown(shown.ask)) entry.gallery = new Stage(part.gallery, shown.ask, owner, true);
}

/** What was chosen, if that still counts. After a correction an option may stand for something else. */
const countedIn = ({ ask, answer }) => (isOlder(answer, ask) || notCounted(ask, answer) ? null : chosenIn(answer));

/** What the template showed as marked. */
function marksIn({ ask, answer }) {
  const extra = extraOf(answer ?? {});
  const choice = ask.several || labelOf(ask, chosenIn(answer)) === null ? null : countedIn({ ask, answer });
  return { choice, words: extra?.words ?? "", data: extra?.data ?? null, askVersion: answer?.askVersion ?? ask.version };
}

function entryOf(row) {
  const { ask, answer } = row;
  const { root, part } = copyOf("entry");
  part.ending.textContent = endingOf(ask, answer);
  part.reason.hidden = !ask.withdrawReason || Boolean(saidInChat(ask));
  part.reasonText.textContent = ask.withdrawReason ?? "";
  const overruled = Boolean(notCounted(ask, answer));
  part.decision.hidden = !ask.settledAt || !answer || overruled;
  const older = isOlder(answer, ask);
  part.decisionText.replaceChildren(older && chosenIn(answer) !== null ? t("archive.older") : decisionOf(ask, answer));
  showTrace(part.trace, tracedIn(row));
  showOrigin(part.origin, tracedIn(row));
  showRecord(part.record, recordOf(ask, answer));
  showTexts(part, ask, "entry");
  for (const input of part.options.querySelectorAll("input")) {
    input.checked = !older && !overruled && isChosen(ask, input.value, chosenIn(answer));
    input.disabled = true;
  }
  part.note.hidden = !answer?.note || overruled;
  part.noteWhose.textContent = isRelayed(answer) ? t("archive.quote", answer.via) : t("archive.note");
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
  byId("archive-delete").textContent = one ? t("delete.do") : count ? t("delete.selectedMany", { n: count }) : t("delete.selected");
  const text = [count && t("archive.selected", { n: count }), why].filter(Boolean).join(" ");
  // Written only when it changes: a screen reader would say it again.
  if (byId("archive-state").textContent !== text) byId("archive-state").textContent = text;
  byId("archive-state").hidden = byId("archive-actions").hidden || (one && !text);
}

/** Why "Reopen" is off, or nothing. */
function whyNotReopen([row, another]) {
  if (!row) return t("archive.selectSome");
  if (another) return t("archive.onlyOne");
  if (row.gone) return row.gone;
  const { removedAt, settledAt } = row.ask;
  if (removedAt && !settledAt) return t("archive.removedUnseen");
  if (settledAt && !removedAt) return "";
  return t(removedAt ? "archive.removedShut" : row.ask.replacedBy ? "archive.replacedShut" : "archive.withdrawnShut");
}

/** The titles of some asks, as texts of agents. */
function named(asks) {
  const shown = asks.slice(0, MOST_NAMED).flatMap(({ title }, at) => [at ? ", " : "", quoted(title)]);
  return asks.length > MOST_NAMED ? [...shown, t("archive.andMore", { n: asks.length - MOST_NAMED })] : shown;
}

/** The line above the table. What it says, or still waits for, holds until the owner goes on. */
function tellArchive(...parts) {
  byId("archive-said").replaceChildren(...parts);
  unsure = returning = null;
}

/** For what the owner has to read, if they have gone to the open asks while a change was on its way. */
function backToArchive(ask) {
  if (!place().archive) goTo(archiveHome(projectOf(ask)));
}

function askToReopen() {
  const [{ key, ask }] = chosen();
  tellArchive("");
  askFirst({
    title: t("reopen.title"),
    items: [ask.title],
    text: t("reopen.text"),
    yes: t("reopen.do"),
    busy: t("reopen.busy"),
  }, async () => {
    const path = `asks/${encodeURIComponent(ask.id)}/reopen`;
    const { text, lost } = await change(path, { endedAt: boardEnd(ask) }, isDone, t("reopen.not"));
    // The sign-in has ended meanwhile, and the form says so.
    if (!signIn) return null;
    return () => {
      if (text) backToArchive(ask);
      tellArchive(text ?? "");
      if (!text || lost) returning = { key, ask, lost };
      readAgain();
    };
  });
}

/** Once the board shows it as open, it is there to be answered. */
function backToOpen() {
  const { key, ask: { id }, ask: reopened, lost } = returning;
  returning = null;
  const card = [...cards.values()].find(({ ask, closed, gone }) => ask.id === id && !closed && !gone);
  if (card) {
    if (place().archive) goTo("", true);
    card.returned();
    return;
  }
  backToArchive(reopened);
  if (latest.has(key)) tellArchive(t("reopen.notAgain"));
  else if (!onBoard.has(id)) tellArchive(refused("not_found")[0]);
  else tellArchive(lost ? refused("end_moved")[0] : t("reopen.endedAgain"));
}

function askToDelete() {
  const asks = chosen().map(({ key, ask }) => ({ key, id: ask.id, project: ask.project, title: ask.title, endedAt: boardEnd(ask) }));
  const several = asks.length > 1;
  const rest = asks.length > MOST_NAMED && t("delete.rest", { n: asks.length - MOST_NAMED });
  tellArchive("");
  askFirst({
    title: several ? t("delete.titleMany", { n: asks.length }) : t("delete.title"),
    items: asks.slice(0, MOST_NAMED).map(({ title }) => title),
    text: [rest, t(several ? "delete.textMany" : "delete.text")].filter(Boolean).join(" "),
    yes: several ? t("delete.many", { n: asks.length }) : t("delete.do"),
    busy: t("delete.busy"),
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
    const notDeleted = t(deleted.length ? "delete.some" : "delete.none");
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
    if (single && deleted.some(({ key }) => key === single.key)) history.replaceState(null, "", archiveHome(projectOf(asks[0])));
    if (failed || kept.length) backToArchive(asks[0]);
    showPlace();
    tellDeleted(deleted, kept, failed?.text ?? "");
    if (failed?.lost) unsure = { asks: asks.filter((ask) => !deleted.includes(ask) && !kept.includes(ask)), deleted, kept };
    byId(place().archive ? "archive-title" : "archive-link").focus();
    readAgain();
  };
}

function tellDeleted(deleted, kept, ...rest) {
  const parts = [];
  if (deleted.length) parts.push(t("delete.done", { n: deleted.length }), " ");
  if (kept.length) parts.push(...tParts("delete.kept", { titles: named(kept) }), " ");
  tellArchive(...parts, ...rest);
}

/** The board has been read since, so it is known now what a deletion without a reply did. */
function settleDoubt() {
  if (!unsure) return;
  const { asks, deleted, kept } = unsure;
  const stayed = asks.filter(({ key }) => latest.has(key));
  const reopened = asks.filter(({ key, id }) => !latest.has(key) && onBoard.has(id));
  const gone = asks.filter(({ id }) => !onBoard.has(id));
  tellDeleted([...deleted, ...gone], [...kept, ...reopened], ...(stayed.length ? tParts("delete.stayed", { titles: named(stayed) }) : []));
}

// ---- its controls ----

byId("archive-all").addEventListener("change", ({ target }) => {
  picked.clear();
  if (target.checked) for (const row of rows.values()) if (canDelete(row) && isInSight(row)) picked.add(row.key);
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
window.addEventListener("hashchange", () => {
  moved();
  // A step back in the browser is no press on the page.
  isHere();
  seesList();
});
