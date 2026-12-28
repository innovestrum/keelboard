// Makes the README's show, assets/show*.svg, out of screenshots of a board that is set up for it. How that is done, and
// what the show has to keep to: docs/develop.md, "The README and its pictures". Needs Chrome, ffmpeg and cwebp.
//   node examples/show.mjs http://127.0.0.1:8099
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Browser, until } from "../tests/page/browser.mjs";

const SCENES = [["map", "Place"], ["gate", "Movement"], ["days", "Time"], ["colour", "Colour"], ["price", "Numbers"]];
const SECONDS = 27.5, FADE = 1.5, SHARE = 100 / SCENES.length;
const LOOKS = {
  light: { card: "#ffffff", text: "#1a1f2a", line: "#ccd2dc", accent: "#2459b5" },
  dark: { card: "#1c2028", text: "#e9ebf0", line: "#3a4150", accent: "#8db5fb" },
};
// At 1.6 a wide one has as many pixels as a sharp screen shows of it in the README.
const VERSIONS = [
  { file: "show", theme: "light", width: 1000, height: 640, scale: 1.6 }, { file: "show", theme: "dark", width: 1000, height: 640, scale: 1.6 },
  { file: "show-phone", theme: "light", width: 390, height: 860, scale: 2 }, { file: "show-phone", theme: "dark", width: 390, height: 860, scale: 2 },
];
const board = process.argv[2];
const scratch = mkdtempSync(join(tmpdir(), "keelboard-show-"));
/** What a program makes of `input`. Through a file: now and then one that reads a pipe from here waits for its end for ever. */
function convert(input, program, ...args) {
  const file = join(scratch, "input");
  writeFileSync(file, input);
  return execFileSync(program, args.map((arg) => (arg === "INPUT" ? file : arg)), { stdio: ["ignore", "pipe", "inherit"], maxBuffer: 2 ** 28 });
}

/** The screenshots by name, and where the parts of the gate are that move. */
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
  let frame, at, gate;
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
  await press(".plan:nth-child(2)");
  await shot("days");
  await takeBack();

  await open("music:front");
  await press(".picks > :nth-child(2) kb-pick");
  await shot("colour");
  await slide("slider", 100);
  await shot("colour-evening");
  await takeBack();

  await open("shop:free-delivery");
  await press("#take");
  await shot("price");
  await takeBack();
  await browser.stop();
  return { shots, gate };
}

