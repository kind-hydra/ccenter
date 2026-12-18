#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cat > frontend/static/index.html <<'EOF'
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy"
      content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self';
               connect-src 'self' https://cdn.jsdelivr.net https://raw.githubusercontent.com https://api.github.com https://*.trycloudflare.com;
               base-uri 'none'; form-action 'none'">
<title>E2E stress test</title>
<link rel="stylesheet" href="style.css">
</head>
<body>
<h1>Encrypted tunnel stress test</h1>
<p>tunnel: <code id="tunnel">…</code></p>
<label>requests <input id="n" type="number" value="200"></label>
<label>concurrency <input id="c" type="number" value="8"></label>
<label>payload bytes <input id="size" type="number" value="1024"></label>
<div>
  <button id="start">Start</button>
  <button id="tamper">Tamper test</button>
  <button id="replay">Replay test</button>
</div>
<pre id="stats"></pre>
<pre id="log"></pre>
<script src="app.js"></script>
</body>
</html>
EOF

cat > frontend/static/style.css <<'EOF'
:root{color-scheme:dark}
body{background:#0b0f14;color:#d7e0ea;font:14px/1.5 ui-monospace,SFMono-Regular,Menlo,monospace;max-width:760px;margin:2rem auto;padding:0 1rem}
h1{font-size:1.2rem}
input{background:#131a22;color:#d7e0ea;border:1px solid #2a3644;padding:.3rem;width:6rem}
button{background:#1f6feb;color:#fff;border:0;padding:.5rem 1rem;margin:.5rem .5rem 0 0;cursor:pointer}
button:disabled{opacity:.5}
pre{background:#131a22;padding:1rem;white-space:pre-wrap;max-height:300px;overflow:auto}
label{margin-right:1rem}
EOF

cat > frontend/src/app.mjs <<'EOF'
import { init, newSession, seal, open } from "./secure.mjs";
import { OWNER, REPO } from "./config.mjs";
const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const log = s => { const el = $("log"); el.textContent += s + "\n"; el.scrollTop = el.scrollHeight; };
const host = u => u.replace("https://", "").split("/")[0];
let sess, tunnel = "";

/* ---- multi-source discovery: API (fresh) first, then CDNs ---- */
const SOURCES = [
  { u: `https://api.github.com/repos/${OWNER}/${REPO}/contents/tunnel.txt?ref=state`, h: { Accept: "application/vnd.github.raw+json" } },
  { u: `https://cdn.jsdelivr.net/gh/${OWNER}/${REPO}@state/tunnel.txt`, h: {} },
  { u: `https://raw.githubusercontent.com/${OWNER}/${REPO}/state/tunnel.txt`, h: {} },
];
async function discover() {
  const found = [];
  for (const s of SOURCES) {
    try {
      const r = await fetch(s.u + (s.u.includes("?") ? "&" : "?") + "v=" + Date.now(), { cache: "no-store", headers: s.h });
      if (!r.ok) { log(`disc ${host(s.u)} -> HTTP ${r.status}`); continue; }
      const t = (await r.text()).trim();
      if (t.startsWith("https://")) { found.push(t); log(`disc ${host(s.u)} -> ${host(t)}`); }
      else log(`disc ${host(s.u)} -> bad content`);
    } catch (e) { log(`disc ${host(s.u)} -> ${e.message}`); }
  }
  if (!found.length) throw new Error("all discovery sources failed");
  const uniq = [...new Set(found)];
  if (uniq.length > 1) log("WARN sources disagree: " + uniq.map(host).join(" vs "));
  return found[0]; // API first = freshest
}

/* ---- reachability probe (no-cors): separates DNS/network from CORS ---- */
async function probe() {
  try { await fetch(tunnel + "/health", { mode: "no-cors", cache: "no-store" }); log("probe: reachable (no-cors opaque)"); }
  catch (e) { log("probe: " + e.message); }
}

/* ---- try every fetch variant until one reads a valid reply ---- */
async function rpcVerify() {
  const wire = seal(sess, { path: "/echo", i: 0, pad: "x" });
  const body = JSON.stringify(wire);
  const variants = [
    { method: "POST", headers: { "Content-Type": "text/plain" }, body, mode: "cors", credentials: "omit", cache: "no-store" },
    { method: "POST", headers: { "Content-Type": "text/plain" }, body, mode: "cors", credentials: "same-origin" },
    { method: "POST", body, mode: "cors", credentials: "omit" },
    { method: "POST", headers: { "Content-Type": "application/json" }, body, mode: "cors", credentials: "omit" },
  ];
  let last;
  for (const o of variants) {
    try {
      const res = await fetch(tunnel + "/rpc", o);
      if (!res.ok) throw new Error("HTTP " + res.status);
      open(sess, await res.json(), wire.n);
      log(`connected via {mode:${o.mode}, cred:${o.credentials}, ct:${o.headers?.["Content-Type"] || "auto"}}`);
      return;
    } catch (e) { last = e; log(`variant failed: ${e.message}`); }
  }
  throw last;
}

async function connect() {
  for (let n = 1; ; n++) {
    try {
      tunnel = await discover();
      $("tunnel").textContent = tunnel;
      await probe();
      await rpcVerify();
      log("CONNECTED ✓");
      return;
    } catch (e) { log(`attempt ${n}: ${e.message}`); await sleep(2000); }
  }
}

async function rpc(payload) {
  const wire = seal(sess, payload);
  const t0 = performance.now();
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(wire), mode: "cors", credentials: "omit", cache: "no-store" });
  if (!res.ok) throw new Error("HTTP " + res.status);
  return { ms: performance.now() - t0, msg: open(sess, await res.json(), wire.n) };
}
const pct = (s, p) => s[Math.min(s.length - 1, Math.floor(p * s.length))] || 0;
async function run() {
  const N = +$("n").value, C = +$("c").value, size = +$("size").value;
  $("start").disabled = true;
  const lat = []; let ok = 0, fail = 0, next = 0; const t0 = performance.now();
  async function worker() {
    for (;;) {
      const i = next++; if (i >= N) return;
      try {
        const r = await rpc({ path: "/echo", i, pad: "x".repeat(size) });
        if (r.msg.data.i !== i) throw new Error("wrong echo index");
        lat.push(r.ms); ok++;
      } catch (e) { fail++; log("req fail: " + e.message); try { tunnel = await discover(); $("tunnel").textContent = tunnel; } catch (_) {} }
      $("stats").textContent = `progress ${ok + fail}/${N}`;
    }
  }
  await Promise.all(Array.from({ length: C }, worker));
  const secs = (performance.now() - t0) / 1000; lat.sort((a, b) => a - b);
  $("stats").textContent = `ok ${ok}  fail ${fail}  time ${secs.toFixed(2)}s  rps ${(ok / secs).toFixed(1)}\nlatency ms  min ${(lat[0] || 0).toFixed(1)}  p50 ${pct(lat, .5).toFixed(1)}  p95 ${pct(lat, .95).toFixed(1)}  max ${(lat[lat.length - 1] || 0).toFixed(1)}`;
  log(`done: ${ok} ok / ${fail} fail`);
  $("start").disabled = false;
}
async function tamper() {
  const wire = seal(sess, { path: "/echo", i: -1, pad: "x" });
  const bad = wire.c.slice(0, -2) + (wire.c.slice(-2, -1) === "A" ? "B" : "A") + wire.c.slice(-1);
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify({ e: wire.e, n: wire.n, c: bad }) });
  log(res.status === 400 ? "tamper: forgery REJECTED (400) ✓" : "tamper: UNEXPECTED " + res.status);
}
async function replay() {
  const wire = seal(sess, { path: "/echo", i: -2, pad: "x" });
  const body = JSON.stringify(wire);
  const a = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body });
  const b = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body });
  log(a.ok && b.status === 400 ? "replay: first OK, replay REJECTED (400) ✓" : "replay: UNEXPECTED " + a.status + "/" + b.status);
}
async function boot() {
  await init(); sess = newSession();
  $("start").disabled = true;
  await connect();
  $("start").disabled = false;
  $("start").onclick = () => run().catch(e => { log("error: " + e.message); $("start").disabled = false; });
  $("tamper").onclick = () => tamper().catch(e => log("error: " + e.message));
  $("replay").onclick = () => replay().catch(e => log("error: " + e.message));
}
boot().catch(e => log("boot: " + e.message));
EOF

npm run build
git add -A && git commit -m "old design + multi-source fresh discovery + exhaustive fetch variants + verbose logging" && git push
echo "DONE — hard-refresh, paste the FULL log"
