#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# ---- optimized crypto: shared key computed ONCE per session (wire-compatible) ----
cat > frontend/src/secure.mjs <<'EOF'
import nacl from "tweetnacl";
import util from "tweetnacl-util";
import { LAPTOP_PUB_B64 } from "./pinned.mjs";
const { decodeBase64, encodeBase64, decodeUTF8, encodeUTF8 } = util;
const PUB = decodeBase64(LAPTOP_PUB_B64);

export function newSession() {
  const eph = nacl.box.keyPair();
  return { publicKey: eph.publicKey, shared: nacl.box.before(PUB, eph.secretKey) };
}
export function seal(sess, payload) {
  const nonce = nacl.randomBytes(nacl.box.nonceLength);
  const rid = encodeBase64(nonce);
  const plain = decodeUTF8(JSON.stringify({ ...payload, ts: Date.now(), rid }));
  const ct = nacl.box.after(plain, nonce, sess.shared);
  return { e: encodeBase64(sess.publicKey), n: rid, c: encodeBase64(ct) };
}
export function open(sess, wire, expectRid) {
  const plain = nacl.box.open.after(decodeBase64(wire.c), decodeBase64(wire.n), sess.shared);
  if (!plain) throw new Error("forged/corrupted");
  const msg = JSON.parse(encodeUTF8(plain));
  if (msg.rid !== expectRid) throw new Error("replayed/spliced");
  return msg;
}
EOF

# ---- sleek minimal debug UI ----
cat > frontend/static/index.html <<'EOF'
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<meta http-equiv="Content-Security-Policy"
      content="default-src 'self'; script-src 'self'; style-src 'self';
               connect-src 'self' https://cdn.jsdelivr.net https://*.trycloudflare.com;
               img-src 'self' data:; base-uri 'none'; form-action 'none';
               upgrade-insecure-requests; block-all-mixed-content; require-trusted-types-for 'script'">
<title>ccenter · debug</title>
<link rel="stylesheet" href="style.css">
</head>
<body>
<main>
  <header>
    <h1>ccenter</h1>
    <div class="status"><span id="dot" class="dot"></span><code id="tunnel">connecting…</code></div>
  </header>
  <section class="controls">
    <label>requests<input id="n" type="number" value="200" min="1"></label>
    <label>concurrency<input id="c" type="number" value="8" min="1"></label>
    <label>bytes<input id="size" type="number" value="1024" min="0"></label>
    <button id="start" class="primary">run</button>
  </section>
  <section class="metrics">
    <div><span id="ok">0</span><small>ok</small></div>
    <div><span id="fail">0</span><small>fail</small></div>
    <div><span id="rps">–</span><small>rps</small></div>
    <div><span id="p50">–</span><small>p50 ms</small></div>
    <div><span id="p95">–</span><small>p95 ms</small></div>
    <div><span id="max">–</span><small>max ms</small></div>
  </section>
  <section class="tests">
    <button id="tamper">tamper</button>
    <button id="replay">replay</button>
    <span id="secresult"></span>
  </section>
  <pre id="log"></pre>
</main>
<script src="app.js"></script>
</body>
</html>
EOF

cat > frontend/static/style.css <<'EOF'
:root{--bg:#0b0e14;--fg:#e6e1cf;--muted:#6b7280;--accent:#39bae6;--ok:#7fd962;--bad:#f26d78;--card:#11151c;--line:#1f2430}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:14px/1.5 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
main{max-width:720px;margin:0 auto;padding:2rem 1.25rem}
header{display:flex;align-items:center;justify-content:space-between;gap:1rem;margin-bottom:1.5rem}
h1{font-size:1.1rem;font-weight:600;letter-spacing:.05em;margin:0;color:var(--accent)}
.status{display:flex;align-items:center;gap:.5rem;min-width:0}
.status code{color:var(--muted);font-size:.75rem;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:320px}
.dot{width:8px;height:8px;border-radius:50%;background:var(--muted);flex:none}
.dot.up{background:var(--ok)}.dot.down{background:var(--bad)}
.controls{display:flex;flex-wrap:wrap;gap:.75rem;align-items:end;margin-bottom:1.25rem}
label{display:flex;flex-direction:column;gap:.25rem;font-size:.7rem;color:var(--muted);text-transform:uppercase;letter-spacing:.05em}
input{background:var(--card);border:1px solid var(--line);color:var(--fg);border-radius:6px;padding:.4rem .5rem;width:5.5rem;font:inherit}
input:focus{outline:none;border-color:var(--accent)}
button{background:var(--card);border:1px solid var(--line);color:var(--fg);border-radius:6px;padding:.45rem .9rem;font:inherit;cursor:pointer}
button:hover{border-color:var(--accent)}
button.primary{background:var(--accent);border-color:var(--accent);color:#0b0e14;font-weight:600}
button:disabled{opacity:.5;cursor:default}
.metrics{display:grid;grid-template-columns:repeat(6,1fr);gap:.5rem;margin-bottom:1.25rem}
.metrics div{background:var(--card);border:1px solid var(--line);border-radius:8px;padding:.6rem .5rem;text-align:center}
.metrics span{display:block;font-size:1.05rem;font-weight:600}
.metrics small{color:var(--muted);font-size:.65rem;text-transform:uppercase;letter-spacing:.05em}
.tests{display:flex;align-items:center;gap:.75rem;margin-bottom:1.25rem}
#secresult{font-size:.75rem;color:var(--muted)}
#log{background:var(--card);border:1px solid var(--line);border-radius:8px;padding:.75rem;font-size:.72rem;color:var(--muted);max-height:200px;overflow:auto;white-space:pre-wrap;margin:0}
@media(max-width:560px){.metrics{grid-template-columns:repeat(3,1fr)}}
EOF

cat > frontend/src/app.mjs <<'EOF'
import { newSession, seal, open } from "./secure.mjs";
import { RAW_URL } from "./config.mjs";

const sess = newSession();
let tunnel = "";
const $ = (id) => document.getElementById(id);
const log = (s) => { const el = $("log"); el.textContent += s + "\n"; el.scrollTop = el.scrollHeight; };
const setDot = (s) => { $("dot").className = "dot " + s; };

let lastRefresh = 0;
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
const pct = (s, p) => s[Math.min(s.length - 1, Math.floor(p * s.length))] || 0;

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
$("start").onclick = () => run().catch(e => { log("error: " + e.message); $("start").disabled = false; setDot("down"); });
$("tamper").onclick = () => tamper().catch(e => log("error: " + e.message));
$("replay").onclick = () => replay().catch(e => log("error: " + e.message));
refreshTunnel().catch(e => { log("waiting: " + e.message); setDot("down"); });
EOF

# ---- protocol auto (normalize whatever flags are present) ----
sed -i 's/, "--protocol", "[a-z0-9]*"//g' backend/src/tunnel.rs
grep -q '"--protocol", "auto"' backend/src/tunnel.rs || sed -i 's/"--edge-ip-version", "4"/"--edge-ip-version", "4", "--protocol", "auto"/' backend/src/tunnel.rs
grep -q 'ha-connections' backend/src/tunnel.rs || sed -i 's/"--edge-ip-version", "4"/"--edge-ip-version", "4", "--ha-connections", "1"/' backend/src/tunnel.rs

npm run build
cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "sleek debug UI; cached shared-key crypto; hardened CSP; protocol auto" && git push
echo "DONE — npm start, hard-refresh the page"
