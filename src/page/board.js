"use strict";

// The board's default page (ADR-0009). What an ask, a file name or an answer says is data: it goes in
// through `textContent` and nothing else. The policy in src/page.rs stands behind that.

/** A quiet poll is answered after 25 s; past this the connection is dead. */
const POLL_LIMIT = 40_000;
const SEND_LIMIT = 20_000;
const PAUSES = [1_000, 2_000, 5_000, 10_000, 30_000];
/** An address comes from an ask, so only a stored file's ever becomes `src` or `href`. */
const FILE_URL = /^\/_blob\/[0-9a-f]{32}$/;
/** A change to what a draft holds, the ask in it included, takes the next number: older ones are then left alone. */
const DRAFTS = "keelboard.drafts.1";
/** Where this browser keeps its sign-in. A cookie would go to every other port of this address too. */
const SIGN_IN = "keelboard.sign-in";
const ENDED = "Your sign-in has ended. Text you haven't sent is kept.";

/** A link from "Add a device" has its code behind the `#`: a browser sends that part to nobody. */
const CODE = "kbd_";
const SPENT = "This link doesn't work any more: each one works once, for 5 minutes. Make a new one on a device that is signed in, or use the owner's key.";
/** Names every device has for itself. */
const THIS_COMPUTER = /^(localhost\.?|127(\.\d+){3}|\[::1\])$/;

/** What happened and what to do next, by the board's refusal code. */
const REFUSALS = {
  closed: ["The agent has closed this ask."],
  removed: ["This ask was removed."],
  not_found: ["This ask is no longer on the board."],
  stale: ["The agent has replaced this ask with a new question."],
  invalid: ["This option is no longer there.", "Choose another one."],
  too_big: ["Your text is too long.", "Shorten it and send again."],
  disk_full: ["The board's disk is full.", "Free some space, then try again."],
  busy: ["The board is busy.", "Try again in a moment."],
  stopping: ["The board is stopping.", "Try again in a moment."],
  too_slow: ["The connection is too slow.", "Try again."],
  signed_out: ["Your sign-in has ended.", "Sign in again."],
  not_owner: ["Only the owner can do this."],
  needs_passkey: ["This ask needs your passkey, and this board can't check one yet."],
  internal: ["Something went wrong on the board. Its log says what."],
};
const REPLACED = "The agent has replaced this ask with a newer one.";
/** The program that puts the key on the clipboard, and what to know about it. */
const CLIPBOARDS = {
  mac: ["pbcopy", ""],
  wayland: ["wl-copy", "wl-copy comes with the package wl-clipboard. If it is missing, the new key is lost: install it and run the command again."],
  x11: ["xclip -sel clip", "xclip is a package of its own. If it is missing, the new key is lost: install it and run the command again."],
  windows: ["clip", "For PowerShell and the Command Prompt. This one hasn't been tried on Windows yet."],
};
const TRIED_AGAIN = "The board tries again every hour, and at once after a restart. With Docker: `docker restart keelboard`.";
/** Why no backup can be made and what to do about it, by the board's `why`. Commands stand in backticks. */
const BACKUPS = {
  missing: ["The backup folder isn't there.", "With Docker, the container was started without it: replace the container with one that has the folder's `-v` line, as in \"Back up and restore\" in the README. Without Docker, make the folder, or connect the disk it is on. The board tries again every hour."],
  notWritable: ["The board can't write to the backup folder.", `With Docker on Linux, give your folder to the board: \`sudo chown 10001 ~/keelboard-backups\`. Otherwise check that neither the folder nor its disk is read-only. ${TRIED_AGAIN}`],
  full: ["The disk with the backup folder is full.", `Make some room there. ${TRIED_AGAIN}`],
  stuck: ["One has been running for over two hours.", "Check that the disk it goes to still answers, then restart the board. With Docker: `docker restart keelboard`."],
  failed: ["The board couldn't make one.", `The board's log says why. With Docker: \`docker logs keelboard\`. ${TRIED_AGAIN}`],
};
/** The default place, which the owner never chose. */
const OWN_DISK = {
  notWritable: ["The board can't write to `backups` in its data directory.", `With Docker, give it back to the board: \`docker exec -u 0 keelboard chown -R 10001 /data/backups\`. Otherwise check that neither it nor its disk is read-only. ${TRIED_AGAIN}`],
  full: ["The board's own disk is full.", `Make some room there, or the board soon can't save your answers either. The README says under "Back up and restore" how to keep the backups in a folder of your computer. ${TRIED_AGAIN}`],
};
const UNKNOWN = ["The board didn't accept this.", "Reload the page and try again."];
/** After these the ask takes no answer any more, so the owner must see them even once it is gone. */
const FINAL = new Set(["closed", "removed", "not_found", "stale"]);

