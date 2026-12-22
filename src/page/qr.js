"use strict";

// The QR code for the link that "Add a device" shows, ISO/IEC 18004: the text as bytes, error correction
// M, versions 1 to 15. That is up to 412 bytes, and the longest link, with a host name of 253 letters, has
// under 340. Our own, because one picture isn't worth a dependency (ADR-0011).

/** By version: the check bytes of each block, and how many blocks there are. */
const QR_CHECK = [10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24];
const QR_BLOCKS = [1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10];

/** A module turns over where its mask gives 0. */
const QR_MASKS = [
  (x, y) => (x + y) % 2,
  (x, y) => y % 2,
  (x) => x % 3,
  (x, y) => (x + y) % 3,
  (x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2,
  (x, y) => ((x * y) % 2) + ((x * y) % 3),
  (x, y) => (((x * y) % 2) + ((x * y) % 3)) % 2,
  (x, y) => (((x + y) % 2) + ((x * y) % 3)) % 2,
];

/** The rows of the code from top to bottom, each one a string with "1" for a dark module. */
function qrCode(text) {
  const bytes = [...new TextEncoder().encode(text)];
  const version = QR_CHECK.findIndex((_, i) => qrRoom(i + 1) >= qrBits(i + 1, bytes).length) + 1;
  if (!version) throw new RangeError("too long for a QR code");
  const { size, set, isFree } = qrGrid(version);
  const all = qrInterleaved(version, qrPadded(version, bytes));
  const free = qrPath(size).filter(([x, y]) => isFree(x, y));
  const drawn = QR_MASKS.map((mask, number) => {
    // What doesn't fill a byte at the end stays 0, and is masked like the rest.
    free.forEach(([x, y], i) => set(x, y, ((all[i >> 3] >> (7 - (i & 7))) & 1) ^ Number(mask(x, y) === 0)));
    qrFormat(size, number, set);
    return set.rows();
  });
  return drawn.reduce((best, rows) => (qrPenalty(rows) < qrPenalty(best) ? rows : best));
}

const qrBinary = (value, length) => value.toString(2).padStart(length, "0");

/** Bits for data in this version. */
const qrRoom = (version) => 8 * (qrBytes(version) - QR_CHECK[version - 1] * QR_BLOCKS[version - 1]);

/** Data and check bytes together: what the fixed patterns leave of the square. */
function qrBytes(version) {
  const marks = version === 1 ? 0 : Math.floor(version / 7) + 2;
  const aligned = marks ? (25 * marks - 10) * marks - 55 : 0;
  return Math.floor(((16 * version + 128) * version + 64 - aligned - (version >= 7 ? 36 : 0)) / 8);
}

/** "These are bytes", how many, and the bytes. */
const qrBits = (version, bytes) =>
  "0100" + qrBinary(bytes.length, version < 10 ? 8 : 16) + bytes.map((byte) => qrBinary(byte, 8)).join("");

function qrPadded(version, bytes) {
  const room = qrRoom(version);
  let bits = qrBits(version, bytes);
  bits += "0".repeat(Math.min(4, room - bits.length));
  bits += "0".repeat(-bits.length & 7);
  const data = bits.match(/.{8}/g).map((byte) => parseInt(byte, 2));
  for (let pad = 0xec; data.length < room / 8; pad ^= 0xec ^ 0x11) data.push(pad);
  return data;
}

/** The blocks with their check bytes, one byte of each in turn. The later blocks can be a byte longer. */
function qrInterleaved(version, data) {
  const [count, check] = [QR_BLOCKS[version - 1], QR_CHECK[version - 1]];
  const short = Math.floor(data.length / count);
  const longer = data.length % count;
  const divisor = qrDivisor(check);
  let start = 0;
  const blocks = Array.from({ length: count }, (_, i) => {
    const part = data.slice(start, (start += short + (i >= count - longer ? 1 : 0)));
    return { part, rest: qrRemainder(part, divisor) };
  });
  const turns = (length, byte) => Array.from({ length }, (_, i) => blocks.map((block) => byte(block, i))).flat();
  return [...turns(short + 1, ({ part }, i) => part[i]), ...turns(check, ({ rest }, i) => rest[i])]
    .filter((byte) => byte !== undefined);
}

/** Multiplies in the field of 256 elements that Reed-Solomon uses. */
function qrTimes(a, b) {
  let product = 0;
  for (let i = 7; i >= 0; i--) product = (product << 1) ^ ((product >> 7) * 0x11d) ^ (((b >> i) & 1) * a);
  return product;
}

function qrDivisor(degree) {
  const divisor = [...Array(degree - 1).fill(0), 1];
  for (let i = 0, root = 1; i < degree; i++, root = qrTimes(root, 2)) {
    for (let j = 0; j < degree; j++) divisor[j] = qrTimes(divisor[j], root) ^ (divisor[j + 1] ?? 0);
  }
  return divisor;
}

function qrRemainder(data, divisor) {
  const rest = divisor.map(() => 0);
  for (const byte of data) {
    const factor = byte ^ rest.shift();
    rest.push(0);
    divisor.forEach((value, i) => (rest[i] ^= qrTimes(value, factor)));
  }
  return rest;
}

/** An empty square with the patterns that depend on nothing but the version. */
function qrGrid(version) {
  const size = 4 * version + 17;
  const grid = Array.from({ length: size }, () => Array(size).fill(null));
  const set = (x, y, dark) => {
    if (grid[y]?.[x] !== undefined) grid[y][x] = Number(dark);
  };
  set.rows = () => grid.map((row) => row.join(""));
  for (let i = 0; i < size; i++) {
    set(6, i, i % 2 === 0);
    set(i, 6, i % 2 === 0);
  }
  const rings = (cx, cy, reach, light) => {
    for (let y = -reach; y <= reach; y++) {
      for (let x = -reach; x <= reach; x++) set(cx + x, cy + y, !light.includes(Math.max(Math.abs(x), Math.abs(y))));
    }
  };
  const corners = [[3, 3], [size - 4, 3], [3, size - 4]];
  for (const [x, y] of corners) rings(x, y, 4, [2, 4]);
  const marks = qrMarks(version, size);
  const last = marks.length - 1;
  marks.forEach((x, i) => marks.forEach((y, j) => {
    const atCorner = (i === 0 && j === 0) || (i === 0 && j === last) || (i === last && j === 0);
    if (!atCorner) rings(x, y, 2, [1]);
  }));
  if (version >= 7) {
    const bits = (version << 12) | qrRest(version, 12, 0x1f25);
    for (let i = 0; i < 18; i++) {
      const [far, near] = [size - 11 + (i % 3), Math.floor(i / 3)];
      set(far, near, (bits >> i) & 1);
      set(near, far, (bits >> i) & 1);
    }
  }
  qrFormat(size, 0, set);
  const taken = grid.map((row) => row.map((module) => module !== null));
  return { size, set, isFree: (x, y) => !taken[y][x] };
}

/** Where the small squares sit, along either side. */
function qrMarks(version, size) {
  if (version === 1) return [];
  const count = Math.floor(version / 7) + 2;
  const step = Math.ceil((size - 13) / (2 * count - 2)) * 2;
  return [6, ...Array.from({ length: count - 1 }, (_, i) => size - 7 - (count - 2 - i) * step)];
}

/** The check bits behind `value` in the version and format patterns. */
function qrRest(value, length, divisor) {
  let rest = value;
  for (let i = 0; i < length; i++) rest = (rest << 1) ^ ((rest >> (length - 1)) * divisor);
  return rest;
}

/** Which mask is on, twice. Level M is 0. */
function qrFormat(size, mask, set) {
  const bits = ((mask << 10) | qrRest(mask, 10, 0x537)) ^ 0x5412;
  for (let i = 0; i < 15; i++) {
    const dark = (bits >> i) & 1;
    // Past the dotted line that crosses them.
    const beside = i < 6 ? i : i < 8 ? i + 1 : size - 15 + i;
    const above = i < 8 ? size - 1 - i : i === 8 ? 7 : 14 - i;
    set(8, beside, dark);
    set(above, 8, dark);
  }
  set(8, size - 8, 1);
}

/** Every module in the order the data goes in: up and down in columns of two, from the right. */
function qrPath(size) {
  const path = [];
  for (let right = size - 1, up = true; right > 0; right -= 2, up = !up) {
    if (right === 6) right = 5;
    for (let i = 0; i < size; i++) {
      const y = up ? size - 1 - i : i;
      path.push([right, y], [right - 1, y]);
    }
  }
  return path;
}

/** How hard this would be to read, by the standard's four rules. */
function qrPenalty(rows) {
  const size = rows.length;
  const lines = [...rows, ...Array.from(rows, (_, x) => rows.map((row) => row[x]).join(""))];
  let penalty = 0;
  for (const line of lines) {
    for (const { length } of line.match(/0{5,}|1{5,}/g) ?? []) penalty += length - 2;
    penalty += 40 * [...line.matchAll(/(?=10111010000|00001011101)/g)].length;
  }
  for (let y = 1; y < size; y++) {
    for (let x = 1; x < size; x++) {
      const square = rows[y][x] + rows[y][x - 1] + rows[y - 1][x] + rows[y - 1][x - 1];
      if (square === "0000" || square === "1111") penalty += 3;
    }
  }
  const dark = rows.join("").split("1").length - 1;
  return penalty + 10 * Math.floor(Math.abs((20 * dark) / size ** 2 - 10));
}
