// Headless Chrome through its debugging port, with what Node has built in: no npm package.

import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { HTTPS_NAME } from "./https.mjs";

const CHROME =
  process.env.CHROME ??
  (process.platform === "darwin" ? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" : "google-chrome");
/** How long anything here may take before the test calls it broken. */
const PATIENCE = 15_000;
/** How long a key or a press may stay unanswered: see `send`. */
const INPUT_PATIENCE = 2_000;
/** So many connections Chrome opens to one host and port for the tabs that share a browser context. */
const CONNECTIONS = 6;
/** The document that Chrome shows in place of one that it can't load. */
const ERROR_PAGE = "chrome-error://chromewebdata/";

/** Asks until `probe` gives something truthy, and gives that back. */
export async function until(what, probe, patience = PATIENCE) {
  const deadline = Date.now() + patience;
  for (;;) {
    const got = await probe();
    if (got) return got;
    if (Date.now() > deadline) throw new Error(`timed out waiting until ${what}`);
    await new Promise((done) => setTimeout(done, 50));
  }
}

const KEYS = {
  Tab: [9], Enter: [13, "\r"], Space: [32, " "], Escape: [27], Backspace: [8], ArrowDown: [40], ArrowUp: [38],
};

export class Browser {
  #socket;
  #process;
  #profile;
  #calls = new Map();
  #last = 0;
  #pages = new Map();
  /** The open tabs that `open` made: in which browser context, on which board, and their session. */
  #tabs = new Set();

  /** `more` are further flags for Chrome. */
  static async start(more = []) {
    const browser = new Browser();
    browser.#profile = mkdtempSync(join(tmpdir(), "keelboard-chrome-"));
    // A tab behind another one counts as hidden otherwise, and the page then stops polling.
    // The last flag: Chrome itself keeps a page that `intercept` answered away from this computer's other
    // ports, and would hide whether the page's own policy does.
    const flags = ["--headless=new", "--remote-debugging-port=0", "--no-first-run", "--disable-background-networking",
      "--disable-backgrounding-occluded-windows", "--disable-features=LocalNetworkAccessChecks",
      // As on a computer with a mouse: a runner has none, and the page goes by that.
      "--blink-settings=primaryHoverType=2,availableHoverTypes=2,primaryPointerType=4,availablePointerTypes=4",
      // For the board behind an HTTPS address, `https.mjs`.
      `--host-resolver-rules=MAP ${HTTPS_NAME} 127.0.0.1`, "--ignore-certificate-errors",
      // Or a Mac asks the person in front of it for a keychain when the test has a HOME of its own.
      "--use-mock-keychain"];
    const child = spawn(CHROME, [...flags, ...more, `--user-data-dir=${browser.#profile}`, "about:blank"], {
      stdio: ["ignore", "ignore", "pipe"],
    });
    browser.#process = child;
    process.on("exit", () => browser.#clean());
    const address = await new Promise((found, failed) => {
      let log = "";
      child.on("error", (cause) => failed(new Error(`${CHROME} doesn't start: ${cause.message}`)));
      child.on("exit", (code) => failed(new Error(`${CHROME} exited with ${code}:\n${log}`)));
      child.stderr.on("data", (data) => {
        log += data;
        const line = log.match(/DevTools listening on (ws:\S+)/);
        if (line) found(line[1]);
      });
      setTimeout(() => failed(new Error(`${CHROME} opened no debugging port:\n${log}`)), 2 * PATIENCE).unref();
    });
    browser.#socket = new WebSocket(address);
    browser.#socket.onmessage = ({ data }) => browser.#receive(JSON.parse(data));
    await new Promise((open, failed) => Object.assign(browser.#socket, { onopen: open, onerror: failed }));
    return browser;
  }

  #receive({ id, result, error, method, params, sessionId }) {
    if (method === "Target.detachedFromTarget") this.#lose(params.sessionId);
    if (id === undefined) {
      this.#pages.get(sessionId)?.receive(method, params);
      return;
    }
    // Given up in `#lose`, and refused by Chrome after that.
    if (!this.#calls.has(id)) return;
    const { done, failed, call } = this.#calls.get(id);
    this.#calls.delete(id);
    if (error) failed(new Error(`${call}: ${error.message}`));
    else done(result);
  }

  /** A tab or frame is gone, and Chrome answers none of the calls that were on their way to it. */
  #lose(sessionId) {
    for (const tab of this.#tabs) if (tab.sessionId === sessionId) this.#tabs.delete(tab);
    for (const [id, { failed, call, to }] of this.#calls) {
      if (to !== sessionId) continue;
      this.#calls.delete(id);
      failed(new Error(`${call}: what it was sent to is gone`));
    }
  }

  send(call, params = {}, sessionId = undefined) {
    const id = ++this.#last;
    return new Promise((done, failed) => {
      this.#calls.set(id, { done, failed, call, to: sessionId });
      // Chrome may never answer for a key that has taken the focus out of a frame. What it did, the check looks at itself.
      const isInput = call.startsWith("Input.");
      const giveUp = () => (isInput ? done({}) : failed(new Error(`${call} to ${this.#pages.get(sessionId)?.url ?? "the browser"}: no answer`)));
      setTimeout(() => this.#calls.delete(id) && giveUp(), isInput ? INPUT_PATIENCE : 2 * PATIENCE).unref();
      this.#socket.send(JSON.stringify({ id, method: call, params, sessionId }));
    });
  }

  /**
   * A new tab, wide enough for the list, the question and the answer beside each other. `phone` gives it a 375 px
   * touch screen. It shares no storage with other tabs, unless `beside` names one. `cutOff`: see `#cutOff`. An `ordinary` one is what an owner uses: only there Chrome connects ahead of a request.
   * `close` ends it alone if it is `ordinary` or was opened `beside` another one, else with all that are beside it.
   */
  async open(url, { phone = false, beside = null, ordinary = false, cutOff = false } = {}) {
    const { browserContextId } = ordinary ? {} : (beside ?? (await this.send("Target.createBrowserContext")));
    const tab = this.#take(browserContextId, new URL(url).origin);
    const { targetId } = await this.send("Target.createTarget", {
      url: "about:blank", browserContextId, newWindow: true, // in one window only the last tab is visible
    });
    const { sessionId } = await this.send("Target.attachToTarget", { targetId, flatten: true });
    tab.sessionId = sessionId;
    const page = new Page((call, params) => this.send(call, params, sessionId));
    this.#pages.set(sessionId, page);
    for (const domain of ["Page", "Runtime", "Network", "Log", "Accessibility"]) await page.send(`${domain}.enable`);
    await page.send("Page.setLifecycleEventsEnabled", { enabled: true });
    if (phone) {
      const screen = { width: 375, height: 700, deviceScaleFactor: 2, mobile: true };
      await page.send("Emulation.setDeviceMetricsOverride", screen);
      await page.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 1 });
    }
    // Else as on a computer, and not as large as this one's Chrome happens to open.
    else await page.send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 850, deviceScaleFactor: 1, mobile: false });
    if (cutOff) await this.#cutOff(page);
    page.browserContextId = browserContextId;
    page.phone = phone;
    page.close = async () => {
      if (!ordinary && !beside) return this.send("Target.disposeBrowserContext", { browserContextId });
      await this.send("Target.closeTarget", { targetId });
      await until(`the tab of ${page.url} is closed`, () => !this.#tabs.has(tab));
    };
    page.url = url;
    return page;
  }

  /**
   * Counts a new tab in, before Chrome has made it. Each one in sight keeps a request waiting for news, for up to 25 s.
   * So one more than there are connections can get nothing for that long, and a check waits 15 s. With as many tabs as
   * connections an answer can wait already: a check that sends one needs fewer.
   */
  #take(browserContextId, board) {
    const open = [...this.#tabs].filter((tab) => tab.browserContextId === browserContextId && tab.board === board).length;
    if (open >= CONNECTIONS) {
      throw new Error(`${open} tabs of one browser are open on ${board}, and Chrome has no connection for another one: \`close\` those that the check is done with`);
    }
    const tab = { browserContextId, board, sessionId: null };
    this.#tabs.add(tab);
    return tab;
  }

  /**
   * As the pane of the Claude desktop app: a frame gets its document, and Chrome refuses it every request after that.
   * `page.refused` has what they wanted, and `page.refusing`, if a check sets it, can hold that up.
   */
  async #cutOff(page) {
    page.refused = [];
    page.onFrame = async (sessionId) => {
      const send = (call, params) => this.send(call, params, sessionId);
      this.#pages.set(sessionId, { receive: (method, { requestId, request, resourceType }) => {
        if (method !== "Fetch.requestPaused") return;
        // One that loads itself anew.
        if (resourceType === "Document") {
          send("Fetch.continueRequest", { requestId }).catch(() => {});
          return;
        }
        page.refused.push(request.url);
        // The frame, or the tab, may be gone meanwhile.
        const refuse = () => send("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" }).catch(() => {});
        if (page.refusing) page.refusing(request.url).then(refuse, refuse);
        else refuse();
      } });
      await send("Fetch.enable", { patterns: [{ urlPattern: "http*" }] });
      await send("Runtime.runIfWaitingForDebugger");
    };
    await page.send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: true, flatten: true });
  }

  /** The frame of a template in `page`, which is a process of its own, once its document is there. `ask` tells it from others,
   *  and `which` the "stage" of its template from the "gallery" of its files. */
  async frameIn(page, ask = null, which = "stage") {
    const target = await until("the frame is there", async () => {
      // Read each time: a template that is loaded anew meanwhile gets another address.
      const address = ask && (await page.get(`[...cards.values()].find((card) => card.ask.id === ${JSON.stringify(ask)}).${which}?.frame?.src`));
      const { targetInfos } = await this.send("Target.getTargets");
      return targetInfos.find(({ type, url, browserContextId }) => browserContextId === page.browserContextId &&
        type === "iframe" && (ask ? url === address : url.includes("/_frame/")));
    });
    const { sessionId } = await this.send("Target.attachToTarget", { targetId: target.targetId, flatten: true });
    const frame = new Page((call, params) => this.send(call, params, sessionId));
    this.#pages.set(sessionId, frame);
    for (const domain of ["Runtime", "Log"]) await frame.send(`${domain}.enable`);
    // Without its own word a frame takes the emulated phone for one with a mouse.
    if (page.phone) await frame.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 1 });
    frame.url = target.url;
    await until("its document is parsed", () => frame.get(`document.readyState === "complete"`));
    return frame;
  }

  /** Not by `Browser.close`: now and then Chrome, with nothing left to do, answers neither that nor anything after it. */
  async stop() {
    const gone = new Promise((done) => this.#process.on("exit", done));
    if (this.#process.exitCode === null && this.#process.kill("SIGKILL")) await gone;
    this.#clean();
  }

  #clean() {
    if (this.#process.exitCode === null) this.#process.kill("SIGKILL");
    rmSync(this.#profile, { recursive: true, force: true, maxRetries: 5 });
  }
}

export class Page {
  /** What the page asked for, without what Chrome's error page did, and what it wrote to the console, the browser's own errors included. */
  requests = [];
  problems = [];
  /** What the browser asked before it left the page. The answer is always yes. */
  asked = [];
  #answer = null;
  /** Whether the address is one that `intercept` was last asked for. */
  #isAsked = () => false;
  /** What the tab shows. The browser names each document by its loader. `broke` are the errors that ended a script of it at the start. */
  #document = { loader: null, hasRun: false, broke: [] };
  /** The frame that each script context belongs to. */
  #contexts = new Map();

  constructor(send) {
    this.send = send;
  }

  receive(method, params) {
    // It may be gone again, with a template that was started anew.
    if (method === "Target.attachedToTarget") this.onFrame?.(params.sessionId).catch(() => {});
    if (method === "Network.requestWillBeSent" && params.documentURL !== ERROR_PAGE) this.requests.push(params.request);
    if (method === "Log.entryAdded") this.problems.push(params.entry.text);
    if (method === "Runtime.consoleAPICalled") this.problems.push(params.args.map((arg) => arg.value).join(" "));
    if (method === "Runtime.exceptionThrown") this.#fail(params.exceptionDetails);
    if (method === "Runtime.executionContextCreated") this.#contexts.set(params.context.id, params.context.auxData.frameId);
    if (method === "Page.frameNavigated" && !params.frame.parentId) {
      this.#document = { loader: params.frame.loaderId, frame: params.frame.id, hasRun: false, broke: [] };
    }
    if (method === "Page.lifecycleEvent" && params.name === "DOMContentLoaded" && params.loaderId === this.#document.loader) {
      this.#document.hasRun = true;
    }
    if (method === "Fetch.requestPaused") this.#reply(params);
    if (method === "Page.javascriptDialogOpening") {
      this.asked.push(params.type);
      // The tab may be gone with the answer.
      this.send("Page.handleJavaScriptDialog", { accept: true }).catch(() => {});
    }
  }

  #fail({ text, exception, executionContextId }) {
    const what = exception?.description ?? text;
    this.problems.push(what);
    // Neither a promise, which may fail at any time, nor a template in a frame.
    const isStart = text === "Uncaught" && !this.#document.hasRun && this.#contexts.get(executionContextId) === this.#document.frame;
    if (isStart) this.#document.broke.push(what);
  }

  /** Comes back once the new document is there and its scripts have run, the deferred ones too. An error that ended one of them is thrown. */
  async load() {
    await this.#go(this.url);
    this.#assertWhole();
  }

  /** The same for the address that the tab has now. */
  async reload() {
    const { loader: old } = this.#document;
    await this.send("Page.reload");
    await this.#hasRun("the page loaded anew", (loader) => loader !== old);
    this.#assertWhole();
  }

  /** To an empty document. The next `load` then loads, also where only the hash is another. */
  async leave() {
    await this.#go("about:blank");
  }

  async #go(url) {
    const { loaderId, errorText } = await this.send("Page.navigate", { url });
    if (errorText) throw new Error(`${url} doesn't load: ${errorText}`);
    if (!loaderId) throw new Error(`${url} is in the document that the tab shows already, so nothing is loaded`);
    await this.#hasRun(url, (loader) => loader === loaderId);
  }

  /** By what the browser tells. `readyState` is "interactive" before the deferred scripts, and a question may be lost with the old document. */
  async #hasRun(what, isNew) {
    try {
      await until(`${what} has run its scripts`, () => isNew(this.#document.loader) && this.#document.hasRun);
    } catch (cause) {
      throw await this.#withPage(cause);
    }
  }

  #assertWhole() {
    const { broke } = this.#document;
    if (broke.length) throw new Error(`${this.url} breaks at the start:\n${broke.join("\n")}`);
  }

  async #withPage({ message }) {
    const text = await this.get("document.body.innerText").catch((cause) => `nothing: ${cause.message}`);
    // A hostile template may say one thing thousands of times.
    const console = [...new Set(this.problems)].slice(-20).join("\n") || "nothing";
    return new Error(`${message}\nThe page says:\n${text}\nIts console:\n${console}`);
  }

  /** Runs `source` in every document this tab loads from now on, before the page's own script. */
  async before(source) {
    await this.send("Page.addScriptToEvaluateOnNewDocument", { source });
  }

  /**
   * Answers the page's requests that match `pattern` in the board's place. `answer` may take its time,
   * and gives null to let the board reply, or "lost" to cut the connection.
   */
  async intercept(pattern, answer) {
    this.#answer = answer;
    const parts = pattern.split("*").map((part) => part.replace(/[.+?^${}()|[\]\\]/g, "\\$&"));
    const asked = new RegExp(`^${parts.join(".*")}$`);
    this.#isAsked = (url) => asked.test(url);
    await this.send("Fetch.enable", { patterns: [{ urlPattern: pattern }] });
  }

  async #reply({ requestId, request }) {
    // One for the pattern before can come after the change, and isn't for this answer.
    const reply = this.#isAsked(request.url) ? await this.#answer(request) : null;
    const { status = 200, type = "application/json", body = "", headers = {} } = reply ?? {};
    const [call, params] =
      reply === null ? ["continueRequest"]
      : reply === "lost" ? ["failRequest", { errorReason: "ConnectionReset" }]
      : ["fulfillRequest", {
          responseCode: status,
          responseHeaders: Object.entries({ "Content-Type": type, ...headers }).map(([name, value]) => ({ name, value })),
          body: Buffer.from(body).toString("base64"),
        }];
    // The page may have given the request up meanwhile.
    await this.send(`Fetch.${call}`, { requestId, ...params }).catch(() => {});
  }

  /** The value of `expression` in the page. */
  async get(expression) {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", { expression, returnByValue: true });
    if (exceptionDetails) throw new Error(`${expression}: ${exceptionDetails.exception?.description}`);
    return result.value;
  }

  async until(what, expression, patience) {
    try {
      return await until(what, () => this.get(expression), patience);
    } catch (cause) {
      throw await this.#withPage(cause);
    }
  }

  async press(...keys) {
    for (const key of keys) {
      const [windowsVirtualKeyCode, text] = KEYS[key];
      const event = { key: key === "Space" ? " " : key, code: key, windowsVirtualKeyCode };
      await this.send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", text, ...event });
      await this.send("Input.dispatchKeyEvent", { type: "keyUp", ...event });
    }
  }

  async type(text) {
    await this.send("Input.insertText", { text });
  }

  /** The text of what has the focus; empty when nothing has, which the browser reports as the body. */
  focused() {
    return this.get(`document.activeElement === document.body ? "" : document.activeElement.innerText`);
  }

  /** Tab, until the text of what has the focus contains `text`: what a keyboard user does. */
  async tabTo(text) {
    for (let presses = 0; presses < 60; presses++) {
      if ((await this.focused()).includes(text)) return;
      await this.press("Tab");
    }
    throw new Error(`Tab never reaches ${JSON.stringify(text)}`);
  }

  /** What a screen reader gets, in the order it reads: `[{ role, name, ...properties }]`. */
  async spoken() {
    const { nodes } = await this.send("Accessibility.getFullAXTree");
    // They come level by level.
    const byId = new Map(nodes.map((node) => [node.nodeId, node]));
    const inOrder = (node) => (node ? [node, ...(node.childIds ?? []).flatMap((id) => inOrder(byId.get(id)))] : []);
    return inOrder(nodes[0])
      .filter((node) => !node.ignored)
      .map(({ role, name, properties = [] }) => ({
        ...Object.fromEntries(properties.map(({ name: key, value }) => [key, value.value])),
        role: role?.value,
        name: name?.value ?? "",
      }));
  }
}
