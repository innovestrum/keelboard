// Makes the README's show, assets/show*.svg, and a shorter one for the directory's plugin, out of screenshots of a board
// that is set up for it. How that is done, and what the show has to keep to: docs/develop.md, "The README and its
// pictures". Needs Chrome, ffmpeg and cwebp.
//   node examples/show.mjs http://127.0.0.1:8099
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Browser, until } from "../tests/page/browser.mjs";

const SCENES = [
  ["map", "Place", "places on a map"], ["gate", "Movement", "a gate that opens"], ["days", "Time", "the weeks of a calendar"],
  ["colour", "Colour", "the front of a house in three colours as it gets dark"], ["price", "Numbers", "a chart of what each price brings"],
];
/** Seconds for each scene. */
const EACH = 5.5;
const LOOKS = {
  light: { card: "#ffffff", text: "#1a1f2a", line: "#ccd2dc", accent: "#2459b5" },
  dark: { card: "#1c2028", text: "#e9ebf0", line: "#3a4150", accent: "#8db5fb" },
};
// At 1.6 a wide one has as many pixels as a sharp screen shows of it in the README.
const VERSIONS = [
  { file: "show", theme: "light", width: 1000, height: 640, scale: 1.6 }, { file: "show", theme: "dark", width: 1000, height: 640, scale: 1.6 },
  { file: "show-phone", theme: "light", width: 390, height: 860, scale: 2 }, { file: "show-phone", theme: "dark", width: 390, height: 860, scale: 2 },
];
// In Claude's plugin directory an SVG has to stay below 256 KiB, which takes fewer scenes and fewer colours.
const FOR_THE_PLUGIN = { scenes: SCENES.filter(([name]) => ["map", "gate", "colour"].includes(name)), colours: 256 };
const board = process.argv[2];
const scratch = mkdtempSync(join(tmpdir(), "keelboard-show-"));
/** What a program makes of `input`. Through a file: now and then one that reads a pipe from here waits for its end for ever. */
function convert(input, program, ...args) {
  const file = join(scratch, "input");
  writeFileSync(file, input);
  return execFileSync(program, args.map((arg) => (arg === "INPUT" ? file : arg)), { stdio: ["ignore", "pipe", "inherit"], maxBuffer: 2 ** 28 });
}

