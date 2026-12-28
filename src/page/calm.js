"use strict";

// The picture where no ask is open (#252): one of three, each with a short way to it that is played once. A drawing is a
// function of the time, from 0 to 1, so what stands there afterwards is its last frame and nothing can jump. The frames
// come from here and not from CSS, because Safari can't change the outline of a shape there.

/** The drawing that was shown last. */
const LAST_DRAWING = "keelboard.calm";
/** How long one is played, in ms. */
const PLAYED = 2_600;

const mix = (from, to, by) => from + (to - from) * by;

/** How much of the way from `from` to `to` is done at `t`, slow at both ends. */
function eased(t, from, to) {
  const x = Math.min(1, Math.max(0, (t - from) / (to - from)));
  return x * x * x * (x * (6 * x - 15) + 10);
}

/** The same, let go like a spring: it swings a little over the end and comes to rest there. */
function sprung(t, from, to, speed) {
  const x = Math.min(1, Math.max(0, (t - from) / (to - from)));
  const [fall, swing] = [0.62 * speed, speed * Math.sqrt(1 - 0.62 ** 2)];
  return 1 - Math.exp(-fall * x) * (1 - eased(x, 0.7, 1)) * (Math.cos(swing * x) + (fall / swing) * Math.sin(swing * x));
}

const spot = ([x, y]) => `${x.toFixed(2)} ${y.toFixed(2)}`;
const lineOf = (points) => `M${points.map(spot).join("L")}`;
/** A level line, `half` of it on each side of `x`. */
const level = (x, y, half) => lineOf([[x - half, y], [x + half, y]]);

// ---- a question mark becomes the horizon, and its dot the sun that sets ----

/** How a question mark turns along its line: over so much of it from one direction to another, in radians. */
const BENDS = [[114, -1.75, 2.42], [18, 2.42, Math.PI / 2], [8, Math.PI / 2, Math.PI / 2]];
const HOOK = { long: 140, steps: 76, foot: [147, 74], dot: 91 };

function directionAt(s) {
  for (const [long, from, to] of BENDS) {
    if (s <= long) return mix(from, to, s / long);
    s -= long;
  }
  return Math.PI / 2;
}

/** The line from its start, straightened by `open`: 0 is the mark, 1 is level. */
function unbent(open) {
  const step = mix(HOOK.long, 240, Math.min(1, open)) / HOOK.steps;
  const points = [[0, 0]];
  for (let i = 0; i < HOOK.steps; i++) {
    const direction = directionAt(((i + 0.5) / HOOK.steps) * HOOK.long) * (1 - open);
    points.push([points[i][0] + step * Math.cos(direction), points[i][1] + step * Math.sin(direction)]);
  }
  return points;
}

/** Where the middle of the line is while the mark stands on its foot. */
const HOOK_MIDDLE = ((points) => HOOK.foot.map((foot, i) => foot - points[HOOK.steps][i] + points[HOOK.steps / 2][i]))(unbent(0));

/** The same in its place: the middle goes from there to the horizon. */
function wire(open) {
  const points = unbent(open);
  const by = [140, 100].map((to, i) => mix(HOOK_MIDDLE[i], to, open) - points[HOOK.steps / 2][i]);
  return points.map(([x, y]) => [x + by[0], y + by[1]]);
}

function horizon(t) {
  const line = wire(sprung(t, 0.1, 0.94, 10.5));
  const [[x1, y1], [x2, y2]] = [line[HOOK.steps / 2 - 1], line[HOOK.steps / 2 + 1]];
  const lineAt = (x) => y1 + ((x - x1) * (y2 - y1)) / (x2 - x1);
  const up = eased(t, 0.14, 0.56);
  const [x, y, r] = [mix(HOOK.foot[0], 140, up), mix(mix(HOOK.dot, 58, up), 100, eased(t, 0.46, 0.9)), mix(3.8, 27, eased(t, 0.2, 0.66))];
  const sun = Array.from({ length: 72 }, (_, i) => [x + r * Math.cos((i * Math.PI) / 36), y + r * Math.sin((i * Math.PI) / 36)]);
  // It goes down behind the line, which may still tremble.
  const seen = t < 0.45 ? sun : sun.map(([a, b]) => [a, Math.min(b, lineAt(a))]);
  const glints = [[34, 111, 0.75], [19, 120, 0.5], [7, 129, 0.3]].map(([half, down, light], i) => {
    const wide = half * eased(t, 0.7 + 0.06 * i, 0.88 + 0.06 * i);
    return ["glint", level(140, down, wide), light * Math.min(1, wide / 4)];
  });
  return [["owner", `${lineOf(seen)}Z`], ["line", lineOf(line)], ...glints];
}

