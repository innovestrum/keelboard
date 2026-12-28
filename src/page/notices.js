"use strict";

// What the page tells the owner by itself: a sign-in they haven't seen, and backups that have stopped.

/** After these the board tries again by itself, and a restart makes it try at once. */
const TRIED_AGAIN = new Set(["notWritable", "full", "failed"]);
/** How many sign-ins the board had when this page last read it. */
let signInsMade = null;

// ---- an ask that has ended while it was open ----

/** The one from which the page has led on by itself, until the owner goes on. */
let ledFrom = null;

/** What has become of it, in the words of its card, with the way to it. */
const ledWords = (card) => (card.gone ? refused("not_found")[0] : card.closed ? card.fate() : t(card.postponed ? "answer.putOff" : "tag.crossed"));

function showLed() {
  const line = byId("led");
  line.hidden = !ledFrom || !signIn || place().archive;
  if (line.hidden) return;
  const { ask, closed, gone } = ledFrom;
  const href = gone ? "" : closed ? archiveAddress(ask.id) : `#${ask.id}`;
  const about = JSON.stringify([ask.title, href]);
  // The time goes on, and the link must keep the focus.
  if (line.dataset.about !== about) line.replaceChildren(href ? el("a", { href }, quoted(ask.title)) : quoted(ask.title), "");
  line.dataset.about = about;
  line.lastChild.data = `: ${ledWords(ledFrom)}`;
}

function forgetLed() {
  [ledFrom, ledAt, over] = [null, -Infinity, null];
  byId("led").hidden = true;
  byId("led").replaceChildren();
  delete byId("led").dataset.about;
}

// ---- a sign-in the owner hasn't seen ----

/** How many sign-ins outside this browser has told of at home. For the others the board knows it. */
const TOLD = "keelboard.sign-ins-told";
let told = null;

function toldAtHome() {
  try {
    return Number(localStorage.getItem(TOLD) ?? NaN);
  } catch {
    return told ?? NaN;
  }
}

function tellAtHome(made) {
  told = made;
  try {
    localStorage.setItem(TOLD, made);
  } catch {
    // Storage is off: it holds until the page is reloaded.
  }
}

/** What was there before the first look at home is no news, nor is a board with new keys. */
function unseenAtHome(made) {
  const known = toldAtHome();
  if (!(known <= made)) tellAtHome(made);
  return known <= made ? made - known : 0;
}

function showNews({ made, unseen: unseenHere, lastMade }) {
  const unseen = AT_HOME ? unseenAtHome(made) : unseenHere;
  const news = byId("news");
  const isNew = unseen > 0 && (news.hidden || made > signInsMade);
  signInsMade = made;
  const text = t(unseen > 1 ? "news.many" : "news.one", { n: unseen, ago: ago(lastMade) });
  if (!unseen && news.contains(document.activeElement)) byId("name").focus();
  inPlace(() => {
    if (byId("news-title").textContent !== text) byId("news-title").textContent = text;
    news.hidden = !unseen;
  });
  showNewsBar();
  showTitle();
  if (isNew) byId("alarm").textContent = t("atTheTop", { title: text });
}

/** Points to the notice while that is scrolled out of view. */
function showNewsBar() {
  const { top, bottom } = byId("news").getBoundingClientRect();
  const inView = bottom > 60 && top < innerHeight - 60;
  byId("news-bar").hidden = byId("news").hidden || inView;
}

/** Says which sign-ins the owner has seen: one that came in since then stays to be told of. */
async function seen() {
  const problem = byId("news-problem");
  problem.textContent = "";
  if (AT_HOME) {
    tellAtHome(signInsMade);
    readAgain();
    return;
  }
  const { status, data } = await request("sign-ins/seen", SEND_LIMIT, post({ made: signInsMade })).catch(() => ({}));
  if (status === 204) readAgain();
  else if (signIn) problem.textContent = t("news.notSaved", { why: whyNotSignedIn(status, data?.code) });
}

// ---- backups that have stopped ----

/** What the notice was made from; empty while there is none. */
let backupsShown = "";

/** Silent while they work. A board that has just started doesn't know yet: what the page says then stays. */
function showBackups(health) {
  if (!health || health.state === "unknown") return;
  const stopped = health.state === "stopped";
  const shown = stopped ? JSON.stringify(health) : "";
  if (shown === backupsShown) return;
  backupsShown = shown;
  const { title, what, todo } = stopped ? backupWords(health) : { title: "", what: "", todo: "" };
  inPlace(() => {
    byId("backups-title").textContent = title;
    byId("backups-what").replaceChildren(...withCommands(what));
    byId("backups-do").replaceChildren(...withCommands(todo));
    byId("backups").hidden = !stopped;
  });
  byId("backups-spoken").textContent = stopped ? t("atTheTop", { title }) : "";
}

/** Why no backup can be made and what to do about it, by the board's `why`. Commands stand in backticks. */
function backupWords({ why, newestDamaged, ownDisk, lastGood }) {
  // The default place has words of its own, for the owner never chose it.
  const names = [ownDisk && `backups.own.${why}`, `backups.${why}`, "backups.failed"];
  const name = names.find((name) => name && Object.hasOwn(WORDS, `${name}.next`));
  const again = TRIED_AGAIN.has(name.split(".").at(-1)) && t("backups.triesAgain");
  return {
    title: t(newestDamaged ? "backups.damaged" : "backups.stopped"),
    what: [newestDamaged && t("backups.noNew"), t(name), lastGoodBackup(lastGood)].filter(Boolean).join(" "),
    todo: [t(`${name}.next`), again, t("backups.goesAway")].filter(Boolean).join(" "),
  };
}

function lastGoodBackup(last) {
  if (last === "none") return t("backups.noneGood");
  // `"unknown"` is a string, and every string has a method `at`.
  if (typeof last?.at !== "string") return t("backups.lastUnknown");
  const at = new Date(last.at).toLocaleString(LOCALE, { dateStyle: "long", timeStyle: "short" });
  return t("backups.lastGood", { at });
}

const withCommands = (text) => text.split("`").map((part, i) => (i % 2 ? el("code", { textContent: part }) : part));

if (AT_HOME) byId("news-what").replaceChildren(...withCommands(t("news.whatOutside")));
byId("news-seen").addEventListener("click", seen);
byId("news-sign-out").addEventListener("click", () => signOut(true, byId("news-problem")));
byId("news-bar").addEventListener("click", () => {
  byId("news").scrollIntoView({ block: "center" });
  byId("news-title").focus({ preventScroll: true });
});
new IntersectionObserver(showNewsBar, { threshold: [0, 0.25, 0.5, 0.75] }).observe(byId("news"));
