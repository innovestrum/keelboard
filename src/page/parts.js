
// Ready parts for a template to use or leave (ADR-0017): `kb-media`, `kb-compare` and `kb-pick`. A caption is text
// of an agent and goes in as text. A picture is drawn once: a flip, and the full window, load nothing.

(() => {
  const { ask, kinds, tell } = frame;
  const MISSING = "This file is no longer on the board";
  const UNSHOWN = "This browser can't show this file";
  const NO_PICTURE = "This browser shows no picture for this file, only its sound";
  const NOT_NOW = "This file can't be loaded now. Close the ask and open it again";
  const ICONS = {
    full: "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5",
    back: "m15 6-6 6 6 6",
    on: "m9 6 6 6-6 6",
    zoom: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14M20 20l-4-4M11 8v6M8 11h6",
  };
  const MOST_ZOOM = 12;
  /** What one press on "Zoom" gives. */
  const ZOOM = 2.5;
  /** A press that has moved so far was a drag, and a finger that has moved so far wants the next picture. */
  const DRAGGED = 8;
  const SWIPED = 60;

  // ---- small things ----

  function el(tag, className = "", ...children) {
    const node = Object.assign(document.createElement(tag), { className });
    node.append(...children.filter(Boolean));
    return node;
  }

  function button(className, press, ...children) {
    const node = Object.assign(el("button", className, ...children), { type: "button" });
    node.addEventListener("click", press);
    return node;
  }

  function iconButton(name, label, press) {
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.append(document.createElementNS(svg.namespaceURI, "path"));
    svg.firstChild.setAttribute("d", ICONS[name]);
    const node = button("kb-tool", press, svg);
    node.title = node.ariaLabel = label;
    return node;
  }

  const kindOf = (src) => kinds[src] ?? /^data:(audio|video)\//.exec(src)?.[1].replace("audio", "sound") ?? "picture";
  const lost = (why, caption) => el("span", "kb-lost", el("b", "", why), caption);

  /** The browser only says that it failed. */
  async function whyNot(src) {
    if (!kinds[src]) return UNSHOWN;
    const isThere = await fetch(src, { method: "HEAD" }).then(({ ok }) => ok, () => false);
    return isThere ? UNSHOWN : NOT_NOW;
  }

  /** `sized` once it is there, `failed` with the reason if it never will be. */
  function pictureOf({ src, caption }, sized, failed) {
    // "sync": a flip never shows a picture that isn't decoded yet.
    const img = Object.assign(el("img"), { alt: caption, draggable: false, decoding: "sync" });
    img.addEventListener("load", sized);
    img.addEventListener("error", async () => failed(await whyNot(src)));
    img.src = src;
    return img;
  }

  function playerOf({ src, caption }, kind, sized, failed) {
    const player = Object.assign(el(kind === "sound" ? "audio" : "video"), { controls: true, preload: "metadata", playsInline: true, ariaLabel: caption });
    player.addEventListener("loadedmetadata", sized);
    player.addEventListener("error", async () => failed(await whyNot(src)));
    // Two at once can't be compared.
    player.addEventListener("play", () => {
      for (const other of document.querySelectorAll("video, audio")) if (other !== player) other.pause();
    });
    // WebKit loads the first picture of a clip only if it is asked to go there.
    player.src = kind === "video" ? `${src}#t=0.001` : src;
    return player;
  }

  // ---- what the parts share ----

  class Part extends HTMLElement {
    static fields = ["src", "caption", "option"];

    connectedCallback() {
      // Set as a property before the part was defined, it would hide the attribute.
      for (const name of Part.fields) {
        if (!Object.hasOwn(this, name)) continue;
        const value = this[name];
        delete this[name];
        this[name] = value;
      }
      if (!this.drawn) this.draw();
      this.drawn = true;
    }

    attributeChangedCallback() {
      if (this.drawn) this.draw();
    }
  }
  for (const name of Part.fields) {
    Object.defineProperty(Part.prototype, name, {
      get() { return this.getAttribute(name) ?? ""; },
      set(value) { this.setAttribute(name, value); },
    });
  }

  /** One that shows something: `stage` with the bar below it, before what the author has put into it. */
  class Shown extends Part {
    disconnectedCallback() {
      if (view.part === this && !this.isConnected) view.close();
    }

    get isFull() {
      return view.part === this;
    }

    put(stage, ...tools) {
      this.stage?.remove();
      this.bar?.remove();
      this.stage = stage;
      const full = this.canOpen && iconButton("full", "Full window", () => view.open(this));
      if (full) full.classList.add("kb-full");
      this.bar = el("span", "kb-bar", this.caption && el("span", "kb-caption", this.caption), ...tools, full);
      this.bar.hidden = !this.bar.childElementCount;
      this.prepend(stage, this.bar);
    }

    /**
     * The same width for all, so that a flip moves nothing when one is higher. Not if one stands and one lies:
     * then each has as much as it can get. `--kb-ratio`, height by width, is for a template's own layout too.
     */
    size(layers) {
      const there = layers.map((layer) => [layer, layer.querySelector("img")]).filter(([, img]) => img?.naturalWidth);
      const ratios = there.map(([, img]) => img.naturalHeight / img.naturalWidth);
      const turned = Math.min(...ratios) < 0.95 && Math.max(...ratios) > 1.05;
      const widest = Math.max(...there.map(([, img]) => img.naturalWidth));
      there.forEach(([layer, img], at) => {
        layer.style.setProperty("--kb-ratio", turned ? ratios[at] : Math.max(...ratios));
        layer.style.setProperty("--kb-most", `${turned ? img.naturalWidth : widest}px`);
      });
      if (there.length) this.style.setProperty("--kb-ratio", Math.max(...ratios));
      this.stage.classList.toggle("flat", ratios.every((ratio) => ratio < 0.8));
    }
  }

  // ---- the parts ----

  class Media extends Shown {
    static observedAttributes = ["src", "caption"];

    draw() {
      const { src, caption } = this;
      if (!src) return null;
      const kind = kindOf(src);
      this.player = null;
      this.canOpen = kind === "picture" || kind === "video";
      this.dataset.kind = kind;
      if (kind === "missing") return this.lose(MISSING);
      if (kind === "download") return this.lose(UNSHOWN);
      const failed = (why) => this.lose(why);
      if (kind === "picture") {
        const layer = el("span", "kb-layer on", pictureOf({ src, caption }, () => this.size([layer]), failed));
        const stage = button("kb-stage", (event) => (this.isFull ? view.magnify(event) : view.open(this)), layer);
        stage.ariaLabel = `${caption || "Picture"}: full window`;
        return this.put(stage);
      }
      this.player = playerOf({ src, caption }, kind, () => this.sizePlayer(), failed);
      return this.put(el("div", `kb-stage kb-${kind}`, this.player));
    }

    sizePlayer() {
      const { videoWidth: width, videoHeight: height } = this.player;
      if (width) this.style.setProperty("--kb-ratio", height / width);
      else if (this.dataset.kind === "video") this.bar.prepend(el("span", "kb-note", NO_PICTURE));
    }

    lose(why) {
      if (this.isFull) view.close();
      Object.assign(this, { player: null, canOpen: false });
      const { caption } = this;
      this.put(el("div", "kb-stage", lost(why, caption)));
      this.bar.hidden = true;
    }
  }

  /** Two pictures or more on one spot, or side by side. */
  class Compare extends Shown {
    draw() {
      const all = [...this.querySelectorAll("kb-media")];
      const files = all.map((media) => ({ media, src: media.src ?? media.getAttribute("src"), caption: media.getAttribute("caption") ?? "" })).filter(({ src }) => src);
      const isPicture = ({ src }) => ["picture", "missing"].includes(kindOf(src));
      // One alone is just that picture. Sounds and clips can't be flipped: they stand side by side.
      if (files.length < 2 || !files.every(isPicture)) return this.leave(files);
      for (const media of all) media.remove();
      Object.assign(this, { canOpen: true, at: 0, isSide: false });
      this.names = files.map(({ caption }, at) => caption || String(at + 1));
      this.layers = files.map((file, at) => this.layerOf(file, this.names[at]));
      this.switches = this.names.map((name, at) => button("", () => this.show(at), name));
      this.switches.push(button("", () => this.show(this.at, !this.isSide), "Side by side"));
      this.switches.at(-1).title = "S";
      const stage = button("kb-stage", () => (this.isSide && !this.isFull ? view.open(this) : this.flip()), ...this.layers);
      const group = el("span", "kb-switch", ...this.switches);
      group.role = "group";
      this.put(stage, group);
      return this.show(0);
    }

    leave(files) {
      this.classList.add("kb-plain");
      if (!this.caption) return;
      if (files.length === 1) files[0].media.setAttribute("caption", [this.caption, files[0].caption].filter(Boolean).join(": "));
      else this.prepend(el("b", "", this.caption));
    }

    layerOf(file, name) {
      const failed = (why) => picture.replaceWith(lost(why, file.caption));
      const picture = kindOf(file.src) === "missing" ? lost(MISSING, file.caption) : pictureOf(file, () => this.size(this.layers), failed);
      return el("span", "kb-layer", picture, el("span", "kb-name", name));
    }

    show(at, isSide = false) {
      Object.assign(this, { at, isSide });
      this.stage.classList.toggle("side", isSide);
      this.layers.forEach((layer, n) => layer.classList.toggle("on", isSide || n === at));
      this.switches.forEach((node, n) => node.setAttribute("aria-pressed", n === this.names.length ? isSide : !isSide && n === at));
      const next = this.names[(at + 1) % this.names.length];
      this.stage.ariaLabel = [this.caption, isSide ? `side by side: ${this.names.join(", ")}` : `${this.names[at]}. Press for ${next}`].filter(Boolean).join(": ");
      if (this.isFull) view.place();
    }

    flip() {
      this.show((this.at + 1) % this.names.length);
    }
  }

  /** It says of its option what the page's own list would, because that may be folded. */
  class Pick extends Part {
    static observedAttributes = ["option"];

    draw() {
      const option = ask.options.find(({ key }) => key === this.option);
      this.hidden = !option;
      if (!option) return;
      const { key, label, detail } = option;
      const text = el("span", "", el("b", "", label), ...(key === ask.recommended ? [" ", el("span", "kb-tag", "Recommended")] : []), detail && el("small", "", detail));
      this.replaceChildren(button("kb-pick", () => ask.answer({ choice: key }), text));
      this.mark();
    }

    mark() {
      this.firstChild?.setAttribute("aria-pressed", ask.current.choice === this.option);
    }
  }
  frame.marked = () => {
    for (const pick of document.querySelectorAll("kb-pick")) if (pick.drawn) pick.mark();
  };

  // ---- the full window ----

  const clamp = (value, least, most) => Math.min(most, Math.max(least, value));

  /** The page makes the frame as large as the window, and one part then fills the frame. */
  const view = {
    part: null,
    wanted: null,
    /** How far the picture is moved from its place, and how much larger it is. The same for all of a comparison. */
    look: { x: 0, y: 0, zoom: 1 },
    /** The press that is ending was a drag, and must not count as one on the picture. */
    dragged: false,

    /** The page has the last word: it takes a press in this frame. */
    open(part) {
      this.wanted = part;
      tell({ full: true });
    },

    close() {
      tell({ full: false });
    },

    all() {
      return [...document.querySelectorAll("kb-media, kb-compare")].filter((part) => part.canOpen && part.checkVisibility());
    },

    show(part) {
      const focused = tools.contains(document.activeElement) && document.activeElement;
      const all = this.all();
      this.part?.player?.pause();
      this.leave();
      this.part = part;
      part.popover = "manual";
      part.showPopover();
      count.textContent = `${all.indexOf(part) + 1} / ${all.length}`;
      steps.hidden = all.length < 2;
      zoom.hidden = Boolean(part.player);
      part.bar.hidden = false;
      part.bar.prepend(tools);
      this.place({ x: 0, y: 0, zoom: 1 });
      (focused || part.player || part.stage).focus({ preventScroll: true });
    },

    /** Out of the full window. The keyboard goes on where the owner has got to. */
    hide() {
      const { part } = this;
      if (!part) return;
      this.leave();
      (part.player ?? part.stage).focus({ preventScroll: true });
      part.scrollIntoView({ block: "nearest", inline: "nearest" });
    },

    leave() {
      const { part } = this;
      this.part = null;
      tools.remove();
      if (!part) return;
      part.bar.hidden = !part.bar.childElementCount;
      if (part.isConnected) part.hidePopover();
      part.popover = null;
    },

    step(by) {
      const all = this.all();
      if (all.length > 1) this.show(all[(all.indexOf(this.part) + by + all.length) % all.length]);
    },

    // ---- the magnifier ----

    /** The pane at a point of the window, or the first one, and where its picture stands. */
    pane(at) {
      const panes = [...this.part.stage.querySelectorAll(".kb-layer.on")].filter((layer) => layer.querySelector("img"));
      const boxes = panes.map((layer) => ({ layer, box: layer.getBoundingClientRect() }));
      const found = boxes.find(({ box }) => at && at.x >= box.left && at.x <= box.right && at.y >= box.top && at.y <= box.bottom) ?? boxes[0];
      if (!found) return null;
      const img = found.layer.querySelector("img");
      const height = img.offsetWidth * parseFloat(found.layer.style.getPropertyValue("--kb-ratio"));
      return { ...found, width: img.offsetWidth, height, top: (found.box.height - height) / 2 };
    },

    scale(by, at = null) {
      const pane = this.pane(at);
      if (!pane) return;
      const { x, y, zoom: was } = this.look;
      const now = clamp(was * by, 1, MOST_ZOOM);
      const { box } = pane;
      const spot = at ? { x: at.x - box.left - box.width / 2, y: at.y - box.top - pane.top } : { x: 0, y: box.height / 2 - pane.top };
      const moved = (from, to) => to - ((to - from) * now) / was;
      this.place({ x: moved(x, spot.x), y: moved(y, spot.y), zoom: now });
    },

    /** Never so far that the picture leaves the window. */
    place({ x, y, zoom: by } = this.look) {
      const pane = this.pane();
      if (!pane) return;
      const { box, width, height, top } = pane;
      const aside = Math.max(0, (width * by - box.width) / 2);
      const over = box.height - height * by;
      this.look = { x: clamp(x, -aside, aside), y: over > 0 ? over / 2 - top : clamp(y, over - top, -top), zoom: by };
      const { style, classList } = this.part.stage;
      for (const [name, value] of [["x", `${this.look.x}px`], ["y", `${this.look.y}px`], ["zoom", by]]) style.setProperty(`--kb-${name}`, value);
      classList.toggle("zoomed", by > 1);
      zoom.setAttribute("aria-pressed", by > 1);
    },

    /** A press on the picture, or on "Zoom": in, and out again. */
    magnify({ detail, clientX, clientY, currentTarget }) {
      if (this.look.zoom > 1) this.place({ x: 0, y: 0, zoom: 1 });
      else this.scale(ZOOM, detail && currentTarget !== zoom ? { x: clientX, y: clientY } : null);
    },

    move(x, y) {
      const { look } = this;
      this.place({ ...look, x: look.x + x, y: look.y + y });
    },
  };

  const count = el("span", "kb-count");
  const steps = el("span", "kb-steps", iconButton("back", "Previous", () => view.step(-1)), count, iconButton("on", "Next", () => view.step(1)));
  const zoom = iconButton("zoom", "Zoom", (event) => view.magnify(event));
  const tools = el("span", "kb-tools", steps, zoom);

  frame.full = (isFull) => {
    if (isFull && view.wanted?.isConnected) view.show(view.wanted);
    else view.hide();
    view.wanted = null;
  };

  // ---- fingers, wheel and keys in it ----

  const fingers = new Map();
  let start = null;
  let gap = 0;
  const isOnPicture = ({ target }) => Boolean(view.part && !view.part.player && view.part.stage.contains(target));

  addEventListener("wheel", (event) => {
    if (!isOnPicture(event)) return;
    event.preventDefault();
    view.scale(Math.exp(-event.deltaY * (event.ctrlKey ? 0.01 : 0.0025)), { x: event.clientX, y: event.clientY });
  }, { passive: false });

  addEventListener("pointerdown", (event) => {
    if (!isOnPicture(event) || event.button) return;
    fingers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    view.part.stage.setPointerCapture(event.pointerId);
    if (fingers.size === 1) view.dragged = false;
    start = fingers.size === 1 ? { x: event.clientX, y: event.clientY } : null;
    gap = 0;
  });

  addEventListener("pointermove", (event) => {
    const finger = fingers.get(event.pointerId);
    if (!finger || !view.part) return;
    const [x, y] = [event.clientX - finger.x, event.clientY - finger.y];
    Object.assign(finger, { x: event.clientX, y: event.clientY });
    if (!start || Math.hypot(event.clientX - start.x, event.clientY - start.y) > DRAGGED) view.dragged = true;
    if (fingers.size === 1) {
      if (view.look.zoom > 1) view.move(x, y);
      return;
    }
    const [a, b] = [...fingers.values()];
    const wide = Math.hypot(a.x - b.x, a.y - b.y);
    if (gap) view.scale(wide / gap, { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
    gap = wide;
  });

  for (const end of ["pointerup", "pointercancel"]) {
    addEventListener(end, (event) => {
      if (!fingers.delete(event.pointerId) || fingers.size) return;
      const [x, y] = start && end === "pointerup" ? [event.clientX - start.x, event.clientY - start.y] : [0, 0];
      if (view.look.zoom === 1 && Math.abs(x) > SWIPED && Math.abs(x) > 1.5 * Math.abs(y)) view.step(x < 0 ? 1 : -1);
      // The click comes right behind it, or not at all.
      setTimeout(() => (view.dragged = false));
    });
  }
  addEventListener("click", (event) => {
    // After a swipe the click is still on the picture that was left.
    if (view.dragged && event.target.closest(".kb-stage")) event.stopPropagation();
  }, true);

  const PAN = 90;
  const PANS = { ArrowLeft: [PAN, 0], ArrowRight: [-PAN, 0], ArrowUp: [0, PAN], ArrowDown: [0, -PAN] };
  const KEYS = {
    Escape: () => view.close(),
    ArrowLeft: () => view.step(-1),
    ArrowRight: () => view.step(1),
    Equal: () => view.scale(1.5),
    NumpadAdd: () => view.scale(1.5),
    Minus: () => view.scale(1 / 1.5),
    NumpadSubtract: () => view.scale(1 / 1.5),
    Digit0: () => view.place({ x: 0, y: 0, zoom: 1 }),
  };

  addEventListener("keydown", (event) => {
    const { code, target } = event;
    if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
    if (target.matches?.("input, select, textarea, [contenteditable]")) return;
    const comparison = view.part ?? target.closest?.("kb-compare");
    if (code === "KeyS" && comparison?.names) comparison.show(comparison.at, !comparison.isSide);
    else if (!view.part) return;
    // They move the time of a clip that has the focus.
    else if (target === view.part.player && code.startsWith("Arrow")) return;
    else if (view.look.zoom > 1 && PANS[code]) view.move(...PANS[code]);
    else if (KEYS[code]) KEYS[code]();
    else return;
    event.preventDefault();
  });
  addEventListener("resize", () => view.part && view.place());

  // Once the template is read, so that a comparison finds its pictures in it, before they draw themselves.
  document.addEventListener("DOMContentLoaded", () => {
    customElements.define("kb-compare", Compare);
    customElements.define("kb-media", Media);
    customElements.define("kb-pick", Pick);
  });
})();
