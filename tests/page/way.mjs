// The way home (#317): the house and `H` from wherever the owner is, and the empty place while sessions wait in their
// chats. `check.mjs` runs this with its own helpers. No link to the app is followed: see `session.mjs`.

import assert from "node:assert/strict";
import { bringIntoSight, cardOf, pressAt } from "./templates.mjs";

const IN_APP = "local_0a0f0c1e-0000-4000-8000-00000000000a";
const chat = (n, project = "") => `${project}claude-0123456789abcde${n}-1`;
/** The open ask, or in the archive its address, and whether the house shows that the owner is at home. */
const AT = `[place().archive ? location.hash : (opened?.ask.id ?? null), home.ariaCurrent === "page"]`;
/** What the empty place says of the sessions: its heading, and of each line the mark, the question, the name and where that leads. */
const HERE = `(byId("nothing-waits").checkVisibility() ? [byId("nothing-waits-title").innerText, ...[...document.querySelectorAll("#nothing-waits .wait")].map((row) => [...[".chip", ".asks", "bdi"].map((part) => row.querySelector(part)?.innerText ?? null), row.querySelector(".lead").getAttribute("href")])] : null)`;
const shown = (id) => `byId("${id}").checkVisibility()`;
const EMPTY = `[${shown("nothing-picture")}, ${shown("nothing-text")} && byId("nothing-text").innerText, ${shown("nothing-more")} && byId("nothing-more").innerText]`;