const byId = (id) => document.getElementById(id);
const list = byId("list");
const cards = new Map();
let cursor = null;
let started = false;
/** How many sign-ins the board had when this page last read it. */
let signInsMade = null;
/** The code this tab was opened with, until it is used or not needed. In memory only. */
let offered = takeCode();
/** Ends the poll or the pause that is running. */
let round = new AbortController();
let signIn = storedSignIn();
/** Goes on once this page has a sign-in. */
let entered = () => {};

function el(tag, props, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

/** Text of an ask beside the page's own: `bdi` keeps its direction marks from reordering the line. */
const quoted = (text) => el("bdi", { textContent: text });

function announce(text) {
  byId("announcer").textContent = text;
}

// ---- talking to the board ----

/** The reply, whatever its status; a reply that isn't JSON has null data. Throws when none came. */
async function request(path, limit, options) {
  const signals = [AbortSignal.timeout(limit), options.signal].filter(Boolean);
  const sent = signIn;
  const headers = { ...options.headers, ...(sent && { Authorization: `Bearer ${sent}` }) };
  const reply = await fetch(`/api/${path}`, { ...options, headers, cache: "no-store", signal: AbortSignal.any(signals) });
  const text = await reply.text();
  let data = null;
  try {
    data = JSON.parse(text);
  } catch {
    // A 204, the address check's plain text, or a proxy's error page.
  }
  if (sent && data?.code === "signed_out") signInEnded(sent);
  return { status: reply.status, data };
}

const post = (body) => ({
  method: "POST",
  headers: { "Content-Type": "application/json" },
  body: JSON.stringify(body),
});

/** Its message is for the owner. */
class Unreadable extends Error {}

async function readBoard(signal) {
  const known = signInsMade === null ? "" : `&signIns=${signInsMade}`;
  const query = cursor === null ? "" : `?since=${cursor}${known}`;
  const { status, data } = await request(`board${query}`, POLL_LIMIT, { signal }).catch(() => {
    throw new Unreadable("No connection. Trying again…");
  });
  if (status !== 200 || !Array.isArray(data?.asks)) {
    throw new Unreadable("The board can't be read. Trying again…");
  }
  return data;
}

/**
 * Sends an answer or a removal of the ask the owner sees. `{ saved }` once the board has taken it,
 * else `{ text, code }`, with no code when nothing came back.
 */
async function write(ask, action, fields, notSaved) {
  const options = post({ ...fields, for: ask.createdAt });
  let reply;
  try {
    reply = await request(`asks/${encodeURIComponent(ask.id)}/${action}`, SEND_LIMIT, options);
  } catch {
    return { text: action === "answer" ? "Not sent. Your text is kept. Try again." : "Not removed. Try again." };
  }
  // Not any 2xx: a proxy or a guest network can answer 200 with a page of its own.
  if (action === "answer" && reply.status === 200 && reply.data?.for === ask.createdAt) return { saved: reply.data };
  if (action === "remove" && reply.status === 204) return { saved: true };
  const code = reply.data?.code ?? "unknown";
  const [happened, next = ""] = Object.hasOwn(REFUSALS, code) ? REFUSALS[code] : UNKNOWN;
  return { code, text: `${happened} ${notSaved} ${next}`.trim() };
}

// ---- signing in and out ----

function storedSignIn() {
  try {
    return localStorage.getItem(SIGN_IN);
  } catch {
    return null;
  }
}

/** Takes a new sign-in, or with null ends this one, and `why` is for the owner. */
function keepSignIn(value, why = "") {
  try {
    if (value) localStorage.setItem(SIGN_IN, value);
    else localStorage.removeItem(SIGN_IN);
  } catch {
    // Storage is off: this one lasts until the page is reloaded.
  }
  useSignIn(value, why);
}

/** The board has refused `sent`. Another tab may have signed in again already: that one must stay. */
function signInEnded(sent) {
  if (sent !== signIn) return;
  const stored = storedSignIn();
  if (stored && stored !== sent) useSignIn(stored, "");
  else keepSignIn(null, ENDED);
}

/** What the board showed belongs to the sign-in before. */
function useSignIn(value, why) {
  if (value === signIn) return;
  signIn = value;
  clearBoard();
  round.abort();
  if (signIn) enter();
  else askForKey(why);
}

/** Unsent text stays in `drafts`, and `openFirst` brings it back after the next sign-in. */
function clearBoard() {
  cards.clear();
  list.replaceChildren();
  cursor = null;
  started = false;
  document.title = byId("name").textContent = "Board";
  byId("count").textContent = "Loading…";
  byId("signed-in").textContent = byId("sign-out-problem").textContent = "";
  signInsMade = null;
  byId("news").hidden = byId("news-bar").hidden = byId("unused").hidden = true;
  byId("news-problem").textContent = byId("alarm").textContent = "";
  showBackups({ state: "working" });
  handout = null;
  closeDevice();
  announce("");
}

function showDoor(shut) {
  byId("door").hidden = !shut;
  for (const id of ["count", "link", "list", "session"]) byId(id).hidden = shut;
}

function enter() {
  showDoor(false);
  byId("name").focus();
  entered();
}

async function askForKey(why = "") {
  showDoor(true);
  byId("ended").textContent = why;
  byId("sign-in-problem").textContent = byId("offer-problem").textContent = "";
  byId("door").classList.toggle("offered", Boolean(offered));
  byId(offered ? "offer-send" : "key").focus();
  for (let failures = 0; !signIn; failures++) {
    const reply = await request("sign-in", SEND_LIMIT, {}).catch(() => null);
    if (typeof reply?.data?.hasOwnerKey === "boolean") {
      showHowTo(reply.data.hasOwnerKey);
      return;
    }
    await new Promise((done) => setTimeout(done, PAUSES[Math.min(failures, PAUSES.length - 1)]));
  }
}

/** Without a key there is nothing to sign in with, so the way to make one comes first. */
function showHowTo(hasKey) {
  const howTo = byId("make-key");
  byId("door").classList.toggle("no-key", !hasKey);
  if (hasKey) byId("sign-in").after(howTo);
  else byId("sign-in").before(howTo);
  howTo.open = !hasKey;
  byId("make-key-title").textContent = hasKey ? "Lost the key?" : "This board has no owner's key yet. Make one first.";
  byId("make-key-effect").textContent = hasKey
    ? "The old key then stops working, and every browser is signed out."
    : "The asks already on this board are kept.";
}

/** A phone has no terminal for this, and Linux doesn't say which of its two it is: the owner can choose. */
function ownSystem() {
  const name = navigator.userAgentData?.platform || navigator.platform;
  if (/^win/i.test(name)) return "windows";
  return /^linux/i.test(name) && !/android/i.test(navigator.userAgent) ? "wayland" : "mac";
}

function showCopyCommand() {
  const [program, note] = CLIPBOARDS[byId("system").value];
  byId("copy-command").textContent = `docker exec keelboard keelboard owner-key --copy | ${program}`;
  byId("copy-note").textContent = note;
}

async function sendKey() {
  const field = byId("key");
  const problem = byId("sign-in-problem");
  const button = byId("sign-in-send");
  const key = field.value.trim();
  if (button.disabled) return;
  problem.textContent = key ? "" : "Paste the owner's key.";
  if (!key) return;
  button.disabled = true;
  const { status, data } = await request("sign-in", SEND_LIMIT, post({ key })).catch(() => ({}));
  button.disabled = false;
  if (status === 200 && typeof data?.signIn === "string") {
    keepSignIn(data.signIn);
    // Not before the form is hidden: that is how a password manager sees that the key was right.
    byId("sign-in").reset();
    return;
  }
  problem.textContent = whyNotSignedIn(status, data?.code);
  field.select();
}

function whyNotSignedIn(status, code) {
  if (code === "wrong_key") return "This key doesn't work.";
  if (!status) return "No connection. Try again.";
  return (Object.hasOwn(REFUSALS, code ?? "") ? REFUSALS[code] : UNKNOWN).join(" ");
}

async function signOut(everywhere, problem) {
  problem.textContent = "";
  const { status } = await request("sign-out", SEND_LIMIT, post({ everywhere })).catch(() => ({}));
  if (status === 204) keepSignIn(null);
  // Still signed in: the board hasn't forgotten the sign-in, so the page mustn't look as if it had.
  else if (signIn) problem.textContent = "Not signed out. Try again.";
}

function showSignIns({ count, latest }) {
  const text = count > 1 ? `Signed in on ${count} browsers, the last one ${ago(latest)}` : "Signed in on this browser only";
  if (byId("signed-in").textContent !== text) byId("signed-in").textContent = text;
}

// ---- this device, opened with a link from another one ----

/** Out of the address before anything else, and out of this tab's history with it. */
function takeCode() {
  if (!location.hash.includes(CODE)) return null;
  const code = location.hash.slice(1);
  history.replaceState(null, "", location.pathname + location.search);
  return code;
}

/** Only on the owner's press, so that a preview of the link doesn't use it up. */
async function useCode() {
  const button = byId("offer-send");
  const code = offered;
  if (button.disabled) return;
  byId("offer-problem").textContent = "";
  button.disabled = true;
  const { status, data } = await request("sign-in", SEND_LIMIT, post({ code })).catch(() => ({}));
  button.disabled = false;
  if (status === 200 && typeof data?.signIn === "string") {
    offered = null;
    keepSignIn(data.signIn);
  } else if (data?.code !== "wrong_code") {
    byId("offer-problem").textContent = whyNotSignedIn(status, data?.code);
    button.focus();
  } else if (offered === code) {
    offered = null;
    askForKey(SPENT);
  }
}

/** The board has just taken this browser's sign-in, so the link is for another device. */
function leaveCode() {
  offered = null;
  byId("unused").hidden = false;
  byId("unused-text").focus();
}

// ---- adding another device ----

/** The link this page has made: `{ url, expiresAt }`, and once it no longer works `ended` says why. */
let handout = null;
let handoutTimer;

async function openDevice() {
  byId("device").hidden = false;
  byId("add-device").setAttribute("aria-expanded", "true");
  byId("device-title").focus();
  byId("device").scrollIntoView({ block: "nearest" });
  showDevice();
  if (!handout || handout.ended) await makeLink();
}

/** The link stays good: the owner may have just sent it to their phone. */
function closeDevice() {
  byId("device").hidden = true;
  byId("add-device").setAttribute("aria-expanded", "false");
  showDevice();
}

async function makeLink() {
  const button = byId("device-new");
  const by = signIn;
  if (button.disabled) return;
  byId("device-problem").textContent = "";
  button.disabled = true;
  const { status, data } = await request("device-code", SEND_LIMIT, post({})).catch(() => ({}));
  button.disabled = false;
  if (by !== signIn) return;
  if (status === 200 && typeof data?.code === "string") {
    handout = { url: `${location.origin}/#${data.code}`, expiresAt: data.expiresAt, ended: "" };
    byId("device-state").textContent = "";
    // A poll on its way knows only the code before.
    readAgain();
  } else {
    byId("device-problem").textContent = `No link was made. ${whyNotSignedIn(status, data?.code)}`;
  }
  showDevice();
  byId("device").scrollIntoView({ block: "nearest" });
}

/** What the board says of the last code it made. */
function checkHandout(code) {
  if (!handout || handout.ended) return;
  if (code?.expiresAt !== handout.expiresAt) handout.ended = "A newer link has replaced this one.";
  else if (code.used) handout.ended = "This link has been used: a browser has signed in with it.";
  showDevice();
}

function showDevice() {
  clearTimeout(handoutTimer);
  const left = handout ? Date.parse(handout.expiresAt) - Date.now() - clockAhead : 0;
  if (handout && left <= 0) handout.ended ||= "This link has run out.";
  const live = Boolean(handout && !handout.ended);
  const url = live && !byId("device").hidden ? handout.url : "";
  if (live) handoutTimer = setTimeout(showDevice, Math.min(left, 10_000));
  // A second less: the two clocks never agree to the last bit.
  const minutes = Math.max(1, Math.ceil(left / 60_000 - 1 / 60));
  byId("device-left").textContent = `It works once, for ${minutes} more minute${minutes === 1 ? "" : "s"}.`;
  if (handout?.ended) byId("device-state").textContent = handout.ended;
  else if (byId("device").hidden) byId("device-state").textContent = "";
  if (byId("device-link").textContent !== url) showLink(url);
  // A button that goes must not take the focus with it.
  if (!live && document.activeElement === byId("device-copy")) byId("device-new").focus();
  byId("device-live").hidden = byId("device-copy").hidden = !live;
}

function showLink(url) {
  const { hostname } = location;
  const here = THIS_COMPUTER.test(hostname);
  byId("device-link").textContent = url;
  byId("device-qr").replaceChildren(...(url && !here ? [qrPicture(url)] : []));
  byId("device-how").textContent = here
    ? `Only this computer can open this link, for example in another browser: every device takes the address ${hostname} for itself. To add a phone, open this board at an address that the phone can reach, and add it from there.`
    : "Scan this with your other device, or open the link there.";
}

async function copyLink() {
  const state = byId("device-state");
  state.textContent = "";
  try {
    await navigator.clipboard.writeText(handout.url);
    state.textContent = "Link copied.";
  } catch {
    // Over plain HTTP a browser gives no clipboard.
    getSelection().selectAllChildren(byId("device-link"));
    state.textContent = "The link is selected. Copy it from there.";
  }
}

/** Four light modules around it belong to a QR code. */
function qrPicture(text) {
  const rows = qrCode(text);
  const side = rows.length + 8;
  const runs = rows.flatMap((row, y) =>
    [...row.matchAll(/1+/g)].map(({ 0: { length }, index }) => `M${index + 4} ${y + 4}h${length}v1h-${length}z`));
  const part = (tag, attributes, ...children) => {
    const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
    node.append(...children);
    return node;
  };
  return part("svg", { viewBox: `0 0 ${side} ${side}`, role: "img", "aria-label": "QR code with the link below", "shape-rendering": "crispEdges" },
    part("rect", { width: side, height: side, fill: "#fff" }), part("path", { d: runs.join(""), fill: "#000" }));
}

// ---- a sign-in the owner hasn't seen ----

function showNews({ made, unseen, lastMade }) {
  const news = byId("news");
  const isNew = unseen > 0 && (news.hidden || made > signInsMade);
  signInsMade = made;
  const text = unseen > 1
    ? `${unseen} new sign-ins on other browsers, the last one ${ago(lastMade)}`
    : `New sign-in on another browser, ${ago(lastMade)}`;
  if (!unseen && news.contains(document.activeElement)) byId("name").focus();
  inPlace(() => {
    if (byId("news-title").textContent !== text) byId("news-title").textContent = text;
    news.hidden = !unseen;
  });
  showNewsBar();
  if (unseen) document.title = `New sign-in · ${document.title}`;
  if (isNew) byId("alarm").textContent = `${text}. What to do is at the top of the page.`;
}

/** Points to the notice while that is scrolled out of view. */
function showNewsBar() {
  const { top, bottom } = byId("news").getBoundingClientRect();
  const inView = bottom > 60 && top < innerHeight - 60;
  byId("news-bar").hidden = byId("news").hidden || inView;
}

/** The text the owner is writing stays where it is on the screen, whatever comes in above it. */
function inPlace(change) {
  const field = document.activeElement?.closest("textarea");
  const before = field?.getBoundingClientRect().top;
  change();
  if (field) scrollBy(0, field.getBoundingClientRect().top - before);
}

/** Says which sign-ins the owner has seen: one that came in since then stays to be told of. */
async function seen() {
  const problem = byId("news-problem");
  problem.textContent = "";
  const { status, data } = await request("sign-ins/seen", SEND_LIMIT, post({ made: signInsMade })).catch(() => ({}));
  if (status === 204) readAgain();
  else if (signIn) problem.textContent = `Not saved. ${whyNotSignedIn(status, data?.code)}`;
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
  byId("backups-spoken").textContent = stopped ? `${title}. What to do is at the top of the page.` : "";
}

function backupWords({ why, newestDamaged, ownDisk, lastGood }) {
  const words = ownDisk && Object.hasOwn(OWN_DISK, why) ? OWN_DISK : BACKUPS;
  const [cause, todo] = Object.hasOwn(words, why) ? words[why] : BACKUPS.failed;
  return {
    title: newestDamaged ? "The newest backup can't be restored" : "Backups have stopped",
    what: [newestDamaged && "No new one could be made.", cause, lastGoodBackup(lastGood)].filter(Boolean).join(" "),
    todo: `${todo} This notice goes away when a backup has worked.`,
  };
}

function lastGoodBackup(last) {
  if (last === "none") return "There is no good backup of this board.";
  // `"unknown"` is a string, and every string has a method `at`.
  if (typeof last?.at !== "string") return "The board can't tell when the last good backup was made.";
  const at = new Date(last.at).toLocaleString("en-GB", { dateStyle: "long", timeStyle: "short" });
  return `The last good backup is from ${at}. Nothing newer is backed up.`;
}

const withCommands = (text) => text.split("`").map((part, i) => (i % 2 ? el("code", { textContent: part }) : part));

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

/** The board's clock minus this device's. */
let clockAhead = 0;

function ago(createdAt) {
  const then = new Date(createdAt);
  const now = new Date(Date.now() + clockAhead);
  const minutes = Math.floor((now - then) / 60_000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  if (minutes < 24 * 60) return `${Math.floor(minutes / 60)} h ago`;
  // Rounded, because a day with a clock change is 23 or 25 hours long.
  const days = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(then).setHours(0, 0, 0, 0)) / 86_400_000);
  return days === 1 ? "yesterday" : `${days} days ago`;
}

