"use strict";

// What agents write, on a card and in the archive: the texts of an ask, its options, its files and the
// place where an answer was written down. All of it is hostile until shown as text.

/** An address comes from an ask, so only a stored file's ever becomes `src` or `href`. */
const FILE_URL = /^\/_blob\/[0-9a-f]{32}$/;

/** Fills the parts of the template `texts`, the question and the options; `name` groups the options of one ask. */
function showTexts({ question, refs, story, why, blocks, context, files, data, options }, ask, name) {
  question.textContent = ask.question;
  refs.replaceChildren(...Object.entries(ask.refs ?? {}).map(refView).filter(Boolean));
  refs.hidden = !refs.childElementCount;
  // One of these may go on in the next column. A shorter one stays whole.
  const isLong = (text) => linesIn([text]) > LONG;
  for (const [node, text] of [[why, ask.why], [blocks, ask.blocks]]) {
    node.hidden = !text;
    node.classList.toggle("breaks", isLong(text ?? ""));
    node.querySelector("bdi").textContent = text ?? "";
  }
  const said = [ask.why, ask.blocks, ...(ask.context ?? [])].filter(Boolean);
  story.toggleAttribute("data-wordy", linesIn(said) > LONG);
  // Two texts stand in two columns, and not in two of three.
  story.style.setProperty("--columns", said.length === 2 ? 2 : 3);
  context.replaceChildren(...(ask.context ?? []).flatMap((text) => paragraphs(text, isLong(text) ? "breaks" : "")));
  files.replaceChildren(...(ask.files ?? []).map(fileLine).filter(Boolean));
  // With a template it is for that one, which shows it or stands in its place.
  data.replaceChildren(...(isObject(ask.data) && !ask.template ? [dataView(t("ask.data"), ask.data)] : []));
  options.hidden = !ask.options?.length;
  options.setAttribute("role", ask.several ? "group" : "radiogroup");
  options.classList.toggle("many", ask.several === true);
  const views = (ask.options ?? []).map((option) => optionView(option, option.key === ask.recommended, name, ask.several));
  if (ask.several) {
    const none = optionView({ key: "", label: t("options.noneOfThese") }, false, name, true);
    none.classList.add("none");
    views.unshift(el("p", { className: "muted", textContent: t("options.several") }));
    views.push(none);
  }
  options.replaceChildren(...views);
}

/** A piece of code in a text, as agents mark it. */
const FENCED = /^(`{3,}|~{3,})[^`\n]*\n([\s\S]*?)\n?^\1$/gm;

/** A text in its paragraphs. In code each letter is as wide as the other, and each space stays. */
function paragraphs(text, className) {
  const views = [];
  const plain = (words) => el("p", { textContent: words, className });
  let end = 0;
  for (const { 0: { length }, 2: code, index } of text.matchAll(FENCED)) {
    if (text.slice(end, index).trim()) views.push(plain(text.slice(end, index).trim()));
    views.push(el("pre", { textContent: code, className }));
    end = index + length;
  }
  if (!end) return [plain(text)];
  return text.slice(end).trim() ? [...views, plain(text.slice(end).trim())] : views;
}

function optionView({ key, label, detail }, recommended, name, several = false) {
  const title = el("span", { className: "label" }, quoted(label));
  if (recommended) title.append(" ", el("span", { className: "tag success", textContent: t("frame.recommended") }));
  const text = el("span", {}, title);
  if (detail) text.append(el("span", { className: "muted", textContent: detail }));
  return el("label", { className: "option" }, el("input", { type: several ? "checkbox" : "radio", name, value: key }), text);
}

/** A text far longer than this many lines folds to them in one column. In board.css they are `--lines`. */
const FOLDED = 9;
/** So many more it may have before that is worth a button. */
const SPARE = 4;

/** What is a long text elsewhere too. */
const LONG = FOLDED + SPARE;
/** About so many letters stand in one line of 72ch. */
const LINE = 80;
/** By the letters, and not as drawn: where the text stands goes by this, and must not change it in turn. */
const linesIn = (texts) => texts.flatMap((text) => text.split("\n")).reduce((sum, line) => sum + Math.max(1, Math.ceil(line.length / LINE)), 0);

/** The question, the options and what each leads to stand outside it, and never fold. */
function foldLong({ story, more }) {
  const unfold = (all) => {
    story.classList.toggle("all", all);
    more.ariaExpanded = String(all);
    more.textContent = all ? t("ask.showLess") : t("ask.showText");
  };
  unfold(false);
  more.addEventListener("click", () => unfold(!story.classList.contains("all")));
  story.style.setProperty("--lines", FOLDED);
  // Its own height changes with that, what is in it doesn't.
  new ResizeObserver(() => {
    const lines = story.scrollHeight / parseFloat(getComputedStyle(story).lineHeight);
    story.classList.toggle("long", lines > LONG);
  }).observe(story);
}

