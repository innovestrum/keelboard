"use strict";

// What agents write, on a card and in the archive: the texts of an ask, its options, its files and the
// place where an answer was written down. All of it is hostile until shown as text.

/** An address comes from an ask, so only a stored file's ever becomes `src` or `href`. */
const FILE_URL = /^\/_blob\/[0-9a-f]{32}$/;

/** Fills the parts of the template `texts` and the options; `name` groups the options of one ask. */
function showTexts({ question, why, blocks, context, files, data, options }, ask, name) {
  question.textContent = ask.question;
  for (const [node, text] of [[why, ask.why], [blocks, ask.blocks]]) {
    node.hidden = !text;
    node.querySelector("bdi").textContent = text ?? "";
  }
  context.replaceChildren(...(ask.context ?? []).map((text) => el("p", { textContent: text })));
  files.replaceChildren(...(ask.files ?? []).map(fileView));
  // With a template it is for that one, which shows it or stands in its place.
  data.replaceChildren(...(isObject(ask.data) && !ask.template ? [dataView("Data from the agent", ask.data)] : []));
  options.hidden = !ask.options?.length;
  options.replaceChildren(...(ask.options ?? []).map((option) => optionView(option, option.key === ask.recommended, name)));
}

function optionView({ key, label, detail }, recommended, name) {
  const title = el("span", { className: "label" }, quoted(label));
  if (recommended) title.append(" ", el("span", { className: "tag success", textContent: "Recommended" }));
  const text = el("span", {}, title);
  if (detail) text.append(el("span", { className: "muted", textContent: detail }));
  return el("label", { className: "option" }, el("input", { type: "radio", name, value: key }), text);
}

/** The ask was corrected after this answer, so what the owner chose may have said something else. */
const isOlder = (answer, ask) => answer?.askVersion < ask.version;
const ANSWERED_BEFORE = "Answered before the question changed";

/** The option the owner chose. The agent may have taken it out of the ask since: then its letter. */
const chosenText = ({ options }, choice) => quoted(options?.find(({ key }) => key === choice)?.label ?? choice);

/** A copy of a template, and its parts by name. */
function copyOf(id) {
  const root = byId(id).content.firstElementChild.cloneNode(true);
  root.querySelector("[data-slot=texts]")?.replaceWith(byId("texts").content.cloneNode(true));
  const part = {};
  for (const node of root.querySelectorAll("[data-part]")) part[node.dataset.part] = node;
  return { root, part };
}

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

/** `settle` says no more than this: what the agent does with the answer, the board never hears. */
function endingOf({ removedAt, settledAt, replacedBy }) {
  if (removedAt) return "You have removed this ask.";
  if (settledAt) return "The agent has taken your answer on, and that locks it. The board doesn't hear when the work is done.";
  return replacedBy ? "The agent has replaced this ask with a newer one." : "The agent has withdrawn this ask.";
}

/** Fills the line `record`, if the agent has said where it wrote the answer down. */
function showRecord(line, written) {
  line.hidden = !written;
  const place = line.querySelector("[data-part=recordText]");
  // A new link on each update would take the focus from the old one.
  if (written && place.textContent !== (webAddress(written) ?? written)) place.replaceChildren(recordView(written));
}
