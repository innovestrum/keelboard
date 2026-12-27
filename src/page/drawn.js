"use strict";

// What agents write as in a chat, drawn: bold, code, headings, lists and tables (ADR-0009). It is a text of an ask, so
// each piece of it goes in through `textContent`. All else stays as it was written, and so does what may be no mark:
// `*.rs`, `2 * 3 * 4`, a lone `|`, "3." at the start of a line.

/** A piece of code in a text, as agents mark it. */
const FENCED = /^( *)(`{3,}|~{3,}(?!~))[^`\n]*\n([\s\S]*?)\n?^(?:\1)? {0,3}\2\s*?$/gm;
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

/** A text in its paragraphs and what stands between them. One without marks is one paragraph, as it is. */
function drawBlocks(text, className = "") {
  const views = [];
  let end = 0;
  for (const { 0: { length }, 3: code, index } of text.matchAll(FENCED)) {
    views.push(...blocksOf(text.slice(end, index), className), el("pre", { textContent: code, className }));
    end = index + length;
  }
  const rest = text.slice(end);
  if (OPEN.test(rest)) return [...views, el("p", { textContent: end ? rest.trim() : text, className })];
  views.push(...blocksOf(rest, className));
  return views.some(({ tagName }) => tagName !== "P") ? views : [holding("p", text, className)];
}

/** Puts it where a line has begun already. */
function drawInto(node, text) {
  const [first, ...rest] = drawBlocks(text);
  node.replaceChildren(...(first.tagName === "P" ? first.childNodes : [first]), ...rest);
}

function blocksOf(text, className) {
  const lines = text.split(/\r?\n/);
  const isSigned = SIGNED.test(text);
  const views = [];
  let plain = [];
  const endPlain = () => {
    const words = plain.join("\n").trim();
    if (words) views.push(holding("p", words, className));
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
    list.append(holding("li", item.text));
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