/** The screenshots by name, and where the parts are that move. */
async function shoot({ theme, width, height, scale }) {
  // By this flag, and not emulated: or a template is drawn at half its width.
  const browser = await Browser.start([`--force-device-scale-factor=${scale}`, "--force-prefers-reduced-motion", "--hide-scrollbars"]);
  const page = await browser.open(board, { phone: width < 500 });
  const colours = { features: [{ name: "prefers-color-scheme", value: theme }] };
  await page.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 0, mobile: false });
  await page.send("Emulation.setEmulatedMedia", colours);
  // However long it takes: each picture says the same, and none "3 min ago".
  await page.before(`document.addEventListener("DOMContentLoaded", () => { ago = () => t("time.now"); })`);
  const shots = {};
  let frame, at, gate, week, amount;
  const settled = () => new Promise((done) => setTimeout(done, 700));
  async function open(id) {
    await page.leave();
    page.url = `${board}/#${id}`;
    await page.load();
    frame = await browser.frameIn(page, id);
    await frame.send("Emulation.setEmulatedMedia", colours);
    await settled();
    at = await page.get(`(({ x, y }) => ({ x, y }))([...cards.values()].find((card) => card.ask.id === "${id}").stage.frame.getBoundingClientRect())`);
  }
  async function press(selector) {
    const { x, y } = await frame.get(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(document.querySelector("${selector}").getBoundingClientRect())`);
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: at.x + x, y: at.y + y, button: "left", clickCount: 1 });
  }
  const slide = (id, value) => frame.get(`(() => { const slider = document.getElementById("${id}"); slider.value = ${value}; slider.dispatchEvent(new Event("input")); })()`);
  async function shot(name) {
    await page.get("document.activeElement.blur(), scrollTo(0, 0)");
    await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: width - 2, y: 2 });
    await settled();
    shots[name] = Buffer.from((await page.send("Page.captureScreenshot", { format: "png" })).data, "base64");
  }
  /** The next question finds none that is answered already. */
  async function takeBack() {
    await page.get(`[...document.querySelectorAll("button")].find((button) => button.innerText.startsWith("Take back") && button.offsetWidth).click()`);
    await until("the board has it", () => page.get(`!document.querySelector("#list").innerText.includes("Ready")`));
    await settled();
  }

  await open("shop:second-shop");
  await press("button.place");
  await shot("map");
  await takeBack();

  await open("shop:gate");
  await press(".way:nth-child(2) kb-pick");
  await slide("open", 100);
  await shot("gate-open");
  // `show` below draws the leaves itself, as they move.
  await slide("open", 0);
  gate = await frame.get(`(() => {
    const rect = (node) => (({ x, y, width, height }) => [x, y, width, height])(node.getBoundingClientRect());
    const leaves = [...document.querySelectorAll(".leaf")].map((leaf) => { const { e, f } = leaf.getScreenCTM(); return { x: e, y: f, colour: getComputedStyle(leaf).stroke }; });
    const unit = document.querySelector(".leaf").getScreenCTM().a, hinge = getComputedStyle(document.querySelector(".hinge")).fill;
    document.head.append(Object.assign(document.createElement("style"), { textContent: ".leaf { visibility: hidden }" }));
    return { unit, hinge, leaves, slider: rect(document.getElementById("open")), panels: [...document.querySelectorAll("svg")].map(rect) };
  })()`);
  for (const leaf of gate.leaves) Object.assign(leaf, { x: leaf.x + at.x, y: leaf.y + at.y });
  for (const box of [gate.slider, ...gate.panels]) { box[0] += at.x; box[1] += at.y; }
  await shot("gate");
  await takeBack();

  await open("cafe:floor");
  await press("button.week[aria-label*=Recommended]");
  // Drawn by `show` below, as the marker of the amounts is.
  week = await frame.get(`(() => {
    const block = document.getElementById("block"), { x, y, width, height } = block.getBoundingClientRect(), { borderTopWidth, borderTopColor, borderTopLeftRadius } = getComputedStyle(block);
    block.style.visibility = "hidden";
    return { x, y, width, height, border: parseFloat(borderTopWidth), radius: parseFloat(borderTopLeftRadius), colour: borderTopColor, stops: [...document.querySelectorAll("button.week")].map((row) => Math.round(row.getBoundingClientRect().y - y)) };
  })()`);
  week.x += at.x;
  week.y += at.y;
  await shot("days");
  await takeBack();

  await open("music:front");
  await press(".front:nth-child(2)");
  await shot("colour-evening");
  await slide("slider", 0);
  await shot("colour");
  await takeBack();

  await open("shop:free-delivery");
  amount = await frame.get(`(() => {
    const marker = document.getElementById("marker"), { borderTopWidth, borderTopColor, backgroundColor } = getComputedStyle(marker);
    const middle = (node) => { const { x, y, width, height } = node.getBoundingClientRect(); return [x + width / 2, y + height / 2]; };
    const own = middle(marker);
    marker.style.visibility = "hidden";
    return { own, size: marker.offsetWidth, border: parseFloat(borderTopWidth), edge: borderTopColor, colour: backgroundColor, stops: [...document.querySelectorAll(".bar i")].map((bar) => { const { x, y, width } = bar.getBoundingClientRect(); return [x + width / 2 - own[0], y - own[1]]; }) };
  })()`);
  amount.own = [amount.own[0] + at.x, amount.own[1] + at.y];
  await press(".bar.best i");
  await shot("price");
  await takeBack();
  await browser.stop();
  return { shots, gate, week, amount };
}

function draw({ theme, width, height, scale, scenes = SCENES, colours }, { shots, gate: { slider, leaves, unit, hinge, panels }, week, amount }) {
  const look = LOOKS[theme], isPhone = width < 500, strip = isPhone ? 40 : 52, letters = isPhone ? 14 : 23;
  const columns = width * scale, rows = height * scale;
  // In percent of the whole, as keyframes want it. The numbers below are for five scenes, and `stretch` fits them to fewer.
  const share = 100 / scenes.length, stretch = 5 / scenes.length, fade = 1.5 * stretch, percent = (n) => Math.round(n * 100) / 100;
  const turnOf = (name) => scenes.findIndex(([own]) => own === name);
  const pixels = (name) => { const raw = convert(shots[name], "ffmpeg", "-loglevel", "error", "-i", "INPUT", "-f", "rawvideo", "-pix_fmt", "rgba", "-"); return new Uint32Array(raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.length)); };

  /** A part of a screenshot as an <image>. Never with holes for what two pictures share: drawn smaller, Firefox gives each hole a white edge. */
  function image(from, [x, y, w, h] = [0, 0, columns, rows]) {
    const part = new Uint32Array(w * h);
    for (let row = 0; row < h; row++) part.set(from.subarray((row + y) * columns + x, (row + y) * columns + x + w), row * w);
    const pam = Buffer.concat([Buffer.from(`P7\nWIDTH ${w}\nHEIGHT ${h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n`), Buffer.from(part.buffer)]);
    const drawn = colours ? convert(pam, "ffmpeg", "-loglevel", "error", "-f", "pam_pipe", "-i", "INPUT", "-vf", `split[a][b];[a]palettegen=max_colors=${colours}:reserve_transparent=0[p];[b][p]paletteuse=dither=none`, "-f", "image2pipe", "-c:v", "png", "-") : pam;
    const webp = convert(drawn, "cwebp", "-quiet", "-lossless", "-z", "9", "INPUT", "-o", "-");
    return `<image x="${x / scale}" y="${y / scale}" width="${w / scale}" height="${h / scale}" href="data:image/webp;base64,${webp.toString("base64")}"/>`;
  }
  /** In each column of the page the box around the pixels that differ, and a little more: the edge of a picture lets some of what is below through. */
  function difference(own, differs) {
    const edges = (isPhone ? [0, width] : [0, 188, 731, width]).map((x) => Math.round(x * scale));
    return edges.slice(1).map((end, at) => {
      const start = edges[at];
      let [left, right, top, bottom] = [end, start, rows, 0];
      const more = 4;
      for (let y = 0; y < rows; y++) for (let x = start; x < end; x++) {
        if (differs(y * columns + x)) [left, right, top, bottom] = [Math.max(start, Math.min(left, x - more)), Math.min(end, Math.max(right, x + 1 + more)), Math.max(0, Math.min(top, y - more)), Math.min(rows, y + 1 + more)];
      }
      return bottom ? image(own, [left, top, right - left, bottom - top]) : "";
    }).join("");
  }
  const inside = (boxes) => (place) => { const x = (place % columns) / scale, y = Math.floor(place / columns) / scale; return boxes.some((box) => x >= box[0] && x < box[0] + box[2] && y >= box[1] && y < box[1] + box[3]); };

  const first = pixels("map"), evening = pixels("colour-evening"), shut = pixels("gate");
  let before = [first];
  const layers = scenes.map(([name], at) => {
    const own = name === "gate" ? shut : pixels(name), under = before;
    // A leaf may stand anywhere in its panel while the next picture comes.
    const moved = at && at === turnOf("gate") + 1 ? inside([slider, ...panels]) : () => false;
    const drawn = at ? difference(own, (place) => moved(place) || under.some((one) => one[place] !== own[place])) : image(own);
    before = name === "colour" ? [first, own, evening] : [first, own];
    const evenings = () => `<g class="evening">${difference(evening, (place) => evening[place] !== own[place])}</g>`;
    return { gate: () => `<g id="gate">${drawn}</g>${gate()}`, days: () => drawn + block(), colour: () => drawn + evenings(), price: () => drawn + marker() }[name]?.() ?? drawn;
  });

  /** The leaves are drawn, and the slider is the picture of the full one, pushed along under a window as wide as its track. */
  function gate() {
    const full = slider.map((n) => Math.round(n * scale));
    const [swings, slides] = leaves.map((leaf, at) => `<path class="${["out", "along"][at]}" d="M0 0H100" stroke="${leaf.colour}" stroke-width="8" stroke-linecap="round"/>`);
    const at = ({ x, y }, drawn, dy = 0) => `<g transform="translate(${x} ${y}) scale(${unit}) translate(0 ${dy})">${drawn}</g>`;
    // Whoever stands there is drawn over the leaf.
    const you = `<g clip-path="url(#you)"><use href="#gate"/></g>`;
    return `<g clip-path="url(#track)"><g class="slid">${image(pixels("gate-open"), full)}</g></g>`
      + at(leaves[0], `${swings}<circle r="4" fill="${hinge}"/>`) + you + `<g clip-path="url(#wall)">${at(leaves[1], slides, -9)}</g>`;
  }
  function block() {
    const { x, y, width, height, border, radius, colour } = week;
    return `<rect class="week" x="${x + border / 2}" y="${y + border / 2}" width="${width - border}" height="${height - border}" rx="${radius - border / 2}" fill="none" stroke="${colour}" stroke-width="${border}"/>`;
  }
  function marker() {
    const { own: [x, y], size, border, edge, colour } = amount;
    return `<circle class="amount" cx="${x}" cy="${y}" r="${(size - border) / 2}" fill="${colour}" stroke="${edge}" stroke-width="${border}"/>`;
  }
  const box = ([x, y, w, h]) => `<rect x="${x}" y="${y}" width="${w}" height="${h}"/>`;
  const you = `<ellipse cx="${leaves[0].x + 62 * unit}" cy="${leaves[0].y + 60 * unit}" rx="${29 * unit}" ry="${18 * unit}"/>`;

  const on = (name, from, to, takes = fade) => `@keyframes ${name} { 0%, ${percent(from)}% { opacity: 0; } ${percent(from + takes)}%, ${to < 100 ? `${percent(to)}% { opacity: 1; } ${percent(to + 0.01)}%, 100% { opacity: 0; }` : "100% { opacity: 1; }"} }`;
  const frames = scenes.map((_, at) => {
    const from = at * share, to = from + share, last = at === scenes.length - 1;
    if (!at) return `@keyframes mark0 { 0%, ${percent(to)}% { opacity: 1; } ${percent(to + fade)}%, ${percent(100 - fade)}% { opacity: 0; } 100% { opacity: 1; } }`;
    const goes = last ? `${percent(100 - fade)}% { opacity: 1; } 100% { opacity: 0; }` : `${percent(to)}% { opacity: 1; } ${percent(to + fade)}%, 100% { opacity: 0; }`;
    const mark = `@keyframes mark${at} { 0%, ${percent(from)}% { opacity: 0; } ${percent(from + fade)}%, ${goes} }`;
    // A picture stays until the next one has covered it, so that nothing shines through; the last one gives way to the first.
    return `${mark}\n${last ? mark.replace("mark", "scene") : on(`scene${at}`, from, to + fade)}`;
  }).join("\n");
  const opens = turnOf("gate") * share, darkens = turnOf("colour") * share;
  const [starts, opened, shuts] = [opens + 2.5 * stretch, opens + 11 * stretch, opens + share].map(percent);
  const swing = (name, start, end) => `@keyframes ${name} { 0%, ${starts}% { transform: ${start}; animation-timing-function: ease-in-out; } ${opened}% { transform: ${end}; animation-timing-function: ease-in-out; } ${shuts}%, 100% { transform: ${start}; } }`;
  /** From stop to stop while its scene is seen, and to rest where it belongs. */
  function visits(name, scene, stops, first, step, stay) {
    const moves = [...stops, [0, 0]].map(([x, y], at) => {
      const from = turnOf(scene) * share + (at ? first + at * step : 0);
      return `${from}%, ${turnOf(scene) * share + first + at * step + stay}% { transform: translate(${x}px, ${y}px); animation-timing-function: ease-in-out; }`;
    });
    return `@keyframes ${name} { 0% { transform: translate(${stops[0].join("px, ")}px); } ${moves.join(" ")} 100% { transform: none; } }`;
  }
  const thumb = 16;
  // Round at its left end, as the real one.
  const track = `<circle cx="${slider[0] + thumb / 2}" cy="${slider[1] + slider[3] / 2}" r="${thumb / 2}"/>${box([slider[0] + thumb / 2, slider[1], slider[2] - thumb / 2, slider[3]])}`;

  // By guess, as an SVG can't measure: the dot and its word, with the same room between all of them.
  const long = ([, word]) => (word.length * 0.51 + 0.9) * letters, line = height + strip / 2;
  const room = (width - scenes.reduce((sum, scene) => sum + long(scene), 0)) / (scenes.length + 1);
  const marks = scenes.map(([, word], at) => {
    const r = letters * 0.26, left = room * (at + 1) + scenes.slice(0, at).reduce((sum, scene) => sum + long(scene), r);
    return `<circle cx="${left}" cy="${line}" r="${r}" fill="none" stroke="${look.accent}" stroke-width="1.5"/><circle class="mark m${at}" cx="${left}" cy="${line}" r="${r}" fill="${look.accent}"/><text x="${left + letters * 0.6}" y="${line + letters * 0.35}">${word}</text>`;
  }).join("\n");
  const seen = scenes.map(([, , what]) => what);
  // What moves, by its class and its keyframes.
  const moving = ["evening", "slid", "out", "along", ...(turnOf("days") < 0 ? [] : ["week"]), ...(turnOf("price") < 0 ? [] : ["amount"])];

  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height + strip}" width="${width}" height="${height + strip}" role="img" aria-labelledby="t d">
<title id="t">${{ 3: "Three", 5: "Five" }[scenes.length]} questions on the board, each shown in its own way</title>
<desc id="d">Screenshots of the real page, one after the other: ${seen.slice(0, -1).join(", ")}, and ${seen.at(-1)}.</desc>
<!-- Made by examples/show.mjs. Without motion the first picture stands still, and the words never move. -->
<style>
text { font: ${letters}px 'Segoe UI', 'Helvetica Neue', Helvetica, Arial, sans-serif; fill: ${look.text}; }
.scene, .evening, .mark { opacity: 0; } .s0, .m0 { opacity: 1; }
.slid { transform: translateX(${thumb - slider[2]}px); }
@media (prefers-reduced-motion: no-preference) {
.scene, .evening, .mark, ${moving.slice(1).map((one) => `.${one}`).join(", ")} { animation: ${EACH * scenes.length}s linear infinite; }
${scenes.map((_, at) => `${at ? `.s${at} { animation-name: scene${at}; } ` : ""}.m${at} { animation-name: mark${at}; }`).join("\n")}
.s0 { animation: none; }
${moving.map((one) => `.${one} { animation-name: ${one}; }`).join(" ")}
}
${frames}
${on("evening", darkens + 5 * stretch, darkens + share + fade, 4 * stretch)}
${swing("slid", `translateX(${thumb - slider[2]}px)`, "translateX(0)")}
${swing("out", "rotate(0deg)", "rotate(90deg)")}
${swing("along", "translateX(0)", "translateX(-100px)")}${moving.includes("week") ? `\n${visits("week", "days", week.stops.filter((stop) => stop).map((stop) => [0, stop]), 0, 5, 3)}` : ""}${moving.includes("amount") ? `\n${visits("amount", "price", amount.stops, 1, 1.5, 0.4)}` : ""}
</style>
<defs><clipPath id="card"><rect width="${width}" height="${height + strip}" rx="14"/></clipPath><clipPath id="track">${track}</clipPath><clipPath id="wall">${box(panels[1])}</clipPath><clipPath id="you">${you}</clipPath></defs>
<g clip-path="url(#card)">
<rect width="${width}" height="${height + strip}" fill="${look.card}"/>
${layers.map((layer, at) => `<g class="scene s${at}">${layer}</g>`).join("\n")}
<path d="M0 ${height + 0.5}H${width}" stroke="${look.line}"/>
${marks}
</g>
<rect x=".75" y=".75" width="${width - 1.5}" height="${height + strip - 1.5}" rx="13.25" fill="none" stroke="${look.line}" stroke-width="1.5"/>
</svg>
`;
}

const shown = [];
for (const version of VERSIONS) shown.push([version, await shoot(version)]);
for (const [version, shots] of shown) writeFileSync(new URL(`../assets/${version.file}-${version.theme}.svg`, import.meta.url), draw(version, shots));
writeFileSync(new URL("../directory-plugin/assets/show.svg", import.meta.url), draw({ ...shown[0][0], ...FOR_THE_PLUGIN }, shown[0][1]));
rmSync(scratch, { recursive: true });
