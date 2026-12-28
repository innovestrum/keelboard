// How the checks load the page: `load` and `reload` of browser.mjs, on which all others stand.

import assert from "node:assert/strict";
import { until } from "./browser.mjs";

/** `opened` is a name of the page's own scripts. */
const STATE = `[window.isOld ?? false, typeof opened !== "undefined"]`;

export function loadingChecks({ board, openTab, fresh, seconds }) {
  /** A tab whose request for `script` gets `answer`. */
  async function tabWith(script, answer) {
    const base = await fresh();
    const page = await openTab();
    await page.intercept(`${base}/${script}`, answer);
    return page;
  }

  return {
    async "loading: it comes back to the new document, with scripts that came late"() {
      const page = await tabWith("*.js", async () => (await seconds(0.3), null));
      for (const again of ["load", "load", "reload"]) {
        await page[again]();
        assert.deepEqual(await page.get(STATE), [false, true], again);
        await page.get("window.isOld = true");
      }
      return page;
    },

    async "loading: a page that breaks at the start, or isn't there, says so"() {
      const page = await tabWith("board.js", () => ({ type: "text/javascript", body: "nothere();" }));
      await assert.rejects(page.load(), /breaks at the start:\nReferenceError: nothere is not defined/);
      await assert.rejects(page.reload(), /breaks at the start:\nReferenceError: nothere is not defined/);
      const picture = "data:image/png;base64,AAAA";
      await page.get(`void (new Image().src = "${picture}")`);
      await until("the page's own picture counts as loaded", () => page.requests.some(({ url }) => url === picture));
      page.requests = page.requests.filter(({ url }) => url !== picture);
      page.url += "/#archive";
      await assert.rejects(page.load(), /nothing is loaded/);
      await page.leave();
      await board("stop");
      await assert.rejects(page.load(), /doesn't load: net::ERR_CONNECTION_REFUSED/);
      // Chrome's own page has pictures too, and they don't count. It loads itself anew now and then, and has no document then.
      await until("Chrome's own page is whole", () =>
        page.get(`location.protocol === "chrome-error:" && document.readyState === "complete"`).catch(() => false));
      await board("start");
      return page;
    },
  };
}