// ---- the list ----

function add(ask) {
  const card = new Card(ask);
  cards.set(card.key, card);
  list.append(card.root);
  return card;
}

/** Opens the next ask that waits and moves the focus there, or back to the one just answered. */
function openNext(from) {
  const next = [...cards.values()].find((card) => card.waiting);
  next?.toggle(true);
  (next ?? from).part.head.focus();
}

function count() {
  const all = [...cards.values()];
  const waiting = all.filter((card) => card.waiting).length;
  const later = all.filter((card) => card.postponed).length;
  let text = `${waiting} asks wait for you`;
  if (waiting === 0) text = "Nothing waits for you";
  if (waiting === 1) text = "1 ask waits for you";
  byId("count").textContent = later ? `${text} · ${later} for later` : text;
}

function showBoard({ name, now, asks, answers, signIns, backups }) {
  const focused = document.activeElement;
  const owner = [...cards.values()].find((card) => card.root.contains(focused));
  document.title = byId("name").textContent = name ?? "Board";
  clockAhead = Date.parse(now) - Date.now();
  const arrived = [];
  for (const ask of asks) {
    const known = cards.get(keyOf(ask));
    // Its own reply says more than this board, which may be older than the answer.
    if (known?.sending) continue;
    if (!known) arrived.push(ask.title);
    // `constructor` is a valid id, and every object inherits something under that name.
    const answer = Object.hasOwn(answers, ask.id) ? answers[ask.id] : null;
    (known ?? add(ask)).show(ask, answer);
  }
  dropGone(asks);
  if (!started) openFirst(asks);
  else if (arrived.length) announce(`New ask: ${arrived.join(", ")}`);
  started = true;
  count();
  if (signIns) {
    showSignIns(signIns);
    showNews(signIns);
    checkHandout(signIns.code);
  }
  showBackups(backups);
  if (offered) leaveCode();
  keepFocus(focused, owner);
}

