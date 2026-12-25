"use strict";

// Where the pictures of an ask stand to its text: below it, or beside it (ADR-0009). Only the page knows how much room
// each of the two leaves, and only our gallery in its frame how large its pictures get in it. So the page measures and
// offers both, and the gallery takes one. That holds for as long as the window has this size, also when the ask is
// corrected meanwhile: what the owner looks at doesn't move.

/** So long an ask that opens may stay unseen, for its text not to move once the pictures are known. */
const PLACING = 1_500;
/** A strip above the pictures is low: it takes no more than this part of the column. */
const STRIP = 0.25;
/** In a narrower column the text has no room beside the title. */
const SIDE = 640;
/** Narrower a frame never is. */
const NARROWEST = 280;
const LAYOUT = /^(above|beside)[a-z ]{0,40}$/;

class Placement {
  constructor(stage) {
    this.stage = stage;
    this.root = stage.root;
    this.thing = this.root.closest(".thing");
    if (!wide.matches || this.kept) return;
    this.thing.classList.add("unplaced");
    this.patience = setTimeout(() => this.guess(), PLACING);
  }

  static get window() {
    return `${innerWidth} ${innerHeight}`;
  }

  /** Another template stands there now. */
  static clear(root) {
    root.placed = null;
    root.style.minHeight = "";
    delete root.dataset.place;
    delete root.dataset.strip;
  }

  /** What the gallery took in a window of this size. It outlives a frame, so that a corrected ask gets it again. */
  get kept() {
    const { placed } = this.root;
    return placed?.window === Placement.window ? placed.layout : "";
  }

  /** Its pictures take long. The text comes where they will most likely have it, and stays there. */
  guess() {
    const [above] = this.places();
    this.take(above.at === "above" && !above.isHigh ? "above" : "beside");
    this.offer();
  }

  show() {
    clearTimeout(this.patience);
    this.thing.classList.remove("unplaced");
  }

  watch() {
    this.isHeld = this.kept !== "";
    if (this.isHeld) this.patience = setTimeout(() => this.release(), PLACING);
    const column = scrollerOf(this.root);
    this.sizes = new ResizeObserver(() => this.offer());
    for (const node of [this.root, column, ...this.thing.children]) this.sizes.observe(node);
  }

  /** Until a new frame has taken the place again it is as high as its plain tiles, which nobody is to see. */
  holds(height) {
    this.height = height;
    return this.isHeld;
  }

  release() {
    this.isHeld = false;
    this.root.style.minHeight = "";
    if (this.height) this.stage.grow(this.height);
  }

  /** `anew` for a frame that has heard nothing yet. */
  offer(anew = false) {
    if (!this.stage.frame || this.stage.giveBack) return;
    const { kept } = this;
    const places = wide.matches ? this.places() : [];
    const told = JSON.stringify([places, kept !== ""]);
    if (told === this.told && !anew) return;
    this.told = told;
    this.stage.tell({ places, kept });
  }

  /** Each place as it would be. All of it is put back before anything is drawn. */
  places() {
    const column = scrollerOf(this.root);
    const { scrollTop } = column;
    const { place, strip } = this.root.dataset;
    const as = (...how) => {
      this.put(...how);
      return this.room(column);
    };
    const canSide = this.thing.querySelector(".heading") && this.thing.clientWidth >= SIDE;
    const strips = this.kept && strip ? [strip] : canSide ? ["side", "stack"] : ["stack"];
    const above = strips.map((strip) => ({ strip, ...as("above", strip) }));
    const { strip: lowest, ...room } = above.reduce((best, one) => (one.height > best.height ? one : best));
    this.strip = lowest;
    const places = [{ at: "above", ...room }, { at: "beside", ...as("beside") }];
    const { width } = as();
    this.put(place, strip);
    column.scrollTop = scrollTop;
    return [...places.filter((one) => one.width >= NARROWEST && one.height > 0), { at: "", width }];
  }

  room(column) {
    const side = this.root.parentElement;
    const { paddingTop, paddingBottom } = getComputedStyle(column);
    const start = column.getBoundingClientRect().top + parseFloat(paddingTop) - column.scrollTop;
    const above = this.root.dataset.place === "above" ? side.getBoundingClientRect().top - start : 0;
    const others = side.offsetHeight - this.root.offsetHeight + (this.stage.lines?.offsetHeight ?? 0);
    const height = column.clientHeight - parseFloat(paddingTop) - parseFloat(paddingBottom) - above - others;
    return { width: this.root.clientWidth, height: Math.floor(height), isHigh: above > STRIP * column.clientHeight };
  }

  put(place, strip) {
    for (const [name, value] of Object.entries({ place, strip })) {
      if (value) this.root.dataset[name] = value;
      else delete this.root.dataset[name];
    }
  }

  /** The gallery has taken one, or none: then it is drawn like any other template. */
  take(layout) {
    const place = LAYOUT.exec(layout)?.[1];
    this.root.placed = place ? { window: Placement.window, layout } : null;
    this.put(place, place === "above" ? this.strip : undefined);
    this.isHeld = false;
    this.root.style.minHeight = "";
    this.show();
  }

  /** Until the next frame stands here, after a correction or when the owner comes back to the ask, its room is kept. */
  stop() {
    // Of an ask that the owner has left nothing is laid out any more.
    const height = this.root.offsetHeight || this.stage.height;
    if (this.kept && height) this.root.style.minHeight = `${height}px`;
    this.sizes?.disconnect();
    this.show();
  }

  /** It isn't our gallery, or there is none any more. */
  drop() {
    this.stop();
    this.take("");
  }
}
