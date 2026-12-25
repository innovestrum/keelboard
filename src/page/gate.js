"use strict";

// Alone in a frame (src/api/frame.rs), before any code of an agent is in it, when `frame.js` has said that the browser
// refuses it every request. The page takes that only from here. If it is so, the page fetches the document and the files
// for this frame, and the document takes the place of this one. In a block, so that no name stays behind for a template.

{
  /** A browser that doesn't answer either is taken for one that refuses. */
  const PATIENCE = 5_000;
  const page = window.parent;
  const tell = (message) => page.postMessage({ keelboard: 1, ...message }, "*");

  /**
   * In a document that is written, Chrome counts the lines of each script from its own start. With as many empty ones
   * before it an error names the line that it would in the document from the board.
   */
  function withLines(sent) {
    const html = sent.replace(/\r\n?/g, "\n");
    /** For the search: as long as before, however an author writes the tag. */
    const lower = (text) => text.replace(/<\/script/gi, "<\/script");
    const tags = lower(html);
    let [padded, at, from, lines] = ["", 0, 0, 0];
    for (const { text, type } of new DOMParser().parseFromString(html, "text/html").scripts) {
      if (!text) continue;
      const start = tags.indexOf(`>${lower(text)}<\/script`, from) + 1;
      if (!start) continue;
      from = start + text.length;
      if (!["", "module", "text/javascript"].includes(type)) continue;
      const before = html.slice(at, start);
      lines += before.split("\n").length - 1;
      padded += before + "\n".repeat(lines);
      at = start;
    }
    return padded + html.slice(at);
  }

  addEventListener("message", ({ source, data }) => {
    if (source !== page || data?.keelboard !== 1) return;
    if (data.ping) tell({ pong: data.ping });
    if (typeof data.html !== "string") return;
    window.keelboardFiles = data.files;
    const html = withLines(data.html);
    // The new document keeps the policy, the sandbox and the address of this one, and ends what listens here.
    document.open();
    document.write(html);
    document.close();
  });

  // Not before: a document that is still being read can't be replaced.
  addEventListener("load", async () => {
    tell({ cut: await fetch("gate", { method: "HEAD", signal: AbortSignal.timeout(PATIENCE) }).then(() => false, () => true) });
  });
}