function dropGone(asks) {
  const keys = new Set(asks.map(keyOf));
  const ids = new Set(asks.map((ask) => ask.id));
  for (const card of [...cards.values()]) {
    if (keys.has(card.key) || card.gone || card.sending) continue;
    if (!card.leave(ids.has(card.ask.id))) card.discard();
  }
}

/** The first time: text kept over a reload shows again, also when its ask has left meanwhile. */
function openFirst(asks) {
  const ids = new Set(asks.map((ask) => ask.id));
  for (const [key, { ask }] of [...drafts]) {
    if (cards.has(key)) continue;
    const card = add(ask);
    if (!card.leave(ids.has(ask.id))) card.discard();
  }
  const all = [...cards.values()];
  const drafted = all.filter((card) => card.draft);
  const open = drafted.length ? drafted : all.filter((card) => card.waiting).slice(0, 1);
  for (const card of open) card.toggle(true);
}

/** An update must not throw the keyboard back to the top of the page. */
function keepFocus(focused, owner) {
  if (!owner?.root.isConnected) return;
  if (focused.isConnected && !focused.closest("[hidden]") && !focused.disabled) return;
  const options = [...owner.part.options.querySelectorAll("input:enabled")];
  const option = focused.type === "radio" && options.find((input) => input.value === focused.value);
  (option || owner.part.head).focus();
}

