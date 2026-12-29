"use strict";

// What agents write as in a chat, drawn: bold, code, headings, lists and tables (ADR-0009). It is a text of an ask, so
// each piece of it goes in through `textContent`. All else stays as it was written, and so does what may be no mark:
// `*.rs`, `2 * 3 * 4`, a lone `|`, "3." at the start of a line.

/** A piece of code in a text, as agents mark it. */
const FENCED = /^( *)(`{3,}|~{3,}(?!~))([^`\n]*)\n([\s\S]*?)\n?^(?:\1)? {0,3}\2\s*?$/gm;
/** One that doesn't end: what is code there, and what isn't, can't be told. */
const OPEN = /^ *(`{3,}|~{3,}(?!~))[^`\n]*$/m;
const HEADING = /^ {0,3}#{1,6}\s+(\S.*)$/;
const ITEM = /^(\s*)(?:[-*]|(\d{1,3})[.)])\s+(\S.*)$/;
/** Beside a plus a "-" is a minus: for and against, or old and new. */
const SIGNED = /^[ \t]*\+ /m;
/** The line below the first of a table. */
const RULE = /^:?-+:?$/;
/** Code, or bold with code in it. Neither begins in a word, where "`" can be an apostrophe, and bold not at a path. */
const PIECE = /(?<![\w\p{sc=Cyrillic}`])(`+)(?!`)(.*?[^`])\1(?!`)|(?<![\w\p{sc=Cyrillic}/\\*])\*\*(?![\s*/])((?:`[^`\n]+`|[^*`\n]|\*(?!\*))+)(?<![\s/])\*\*(?![\w*/])/gu;

/** Code as a block: longer than a line of the narrowest column, or alone on its line. Any other is passed over. */
const BLOCK = /\*\*.+?\*\*|\((?:`[^`\n]*`|[^()`\n])*\)|(?<=^|[^\s*+-] )(?<!^\d+[.)] )`([^`\n]{61,})`[.,;:]*(?=\s|$)|^[ \t]*`([^`\n]+)`[.,;:]?[ \t]*$|(?<!`)`[^`\n]+`/gm;
/** After the fence these bring colours. */
const KNOWN = /^\s*([cm]?[jt]sx?|\w*script|rust|rs|go|c|h|cpp|cs|java|kotlin|swift|json|py|python|\w*sh|shell|toml)(?![\w-])/i;
/** What has no end matches too, so no input is read twice. */
const COLOURED = /(?<comment>(?<!\S)(?:\/\/.*|#\s.*|\/\*[^]*?(?:\*\/|$)))|(?<string>(?<q>["`]|(?<![\p{L}\d_](?<!\b[bfr]))')(?:\\[^]|(?!\k<q>)[^\\])*(?<end>\k<q>?))|(?<![\w$.-])(?<word>as|async|await|break|case|catch|class|const|continue|def|do|done|elif|else|enum|esac|export|false|False|fi|finally|fn|for|from|func|function|if|impl|import|in|let|mut|new|nil|None|null|pub|raise|return|self|static|struct|switch|then|this|throw|true|True|try|var|while|with)(?![\w$.-])|(?<![\w.$])(?<number>\d[\d_.]*)\b/gu;

/** A text in its paragraphs and what stands between them. One without marks is one paragraph, as it is. */
function drawBlocks(text, className = "") {
  const views = [];
  let end = 0;
  for (const { 0: { length }, 3: name, 4: code, index } of text.matchAll(FENCED)) {
    views.push(...blocksOf(text.slice(end, index), className), codeBlock(code, languageOf(name, code)));
    end = index + length;
  }
  const rest = text.slice(end);
  if (OPEN.test(rest)) return [...views, el("p", { textContent: end ? rest.trim() : text, className })];
  views.push(...blocksOf(rest, className));
  return views.some(({ tagName }) => tagName !== "P") ? views : [holding("p", text, className)];
}

/** Puts it where a line has begun already. */
function drawInto(node, text, views = drawBlocks(text)) {
  const [first, ...rest] = views;
  node.replaceChildren(...(first.tagName === "P" ? first.childNodes : [first]), ...rest);
}

function blocksOf(text, className) {
  const lines = text.split(/\r?\n/);
  const isSigned = SIGNED.test(text);
  const views = [];
  let plain = [];
  const endPlain = () => {
    views.push(...proseOf(plain.join("\n"), className));
    plain = [];
  };
  for (let at = 0; at < lines.length; ) {
    const block = headingAt(lines, at) ?? tableAt(lines, at) ?? (isSigned ? null : listAt(lines, at));
    if (block) {
      endPlain();
      views.push(...block.views);
      at = block.end;
    } else plain.push(lines[at++]);
  }
  endPlain();
  return views;
}

/** Paragraphs and blocks of code. In a list only long code is one. */
function proseOf(text, className, isItem) {
  const views = [];
  let end = 0;
  const drawTo = (to) => {
    const words = text.slice(end, to).trim();
    if (words) views.push(holding("p", words, className));
  };
  for (const { 0: { length }, 1: long, 2: alone, index } of text.matchAll(BLOCK)) {
    const code = long ?? (!isItem && alone);
    if (!code) continue;
    drawTo(index);
    views.push(codeBlock(code, "piece"));
    end = index + length;
  }
  drawTo();
  return views;
}

/** Without a name, two lines end as only code does. */
const languageOf = (name, code) => (name.trim() ? KNOWN.exec(name)?.[1] : code.match(/[;{}]$/gm)?.length > 1 && (/[<&]'\w|'static[^']|'\w+: loop/.test(code) ? "rs" : "js"));

/** Without a language it may be a drawing, and scrolls. */
function codeBlock(code, language) {
  const pre = el("pre", { textContent: language ? "" : code });
  if (language) colour(pre, code, language);
  const button = el("button", { type: "button", ariaLabel: t("code.copy") }, icon("copy"));
  button.addEventListener("click", async () => {
    button.textContent = await copyText(pre);
    announce(button.textContent);
    setTimeout(() => button.replaceChildren(icon("copy")), 3_000);
  });
  return el("div", { className: language ? "code wraps" : "code" }, pre, button);
}

/** A wrong colour is worse than none: a piece of a text has one for strings, and with a ";" for words. */
function colour(pre, code, language) {
  // No comment in Python, no string in Rust.
  const plain = /^py|sh|toml/i.test(language) ? /\//g : /^r/i.test(language) ? /'\\?.'|'/g : /$^/;
  let end = 0;
  for (const { 0: { length }, groups, index } of code.replace(plain, (it) => "$".repeat(it.length)).matchAll(COLOURED)) {
    const className = Object.keys(groups).find((kind) => groups[kind]);
    if (!(groups.string ? groups.end : language !== "piece" || (groups.word && code.includes(";")))) continue;
    pre.append(code.slice(end, index), el("span", { className, textContent: code.slice(index, (end = index + length)) }));
  }
  pre.append(code.slice(end));
}

function headingAt(lines, at) {
  const text = HEADING.exec(lines[at])?.[1];
  return text ? { views: [holding("h4", text)], end: at + 1 } : null;
}

const cellsOf = (line) => line.trim().replace(/^\||(?<!\\)\|$/g, "").split(/(?<!\\)\|/).map((cell) => cell.trim().replaceAll("\\|", "|"));

/** A row may have more cells than the first, or fewer: it shows those that it has. */
function tableAt(lines, at) {
  if (![lines[at], lines[at + 1]].every((line) => line?.includes("|"))) return null;
  const [heads, rules] = [cellsOf(lines[at]), cellsOf(lines[at + 1])];
  if (heads.length !== rules.length || !rules.every((rule) => RULE.test(rule))) return null;
  let end = at + 2;
  while (lines[end]?.includes("|")) end++;
  const row = (tag, cells) => el("tr", {}, ...cells.map((cell) => holding(tag, cell)));
  const rows = lines.slice(at + 2, end).map((line) => row("td", cellsOf(line)));
  const table = el("table", {}, el("thead", {}, row("th", heads)), el("tbody", {}, ...rows));
  return { views: [el("div", { className: "grid" }, table)], end };
}

/** One item alone can be a footnote, or a date at the start of a sentence. */
function listAt(lines, at) {
  const items = [];
  let end = at;
  for (let next = at; next < lines.length; next++) {
    const [, room, number, text] = ITEM.exec(lines[next]) ?? [];
    if (text) items.push({ depth: room.replaceAll("\t", "    ").length, number, text });
    else if (!items.length) return null;
    else if (!lines[next].trim()) continue;
    else if (/^\s{2}/.test(lines[next])) items.at(-1).text += `\n${lines[next].trim()}`;
    else break;
    end = next + 1;
  }
  if (items.length < 2) return null;
  const views = [];
  while (items.length) views.push(listOf(items));
  return { views, end };
}

/** Takes from `items` those of one list, with the lists in them. A number stays the one that was written. */
function listOf(items) {
  const [{ depth, number }] = items;
  const list = el(number ? "ol" : "ul");
  while (items[0]?.depth >= depth) {
    if (items[0].depth > depth + 1) {
      list.lastChild.append(listOf(items));
      continue;
    }
    if (Boolean(items[0].number) !== Boolean(number)) break;
    const item = items.shift();
    list.append(el("li"));
    drawInto(list.lastChild, "", proseOf(item.text, "", true));
    if (number) list.lastChild.value = item.number;
  }
  return list;
}

/** An element with a text, in which code and bold are drawn. */
function holding(tag, text, className = "") {
  const pieces = [];
  let end = 0;
  const plain = (to) => to > end && pieces.push(el("span", { textContent: text.slice(end, to) }));
  for (const { 0: { length }, 2: code, 3: bold, index } of text.matchAll(PIECE)) {
    plain(index);
    pieces.push(code ? el("code", { textContent: code }) : holding("strong", bold));
    end = index + length;
  }
  if (!end) return el(tag, { textContent: text, className });
  plain(text.length);
  return el(tag, { className }, ...pieces);
}
