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

/** A command as it is asked about, longer than a line. */
const COMMAND = `(cd "$(mktemp -d)" && curl -fsSLO "https://example.org/raw/main/tools/{get.sh,program.txt}" && sh get.sh)`;
const SCRIPT = `// It's the last one
async function last(shop) {
  const all = await load("prices.json");
  return all.slice(-1);
}`;
const RUST = `fn first<'a>(all: &'a str, more: 'static) {
  all.split('"').join('\\'') // the "first", it's
}`;
const PYTHON = `# don't
half = n // 2 + f'{n}!' + x + 'b'
"""For
all"""`;
const SHELL = `git commit -m "fix: in

for all" && ls src/**/*.rs /* https://example.org/ # end
sed 's/a/b/' in.txt && echo 'a ' ; rm -r /tmp/2024/01/for/x ; echo ' '`;
const LOOP = `'outer: loop {
  break 'outer;
}`;
/** Nobody says what it is. */
const UNNAMED = `// it's for all: loop
style.position = 'static';
const said = 'wait for it // 2';
run(said, "step 3");`;
const FIGURES = `EUR  50   free for "all"
EUR  20   ${"wide ".repeat(40)}`;
const fenced = (name, code) => `\`\`\`${name}\n${code}\n\`\`\``;
/** The pieces with a colour in the blocks of `root`, by block. */
const coloured = (root) => `[...${root}.querySelectorAll(".code")].map((block) => [...block.querySelectorAll("pre span")].map((n) => n.className[0] + ":" + n.textContent))`;
const codes = (root) => `[...${root}.querySelectorAll(".code pre")].map((n) => n.textContent)`;

/** None of these is a mark, so not a letter goes. */
const PLAIN = [
  "2 * 3 * 4 and a lone * or | or # or ` or ** too", "*.rs, src/**/*.rs and tests/**/*.mjs, **/*.md", "f(*args, **kwargs), g(**kwargs), 2**3 and 4**5",
  "snake_case, __init__, _one_ and *two*", "м`яч і п`ять, м**ч і п**ять", "+ no new dependency\n- 40 KiB more", "- slow\n- old\n+ cheap\n+ known",
  "```sh\n# wipes `date`\n- a\n- b", "3. December is the day.", "* without the rent", "Since\n1986. A year.\n1987. Another.",
  "| a | b |", "one | two\nthree | four", "#123 is done, C# isn't", "-v\n-q", "> quoted\n\n---", "[a link](https://example.org) ![a picture](x.png)",
  "\n  two  spaces\n\n\nand lines \n",
];