// ---- live updates ----

function link(problem) {
  byId("link").classList.toggle("lost", Boolean(problem));
  const text = problem || "Updates by itself";
  if (byId("link-text").textContent !== text) byId("link-text").textContent = text;
}

/** Reads the whole board now: after a write, a poll already on its way may carry the state before it. */
function readAgain() {
  cursor = null;
  round.abort();
}

function pause(ms, signal) {
  return new Promise((done) => {
    const timer = setTimeout(done, ms);
    signal.addEventListener("abort", () => (clearTimeout(timer), done()), { once: true });
  });
}

/** A hidden tab holds no connection. */
async function visible() {
  while (document.hidden) {
    await new Promise((done) => document.addEventListener("visibilitychange", done, { once: true }));
  }
}

async function watch() {
  let failures = 0;
  for (;;) {
    await visible();
    if (!signIn) {
      await new Promise((done) => (entered = done));
      continue;
    }
    round = new AbortController();
    const { signal } = round;
    const since = cursor;
    const asked = performance.now();
    try {
      const board = await readBoard(signal);
      if (signal.aborted) continue;
      showBoard(board);
      cursor = board.cursor;
      failures = 0;
      link("");
      // The board waits before it says "nothing new". A proxy that doesn't must not make this a busy loop.
      if (cursor === since && performance.now() - asked < 1_000) await pause(PAUSES[0], signal);
    } catch (cause) {
      if (signal.aborted) continue;
      if (!(cause instanceof Unreadable)) console.error(cause);
      link(cause instanceof Unreadable ? cause.message : "This page has failed. Reload it.");
      await pause(PAUSES[Math.min(failures++, PAUSES.length - 1)], signal);
    }
  }
}