// ---- the three cards of keelboard's sign become a boat, and the water goes calm ----

/** Four corners, clockwise, each as round as `round` says. A side swells by `swell`. */
function sheet(corners, round, swell) {
  const towards = (from, to, by) => {
    const long = Math.hypot(to[0] - from[0], to[1] - from[1]) || 1;
    const share = Math.min(by, long / 2) / long;
    return [mix(from[0], to[0], share), mix(from[1], to[1], share)];
  };
  const sides = corners.map((corner, i) => {
    const [before, after, next] = [corners[(i + 3) % 4], corners[(i + 1) % 4], (i + 1) % 4];
    const [from, start, end] = [towards(corner, before, round[i]), towards(corner, after, round[i]), towards(after, corner, round[next])];
    const [x, y] = [after[0] - corner[0], after[1] - corner[1]];
    const out = swell[i] / (Math.hypot(x, y) || 1);
    const middle = [(start[0] + end[0]) / 2 + out * y, (start[1] + end[1]) / 2 - out * x];
    return `${spot(from)}Q${spot(corner)} ${spot(start)}Q${spot(middle)} ${spot(end)}`;
  });
  return `M${sides.join("L")}Z`;
}

const cardAt = (y) => [[85, y], [189, y], [189, y + 22], [85, y + 22]];
const SHEETS = [
  { kind: "soft", from: cardAt(85), to: [[79, 94], [201, 94], [183, 116], [99, 116]], round: [3, 3, 11, 11], swell: [0, 0, 0, 0], start: 0.12 },
  { kind: "soft", from: cardAt(29), to: [[131, 22], [132, 22], [132, 86], [89, 86]], round: [1, 1, 4, 5], swell: [0, 0, 0, 5], start: 0.16 },
  { kind: "owner", from: cardAt(57), to: [[140, 8], [141, 8], [191, 86], [140, 86]], round: [1, 1, 5, 4], swell: [0, 10, 0, 0], start: 0.16 },
];

function boat(t) {
  const words = 1 - eased(t, 0.08, 0.2);
  const rest = Math.max(0, (t - 0.5) / 0.5);
  const sway = 4 * Math.sin(rest * 11) * (1 - rest) ** 2 * eased(t, 0.5, 0.6);
  const sheets = SHEETS.map(({ kind, from, to, round, swell, start }) => {
    // Sideways before upwards, so that no card goes over another one.
    const [aside, up] = [eased(t, start, start + 0.26), eased(t, start + 0.12, start + 0.42)];
    const corners = from.map(([x, y], i) => [mix(x, to[i][0], aside), mix(y, to[i][1], up)]);
    return [kind, sheet(corners, round.map((r) => mix(6, r, up)), swell.map((by) => by * up)), 1, sway];
  });
  const [wide, wave] = [126 * eased(t, 0.42, 0.72), 5 * (1 - eased(t, 0.5, 1))];
  const water = Array.from({ length: 61 }, (_, i) => i - 30).map((i) => [140 + (i / 30) * wide, 111 + wave * Math.sin(i / 3 + t * 22) * Math.min(1, Math.abs(i) / 8)]);
  const low = eased(t, 0.68, 0.94);
  return [
    // Under the hull it would look out before it is wide enough.
    ["line", lineOf(water), eased(wide, 46, 66)],
    ...sheets,
    ["line", lineOf([[109, 40], [165, 40]]), words],
    ["line", lineOf([[109, 96], [149, 96]]), words],
    ["cut", lineOf([[109, 68], [157, 68]]), words],
    ["line", level(140, 126, 38 * low) + level(140, 136, 18 * low), 0.4 * Math.min(1, 5 * low)],
  ];
}

// ---- the lines of questions become even, and the answer lies between them like a stone ----

const STONE = { x: 176, y: 75, wide: 23, high: 15 };
/** From the top: where the words of a line begin and end, and how far the stone pushes it away in the end. */
const LINES = [
  [[[26, 62], [72, 118], [128, 150], [160, 214]], 1],
  [[[26, 88], [98, 128], [138, 196]], 3.4],
  [[[26, 54], [64, 122], [132, 160]], 8],
  // These two come out from under the answer.
  [[[60, 220]], 14.5],
  [[[60, 220]], 14.5],
  [[[26, 78], [88, 112], [122, 184], [194, 226]], 8],
  [[[26, 58], [68, 134], [144, 178]], 3.4],
  [[[26, 96], [106, 142]], 1],
].map(([words, push], i) => {
  const [first, last] = [words[0][0], words.at(-1)[1]];
  const spread = (x) => mix(8, 272, (x - first) / (last - first));
  /** Where one word ends the next one begins: in the middle of what was between them. */
  const joined = words.map(([from, to], j) => [spread(j ? (words[j - 1][1] + from) / 2 : from), spread(j < words.length - 1 ? (to + words[j + 1][0]) / 2 : to)]);
  const off = 18 * i - 63;
  return { words, joined, off, push: push * Math.sign(off), far: (Math.abs(off) - 9) / 54 };
});

