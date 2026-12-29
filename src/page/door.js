"use strict";

// Who is at the page: signing in and out, and handing the sign-in on to another device (ADR-0011). At the home
// door the owner is in without any of it, and hears of the outside door while there is one (ADR-0019).

/** Where this browser keeps its sign-in. A cookie would go to every other port of this address too. */
const SIGN_IN = "keelboard.sign-in";

/** A link from "Add a device" has its code behind the `#`: a browser sends that part to nobody. */
const CODE = "kbd_";
/** Names every device has for itself. */
const THIS_COMPUTER = /^(localhost\.?|127(\.\d+){3}|\[::1\])$/;
/** The program that puts the key on the clipboard. */
const CLIPBOARDS = { mac: "pbcopy", wayland: "wl-copy", x11: "xclip -sel clip", windows: "clip" };

/** The code this tab was opened with, until it is used or not needed. In memory only. */
let offered = takeCode();
let signIn = storedSignIn();
/** Goes on once this page has a sign-in. */
let entered = () => {};

// ---- signing in and out ----

function storedSignIn() {
  // Never sent. One from before the board had two doors may be stored: it is for the outside door.
  if (AT_HOME) return "at home";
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
  else keepSignIn(null, t("signIn.ended"));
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
  // One of them may have the whole window.
  for (const stage of [...stages]) stage.stop();
  cards.clear();
  opened = null;
  forgetLed();
  byId("open").replaceChildren();
  clearArchive();
  leftAt.clear();
  closeChooser();
  clearWaits();
  renderFilter();
  arrange();
  clearSending();
  cursor = null;
  arrived = true;
  started = false;
  hasAnswered = false;
  document.title = pageName = byId("name").textContent = t("board.name");
  byId("count").textContent = t("list.loading");
  byId("count").dataset.drawn = "";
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
  document.body.classList.toggle("shut", shut);
  for (const id of ["count", "link"]) byId(id).hidden = shut;
  // At home it comes with the outside door, in `showSignIns`.
  byId("session").hidden = shut || AT_HOME;
  showPlace();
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
  byId("make-key-title").textContent = t(hasKey ? "signIn.lostKey" : "signIn.noKey");
  byId("make-key-effect").textContent = t(hasKey ? "signIn.newKey" : "signIn.firstKey");
}

/** A phone has no terminal for this, and Linux doesn't say which of its two it is: the owner can choose. */
function ownSystem() {
  const name = navigator.userAgentData?.platform || navigator.platform;
  if (/^win/i.test(name)) return "windows";
  return /^linux/i.test(name) && !/android/i.test(navigator.userAgent) ? "wayland" : "mac";
}

function showCopyCommand() {
  const system = byId("system").value;
  byId("copy-command").textContent = `docker exec keelboard keelboard owner-key --copy | ${CLIPBOARDS[system]}`;
  // Nothing goes wrong with the one of a Mac.
  byId("copy-note").textContent = system === "mac" ? "" : t(`signIn.${system}`);
}

async function sendKey() {
  const field = byId("key");
  const problem = byId("sign-in-problem");
  const button = byId("sign-in-send");
  const key = field.value.trim();
  if (button.disabled) return;
  problem.textContent = key ? "" : t("signIn.paste");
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
  if (code === "wrong_key") return t("signIn.wrongKey");
  if (!status) return t("signIn.noConnection");
  return refused(code).join(" ").trim();
}

async function signOut(everywhere, problem) {
  problem.textContent = "";
  const { status } = await request("sign-out", SEND_LIMIT, post({ everywhere })).catch(() => ({}));
  if (status === 204 && AT_HOME) {
    // The one it may have told of is out, so there is nothing left to say of it.
    if (everywhere) tellAtHome(signInsMade);
    readAgain();
  }
  else if (status === 204) keepSignIn(null);
  // Still signed in: the board hasn't forgotten the sign-in, so the page mustn't look as if it had.
  else if (signIn) problem.textContent = t("signOut.not");
}

function showSignIns({ count, latest }) {
  byId("session").hidden = false;
  byId("sign-out").hidden = AT_HOME;
  byId("sign-out-everywhere").hidden = !count;
  const none = t(AT_HOME ? "signedIn.outsideNone" : "signedIn.one");
  const some = AT_HOME ? "signedIn.outside" : "signedIn.many";
  const text = count > (AT_HOME ? 0 : 1) ? t(some, { n: count, ago: ago(latest) }) : none;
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
    askForKey(t("signIn.spent"));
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
  // Home gives out nothing that opens the outside door.
  if (AT_HOME) byId("device-state").textContent = t("device.outside");
  else if (!handout || handout.ended) await makeLink();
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
    byId("device-problem").textContent = t("device.notMade", { why: whyNotSignedIn(status, data?.code) });
  }
  showDevice();
  byId("device").scrollIntoView({ block: "nearest" });
}

/** What the board says of the last code it made. */
function checkHandout(code) {
  if (!handout || handout.ended) return;
  if (code?.expiresAt !== handout.expiresAt) handout.ended = t("device.newer");
  else if (code.used) handout.ended = t("device.used");
  showDevice();
}

function showDevice() {
  clearTimeout(handoutTimer);
  const left = handout ? Date.parse(handout.expiresAt) - Date.now() - clockAhead : 0;
  if (handout && left <= 0) handout.ended ||= t("device.over");
  const live = Boolean(handout && !handout.ended);
  const url = live && !byId("device").hidden ? handout.url : "";
  if (live) handoutTimer = setTimeout(showDevice, Math.min(left, 10_000));
  // A second less: the two clocks never agree to the last bit.
  const minutes = Math.max(1, Math.ceil(left / 60_000 - 1 / 60));
  byId("device-left").textContent = t("device.left", { n: minutes });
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
  byId("device-how").textContent = here ? t("device.here", { host: hostname }) : t("device.scan");
}

async function copyLink() {
  const state = byId("device-state");
  state.textContent = "";
  try {
    await navigator.clipboard.writeText(handout.url);
    state.textContent = t("device.copied");
  } catch {
    // Over plain HTTP a browser gives no clipboard.
    getSelection().selectAllChildren(byId("device-link"));
    state.textContent = t("device.marked");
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
  return part("svg", { viewBox: `0 0 ${side} ${side}`, role: "img", "aria-label": t("device.qr"), "shape-rendering": "crispEdges" },
    part("rect", { width: side, height: side, fill: "#fff" }), part("path", { d: runs.join(""), fill: "#000" }));
}

// Another tab of this browser signed in or out. A null key is a cleared storage.
window.addEventListener("storage", ({ key }) => {
  if (key === SIGN_IN || key === null) useSignIn(storedSignIn(), "");
});
byId("device-new").hidden = AT_HOME;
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
