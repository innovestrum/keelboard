// An HTTPS address in front of the board, as a tunnel or a reverse proxy gives it one.

import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { request } from "node:http";
import { createServer } from "node:https";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** `tests/page.rs` lets the board answer to it; `Browser` finds it on this computer. */
export const HTTPS_NAME = "board.test";

/** The address. The certificate is made here, each time: none belongs into a public repository. */
export async function httpsInFrontOf(base) {
  const dir = mkdtempSync(join(tmpdir(), "keelboard-https-"));
  const [key, cert] = ["key.pem", "cert.pem"].map((name) => join(dir, name));
  execFileSync("openssl", ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", `/CN=${HTTPS_NAME}`,
    "-keyout", key, "-out", cert], { stdio: "ignore" });
  const options = { key: readFileSync(key), cert: readFileSync(cert) };
  rmSync(dir, { recursive: true });
  const { hostname, port } = new URL(base);
  const server = createServer(options, (asked, reply) => {
    const { url: path, method, headers } = asked;
    const passed = request({ hostname, port, path, method, headers }, (answer) => {
      reply.writeHead(answer.statusCode, answer.headers);
      answer.pipe(reply);
    });
    passed.on("error", () => reply.destroy());
    reply.on("close", () => passed.destroy());
    asked.pipe(passed);
  });
  await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
  server.unref();
  return `https://${HTTPS_NAME}:${server.address().port}`;
}