function draw({ theme, width, height, scale }, { shots, gate: { slider, leaves, unit, hinge, panels } }) {
  const look = LOOKS[theme], isPhone = width < 500, strip = isPhone ? 40 : 52, letters = isPhone ? 14 : 23;
  const columns = width * scale, rows = height * scale;
  const pixels = (name) => { const raw = convert(shots[name], "ffmpeg", "-loglevel", "error", "-i", "INPUT", "-f", "rawvideo", "-pix_fmt", "rgba", "-"); return new Uint32Array(raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.length)); };

  /** A part of a screenshot as an <image>. Never with holes for what two pictures share: drawn smaller, Firefox gives each hole a white edge. */
  function image(from, [x, y, w, h] = [0, 0, columns, rows]) {
    const part = new Uint32Array(w * h);
    for (let row = 0; row < h; row++) part.set(from.subarray((row + y) * columns + x, (row + y) * columns + x + w), row * w);
    const pam = Buffer.concat([Buffer.from(`P7\nWIDTH ${w}\nHEIGHT ${h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n`), Buffer.from(part.buffer)]);
    const webp = convert(pam, "cwebp", "-quiet", "-lossless", "-z", "9", "INPUT", "-o", "-");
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
  const layers = SCENES.map(([name], at) => {
    const own = at === 1 ? shut : pixels(name), under = before;
    // A leaf may stand anywhere in its panel while the next picture comes.
    const moved = at === 2 ? inside([slider, ...panels]) : () => false;
    const drawn = at ? difference(own, (place) => moved(place) || under.some((one) => one[place] !== own[place])) : image(own);
    before = name === "colour" ? [first, own, evening] : [first, own];
    return name === "gate" ? `<g id="gate">${drawn}</g>${gate()}` : name === "colour" ? `${drawn}<g class="evening">${difference(evening, (place) => evening[place] !== own[place])}</g>` : drawn;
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
  const box = ([x, y, w, h]) => `<rect x="${x}" y="${y}" width="${w}" height="${h}"/>`;
  const you = `<ellipse cx="${leaves[0].x + 62 * unit}" cy="${leaves[0].y + 60 * unit}" rx="${29 * unit}" ry="${18 * unit}"/>`;

  const on = (name, from, to, fade = FADE) => `@keyframes ${name} { 0%, ${from}% { opacity: 0; } ${from + fade}%, ${to}% { opacity: 1; } ${to + 0.01}%, 100% { opacity: 0; } }`;
  const frames = SCENES.map((_, at) => {
    const from = at * SHARE, to = from + SHARE, last = at === SCENES.length - 1;
    if (!at) return `@keyframes mark0 { 0%, ${to}% { opacity: 1; } ${to + FADE}%, ${100 - FADE}% { opacity: 0; } 100% { opacity: 1; } }`;
    const goes = last ? `${100 - FADE}% { opacity: 1; } 100% { opacity: 0; }` : `${to}% { opacity: 1; } ${to + FADE}%, 100% { opacity: 0; }`;
    const mark = `@keyframes mark${at} { 0%, ${from}% { opacity: 0; } ${from + FADE}%, ${goes} }`;
    // A picture stays until the next one has covered it, so that nothing shines through; the last one gives way to the first.
    return `${mark}\n${last ? mark.replace("mark", "scene") : on(`scene${at}`, from, to + FADE)}`;
  }).join("\n");
  const [starts, opened, shuts] = [SHARE + 2.5, SHARE + 11, 2 * SHARE];
  const swing = (name, start, end) => `@keyframes ${name} { 0%, ${starts}% { transform: ${start}; animation-timing-function: ease-in-out; } ${opened}% { transform: ${end}; animation-timing-function: ease-in-out; } ${shuts}%, 100% { transform: ${start}; } }`;
  const thumb = 16;
  // Round at its left end, as the real one.
  const track = `<circle cx="${slider[0] + thumb / 2}" cy="${slider[1] + slider[3] / 2}" r="${thumb / 2}"/>${box([slider[0] + thumb / 2, slider[1], slider[2] - thumb / 2, slider[3]])}`;

  // By guess, as an SVG can't measure: the dot and its word, with the same room between all of them.
  const long = ([, word]) => (word.length * 0.51 + 0.9) * letters, line = height + strip / 2;
  const room = (width - SCENES.reduce((sum, scene) => sum + long(scene), 0)) / (SCENES.length + 1);
  const marks = SCENES.map(([, word], at) => {
    const r = letters * 0.26, left = room * (at + 1) + SCENES.slice(0, at).reduce((sum, scene) => sum + long(scene), r);
    return `<circle cx="${left}" cy="${line}" r="${r}" fill="none" stroke="${look.accent}" stroke-width="1.5"/><circle class="mark m${at}" cx="${left}" cy="${line}" r="${r}" fill="${look.accent}"/><text x="${left + letters * 0.6}" y="${line + letters * 0.35}">${word}</text>`;
  }).join("\n");

  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height + strip}" width="${width}" height="${height + strip}" role="img" aria-labelledby="t d">
<title id="t">Five questions on the board, each shown in its own way</title>
<desc id="d">Screenshots of the real page, one after the other: places on a map, a gate that opens, days in a calendar, the colour of a house by day and in the evening, and a price with its charts.</desc>
<!-- Made by examples/show.mjs. Without motion the first picture stands still, and the words never move. -->
<style>
text { font: ${letters}px 'Segoe UI', 'Helvetica Neue', Helvetica, Arial, sans-serif; fill: ${look.text}; }
.scene, .evening, .mark { opacity: 0; } .s0, .m0 { opacity: 1; }
.slid { transform: translateX(${thumb - slider[2]}px); }
@media (prefers-reduced-motion: no-preference) {
.scene, .evening, .mark, .slid, .out, .along { animation: ${SECONDS}s linear infinite; }
${SCENES.map((_, at) => `${at ? `.s${at} { animation-name: scene${at}; } ` : ""}.m${at} { animation-name: mark${at}; }`).join("\n")}
.s0 { animation: none; }
.evening { animation-name: evening; } .slid { animation-name: slid; } .out { animation-name: out; } .along { animation-name: along; }
}
${frames}
${on("evening", 3 * SHARE + 8.5, 4 * SHARE + FADE, 3.5)}
${swing("slid", `translateX(${thumb - slider[2]}px)`, "translateX(0)")}
${swing("out", "rotate(0deg)", "rotate(90deg)")}
${swing("along", "translateX(0)", "translateX(-100px)")}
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
rmSync(scratch, { recursive: true });
