"use strict";

// What every part of the board's default page uses (ADR-0009): elements, talking to the board, times. What
// an ask, a file name or an answer says is data: it goes in through `textContent` and nothing else. The
// policy in src/page.rs stands behind that.

/** A quiet poll is answered after 25 s; past this the connection is dead. */
const POLL_LIMIT = 40_000;
const SEND_LIMIT = 20_000;
const PAUSES = [1_000, 2_000, 5_000, 10_000, 30_000];

/** What happened and what to do next, by the board's refusal code. */
const REFUSALS = {
  closed: ["The agent has closed this ask."],
  removed: ["This ask was removed."],
  not_found: ["This ask is no longer on the board."],
  stale: ["The agent has replaced this ask with a new question."],
  ask_corrected: ["The question has changed since you opened it.", "Read it again."],
  end_moved: ["This ask was reopened and answered again since."],
  invalid: ["This option is no longer there.", "Choose another one."],
  too_big: ["Your text is too long.", "Shorten it and send again."],
  too_long: ["What the template adds is too long.", "Shorten it in the template, or remove it."],
  unknown_template: ["This board doesn't have the template of this ask."],
  disk_full: ["The board's disk is full.", "Free some space, then try again."],
  busy: ["The board is busy.", "Try again in a moment."],
  stopping: ["The board is stopping.", "Try again in a moment."],
  too_slow: ["The connection is too slow.", "Try again."],
  signed_out: ["Your sign-in has ended.", "Sign in again."],
  not_owner: ["Only the owner can do this."],
  needs_passkey: ["This ask needs your passkey, and this board can't check one yet."],
  internal: ["Something went wrong on the board. Its log says what."],
};
/** For what may have been done all the same: the next reading of the board tells. */
const NO_REPLY = "No reply from the board. Once it is back, this page shows whether it was done.";
const UNKNOWN = ["The board didn't accept this.", "Reload the page and try again."];
/** After these the ask takes no answer any more, so the owner must see them even once it is gone. */
const FINAL = new Set(["closed", "removed", "not_found", "stale"]);

const byId = (id) => document.getElementById(id);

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

/** Waits until there is something new, or with `now` for nothing. */
async function readBoard(signal, now = cursor === null) {
  const known = signInsMade === null ? "" : `&signIns=${signInsMade}&beside=${beside}`;
  const query = now ? "" : `?since=${cursor}${known}`;
  const { status, data } = await request(`board${query}`, POLL_LIMIT, { signal }).catch(() => {
    throw new Unreadable("No connection. Trying again…");
  });
  if (status !== 200 || !Array.isArray(data?.asks)) {
    throw new Unreadable("The board can't be read. Trying again…");
  }
  return data;
}

/**
 * Sends a change. `{ saved }` once the board has taken it: what `taken` makes of its reply. Else
 * `{ text, code }` for the owner, or `{ text, lost }` when nothing came back.
 */
async function change(path, body, taken, notSaved, lost = NO_REPLY) {
  let reply;
  try {
    reply = await request(path, SEND_LIMIT, post(body));
  } catch {
    return { text: lost, lost: true };
  }
  // Not any 2xx: a proxy or a guest network can answer 200 with a page of its own.
  const saved = taken(reply);
  if (saved) return { saved };
  return refusal(reply.data?.code ?? "unknown", notSaved);
}

/** What the owner reads for the board's `code`: what happened, that nothing was saved, what to do. */
function refusal(code, notSaved) {
  // Another tab has signed in again already: no form comes up, and trying again is enough.
  if (code === "signed_out" && signIn) return { code, text: `${notSaved} Try again.`, why: "Try again." };
  const [happened, next = ""] = Object.hasOwn(REFUSALS, code) ? REFUSALS[code] : UNKNOWN;
  return { code, text: `${happened} ${notSaved} ${next}`.trim(), why: happened };
}

const isDone = ({ status }) => status === 204;

// ---- on the screen ----

/** The list, the question and the answer beside each other, each scrolling by itself. As in board.css. */
const wide = matchMedia("(width >= 760px)");

/** What scrolls this: its column, or the page where there is only one. */
const scrollerOf = (node) => (wide.matches && node.closest(".column")) || document.documentElement;

/** What the owner is writing stays where it is on the screen, whatever comes in above it. */
function inPlace(change) {
  const field = document.activeElement?.closest("textarea");
  const before = field?.getBoundingClientRect().top;
  change();
  if (!field?.offsetParent) return;
  const scroller = scrollerOf(field);
  const moved = () => field.getBoundingClientRect().top - before;
  scroller.scrollBy(0, moved());
  if (moved() < 1) return;
  // It ends too early to scroll that far.
  setRoom(scroller, (rooms.get(scroller) ?? 0) + Math.ceil(moved()));
  scroller.scrollBy(0, moved());
}

/** Kept free at the end of what scrolls until the owner has scrolled up from it. */
const rooms = new WeakMap();

function setRoom(scroller, pixels) {
  rooms.set(scroller, pixels);
  scroller.style.setProperty("--room", `${pixels}px`);
}

// A column tells it only on the way down.
window.addEventListener("scroll", ({ target }) => {
  const scroller = target === document ? document.documentElement : target;
  const room = rooms.get(scroller);
  if (room && scroller.scrollTop + scroller.clientHeight <= scroller.scrollHeight - room) setRoom(scroller, 0);
}, { capture: true, passive: true });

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

/** "today, 09:12", "yesterday, 18:40", "20 December". */
function dayAndTime(at) {
  const then = new Date(at);
  const now = new Date(Date.now() + clockAhead);
  const days = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(then).setHours(0, 0, 0, 0)) / 86_400_000);
  if (days > 1) return then.toLocaleDateString("en-GB", { day: "numeric", month: "long" });
  return `${days === 1 ? "yesterday" : "today"}, ${then.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" })}`;
}
