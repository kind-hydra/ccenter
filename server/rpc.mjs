import http from "node:http";
import { readFileSync } from "node:fs";
import nacl from "tweetnacl";
import util from "tweetnacl-util";
import { PORT, SITE_ORIGIN } from "../config.mjs";
const { decodeBase64, encodeBase64, decodeUTF8, encodeUTF8 } = util;

const PRIV = decodeBase64(readFileSync("keys/laptop.key", "utf8").trim());
const seen = new Map();

function send(res, code, obj) {
  res.writeHead(code, {
    "Content-Type": "application/json",
    "Access-Control-Allow-Origin": SITE_ORIGIN,
    "Cache-Control": "no-store"
  });
  res.end(obj === undefined ? "" : JSON.stringify(obj));
}

const server = http.createServer((req, res) => {
  if (req.method === "OPTIONS") {
    res.writeHead(204, {
      "Access-Control-Allow-Origin": SITE_ORIGIN,
      "Access-Control-Allow-Methods": "POST, OPTIONS",
      "Access-Control-Allow-Headers": "Content-Type"
    });
    return res.end();
  }
  if (req.method === "GET" && req.url === "/health") return send(res, 200, { ok: true });
  if (req.method !== "POST" || req.url !== "/rpc") return send(res, 404);

  let body = "", tooBig = false;
  req.on("data", (ch) => { body += ch; if (body.length > 2e6) { tooBig = true; req.destroy(); } });
  req.on("end", () => {
    if (tooBig) return;
    let wire, plain;
    try {
      wire = JSON.parse(body);
      plain = nacl.box.open(decodeBase64(wire.c), decodeBase64(wire.n), decodeBase64(wire.e), PRIV);
    } catch (_) { return send(res, 400); }
    if (!plain) return send(res, 400);

    let m;
    try { m = JSON.parse(encodeUTF8(plain)); } catch (_) { return send(res, 400); }
    if (Math.abs(Date.now() - m.ts) > 60000) return send(res, 400);
    if (seen.has(wire.n)) return send(res, 400);
    seen.set(wire.n, Date.now());
    if (seen.size > 5000) for (const [k, t] of seen) if (Date.now() - t > 120000) seen.delete(k);

    const data = { i: m.i, bytes: (m.pad || "").length, serverTs: Date.now() };
    const n2 = nacl.randomBytes(24);
    const reply = decodeUTF8(JSON.stringify({ rid: wire.n, data: data }));
    const c2 = nacl.box(reply, n2, decodeBase64(wire.e), PRIV);
    send(res, 200, { n: encodeBase64(n2), c: encodeBase64(c2) });
  });
});

server.listen(PORT, "127.0.0.1", () => console.log("rpc on http://127.0.0.1:" + PORT));
