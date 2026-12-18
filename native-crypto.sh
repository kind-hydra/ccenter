#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cat > frontend/package.json <<'EOF'
{
  "name": "ccenter-frontend",
  "private": true,
  "type": "module",
  "scripts": {
    "build": "mkdir -p ../docs && esbuild src/app.mjs --bundle --format=iife --target=es2020 --outfile=../docs/app.js && cp static/index.html static/style.css ../docs/"
  },
  "dependencies": { "libsodium-wrappers": "^0.7.13" },
  "devDependencies": { "esbuild": "^0.25.0" }
}
EOF

cat > frontend/src/secure.mjs <<'EOF'
import sodium from "libsodium-wrappers";
import { LAPTOP_PUB_B64 } from "./pinned.mjs";
const B64 = () => sodium.base64_variants.ORIGINAL;
let PUB;

export async function init() {
  await sodium.ready;
  PUB = sodium.from_base64(LAPTOP_PUB_B64, B64());
}
export function newSession() {
  const kp = sodium.crypto_box_keypair();
  return { publicKey: kp.publicKey, shared: sodium.crypto_box_beforenm(PUB, kp.privateKey) };
}
export function seal(sess, payload) {
  const nonce = sodium.randombytes_buf(sodium.crypto_box_NONCEBYTES);
  const rid = sodium.to_base64(nonce, B64());
  const plain = sodium.from_string(JSON.stringify({ ...payload, ts: Date.now(), rid }));
  const ct = sodium.crypto_secretbox_easy(plain, nonce, sess.shared);
  return { e: sodium.to_base64(sess.publicKey, B64()), n: rid, c: sodium.to_base64(ct, B64()) };
}
export function open(sess, wire, expectRid) {
  const plain = sodium.crypto_secretbox_open_easy(
    sodium.from_base64(wire.c, B64()), sodium.from_base64(wire.n, B64()), sess.shared);
  const msg = JSON.parse(sodium.to_string(plain));
  if (msg.rid !== expectRid) throw new Error("replayed/spliced");
  return msg;
}
EOF

cat > frontend/src/app.mjs <<'EOF'
import { init, newSession, seal, open } from "./secure.mjs";
import { RAW_URL } from "./config.mjs";

const $ = (id) => document.getElementById(id);
const log = (s) => { const el = $("log"); el.textContent += s + "\n"; el.scrollTop = el.scrollHeight; };
const setDot = (s) => { $("dot").className = "dot " + s; };
const pct = (s, p) => s[Math.min(s.length - 1, Math.floor(p * s.length))] || 0;
let sess, tunnel = "", lastRefresh = 0;

async function refreshTunnel(throttle) {
  const now = Date.now();
  if (throttle && now - lastRefresh < 5000) return;
  lastRefresh = now;
  const r = await fetch(RAW_URL + "?v=" + now);
  if (!r.ok) throw new Error("discovery HTTP " + r.status);
  tunnel = (await r.text()).trim();
  $("tunnel").textContent = tunnel.replace("https://", "");
  setDot("up");
}
async function rpc(payload) {
  const wire = seal(sess, payload);
  const t0 = performance.now();
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(wire) });
  if (!res.ok) throw new Error("HTTP " + res.status);
  return { ms: performance.now() - t0, msg: open(sess, await res.json(), wire.n) };
}
async function run() {
  const N = +$("n").value, C = +$("c").value, size = +$("size").value;
  $("start").disabled = true;
  await refreshTunnel();
  const lat = []; let ok = 0, fail = 0, next = 0;
  const t0 = performance.now();
  async function worker() {
    for (;;) {
      const i = next++; if (i >= N) return;
      try {
        const r = await rpc({ path: "/echo", i, pad: "x".repeat(size) });
        if (r.msg.data.i !== i) throw new Error("echo mismatch");
        lat.push(r.ms); ok++;
      } catch (e) {
        fail++; log("fail: " + e.message); setDot("down");
        if (/fetch|network|HTTP 5/i.test(e.message)) { try { await refreshTunnel(true); } catch (_) {} }
      }
      $("ok").textContent = ok; $("fail").textContent = fail;
    }
  }
  await Promise.all(Array.from({ length: C }, worker));
  const secs = (performance.now() - t0) / 1000;
  lat.sort((a, b) => a - b);
  $("rps").textContent = (ok / secs).toFixed(1);
  $("p50").textContent = pct(lat, .5).toFixed(1);
  $("p95").textContent = pct(lat, .95).toFixed(1);
  $("max").textContent = (lat[lat.length - 1] || 0).toFixed(1);
  setDot(fail ? "down" : "up");
  log("done: " + ok + " ok / " + fail + " fail in " + secs.toFixed(2) + "s");
  $("start").disabled = false;
}
async function tamper() {
  await refreshTunnel();
  const wire = seal(sess, { path: "/echo", i: -1, pad: "x" });
  const bad = wire.c.slice(0, -2) + (wire.c.slice(-2, -1) === "A" ? "B" : "A") + wire.c.slice(-1);
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify({ e: wire.e, n: wire.n, c: bad }) });
  $("secresult").textContent = res.status === 400 ? "tamper: rejected ✓" : "tamper: UNEXPECTED " + res.status;
}
async function replay() {
  await refreshTunnel();
  const wire = seal(sess, { path: "/echo", i: -2, pad: "x" });
  const body = JSON.stringify(wire);
  const a = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body });
  const b = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body });
  $("secresult").textContent = a.ok && b.status === 400 ? "replay: rejected ✓" : "replay: UNEXPECTED " + a.status + "/" + b.status;
}
async function main() {
  await init();
  sess = newSession();
  $("start").onclick = () => run().catch(e => { log("error: " + e.message); $("start").disabled = false; setDot("down"); });
  $("tamper").onclick = () => tamper().catch(e => log("error: " + e.message));
  $("replay").onclick = () => replay().catch(e => log("error: " + e.message));
  refreshTunnel().catch(e => { log("waiting: " + e.message); setDot("down"); });
}
main();
EOF

npm run build
git add -A && git commit -m "frontend crypto: libsodium WASM (native), wire-compatible" && git push
echo "DONE — hard-refresh the page"
