// What the page says of a session that is closed and that the answer wakes (ADR-0029). What the board says of it and
// when is in `tests/wake.rs`; here it is put into the board's replies. `check.mjs` runs this with its own helpers.

import assert from "node:assert/strict";
import { cardOf, part } from "./templates.mjs";

const SESSION = "1a6f0c1e-0000-4000-8000-000000000001";
const WHYS = ["app", "editor", "untouched", "noProgram", "noFolder", "noConversation", "trust", "off", "signedOut", "rights", "twofold", "interrupted", "other", "noProgramApp", "trustApp", "offApp", "signedOutApp", "rightsApp", "twofoldApp"];
const HINT = `${part("one", "hint")}.innerText`;
const FATE = `${part("one", "fate")}.innerText`;
const CODES = (name) => `[...${part("one", name)}.querySelectorAll("code")].map((n) => n.textContent)`;
const WIDE = `document.documentElement.scrollWidth > innerWidth || [...document.querySelectorAll(".hint, .fate")].some((n) => n.scrollWidth > n.clientWidth + 1)`;

export function wakeChecks({ browser, push, fresh, sendAll, seconds, size }) {
  /** The page at home with the ask "one", and `say`, which has the board say something else of its session. */
  async function open(wake, language) {
    const base = await fresh({ home: "alone", language });
    await push("one");
    const page = await browser.open(base);
    let now = wake;
    let told;
    let turn = Promise.withResolvers();
    await page.intercept(`${base}/api/board*`, async ({ url }) => {
      if (url.includes("since=") && told === now) await Promise.race([turn.promise, seconds(20)]);
      told = now;
      const board = await (await fetch(`${base}/api/board`)).json();
      const ask = board.asks.find(({ id }) => id === "one");
      if (now) ask.wake = { session: SESSION, ...now };
      return { body: JSON.stringify(board) };
    });
    await page.load();
    await page.until("the ask shows", `Boolean(${cardOf("one")})`);
    await page.get(`opened?.ask.id === "one" || ${part("one", "head")}.click()`);
    const say = (wake) => {
      now = wake;
      const before = turn;
      turn = Promise.withResolvers();
      before.resolve();
    };
    const send = async () => {
      await page.get(`${cardOf("one")}.pick("a")`);
      await sendAll(page);
      say(now && { ...now });
      await page.until("it is sent", `${cardOf("one")}.answered`);
      await page.get(`opened?.ask.id === "one" || ${part("one", "head")}.click()`);
    };
    return { page, say, send };
  }

  /**
   * The page with these asks, of which "one" is settled, and `stop`, which has the board say that its session stands
   * still. `sent` has what the page tells the board of it.
   */
  async function openStopped(others, language) {
    const base = await fresh({ home: "alone", language });
    for (const id of ["one", ...others]) await push(id);
    const page = await browser.open(base);
    const sent = [];
    let now = [];
    await page.intercept(`${base}/api/*`, async ({ url, postData }) => {
      if (url.endsWith("/stopped/seen")) {
        sent.push(JSON.parse(postData));
        now = [];
        return { status: 204 };
      }
      if (!url.includes("/api/board")) return null;
      const board = await (await fetch(`${base}/api/board`)).json();
      Object.assign(board.asks.find(({ id }) => id === "one"), { status: "settled", settledAt: board.now });
      return { body: JSON.stringify({ ...board, stopped: now }) };
    });
    await page.load();
    await page.until("the board is there", "started");
    const stop = async (stopped) => {
      now = stopped;
      await page.get("readAgain()");
      await page.until("the page has it", `JSON.stringify(stops.map(({ since }) => since)) === ${JSON.stringify(JSON.stringify(stopped.map(({ since }) => since)))}`);
    };
    return { page, stop, sent };
  }
  const STOP = { session: SESSION, ask: "one", app: false, since: 1_798_000_000_000 };
  const shows = (id) => `Boolean(byId("${id}").checkVisibility())`;
  const TODO = `byId("stands").querySelector(".todo").innerText`;

  return {
    async "a session that stands still has a row above the asks, moves none of them, and its press says what to do"() {
      const { page, stop, sent } = await openStopped(["two", "three"]);
      const at = () => page.get(`[opened.ask.id, opened.part.heading.getBoundingClientRect().top]`);
      const before = await at();
      assert.equal(await page.get(shows("stopped")), false, "nothing stands still");
      await stop([STOP]);
      assert.deepEqual(await at(), before);
      assert.match(await page.get(`byId("stopped").innerText`), /Title one\s+Agent waits/);
      assert.match(await page.get("document.title"), /^Agent needs you · /);
      assert.match(await page.get(`byId("stopped-spoken").textContent`), /needs you: .*Title one/);

      await page.get(`byId("stopped").querySelector("button").click()`);
      await page.until("its place shows", shows("stands"));
      assert.match(await page.get(TODO), /In a terminal: claude attach 1a6f0c1e$/);
      assert.equal(await page.get(shows("nothing-picture")), false, "all is done, says the picture");
      await stop([STOP]);
      assert.equal(await page.get("opened"), null, "an update leads away from it");
      // The next one that stops, and the first goes on.
      await stop([{ ...STOP, app: true, since: STOP.since + 1 }]);
      assert.match(await page.get(TODO), /Open the session in the Claude app and write “go on”\.$/);

      await page.get(`byId("stands").querySelector("button").click()`);
      await page.until("the next ask opens", `opened?.ask.id === "two"`);
      assert.deepEqual(sent, [{ session: SESSION, since: STOP.since + 1 }]);
      assert.equal(await page.get(shows("stopped")), false);
      return page;
    },

    async "with no ask open the page says that a session stands still, and not that all is done"() {
      const { page, stop } = await openStopped([]);
      await page.until("all is done", shows("nothing-picture"));
      await stop([STOP, { ...STOP, session: SESSION.replace("1a", "2b"), ask: "gone", name: "Prices", since: STOP.since + 1 }]);
      assert.deepEqual(await page.get(`["stands", "nothing-picture", "nothing-text"].map((id) => byId(id).checkVisibility())`), [true, false, false]);
      assert.equal(await page.get(`byId("count").innerText`), "No ask waits");
      assert.match(await page.get(`byId("stands").innerText`), /Title one[^]*Prices[^]*claude attach 2b6f0c1e/);
      await stop([]);
      assert.deepEqual(await page.get(`["stands", "nothing-picture", "nothing-text"].map((id) => byId(id).checkVisibility())`), [false, true, true]);
      return page;
    },

    async "that a session stands still is said in Ukrainian and Russian too, and fits a phone"() {
      let page;
      for (const language of ["uk", "ru"]) {
        await page?.close();
        const tab = await openStopped(["two"], language);
        page = tab.page;
        await size(page, 320);
        for (const app of [false, true]) {
          await tab.stop([{ ...STOP, app, since: STOP.since + Number(app) }]);
          await page.get(`openCard([...cards.values()].find(({ ask }) => ask.id === "two"))`);
          assert.equal(await page.get(shows("stopped")), true, "beside an ask");
          await page.get("goToStops()");
          const words = await page.get(`(() => { const n = byId("stands").cloneNode(true); n.querySelectorAll("code, bdi").forEach((c) => c.remove()); return n.textContent + byId("stopped").querySelector(".sub").textContent; })()`);
          assert.doesNotMatch(words.replace(/Claude/g, ""), /[A-Za-z{}]/, language);
          assert.equal(await page.get(`document.documentElement.scrollWidth > innerWidth`), false, language);
        }
      }
      return page;
    },

    async "a closed session: the owner reads that the answer wakes it, then what came of that"() {
      const { page, say, send } = await open({ state: "asleep" });
      await page.until("before the answer", `${HINT} === "The session that asked is closed. Your answer wakes it, and it goes on in the background."`);
      say({ state: "cannot", why: "editor" });
      await page.until("one of an editor", `${HINT} === "The session that asked won't go on by itself after your answer. It was in your editor: open it there and write “go on”."`);
      say({ state: "cannot", why: "untouched" });
      await page.until("one that was only opened", `${HINT} === "The session that asked won't go on by itself after your answer. It is open, but nothing has been written in it since: write “go on” there."`);
      say(null);
      await page.until("it is open again, or the board wakes none", `${HINT}.startsWith("No agent is listening right now.")`);

      say({ state: "asleep" });
      await page.until("closed again", `${HINT}.includes("wakes it")`);
      await send();
      await page.until("the board is at it", `${FATE} === "Sent. The session that asked is closed, and the board is waking it."`);
      say({ state: "woken" });
      await page.until("it is awake", `${FATE}.startsWith("Sent. The session that asked is awake and goes on in the background.")`);
      assert.deepEqual(await page.get(CODES("fate")), ["claude agents"]);
      say({ state: "needsOwner" });
      await page.until("it needs a permission", `${FATE}.includes("needs your permission or an answer there.")`);
      assert.deepEqual(await page.get(CODES("fate")), ["claude attach 1a6f0c1e"]);
      say({ state: "cannot", why: "trust" });
      await page.until("it can't", `${FATE}.startsWith("Sent, and your answer waits here. The session that asked hasn't gone on by itself.")`);
      assert.deepEqual(await page.get(CODES("fate")), [`claude --resume ${SESSION}`]);
      assert.equal(await page.get(`document.body.innerText.includes("\`") || document.getElementById("announcer").textContent.includes("\`")`), false);
      return page;
    },

    async "a session of the app: the owner reads when it is the app's again, and where it needs them"() {
      const { page, say, send } = await open({ state: "asleep" });
      await page.until("before the answer", `${HINT}.includes("wakes it")`);
      await send();
      say({ state: "wokenApp" });
      await page.until("it goes on", `${FATE} === "Sent. The session that asked is awake and goes on in the background. Once its turn is over, you can go on with it in the Claude app."`);
      say({ state: "ended" });
      await page.until("its turn is over", `${FATE}.endsWith("and its turn is over. Open it in the Claude app to see what it did.")`);
      say({ state: "endedForOwner" });
      await page.until("it needs a permission", `${FATE}.endsWith("until it needed you, for a permission or an answer. Open it in the Claude app and write “go on”.")`);
      assert.deepEqual(await page.get(CODES("fate")), []);
      say({ state: "cannot", why: "signedOutApp" });
      await page.until("it isn't signed in", `${FATE}.includes("open it in the Claude app and write “go on”")`);
      assert.deepEqual(await page.get(CODES("fate")), ["claude auth login"]);
      return page;
    },

    async "the owner reads it in Ukrainian and Russian too, and on a phone all of it"() {
      let page;
      for (const language of ["uk", "ru"]) {
        await page?.close();
        const tab = await open({ state: "asleep" }, language);
        page = tab.page;
        await size(page, 320);
        const read = async (name, mark) => {
          await page.until(mark, `${part("one", name)}.innerText !== window.last`);
          const text = await page.get(`window.last = ${part("one", name)}.innerText`);
          const said = await page.get(`(() => { const n = ${part("one", name)}.cloneNode(true); n.querySelectorAll("code").forEach((c) => c.remove()); return n.textContent; })()`);
          assert.doesNotMatch(said.replace(/Claude( Code)?/g, ""), /[A-Za-z{}]/, `${language}, ${mark}`);
          assert.equal(await page.get(WIDE), false, `${language}, ${mark}: ${text}`);
        };
        await read("hint", "asleep");
        for (const why of WHYS) {
          tab.say({ state: "cannot", why });
          await read("hint", why);
        }
        await tab.send();
        for (const state of ["waking", "woken", "needsOwner", "wokenApp", "ended", "endedForOwner"]) {
          tab.say({ state });
          await read("fate", state);
        }
        for (const why of WHYS) {
          tab.say({ state: "cannot", why });
          await read("fate", why);
        }
      }
      return page;
    },
  };
}
