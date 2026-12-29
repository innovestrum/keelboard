
// Ready parts for a template to use or leave (ADR-0017): `kb-media`, `kb-compare`, `kb-pick` and `kb-key`. A caption is text
// of an agent and goes in as text. A picture is drawn once: a flip, and the full window, load nothing.

(() => {
  const { ask, kinds, tell, t } = frame;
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

  /**
   * Nothing stands at `needs`, a place in the data of one of our templates, or the name of a file that didn't come with
   * the ask. The owner reads it where the picture would be, and the agent gets the place as a problem.
   */
  function unsent({ src, needs }) {
    const named = `${needs ? `${needs}: ` : ""}${JSON.stringify(src.slice(0, 100))}`;
    tell({ refused: src ? `${named} is no file of this ask. {"path": "a.png"} sends one, with no field beside it but "type"` : `${needs} has nothing to show` });
    return t("frame.unsent");
  }

  /** What a template makes itself has such an address, and one on the internet is told as blocked. */
  const isMade = (src) => /^(data|blob|https?):/.test(src);

  /** The browser only says that it failed. */
  async function whyNot({ src, needs }) {
    if (!kinds[src]) return isMade(src) ? t("frame.unshown") : unsent({ src, needs });
    // What the frame has already it can't lose, and such an address takes no HEAD.
    const isThere = src.startsWith("blob:") || (await fetch(src, { method: "HEAD" }).then(({ ok }) => ok, () => false));
    return isThere ? t("frame.unshown") : t("frame.notNow");
  }

  /** `sized` once it is there, `failed` with the reason if it never will be. */
  function pictureOf({ src, caption, needs }, sized, failed) {
    // "sync": a flip never shows a picture that isn't decoded yet.
    const img = Object.assign(el("img"), { alt: caption, draggable: false, decoding: "sync" });
    img.addEventListener("load", sized);
    img.addEventListener("error", async () => failed(await whyNot({ src, needs })));
    img.src = src;
    return img;
  }

  function playerOf({ src, caption }, kind, sized, failed) {
    const player = Object.assign(el(kind === "sound" ? "audio" : "video"), { controls: true, preload: "metadata", playsInline: true, ariaLabel: caption });
    player.addEventListener("loadedmetadata", sized);
    player.addEventListener("error", async () => failed(await whyNot({ src })));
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
      const full = this.canOpen && iconButton("full", t("frame.full"), () => view.open(this));
      if (full) full.classList.add("kb-full");
      this.bar = el("span", "kb-bar", this.caption && el("span", "kb-caption", this.caption), ...tools, full);
      this.bar.hidden = !this.bar.childElementCount;
      this.prepend(stage, this.bar);
    }

    /** What the keyboard goes to. */
    get stop() {
      return this.player ?? this.stage;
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

  /** `needs`, in our own templates: where in the data its file stands. Without it one that has no `src` shows nothing. */
  class Media extends Shown {
    static observedAttributes = ["src", "caption"];

    draw() {
      const { src, caption } = this;
      const needs = this.getAttribute("needs");
      if (!src && !needs) return null;
      const kind = src ? kindOf(src) : "missing";
      this.player = null;
      this.canOpen = kind === "picture" || kind === "video";
      this.dataset.kind = kind;
      if (kind === "missing") return this.lose(src ? t("frame.missing") : unsent({ src, needs }));
      if (kind === "download") return this.lose(t("frame.unshown"));
      const failed = (why) => this.lose(why);
      if (kind === "picture") {
        const layer = el("span", "kb-layer on", pictureOf({ src, caption, needs }, () => this.size([layer]), failed));
        const stage = button("kb-stage", (event) => (this.isFull ? view.magnify(event) : view.open(this)), layer);
        stage.ariaLabel = t("frame.fullCaption", { caption: caption || t("frame.picture") });
        return this.put(stage);
      }
      this.player = playerOf({ src, caption }, kind, () => this.sizePlayer(), failed);
      return this.put(el("div", `kb-stage kb-${kind}`, this.player));
    }

    sizePlayer() {
      const { videoWidth: width, videoHeight: height } = this.player;
      if (width) for (const [name, value] of [["ratio", height / width], ["most", `${width}px`]]) this.style.setProperty(`--kb-${name}`, value);
      else if (this.dataset.kind === "video") this.bar.prepend(el("span", "kb-note", t("frame.noPicture")));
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
      // Before the part is defined, `src` is whatever the author has set.
      const files = all.map((media) => ({ media, src: String(media.src ?? media.getAttribute("src") ?? ""), caption: media.getAttribute("caption") ?? "", needs: media.getAttribute("needs") })).filter(({ src }) => src);
      const isPicture = ({ src }) => ["picture", "missing"].includes(kindOf(src));
      // One alone is just that picture. Sounds and clips can't be flipped: they stand side by side.
      if (files.length < 2 || !files.every(isPicture)) return this.leave(files);
      for (const media of all) media.remove();
      Object.assign(this, { canOpen: true, at: 0, isSide: false });
      this.names = files.map(({ caption }, at) => caption || String(at + 1));
      this.layers = files.map((file, at) => this.layerOf(file, this.names[at]));
      this.switches = this.names.map((name, at) => button("", () => this.show(at), name));
      this.switches.push(button("", () => this.turn(), t("frame.side")));
      this.switches.at(-1).title = "S";
      const stage = button("kb-stage", () => (this.isSide && !this.isFull ? view.open(this) : this.flip()), ...this.layers);
      const group = el("span", "kb-switch", ...this.switches);
      group.role = "group";
      this.put(stage, group);
      this.show(0);
      this.endIfLost();
    }

    /** With no picture left there is nothing to flip or to enlarge, only what became of each. */
    endIfLost() {
      if (this.stage.querySelector("img")) return;
      if (this.isFull) view.close();
      Object.assign(this, { canOpen: false, names: null });
      this.put(el("div", "kb-stage", ...this.stage.querySelectorAll(".kb-lost")));
    }

    leave(files) {
      this.classList.add("kb-plain");
      if (!this.caption) return;
      if (files.length === 1) files[0].media.setAttribute("caption", [this.caption, files[0].caption].filter(Boolean).join(": "));
      else this.prepend(el("b", "", this.caption));
    }

    layerOf(file, name) {
      const failed = (why) => {
        picture.replaceWith(lost(why, file.caption));
        this.endIfLost();
      };
      const picture = kindOf(file.src) === "missing" ? lost(t("frame.missing"), file.caption) : pictureOf(file, () => this.size(this.layers), failed);
      return el("span", "kb-layer", picture, el("span", "kb-name", name));
    }

    show(at, isSide = false) {
      Object.assign(this, { at, isSide });
      this.stage.classList.toggle("side", isSide);
      this.layers.forEach((layer, n) => layer.classList.toggle("on", isSide || n === at));
      this.switches.forEach((node, n) => node.setAttribute("aria-pressed", n === this.names.length ? isSide : !isSide && n === at));
      const next = this.names[(at + 1) % this.names.length];
      this.stage.ariaLabel = [this.caption, isSide ? t("frame.sideNames", { names: this.names.join(", ") }) : t("frame.flip", { name: this.names[at], next })].filter(Boolean).join(": ");
      if (this.isFull) view.place();
    }

    turn() {
      this.show(this.at, !this.isSide);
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
      const text = el("span", "", el("b", "", label), ...(key === ask.recommended ? [" ", el("span", "kb-tag", t("frame.recommended"))] : []), detail && el("small", "", detail));
      this.replaceChildren(button("kb-pick", () => ask.answer({ choice: key }), Object.assign(el("kb-key"), { option: key }), text));
      this.mark();
    }

    mark() {
      this.firstChild?.setAttribute("aria-pressed", ask.current.choice === this.option);
    }
  }

  /** The number on the owner's keyboard for this option, while the page has its keys on. In a button, it presses it. */
  class Key extends Part {
    static observedAttributes = ["option"];

    draw() {
      const at = ask.options.findIndex(({ key }) => key === this.option);
      this.hidden = at < 0;
      this.dataset.key = at + 1;
      this.ariaHidden = "true";
      tellUses();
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
      if (!fromPage) (focused || part.stop).focus({ preventScroll: true });
      tellUses();
    },

    /** Out of the full window. The keyboard goes on where the owner has got to. */
    hide() {
      const { part } = this;
      if (!part) return;
      this.leave();
      goTo(part);
      tellUses();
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
  const steps = el("span", "kb-steps", iconButton("back", t("frame.previous"), () => view.step(-1)), count, iconButton("on", t("frame.next"), () => view.step(1)));
  const zoom = iconButton("zoom", t("frame.zoom"), (event) => view.magnify(event));
  const tools = el("span", "kb-tools", steps, zoom);

  /** `onPage`: the focus was there when it opened, and is there again. */
  frame.full = (isFull, onPage = false) => {
    if (onPage) fromPage = true;
    if (isFull && view.wanted?.isConnected) view.show(view.wanted);
    else view.hide();
    view.wanted = null;
  };

  onRightClick(() => Boolean(view.part), () => view.close());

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
    KeyF: () => view.close(),
    Space: () => (view.part.names ? view.part.flip() : view.part.player ? playOrPause(view.part.player) : view.magnify({ detail: 0 })),
    ArrowLeft: () => view.step(-1),
    ArrowRight: () => view.step(1),
    Equal: () => view.scale(1.5),
    NumpadAdd: () => view.scale(1.5),
    Minus: () => view.scale(1 / 1.5),
    NumpadSubtract: () => view.scale(1 / 1.5),
    Digit0: () => view.place({ x: 0, y: 0, zoom: 1 }),
  };

  /** Whether it did something. With the keys off F and Space go, which are the page's; the others are the window's own. */
  function inWindow(code) {
    if (!isOn && (code === "KeyF" || code === "Space")) return false;
    if (code === "KeyS" && view.part.names) view.part.turn();
    else if (view.look.zoom > 1 && PANS[code]) view.move(...PANS[code]);
    else if (KEYS[code]) KEYS[code]();
    else return pressNumber(code);
    return true;
  }

  // ---- the page's keys: its own do in here what they do there, and the rest it is told of ----

  /** The page has its keys on. */
  let isOn = false;
  /** Those that lead to another ask, as the page names them. */
  let askKeys = [];
  /** The last key was pressed on the page, so the focus stays there and a ring shows the picture. */
  let fromPage = false;
  /** Where the arrows have got to. */
  let reached = null;

  const shownParts = () => [...document.querySelectorAll("kb-media, kb-compare")].filter((part) => (part.canOpen || part.player) && part.checkVisibility());
  const isSeen = (key) => key.drawn && key.checkVisibility({ visibilityProperty: true, opacityProperty: true }) && (!view.part || view.part.contains(key));
  const numbersSeen = () => [...document.querySelectorAll("kb-key")].filter(isSeen);

  /** The page asks for no key that does nothing here, and chooses by no number that isn't here. */
  function uses() {
    const all = shownParts();
    const able = { step: all.length > 1, flip: all.some(({ names }) => names), play: all.some(({ player }) => player), side: all.some(({ names }) => names), full: all.some(({ canOpen }) => canOpen) };
    return Object.keys(able).filter((use) => able[use]);
  }

  let told = "";
  let telling;
  function tellUses() {
    clearTimeout(telling);
    telling = setTimeout(() => {
      const now = { can: uses(), numbers: numbersSeen().map(({ option }) => option) };
      if (JSON.stringify(now) === told) return;
      told = JSON.stringify(now);
      tell(now);
    });
  }

  // A template can hide a part, or a number, at any time.
  new MutationObserver(tellUses).observe(document.documentElement, { subtree: true, childList: true, attributeFilter: ["class", "style", "hidden", "open"] });
  // Or by its style alone, as with tabs made of radio buttons.
  for (const sign of ["resize", "change", "click", "transitionend", "animationend"]) addEventListener(sign, tellUses);

  /** A template that shows one of several on one spot brings it out when it hears of this. */
  function goTo(part) {
    part.dispatchEvent(new Event("kb-go", { bubbles: true }));
    reached?.classList.remove("kb-at");
    reached = part;
    if (fromPage) part.classList.add("kb-at");
    else part.stop.focus({ preventScroll: true });
    part.scrollIntoView({ block: "nearest", inline: "nearest" });
    const { top, bottom } = part.getBoundingClientRect();
    tell({ show: [top, bottom] });
  }

  /** Brought out by our gallery, beside others that are in sight as well. */
  const isOut = (part) => Boolean(part?.hasAttribute("data-out"));
  const isInView = (part) => part.checkVisibility({ visibilityProperty: true });

  /** The one that the owner is at, if it can do this, or else the first that can. Of several on one spot it is the one that shows, and what has the ring goes before what is only large. */
  function partFor(can) {
    const all = shownParts();
    const seen = all.filter(isInView);
    const at = (!fromPage && seen.find((part) => part.contains(document.activeElement))) || seen.find((part) => part === reached && part.matches(".kb-at")) || seen.find(isOut) || seen.find((part) => part === reached);
    return at && can(at) ? at : (seen.find(can) ?? all.find(can));
  }

  function step(by) {
    const all = shownParts();
    const at = partFor(() => true);
    // Where one shows for all of them, the owner is at that one from the start.
    const isThere = at === reached || isOut(at) || at?.contains(document.activeElement) || !all.every(isInView);
    if (all.length > 1) goTo(isThere ? all[(all.indexOf(at) + by + all.length) % all.length] : all.at(by > 0 ? 0 : -1));
    return all.length > 1;
  }

  /** A browser may play nothing before a press in here. Then the page brings the keyboard, and the next one is. */
  function playOrPause(player) {
    if (!player.paused) {
      player.pause();
      return;
    }
    player.play().catch(({ name }) => {
      if (name !== "NotAllowedError") return;
      player.focus({ preventScroll: true });
      tell({ enter: true });
    });
  }

  const doWith = (can, run) => () => {
    const part = partFor(can);
    if (!part) return false;
    // Another one than the owner was at, perhaps: the ring says which.
    if (shownParts().length > 1) goTo(part);
    run(part);
    return true;
  };
  const USES = {
    ArrowLeft: () => step(-1),
    ArrowRight: () => step(1),
    Space: doWith(({ names, player }) => names || player, (part) => (part.names ? part.flip() : playOrPause(part.player))),
    KeyS: doWith(({ names }) => names, (part) => part.turn()),
    KeyF: doWith(({ canOpen }) => canOpen, (part) => view.open(part)),
  };

  const NEEDS = { ArrowLeft: ["step"], ArrowRight: ["step"], Space: ["flip", "play"], KeyS: ["side"], KeyF: ["full"] };
  const isUsed = (name) => Boolean(NEEDS[name]?.some((use) => uses().includes(use)));

  /** As a click on what shows this number, so whatever listens for that hears it. */
  function pressNumber(code) {
    const key = numbersSeen().find(({ dataset }) => code === `Digit${dataset.key}`);
    const place = isOn && key?.closest("button, label, a");
    if (place) place.click();
    return Boolean(place);
  }

  const TEXT = "select, textarea, [contenteditable], input:not([type=checkbox], [type=radio], [type=range], [type=button], [type=submit])";
  const CONTROL = "a, button, summary, input, video, audio, [tabindex]";
  const FOR_PAGE = /^(Key[NALPH]|Alt\+Key[EO]|Digit[0-9]|Enter|NumpadEnter|Backspace)$/;
  /** In the full window the page has only these. */
  const FOR_PAGE_IN_WINDOW = /^(KeyN|Backspace)$/;

  /** What needs the arrows itself, and what an author has made for the keyboard: a map, say. */
  const OWN_ARROWS = "input[type=range], video, audio, [tabindex='0']:not(a, button, summary, input)";

  const scrolls = ({ scrollHeight, clientHeight, scrollWidth, clientWidth }) => scrollHeight > clientHeight || scrollWidth > clientWidth;
  /**
   * There may be a text field in it that can't be seen from outside. A root that is written in the markup goes by no
   * call, so for that: what has the focus and could have it for nothing else.
   */
  const isClosed = (target) => frame.closed.has(target) || !(target.matches?.(`html, body, ${CONTROL}`) || scrolls(target));

  /** What has the focus uses this key itself. */
  function isOwn(target, code) {
    const control = target.closest?.(CONTROL);
    if (!control) return false;
    if (code.startsWith("Arrow")) return control.matches(OWN_ARROWS);
    // Chosen already, it has nothing more to say to Enter.
    if (code.endsWith("Enter")) return !(control.ariaPressed === "true" && control.querySelector("kb-key"));
    return code === "Space";
  }

  function pressed(event) {
    const { code, repeat } = event;
    // Inside a web component too.
    const [target] = event.composedPath();
    const name = `${event.shiftKey ? "Shift+" : ""}${event.altKey ? "Alt+" : ""}${code}`;
    const isForPage = askKeys.includes(name) || FOR_PAGE.test(name);
    if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.isComposing || (event.altKey && !isForPage)) return;
    if (target.matches?.(TEXT) || isClosed(target) || (!event.altKey && isOwn(target, code))) return;
    if (view.part) {
      // Held down, the arrows and the zoom go on, and nothing else turns to and fro.
      const isAgain = repeat && /^(Space|Key[SF]|Digit[0-9])$/.test(code);
      if (!event.altKey && (isAgain ? isOn : inWindow(code))) event.preventDefault();
      else if (isOn && !event.shiftKey && FOR_PAGE_IN_WINDOW.test(name)) {
        event.preventDefault();
        if (!repeat) tell({ key: name });
      }
      return;
    }
    const comparison = target.closest?.("kb-compare");
    if (code === "KeyS" && comparison?.names) {
      event.preventDefault();
      if (!repeat) comparison.turn();
      return;
    }
    if (!isOn || (event.shiftKey && !askKeys.includes(name))) return;
    if (repeat) {
      if (isUsed(name) || isForPage) event.preventDefault();
    } else if (USES[name]?.() || pressNumber(name)) event.preventDefault();
    else if (isForPage) {
      event.preventDefault();
      tell({ key: name });
    }
  }

  // Added at each key, it comes behind all that the template listens with, wherever and whenever that was added.
  addEventListener("keydown", ({ isTrusted }) => {
    if (isTrusted) fromPage = false;
    addEventListener("keydown", pressed, { once: true });
  }, true);
  addEventListener("pointerdown", () => {
    fromPage = false;
    reached?.classList.remove("kb-at");
  }, true);

  frame.keys = (on, forAsks = [], withNumbers = true) => {
    isOn = on;
    askKeys = forAsks;
    document.documentElement.classList.toggle("kb-keys", on && withNumbers);
    if (!on) reached?.classList.remove("kb-at");
    tellUses();
  };
  frame.key = (code) => {
    fromPage = true;
    if (view.part) inWindow(code);
    else USES[code]?.();
  };
  addEventListener("resize", () => view.part && view.place());

  // Once the template is read, so that a comparison finds its pictures in it, before they draw themselves.
  document.addEventListener("DOMContentLoaded", () => {
    customElements.define("kb-compare", Compare);
    customElements.define("kb-media", Media);
    customElements.define("kb-key", Key);
    customElements.define("kb-pick", Pick);
  });
})();