/** The text and what is shown, once they stand beside each other: one higher than the column stays when its end is in sight. */
function letStay(thing) {
  const sides = [...thing.children];
  const fit = new ResizeObserver(() => {
    const { paddingTop, paddingBottom } = getComputedStyle(thing);
    const room = thing.clientHeight - parseFloat(paddingTop) - parseFloat(paddingBottom);
    for (const side of sides) side.style.setProperty("--stay", `${Math.min(0, room - side.offsetHeight)}px`);
  });
  for (const node of [thing, ...sides]) fit.observe(node);
}

/** The ask was corrected after this answer, so what the owner chose may have said something else. */
const isOlder = (answer, ask) => answer?.askVersion < ask.version;

/** What the owner chose. The agent may have taken it out of the ask since: then its letter. */
const chosenText = (ask, choice) => quoted(labelOf(ask, choice) ?? (ask.several ? [...choice].join(", ") : choice));

/** A copy of a template, and its parts by name. */
function copyOf(id) {
  const root = byId(id).content.firstElementChild.cloneNode(true);
  for (const slot of root.querySelectorAll("[data-slot]")) slot.replaceWith(byId(slot.dataset.slot).content.cloneNode(true));
  const part = {};
  for (const node of root.querySelectorAll("[data-part]")) part[node.dataset.part] = node;
  if (part.story) foldLong(part);
  const thing = root.querySelector(".thing");
  if (thing) letStay(thing);
  return { root, part };
}

/**
 * The address in a text of an agent, if the whole of it is one a click may open: no user name that looks like
 * another host, and not this board, which acts on some links to itself.
 */
function webAddress(text, protocols = ["https:"]) {
  if (/\s/.test(text) || !URL.canParse(text)) return null;
  const address = new URL(text);
  const { protocol, username, password, href } = address;
  return protocols.includes(protocol) && !username && !password && !isThisBoard(address) ? href : null;
}

/** Also by another name of this computer, on which the board answers to each. */
function isThisBoard({ origin, hostname, port }) {
  if (origin === location.origin) return true;
  return port === location.port && [hostname, location.hostname].every((name) => THIS_COMPUTER.test(name));
}

/** Where the board leads refs by their name, as it is configured: an address with `{}` for the ref's text. */
let refLinks = {};

/** The ref is an address itself, or the board knows where refs of this name lead. */
function refAddress(name, text) {
  const protocols = ["https:", "http:"];
  const own = webAddress(text, protocols);
  if (own || !Object.hasOwn(refLinks, name)) return own;
  // As a part of a path they would lead out of it, also encoded.
  if (/^\.\.?$/.test(text)) return null;
  return webAddress(refLinks[name].replace("{}", () => encodeURIComponent(text)), protocols);
}

/** The host always shows, whole. A ref that leads nowhere is the agent's own, and the owner needn't see it. */
function refView([name, text]) {
  const href = refAddress(name, text);
  if (!href) return null;
  const { host, pathname, search, hash } = new URL(href);
  const isOwn = webAddress(text, ["https:", "http:"]) === href;
  const words = el("span", { className: "ref" }, isOwn ? name : quoted(`${name} ${text}`));
  const where = el("span", { className: "muted" }, host, ...(isOwn ? [el("span", { textContent: pathname + search + hash })] : []));
  return el("a", { href, target: "_blank", rel: "noopener noreferrer", title: href }, words, " ", where);
}

/** A link shows the address that it opens, whole and as the browser reads it. */
function recordView(text, protocols) {
  const href = webAddress(text, protocols);
  return href ? el("a", { href, target: "_blank", rel: "noopener noreferrer", textContent: href }) : quoted(text);
}

/** Our gallery draws these, in a frame of its own. */
const isShown = ({ kind, url }) => ["picture", "sound", "video"].includes(kind) && FILE_URL.test(url);
const hasShown = ({ files }) => Boolean(files?.some(isShown));

/** What the gallery can't do: a frame downloads nothing. A picture can be saved from where it is. */
function fileLine(file) {
  const { name, url, kind } = file;
  if (kind === "missing" || !FILE_URL.test(url)) {
    return el("p", { className: "muted" }, ...tParts("ask.fileGone", { name: quoted(name) }));
  }
  if (kind === "picture") return null;
  return el("a", { className: "file", href: url, download: name }, ...tParts("ask.download", { name: quoted(name) }));
}