document.addEventListener("visibilitychange", () => round.abort());
window.addEventListener("online", () => round.abort());
// Another tab of this browser signed in or out. A null key is a cleared storage.
window.addEventListener("storage", ({ key }) => {
  if (key === SIGN_IN || key === null) useSignIn(storedSignIn(), "");
});
byId("sign-in").addEventListener("submit", (event) => {
  event.preventDefault();
  sendKey();
});
byId("system").value = ownSystem();
byId("system").addEventListener("change", showCopyCommand);
showCopyCommand();
byId("sign-out").addEventListener("click", () => signOut(false, byId("sign-out-problem")));
byId("sign-out-everywhere").addEventListener("click", () => signOut(true, byId("sign-out-problem")));
byId("offer-send").addEventListener("click", useCode);
// A link pasted into a tab that already shows the board loads nothing again.
window.addEventListener("hashchange", () => {
  const code = takeCode();
  if (!code) return;
  offered = code;
  if (signIn) readAgain();
  else askForKey();
});
byId("unused-close").addEventListener("click", () => {
  byId("unused").hidden = true;
  byId("name").focus();
});
byId("add-device").addEventListener("click", () => (byId("device").hidden ? openDevice() : closeDevice()));
byId("device-new").addEventListener("click", makeLink);
byId("device-copy").addEventListener("click", copyLink);
byId("device-close").addEventListener("click", () => {
  closeDevice();
  byId("add-device").focus();
});
byId("news-seen").addEventListener("click", seen);
byId("news-sign-out").addEventListener("click", () => signOut(true, byId("news-problem")));
byId("news-bar").addEventListener("click", () => {
  byId("news").scrollIntoView({ block: "center" });
  byId("news-title").focus({ preventScroll: true });
});
new IntersectionObserver(showNewsBar, { threshold: [0, 0.25, 0.5, 0.75] }).observe(byId("news"));
if (signIn) showDoor(false);
else askForKey();
watch();