export function wayChecks({ browser, board, push, openTab, fresh, settled, sendAnswer, seconds, size, tap }) {
  const wait = (id, question, folder) => push(id, { title: question, question, refs: { session: "s", folder }, options: undefined, recommended: undefined });
  const key = async (page, code) => {
    const event = { code, key: code.at(-1).toLowerCase(), windowsVirtualKeyCode: code.charCodeAt(3) };
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", text: event.key, ...event });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...event });
    await seconds(0.06);
  };
  const rested = (page) => page.get("typedAt = openedAt = ledAt = -Infinity; 0");

  /** `later` were put off and `sent` answered; `chats` are lines of sessions. The first of these has a way there. */
  async function boardOf({ asks = [], later = [], sent = [], ended = [], chats = [], ...options } = {}) {
    const base = await fresh({ language: options.language });
    for (const id of ended) await settled(id);
    for (const [id, more] of [...asks, ...later, ...sent].map((one) => [one].flat())) await push(id, more);
    for (const id of later) await sendAnswer(id, { choice: "later" });
    for (const [id] of sent.map((one) => [one].flat())) await sendAnswer(id, { choice: "a" });
    for (const [id, question, folder] of chats) await wait(id, question, folder);
    const page = await openTab(options);
    await page.intercept(`${base}/api/board*`, async ({ url, headers }) => {
      // A tab of the board before this one may still ask.
      const reply = await fetch(url, { headers }).then((got) => got.json(), () => null);
      if (!reply) return "lost";
      if (reply.inChat?.[0]?.id === chats[0]?.[0]) Object.assign(reply.inChat[0] ?? {}, { appSession: IN_APP });
      return { body: JSON.stringify(reply) };
    });
    await page.load();
    await page.until("the board is there", `started && cards.size === ${asks.length + later.length + sent.length}`);
    return page;
  }

  return {
    async "way: from the archive, an ask in it, a sent one and one put off, a press or H leads to the ask that was open last"() {
      let last;
      for (const phone of [false, true]) {
        await last?.close();
        const page = (last = await boardOf({ asks: ["one", "two", "three"], later: ["put"], sent: ["gone"], ended: ["old"], phone }));
        const WAYS = phone ? [() => tap(page, "home")] : [() => page.get("home.click()"), () => key(page, "KeyH")];
        const PLACES = {
          "the archive": `goTo(archiveHome())`, "an ask in it": `goTo(archiveAddress("old"))`,
          "a sent ask": `goToCard(${cardOf("gone")})`, "one put off": `goToCard(${cardOf("put")})`,
        };
        assert.deepEqual(await page.get(AT), ["one", true]);
        const all = async (there, why) => {
          for (const [from, leads] of Object.entries(PLACES)) for (const go of WAYS) {
            await page.get(`${leads}; 0`);
            assert.equal((await page.get(AT))[1], false, `${from} looks like home`);
            await rested(page);
            await go();
            assert.deepEqual(await page.get(AT), [there, true], `${from}, ${why}`);
            assert.equal(await page.get(`document.activeElement === (opened?.part.heading ?? byId("nothing"))`), true, `the keyboard stays behind, ${from}`);
          }
        };
        await page.get(`goToCard(${cardOf("two")})`);
        await all("two", "it was open last");
        // It is over, so the one before it is the last that waits, and after that the first in the list.
        await page.get(`goToCard(${cardOf("three")}); goToCard(${cardOf("two")}); goToCard(${cardOf("gone")})`);
        await board("withdraw", { id: "two" });
        await page.until("it has ended", `${cardOf("two")}?.closed ?? true`);
        await rested(page);
        await WAYS[0]();
        assert.deepEqual(await page.get(AT), ["three", true]);
        await page.reload();
        await page.until("the board is there again", "started");
        await page.get(`goToCard(${cardOf("gone")}); openedKeys.clear()`);
        await rested(page);
        await WAYS[0]();
        assert.deepEqual(await page.get(AT), ["one", true], "none was open before");
        // With none that waits it is the empty place, and neither the sent one nor the one put off opens by itself there.
        for (const id of ["one", "three"]) await board("withdraw", { id });
        await page.until("none waits", `waitingIn(null) === 0`);
        await all(null, "none waits");
      }
      return last;
    },

    async "way: what is begun stays, H is a letter in the note, and what wasn't sent is still home"() {
      const page = await boardOf({ asks: ["one", "two"], sent: ["gone"] });
      await page.get(`opened.part.note.focus()`);
      await page.type("half a ");
      await key(page, "KeyH");
      assert.deepEqual(await page.get(`[${AT}, opened.held.note]`), [["one", true], "half a h"]);
      await page.get(`goToCard(${cardOf("gone")}); opened.part.note.focus()`);
      await page.type("more");
      await key(page, "KeyH");
      assert.deepEqual(await page.get(AT), ["gone", false], "it leads away from a text");
      await page.get("home.click()");
      assert.deepEqual(await page.get(`[${AT}, opened.held.note, ${cardOf("gone")}.held.note]`), [["one", true], "half a h", "moreh"]);
      // With nothing else it is where the page would lead by itself.
      for (const id of ["one", "two"]) await page.get(`goToCard(${cardOf(id)}); opened.pick("a")`);
      await page.get(`goToCard(${cardOf("two")}); goTo(archiveHome()); home.click()`);
      assert.deepEqual(await page.get(AT), ["two", true], "one that is ready to go waits too");
      // With the keys off it is no key.
      await page.get(`goToCard(${cardOf("gone")}); turnKeys(false)`);
      await rested(page);
      await key(page, "KeyH");
      assert.deepEqual(await page.get(`[${AT}, home.title]`), [["gone", false], "Home"]);
      return page;
    },

    async "way: the house has one place everywhere, no height of its own, a name, a tip with its key, and 44 px for a finger"() {
      let last;
      for (const project of ["", "cafe:"]) for (const [phone, widths] of [[false, [760, 1150, 1440, 2250]], [true, [320, 390, 800]]]) {
        await last?.close();
        const page = (last = await boardOf({ asks: ["one"], sent: [`${project}gone`], ended: ["old"], phone }));
        for (const width of widths) {
          await size(page, width, 900);
          const seen = [];
          for (const leads of [`goToCard(${cardOf("one")})`, `goToCard(${cardOf(`${project}gone`)})`, `goTo(archiveHome())`, `goTo(archiveAddress("old"))`]) {
            await page.get(`${leads}; scrollTo(0, 0)`);
            seen.push(await page.get(`(() => {
              const box = (id) => byId(id).getBoundingClientRect();
              const { x, y, width, height } = box("home");
              const edges = [[x + 0.5, y + height / 2], [x + width - 0.5, y + height / 2], [x + width / 2, y + 0.5], [x + width / 2, y + height - 0.5]];
              return { at: [x, y, width, height], hit: edges.filter(([a, b]) => a < 0 || home.contains(document.elementFromPoint(a, b))).length, head: box("head").height, name: box("name").height, meets: [...byId("name").querySelectorAll("bdi")].some((node) => node.getBoundingClientRect().x < x + width) };
            })()`));
          }
          const which = `${project || "one project"}, ${width} px, ${JSON.stringify(seen)}`;
          const [first] = seen;
          for (const { at, head, name, meets, hit } of seen) {
            assert.deepEqual([at, head, meets, hit], [first.at, name, false, 4], which);
            assert(!phone || (at[0] >= -2 && at[1] >= 0 && at[2] >= 44 && at[3] >= 44), which);
          }
        }
        await page.get(`goTo(archiveHome())`);
        const [button] = (await page.spoken()).filter(({ role, name }) => role === "button" && name === "Home");
        assert.ok(button, "a screen reader doesn't get it");
        assert.equal(await page.get("home.title"), phone ? "Home" : "Home (H)");
      }
      return last;
    },

    async "way: the legend has H where it leads somewhere, and it comes through the frame of a template too"() {
      const mine = `<title>x</title><script type="application/json" id="example">{}</script><p id="spot" style="height: 90px">Here</p>`;
      await fresh({ templates: { mine } });
      await push("one");
      await push("gone", { template: "mine", data: {} });
      await sendAnswer("gone", { choice: "a" });
      const page = await openTab();
      await page.load();
      await page.until("the asks show", "cards.size === 2");
      const has = `[...legend.querySelectorAll("[data-for=home]")].some((row) => row.checkVisibility())`;
      assert.equal(await page.get(has), false, "at home it leads nowhere");
      await page.get("goTo(archiveHome())");
      assert.equal(await page.get(has), true);
      await page.get(`goToCard(${cardOf("gone")})`);
      assert.equal(await page.get(has), true);
      await page.until("the template runs", "opened.stage?.ready === true");
      await bringIntoSight(page, "gone");
      const frame = await browser.frameIn(page, "gone");
      const [outer, inner] = [await page.get("(({ x, y }) => ({ x, y }))(opened.stage.frame.getBoundingClientRect())"), await frame.get(`(({ x, y }) => ({ x, y }))(document.querySelector("#spot").getBoundingClientRect())`)];
      await pressAt(page, { x: outer.x + inner.x + 9, y: outer.y + inner.y + 9 });
      await page.until("the frame has the focus", `document.activeElement.matches(".stage .frame")`);
      await key(page, "KeyH");
      await page.until("it leads home", `opened.ask.id === "one"`);
      return page;
    },

    async "way: a chosen project or role stays chosen, and out of the archive of one the way leads to all that show"() {
      const page = await boardOf({ asks: ["one", "cafe:one", "cafe:two"], sent: ["cafe:gone"], ended: ["cafe:old", "old"] });
      await page.get(`goProject("cafe"); goToCard(${cardOf("cafe:two")}); goToCard(${cardOf("cafe:gone")}); home.click()`);
      assert.deepEqual(await page.get(`[${AT}, onlyProject]`), [["cafe:two", true], "cafe"]);
      // Nothing waits in it any more: its empty place, though something waits in another project.
      await page.get("goTo(archiveHome())");
      for (const id of ["cafe:one", "cafe:two"]) await board("withdraw", { id });
      await page.until("both have ended", `waitingIn("cafe") === 0`);
      await page.get("home.click()");
      assert.deepEqual(await page.get(`[${AT}, onlyProject, ${shown("nothing-next")}]`), [[null, true], "cafe", true]);
      await page.get(`goProject(null); goTo("#archive/cafe:"); home.click()`);
      assert.deepEqual(await page.get(`[${AT}, onlyProject]`), [["one", true], null]);

      const roles = await boardOf({ asks: ["one", ["plan", { role: "design" }]], sent: [["gone", { role: "design" }]] });
      await roles.get(`showOnly("design"); goToCard(${cardOf("gone")}); home.click()`);
      assert.deepEqual(await roles.get(`[${AT}, onlyRole]`), [["plan", true], "design"]);
      await board("withdraw", { id: "plan" });
      await roles.until("it has ended", `opened?.ask.id !== "plan"`);
      await roles.get(`goToCard(${cardOf("gone")}); home.click()`);
      assert.deepEqual(await roles.get(`[${AT}, onlyRole]`), [[null, true], "design"], "it leads to another role");
      // A link has opened one of another role, so home is elsewhere, and the house leads there.
      await push("plan2", { role: "design" });
      await roles.until("it opens", `opened?.ask.id === "plan2"`);
      await roles.get(`goToCard(${cardOf("one")})`);
      assert.deepEqual(await roles.get(AT), ["one", false]);
      await roles.get("home.click()");
      assert.deepEqual(await roles.get(AT), ["plan2", true]);
      await page.close();
      return roles;
    },

    async "way: an ask that is on its way is home until the board has it, and before the board was read the house loses no address"() {
      const page = await boardOf({ asks: ["one", "two"] });
      let release;
      const base = await page.get("location.origin");
      await page.intercept(`${base}/api/answers`, () => new Promise((done) => (release = () => done(null))));
      await page.get(`goToCard(${cardOf("two")}); opened.pick("a"); goToCard(${cardOf("one")}); opened.pick("a"); 0`);
      await page.get(`byId("send-all").click()`);
      await page.until("it is on its way", `Boolean(opened?.sending)`);
      assert.deepEqual(await page.get(AT), ["one", true]);
      await page.get("home.click()");
      assert.deepEqual(await page.get(AT), ["one", true]);
      release();
      await page.until("both have gone", `opened === null`);

      await push("three");
      await push("four");
      const late = await browser.open(base, { beside: page });
      late.url = `${base}/#four`;
      let read;
      await late.intercept(`${base}/api/board*`, () => (read ??= new Promise((done) => (release = () => done(null)))));
      await late.load();
      await late.get("home.click()");
      assert.equal(await late.get("location.hash"), "#four");
      release();
      await late.until("it opens", `opened?.ask.id === "four"`);
      await late.close();
      return page;
    },

    async "way: with no ask open the place names the sessions that wait, and is the empty place again once the last is gone"() {
      const chats = [[chat(1), "Is <b>it</b> on?", "shop"], [chat(2, "cafe:"), "Have you looked?", "prices"]];
      const page = await boardOf({ asks: ["one", "cafe:one"], chats });
      await page.get(`window.played = 0; const { play } = calm; calm.play = function () { played++; play.call(this); }; 0`);
      assert.equal(await page.get(HERE), null, "beside an open ask");
      for (const id of ["one", "cafe:one"]) {
        await page.get(`goToCard(${cardOf(id)}); opened.pick("a"); byId("send-all").click()`);
        await page.until(`${id} is sent`, `${cardOf(id)}.answered`);
      }
      await page.until("no ask is open", `opened === null && ${shown("nothing")}`);
      const way = `claude://claude.ai/epitaxy/${IN_APP}`;
      const [mine, others] = await page.get(`["", "cafe"].map(lettersOf)`);
      const LINES = [[mine, "Is <b>it</b> on?", "engineering", way], [others, "Have you looked?", "engineering · prices", null]];
      assert.deepEqual(await page.get(HERE), ["Two sessions wait in the chat", ...LINES]);
      assert.deepEqual(await page.get(`[...${EMPTY}, played]`), [false, false, "You have answered every ask", 0]);
      assert((await page.spoken()).some(({ role, name }) => role === "list" && name === "Two sessions wait in the chat"));
      // Nor twice in the list: the line with the count has no number.
      assert.equal(await page.get(`byId("count").innerText`), "No open asks now");
      await page.get(`document.querySelector("#nothing-waits .lead").focus()`);

      await board("withdraw", { id: chats[1][0] });
      await page.until("one is left", `inChat.length === 1`);
      assert.deepEqual(await page.get(HERE), ["One session waits in the chat", LINES[0]]);
      assert.equal(await page.get(`document.activeElement.matches("#nothing-waits .lead")`), true, "the keyboard is lost");
      await board("withdraw", { id: chats[0][0] });
      await page.until("none is left", `inChat.length === 0`);
      assert.equal(await page.get(HERE), null);
      assert.deepEqual(await page.get(`[...${EMPTY}, played]`), [true, "You have answered everything", "A new ask comes in here by itself", 1]);
      // The next one takes the place while the picture plays, and that isn't played once more.
      await wait(chat(3), "And now?", "shop");
      await page.until("it is there", `inChat.length === 1`);
      assert.deepEqual(await page.get(`[${HERE}[0], calm.frame, ${shown("nothing-picture")}]`), ["One session waits in the chat", null, false]);
      await board("withdraw", { id: chat(3) });
      await page.until("it is gone", `inChat.length === 0`);
      assert.deepEqual(await page.get(`[played, calm.frame, getComputedStyle(byId("nothing-text")).opacity]`), [1, null, "1"]);
      return page;
    },

    async "way: with one project chosen the place has its sessions, and leads on to those of another"() {
      const chats = [[chat(1), "Is it on?", "shop"], [chat(2, "cafe:"), "Have you looked?", "prices"]];
      const page = await boardOf({ asks: ["cafe:two"], sent: ["one", "cafe:one", "bar:one"], chats });
      const [here, there] = [["One session waits in the chat", [null, "Is it on?", "engineering", `claude://claude.ai/epitaxy/${IN_APP}`]], ["One session waits in the chat", [null, "Have you looked?", "engineering · prices", null]]];
      // The owner has left an ask that was sent open there.
      await page.get(`window.played = 0; const { play } = calm; calm.play = function () { played++; play.call(this); }; goToCard(${cardOf("one")}); goProject("cafe")`);
      await page.get(`opened.pick("a"); byId("send-all").click()`);
      await page.until("it is in the empty place", "opened === null");
      assert.deepEqual(await page.get(HERE), there);
      // The picture is still to come, but not in a project where nothing was done, whatever the way there.
      for (const go of [`goProject("bar")`, `goTo(archiveHome()); goProject("bar"); home.click()`]) {
        await page.get(`goProject("cafe"); playsNext = true; ${go}`);
        assert.deepEqual(await page.get(`[onlyProject, ${shown("nothing-picture")}, played]`), ["bar", true, 0], go);
      }
      await page.get(`goProject("cafe"); if (opened) home.click()`);
      const name = await page.get(`projectName("")`);
      assert.equal(await page.get(`byId("nothing-next").innerText`), `Next: ${name}, in the chat`);
      await board("withdraw", { id: chats[1][0] });
      await page.until("its own is gone", "inChat.length === 1");
      // Not that everything is answered, nor that nothing is open.
      assert.deepEqual(await page.get(`[${HERE}, ${EMPTY}[1], byId("nothing-next").innerText]`), [null, "Nothing waits for you in this project right now", `Next: ${name}, in the chat`]);
      await page.get(`byId("nothing-next").click()`);
      assert.deepEqual(await page.get(`[${AT}, ${HERE}, ${shown("nothing-next")}]`), [[null, true], here, false]);
      return page;
    },

    async "way: the sessions have room in the empty place in every language and at each width, and on a phone stand there once"() {
      let last;
      const long = "The notes are written and the pictures are made. Have you looked at them on your phone, and may they go out as they are?";
      const LOOK = `(() => {
        const place = byId("nothing-waits").getBoundingClientRect();
        const nodes = [...document.querySelectorAll("#nothing-waits :is(h2, .chip, .asks, bdi, .off)")].filter((node) => node.checkVisibility());
        const outside = nodes.filter((node) => { const { left, right } = node.getBoundingClientRect(); return left < place.left - 8.5 || right > place.right + 8.5 || (node.matches("h2, .asks") && node.scrollWidth > node.clientWidth + 1); });
        const rows = [...document.querySelectorAll("#nothing-waits .wait")].map((row) => ["asks", "off"].map((name) => row.querySelector("." + name).getBoundingClientRect()));
        const middle = byId("nothing").getBoundingClientRect().x + byId("nothing").clientWidth / 2;
        return { outside: outside.map(({ innerText }) => innerText), off: Math.round(Math.abs(place.x + place.width / 2 - middle)), wide: document.documentElement.scrollWidth > innerWidth,
          twice: byId("waits").checkVisibility(), canGo: rows.every(([, off]) => off.width > 0), meets: rows.some(([asks, off]) => off.width > 0 && asks.right > off.left) };
      })()`;
      for (const language of ["en", "uk", "ru"]) for (const [phone, widths] of [[true, [320, 390]], [false, [760, 1150, 2250]]]) {
        await last?.close();
        const page = (last = await boardOf({ sent: ["one", "cafe:one"], chats: [[chat(1), "On?", "shop"], [chat(2), long, "guest-shop-of-the-spring-sale"], [chat(3, "cafe:"), long, "cafe"]], language, phone }));
        for (const width of widths) {
          await size(page, width, 900);
          // What is there twice on a computer stands in the list, and beside it.
          assert.deepEqual(await page.get(LOOK), { outside: [], off: 0, wide: false, twice: !phone, canGo: phone, meets: false }, `${language}, ${width} px`);
        }
      }
      await size(last, 390, 844);
      await last.get(`document.querySelector("#nothing-waits .off").click()`);
      await last.until("it is taken off", `inChat.length === 2 && document.querySelectorAll("#nothing-waits .wait").length === 2`);
      await last.get(`byId("sign-out").click()`);
      await last.until("the form shows", shown("door"));
      assert.equal(await last.get(`document.querySelectorAll(".wait").length`), 0, "their texts stay after a sign-out");
      return last;
    },
  };
}