/** Claude Code's hook begins a reason or a record so, when the chat had the answer first (ADR-0018). */
const IN_CHAT = "Answered in the chat: ";
/** `MAX_REMARK_CHARS` of the store, to which the hook cuts one that is longer. */
const LONGEST_REMARK = 500;
/** What the owner said there, or nothing. Any agent can write that, so the page says whose word it is. */
function saidInChat({ withdrawReason }, answer) {
  // A relayed answer isn't the owner's here, and says itself whose word it is.
  const text = withdrawReason ?? (isRelayed(answer) ? "" : answer?.record);
  return text?.startsWith(IN_CHAT) ? text.slice(IN_CHAT.length) : "";
}
/** The owner's answer on this board, if the agent has taken another one from the chat. It names both, and hides neither. */
function notCounted(ask, answer) {
  const said = saidInChat(ask, answer);
  if (!said || !ask.settledAt || !answer) return "";
  const { note, words } = answer;
  const choice = chosenIn(answer);
  const option = isOlder(answer, ask) ? t("tag.answeredBefore") : choice !== null && chosenText(ask, choice).textContent;
  const more = [words, note].filter(Boolean).join(" ");
  const here = option && more ? `${option} (note: ${more})` : option || more || t("archive.inTemplate");
  // As the hook writes it: `NONE` is English in any language of the page, and a label with a comma has quotation marks.
  const none = said.slice(0, "none of these".length);
  const isNone = choice === "" && none.toLowerCase() === "none of these";
  const asSaid = (isNone ? here.replace(option, none) : here).replaceAll('"', "");
  const isCut = said.endsWith("…") && charactersIn(IN_CHAT + said) === LONGEST_REMARK;
  const isSame = isCut ? asSaid.startsWith(said.slice(0, -1).replaceAll('"', "")) : asSaid === said.replaceAll('"', "");
  return isSame ? "" : here;
}
/** Its letters may run the other way than the page's, but not turn the page's around. */
const isolated = (text) => `\u2068${inSight(text)}\u2069`;
/** Where the answer was written down. */
const recordOf = (ask, answer) => (saidInChat(ask, answer) ? null : answer?.record);

/** `settle` says no more than this: what the agent does with the answer, the board never hears. */
function endingOf(ask, answer) {
  const { removedAt, settledAt, replacedBy } = ask;
  if (removedAt) return t("ending.removed");
  if (settledAt && isRelayed(answer)) return t("ending.relayed", answer.via);
  const said = saidInChat(ask, answer);
  const here = notCounted(ask, answer);
  if (here) return t(isDirect(answer) ? "ending.programNotCounted" : "ending.notCounted", { said: isolated(said), here: isolated(here) });
  if (said) return t("ending.inChat", { said: isolated(said) });
  if (settledAt) return t("ending.settled");
  return t(replacedBy ? "ending.replaced" : "ending.withdrawn");
}

/** A program has given it, without this page (ADR-0020). */
const isDirect = (answer) => answer?.via?.kind === "direct";

/** The owner gave it elsewhere, says the agent that has put it here (ADR-0021). */
const isRelayed = (answer) => answer?.via?.kind === "relayed";

/** When an answer came, from where and how, in one line. No more than the board has written down. */
function showTrace(line, answer) {
  const text = line.querySelector("[data-part=traceText]");
  line.hidden = !answer;
  text.textContent = answer ? traceOf(answer).join(" · ") : "";
  text.classList.toggle("direct", isDirect(answer));
}

function traceOf({ at, auth, via }) {
  const when = momentOf(at);
  if (isRelayed({ via })) return [when, t("trace.relayed", via)];
  const isFromPage = via?.kind === "page";
  if (!isFromPage && !isDirect({ via })) return [when, t("trace.unknown")];
  const from = auth === "local" ? t("trace.local") : t("trace.outside");
  if (!isFromPage) return [when, from, t("trace.direct")];
  return [when, from, via.browser ? t("trace.browser", via) : t("trace.page")];
}

/** Fills the line `record`, if the agent has said where it wrote the answer down. */
const showRecord = (line, written) => showSource(line, "recordText", written);

/** Fills the line about where the owner gave an answer that was relayed, if the agent has named the place. */
const showOrigin = (line, answer) => showSource(line, "originText", isRelayed(answer) && answer.via.link, ["https:", "http:"]);

/** A line with an agent's text that may be an address. */
function showSource(line, name, written, protocols) {
  line.hidden = !written;
  const place = line.querySelector(`[data-part=${name}]`);
  // A new link on each update would take the focus from the old one.
  if (written && place.textContent !== (webAddress(written, protocols) ?? written)) place.replaceChildren(recordView(written, protocols));
}