function garden(t) {
  const small = eased(t, 0.12, 0.6);
  const [x, half, high] = [mix(130, STONE.x, small), mix(104, STONE.wide, small), STONE.high];
  const [rx, ry] = [mix(7, STONE.wide, eased(t, 0.3, 0.62)), mix(7, high, eased(t, 0.3, 0.62))].map((r, i) => Math.min(r, [half, high][i]));
  const round = `A${spot([rx, ry])} 0 0 1 `;
  const stone = `M${spot([x - half + rx, STONE.y - high])}H${x + half - rx}${round}${spot([x + half, STONE.y - high + ry])}V${STONE.y + high - ry}${round}${spot([x + half - rx, STONE.y + high])}H${x - half + rx}${round}${spot([x - half, STONE.y + high - ry])}V${STONE.y - high + ry}${round}${spot([x - half + rx, STONE.y - high])}Z`;
  const lines = LINES.map(({ words, joined, off, push, far }) => {
    const join = eased(t, 0.16 + 0.12 * far, 0.62 + 0.12 * far);
    const bend = push * sprung(t, 0.36 + 0.1 * far, 0.98, 11);
    const parts = words.map(([from, to], j) => {
      const [start, end] = [mix(from, joined[j][0], join), mix(to, joined[j][1], join)];
      const count = Math.max(2, Math.ceil((end - start) / 4));
      return lineOf(Array.from({ length: count + 1 }, (_, k) => mix(start, end, k / count)).map((at) => [at, STONE.y + off + bend * Math.exp(-(((at - STONE.x) / 46) ** 2))]));
    });
    return ["line", parts.join(""), mix(1, 1 - 0.68 * far, eased(t, 0.4, 0.85))];
  });
  const words = lineOf([[44, 75], [86, 75]]) + lineOf([[98, 75], [146, 75]]) + lineOf([[158, 75], [184, 75]]);
  return [...lines, ["owner", stone, 1, -12 * eased(t, 0.4, 0.75), [STONE.x, STONE.y]], ["cut", words, 1 - eased(t, 0.08, 0.2)]];
}

// ---- on the page ----

const DRAWINGS = { horizon, boat, garden };

const calm = {
  /** Which one is there. */
  name: null,
  frame: null,

  /** Any of them but the one before, also over a new load of the page. */
  choose() {
    let last = this.name;
    try {
      last = localStorage.getItem(LAST_DRAWING) ?? last;
    } catch {
      // Without storage this tab still knows its own.
    }
    const others = Object.keys(DRAWINGS).filter((name) => name !== last);
    this.name = others[Math.floor(Math.random() * others.length)];
    try {
      localStorage.setItem(LAST_DRAWING, this.name);
    } catch {
      // The same.
    }
  },

  draw(t) {
    const shapes = DRAWINGS[this.name](t);
    const picture = byId("nothing-picture");
    while (picture.childElementCount > shapes.length) picture.lastElementChild.remove();
    shapes.forEach(([kind, d, opacity = 1, turn = 0, around = [140, 112]], i) => {
      const path = picture.children[i] ?? picture.appendChild(document.createElementNS(picture.namespaceURI, "path"));
      for (const [name, value] of Object.entries({ class: kind, d, opacity, transform: `rotate(${turn} ${around.join(" ")})` })) path.setAttribute(name, value);
    });
    // A screen reader has the words from the start.
    byId("nothing-text").style.opacity = eased(t, 0.66, 0.9);
    byId("nothing-more").style.opacity = eased(t, 0.76, 1);
  },

  /** Another one, once. A hidden tab gets no frames: one that is hidden on the way finds the last frame when it is back. */
  play() {
    this.stop();
    this.choose();
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
      this.draw(1);
      return;
    }
    let start = null;
    const next = (now) => {
      start ??= now;
      const t = Math.min(1, (now - start) / PLAYED);
      this.frame = t < 1 ? requestAnimationFrame(next) : null;
      this.draw(t);
    };
    this.draw(0);
    this.frame = requestAnimationFrame(next);
  },

  /** The place shows: with its picture, and without playing it. */
  show() {
    if (this.name !== null) return;
    this.choose();
    this.draw(1);
  },

  /** The place doesn't show any more. What was on its way is at its end when it does again. */
  stop() {
    if (this.frame === null) return;
    cancelAnimationFrame(this.frame);
    this.frame = null;
    this.draw(1);
  },
};
