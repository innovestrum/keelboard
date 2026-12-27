// The marks of a chat in the texts of an ask (#205). `check.mjs` runs these with its own helpers.

import assert from "node:assert/strict";

/** Such a question as Claude writes it, with a map, a table and a list. */
const CHAT = `I would take **Market Lane**: it costs half of the square.

\`\`\`
  * station     1 Square
        2 Market Lane
\`\`\`

## The numbers

| Place | On foot from the first shop | Rent, a month | Passers-by, an hour | Rent for each of them |
|---|---|---|---|---|
| 1. Square | 0.5 km, 7 min | 60 000 | 900 | 67 |
| **2. Market Lane** | 2 km, 27 min | 35 000 | 700 | 50 |

- **Square:** the same guests as now.
- **Market Lane:** other people, and near enough:
  1. bring \`stock\` by hand
  2. share the staff

Distances are from a map.`;
const DRAWN = [
  "<p><span>I would take </span><strong>Market Lane</strong><span>: it costs half of the square.</span></p>",
  "<pre>  * station     1 Square\n        2 Market Lane</pre>",
  "<h4>The numbers</h4>",
  "<table><thead><tr><th>Place</th><th>On foot from the first shop</th><th>Rent, a month</th><th>Passers-by, an hour</th><th>Rent for each of them</th></tr></thead>",
  "<tbody><tr><td>1. Square</td><td>0.5 km, 7 min</td><td>60 000</td><td>900</td><td>67</td></tr>",
  "<tr><td><strong>2. Market Lane</strong></td><td>2 km, 27 min</td><td>35 000</td><td>700</td><td>50</td></tr></tbody></table>",
  "<ul><li><strong>Square:</strong><span> the same guests as now.</span></li>",
  "<li><strong>Market Lane:</strong><span> other people, and near enough:</span>",
  '<ol><li value="1"><span>bring </span><code>stock</code><span> by hand</span></li><li value="2">share the staff</li></ol></li></ul>',
  "<p>Distances are from a map.</p>",
].join("");

/** None of these is a mark, so not a letter goes. */
const PLAIN = [
  "2 * 3 * 4 and a lone * or | or # or ` or ** too", "*.rs, src/**/*.rs and tests/**/*.mjs, **/*.md", "f(*args, **kwargs), g(**kwargs), 2**3 and 4**5",
  "snake_case, __init__, _one_ and *two*", "м`яч і п`ять, м**ч і п**ять", "+ no new dependency\n- 40 KiB more", "- slow\n- old\n+ cheap\n+ known",
  "```sh\n# wipes `date`\n- a\n- b", "3. December is the day.", "* without the rent", "Since\n1986. A year.\n1987. Another.",
  "| a | b |", "one | two\nthree | four", "#123 is done, C# isn't", "-v\n-q", "> quoted\n\n---", "[a link](https://example.org) ![a picture](x.png)",
  "\n  two  spaces\n\n\nand lines \n",
];