export function drawnChecks({ push, openTab, fresh, settled, size, card, go, tapAt, clipboard }) {
  /** Without the classes, the boxes and the buttons, which say how it looks. */
  const inside = (root, where) => `${root}.querySelector('${where}').innerHTML.replace(/<button.*?<\\/button>|<\\/?div[^>]*>| class="[^"]*"/g, "")`;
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

    async "code: it is a block when it stands alone or is long, and has colours only where they are right"() {
      await fresh();
      const text = `Run:\n\n\`${COMMAND}\`\n\nIt is in \`~/bin\`, and \`a b\` ends it.\n\n\`stop now\`.\n${[fenced("js", SCRIPT), fenced("Rust,ignore", RUST), fenced("python", PYTHON), fenced("sh", SHELL), fenced("", SCRIPT), fenced("", FIGURES), fenced("text", SCRIPT), fenced("", UNNAMED), fenced("", RUST), fenced("", LOOP)].join("\n")}`;
      const words = "`for x in 1; do echo 'x'; done`\nThen \`".replaceAll("\\", "") + `${COMMAND}\`, and again.\n- \`a.rs\`\n- See \`${COMMAND}\`\n\n(run \`${COMMAND}\` once) \`fix: don't look for it\`\n**Never run \`${COMMAND}\` today**`;
      const ask = { context: [text], why: words, options: [{ key: "a", label: "Keep", detail: words }] };
      await push("one", ask);
      await settled("old", ask);
      const page = await openTab();
      await page.load();
      await page.until("the ask shows", card("one"));
      const strings = [`s:"$(mktemp -d)"`, `s:"https://example.org/raw/main/tools/{get.sh,program.txt}"`];
      const script = ["c:// It's the last one", "w:async", "w:function", "w:const", "w:await", `s:"prices.json"`, "w:return", "n:1"];
      const rust = ["w:fn", `c:// the "first", it's`];
      const context = [strings, [], script, rust, ["c:# don't", "n:2", "s:'{n}!'", "s:'b'", `s:""`, `s:"For\nall"`, `s:""`],
        [`s:"fix: in\n\nfor all"`, "c:# end", "s:'s/a/b/'", "s:'a '", "s:' '"], script, [], [], ["c:// it's for all: loop", "s:'static'", "w:const", "s:'wait for it // 2'", `s:"step 3"`], rust, ["w:break"]];
      const short = [["w:for", "w:in", "w:do", "s:'x'", "w:done"], strings, strings];
      const entry = `document.getElementById("archive-entry")`;
      for (const root of [card("one"), entry]) {
        if (root === entry) {
          await go(page, "#archive/old");
          await page.until("the old one shows", `${entry}?.querySelector(".option")`);
        }
        const at = (where) => `${root}.querySelector('${where}')`;
        assert.deepEqual(await page.get(codes(at(CONTEXT))), [COMMAND, "stop now", SCRIPT, RUST, PYTHON, SHELL, SCRIPT, FIGURES, SCRIPT, UNNAMED, RUST, LOOP]);
        assert.deepEqual(await page.get(coloured(at(CONTEXT))), context);
        assert.deepEqual(await page.get(`[...${at(CONTEXT)}.children].filter((n) => n.tagName === "P").map((n) => n.textContent)`), ["Run:", "It is in ~/bin, and a b ends it."]);
        for (const where of ['[data-part="why"] bdi', ".option .muted"]) {
          assert.deepEqual(await page.get(codes(at(where))), ["for x in 1; do echo 'x'; done", COMMAND, COMMAND], where);
          assert.deepEqual(await page.get(coloured(at(where))), short, where);
          assert.equal(await page.get(`${at(where)}.querySelector("ul").children[0].innerHTML`), "<code>a.rs</code>");
          assert.deepEqual(await page.get(`[...${at(where)}.querySelectorAll(":not(li) > code")].map((n) => n.textContent)`), [COMMAND, "fix: don't look for it", COMMAND], "beside other words it stays there");
          assert.equal(await page.get(`${at(where)}.querySelector("strong").textContent`), `Never run ${COMMAND} today`);
        }
      }
      return page;
    },

    async "code: the button copies it as it was written, and chooses nothing"() {
      await fresh();
      const ask = { context: [fenced("js", SCRIPT), fenced("", FIGURES)], options: [{ key: "a", label: "Keep", detail: `\`${COMMAND}\`` }, { key: "b", label: "Drop" }] };
      await push("one", ask);
      await settled("old", ask);
      const button = (at) => `[...document.querySelectorAll(".code button")].filter((n) => n.offsetParent)[${at}]`;
      const middle = (page, at) => page.get(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))((${button(at)}.scrollIntoView({ block: "center" }), ${button(at)}.getBoundingClientRect()))`);
      const chosen = `document.querySelectorAll(".option input:checked").length`;
      let page;
      for (const phone of [true, false]) {
        await page?.close();
        page = await openTab({ phone });
        await page.before(clipboard);
        await page.load();
        await page.until("the ask shows", card("one"));
        // Too soon after it has opened a press may have been meant for the ask before.
        await page.until("it can be pressed", "performance.now() - ledAt > UNREAD");
        const names = (await page.spoken()).filter(({ role, name }) => role === "button" && name === "Copy the code");
        assert.equal(names.length, 3);
        for (const [at, code] of [SCRIPT, FIGURES, COMMAND].entries()) {
          const spot = await middle(page, at);
          if (phone) await tapAt(page, spot);
          else for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, ...spot, button: "left", clickCount: 1 });
          await page.until("it is copied", `window.copied === ${JSON.stringify(code)} && ${button(at)}.textContent === "Copied."`);
          assert.equal(await page.get(`document.getElementById("announcer").textContent`), "Copied.");
        }
        if (phone) {
          const small = `[...document.querySelectorAll(".code button")].filter((n) => n.offsetParent && (n.offsetWidth < 44 || n.offsetHeight < 44 || n.getBoundingClientRect().bottom > n.parentNode.getBoundingClientRect().bottom)).length`;
          assert.equal(await page.get(small), 0, "too small for a thumb");
        }
        for (const key of phone ? [] : ["Space", "Enter"]) {
          await page.get(`window.copied = ""; ${button(2)}.focus()`);
          await page.press(key);
          await page.until(`${key} copies`, `window.copied === ${JSON.stringify(COMMAND)}`);
        }
        assert.equal(await page.get(chosen), 0, "it chooses the option");
      }
      await page.until("its sign is back", `${button(2)}.querySelector("svg") && !${button(2)}.textContent`);

      await go(page, "#archive/old");
      await page.until("the old one shows", `document.getElementById("archive-entry")?.querySelector(".option")`);
      await page.get(`${button(2)}.click()`);
      await page.until("it is copied there", `window.copied === ${JSON.stringify(COMMAND)}`);
      // As over plain HTTP.
      await page.get(`navigator.clipboard.writeText = undefined; ${button(1)}.click()`);
      await page.until("it is selected", `getSelection().toString() === ${JSON.stringify(FIGURES)} && ${button(1)}.textContent === "Selected. Copy it from there."`);
      return page;
    },

    async "code: hostile code stays text, and the worst takes no time"() {
      await fresh();
      const nasty = `"<img src=x onerror=pwn()>" // </pre><script>pwn()</script>\n'javascript:pwn()' \u202Eabc\u2066 if ${"w".repeat(900)};\nhttps://example.org/{};`;
      const line = nasty.replaceAll("\n", " ");
      await push("one", { context: [`${fenced("js", nasty)}\n${fenced("", nasty)}\n${fenced("text", nasty)}\n\`${line}\``], options: [{ key: "a", label: "Keep", detail: `\`${line}\`` }] });
      const page = await openTab({ phone: true });
      await page.before("window.ran = 0; window.pwn = () => window.ran++;");
      await page.load();
      await page.until("the ask shows", card("one"));
      await page.get(`${card("one")}.querySelector(".more").click()`);
      assert.deepEqual(await page.get(codes(card("one"))), [nasty, nasty, nasty, line, line]);
      assert.equal(await page.get(`${card("one")}.querySelectorAll(":is(.story, .option) :is(img, script, a)").length + window.ran`), 0);
      assert.equal(await page.get("document.documentElement.scrollWidth"), 375, "the page scrolls sideways");

      const parts = ['"', '"\\', " '", "'a ", "`\\", " /*", "/*", "//", " # ", "for ", "1.", "1_", " ", "\"'`/*\\", '"\n', "`", "`a", "` ", "``a ", "`a\n", `\`${"b".repeat(61)} `, "`a`.", "`a` ", "**", "**a ", "(", "(`a`", "(`(`a", "1. ", "{\n", ";\t", "\n"];
      const slow = await page.get(`${JSON.stringify(parts)}.map((part) => {
        const text = part.repeat(65536 / part.length);
        const from = performance.now();
        for (const rule of [COLOURED, BLOCK]) for (const found of text.matchAll(rule)) window.last = found;
        languageOf("", text);
        return [part, performance.now() - from];
      }).filter(([, took]) => took > 1000)`);
      assert.deepEqual(slow, []);
      const kept = await page.get(`${JSON.stringify(parts)}.map((part) => part.repeat(6000 / part.length)).every((text) => codeBlock(text, "js").firstChild.textContent === text)`);
      assert(kept, "a letter is lost");
      return page;
    },

    async "code: each colour can be read, in both themes and wherever a block stands"() {
      await fresh();
      const text = `${fenced("js", SCRIPT)}\nAnd \`short\` too.`;
      await push("one", { context: [text], options: [{ key: "a", label: "Keep", detail: text }] });
      const page = await openTab();
      await page.load();
      await page.until("the ask shows", card("one"));
      for (const value of ["light", "dark"]) for (const chosen of [false, true]) {
        await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value }] });
        await page.get(`${card("one")}.querySelector(".option input").checked = ${chosen}`);
        const contrasts = await page.get(`(() => {
          const context = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
          const light = (...colours) => {
            for (const colour of colours) {
              context.fillStyle = colour;
              context.fillRect(0, 0, 1, 1);
            }
            const [r, g, b] = [...context.getImageData(0, 0, 1, 1).data].map((v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
            return 0.2126 * r + 0.7152 * g + 0.0722 * b;
          };
          return [...${card("one")}.querySelectorAll(".code :is(pre, span, button), p > code")].map((node) => {
            const ground = [];
            for (let at = node; at; at = at.parentElement) ground.unshift(getComputedStyle(at).backgroundColor);
            const [a, b] = [light(...ground), light(...ground, getComputedStyle(node).color)].sort((one, other) => other - one);
            return [node.className || node.tagName, (a + 0.05) / (b + 0.05)];
          });
        })()`);
        assert.equal(new Set(contrasts.map(([what]) => what)).size, 7, contrasts.join("; "));
        assert.deepEqual(contrasts.filter(([, contrast]) => contrast < 4.5), [], `${value}, chosen: ${chosen}`);
      }
      return page;
    },

    async "code: a block stays in one column, wraps if it is code, and is never hidden from the keyboard"() {
      await fresh();
      const words = "Some words before. ".repeat(30);
      const text = [words, fenced("js", `${SCRIPT}\n// ${"long ".repeat(60)}`), words, `\`${COMMAND}\``, words, fenced("", FIGURES), words, fenced("sh", "ls\n".repeat(90))].join("\n\n");
      await push("one", { context: [text], options: [{ key: "a", label: "Keep", detail: `\`${COMMAND}\`` }] });
      const page = await openTab();
      await page.load();
      await page.until("the ask shows", card("one"));
      const blocks = `[...${card("one")}.querySelectorAll(".code")]`;
      for (const [width, height] of [[2250, 1115], [1700, 900], [1000, 700], [375, 800]]) {
        await size(page, width, height);
        const which = `${width} × ${height}`;
        assert.equal(await page.get("document.documentElement.scrollWidth"), width, `${which}: the page scrolls sideways`);
        assert.deepEqual(await page.get(`${blocks}.map((node) => node.getClientRects().length)`), [1, 1, 1, 1, 1], `${which}: one is split`);
        assert(await page.get(`${blocks}.every((node) => node.getBoundingClientRect().right <= node.closest(".column").getBoundingClientRect().right)`), `${which}: one leaves its column`);
        assert.deepEqual(await page.get(`${blocks}.map(({ firstChild: { scrollWidth, clientWidth } }) => scrollWidth > clientWidth)`), [false, false, true, false, false], `${which}: what wraps`);
      }
      const last = `${blocks}[3].querySelector("button")`;
      const isSeen = `((box) => document.elementFromPoint(box.x + 5, box.y + 5)?.closest("button"))(${last}.getBoundingClientRect()) === ${last}`;
      assert.equal(await page.get(isSeen), false, "the text isn't folded");
      await page.get(`${blocks}[0].querySelector("button").focus()`);
      // One that scrolls is a stop of its own.
      await page.press("Tab", "Tab", "Tab", "Tab");
      await page.until("the last one is reached and seen", `document.activeElement === ${last} && ${isSeen}`);
      assert.equal(await page.get(`${card("one")}.querySelector(".more").ariaExpanded`), "true", "the page says that it is folded");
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