export function drawnChecks({ push, openTab, fresh, settled, size, card, go }) {
  /** Without the classes and the boxes around tables, which say how it looks. */
  const inside = (root, where) => `${root}.querySelector('${where}').innerHTML.replace(/<\\/?div[^>]*>| class="[^"]*"/g, "")`;
  const CONTEXT = '[data-part="context"]';

  return {
    async "drawn: a question from the chat has its table, lists, headings, bold and code, on a card and in the archive"() {
      await fresh();
      const ask = { context: [CHAT], why: "It ends **today**:\n- one\n- `two`", blocks: "**All**", options: [{ key: "a", label: "**Keep**", detail: "Costs **two** days:\n- `a.rs`\n- b" }] };
      await push("one", ask);
      await settled("old", ask);
      const page = await openTab();
      await page.load();
      await page.until("the ask shows", card("one"));
      const entry = `document.getElementById("archive-entry")`;
      for (const root of [card("one"), entry]) {
        if (root === entry) {
          await go(page, "#archive/old");
          await page.until("the old one shows", `${entry}?.querySelector(".option")`);
        }
        assert.equal(await page.get(inside(root, CONTEXT)), DRAWN);
        assert.equal(await page.get(inside(root, '[data-part="why"] bdi')), "<span>It ends </span><strong>today</strong><span>:</span><ul><li>one</li><li><code>two</code></li></ul>");
        assert.equal(await page.get(inside(root, ".option .muted")), "<span>Costs </span><strong>two</strong><span> days:</span><ul><li><code>a.rs</code></li><li>b</li></ul>");
        assert.equal(await page.get(inside(root, ".option .label bdi")), "**Keep**", "a label is no text to draw");
        assert.equal(await page.get(inside(root, '[data-part="blocks"] bdi')), "**All**");
      }
      return page;
    },

    async "drawn: what may be no mark stays as it was written"() {
      await fresh();
      for (const [at, text] of PLAIN.entries()) await push(`p${at}-`, { why: text, context: [text], options: [{ key: "a", label: "Keep", detail: text }] });
      const page = await openTab();
      await page.load();
      await page.until("the asks show", `document.querySelectorAll(".card").length === ${PLAIN.length}`);
      for (const [at, text] of PLAIN.entries()) {
        const found = await page.get(`['${CONTEXT} > p', '[data-part="why"] bdi', ".option .muted"].map((where) => ${card(`p${at}-`)}.querySelector(where)).map((node) => [node.childNodes.length, node.firstChild.nodeType, node.textContent])`);
        assert.deepEqual(found, Array(3).fill([1, 3, text]), text);
      }
      return page;
    },

    async "drawn: a table and a list stay in one column, and a wide or a long one never leaves its place"() {
      await fresh();
      const rows = (many, cells) => Array.from({ length: many }, (_, at) => `| ${Array(cells).fill(`cell${at}`).join(" | ")} |`).join("\n");
      const tableOf = (many, cells) => `| ${Array(cells).fill("head").join(" | ")} |\n|${"---|".repeat(cells)}\n${rows(many, cells)}`;
      const items = Array.from({ length: 12 }, (_, at) => `- Item ${at} ${"has some words ".repeat(5)}`).join("\n");
      await push("one", { context: [`${"Some words before. ".repeat(20)}\n\n${tableOf(6, 12)}\n\n${tableOf(60, 2)}\n\n${items}\n\nSome words between.\n\n${items}\n\nAnd more.\n\n${items}`], options: [{ key: "a", label: "Keep", detail: tableOf(2, 9) }] });
      const page = await openTab();
      await page.load();
      await page.until("the ask shows", card("one"));
      for (const [width, height] of [[2250, 1115], [1700, 900], [1000, 700], [375, 800]]) {
        await size(page, width, height);
        const which = `${width} × ${height}`;
        assert.equal(await page.get("document.documentElement.scrollWidth"), width, `${which}: the page scrolls sideways`);
        const isInside = `((node) => node.getBoundingClientRect().right <= node.closest(".column").getBoundingClientRect().right)`;
        assert(await page.get(`[...${card("one")}.querySelectorAll(".grid")].every(${isInside})`), `${which}: a table leaves its column`);
        assert.deepEqual(await page.get(`[...${card("one")}.querySelectorAll(".story :is(ul, .grid)")].map((node) => node.getClientRects().length)`), [1, 1, 1, 1, 1], `${which}: one is split`);
        if (width === 375) assert(await page.get(`(({ scrollWidth, clientWidth }) => scrollWidth > clientWidth)(${card("one")}.querySelector(".grid"))`), "the wide table is squeezed");
        const lies = `(() => {
          const boxes = [...${card("one")}.querySelectorAll('${CONTEXT} > *')].map((node) => node.getBoundingClientRect());
          return boxes.some((a, at) => boxes.slice(at + 1).some((b) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1));
        })()`;
        assert.equal(await page.get(lies), false, `${which}: one lies over another`);
      }
      return page;
    },

    async "drawn: a text made to be large draws no more than it has"() {
      await fresh();
      const texts = [`|a|\n|-|\n${"|".repeat(2900)}${"\n|".repeat(1400)}`, "  - a\n- b\n".repeat(550), Array.from({ length: 74 }, (_, at) => `${"  ".repeat(at)}- a`).join("\n"), "**a** `b` ".repeat(550)];
      await push("one", { context: texts });
      const page = await openTab({ phone: true });
      await page.load();
      await page.until("the ask shows", card("one"));
      // Folded, it would hide what is too wide.
      await page.get(`${card("one")}.querySelector(".more").click()`);
      assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "the page scrolls sideways");
      const drawn = await page.get(`${card("one")}.querySelector('${CONTEXT}').querySelectorAll("*").length`);
      assert(drawn > 4000 && drawn < texts.join("").length, `${drawn} elements`);
      return page;
    },
  };
}
