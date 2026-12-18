#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cat > frontend/src/secure.mjs <<'EOF'
import sodium from "../node_modules/libsodium-wrappers/dist/modules/libsodium-wrappers.js";
import { LAPTOP_PUB_B64 } from "./pinned.mjs";
const B64 = () => sodium.base64_variants.ORIGINAL;
let PUB;
export async function init() { await sodium.ready; PUB = sodium.from_base64(LAPTOP_PUB_B64, B64()); }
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
  const plain = sodium.crypto_secretbox_open_easy(sodium.from_base64(wire.c, B64()), sodium.from_base64(wire.n, B64()), sess.shared);
  const msg = JSON.parse(sodium.to_string(plain));
  if (msg.rid !== expectRid) throw new Error("replayed/spliced");
  return msg;
}
export function certInfo() {
  const bytes = sodium.from_base64(LAPTOP_PUB_B64, B64());
  return { pub: sodium.to_hex(bytes), fp: sodium.to_hex(sodium.crypto_hash(PUB).slice(0, 16)).match(/.{4}/g).join(" ") };
}
EOF

cat > frontend/static/index.html <<'EOF'
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<meta http-equiv="Content-Security-Policy"
      content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self';
               connect-src 'self' https://cdn.jsdelivr.net https://*.trycloudflare.com;
               img-src 'self' data:; base-uri 'none'; form-action 'none';
               upgrade-insecure-requests; require-trusted-types-for 'script'">
<title>ccenter</title>
<link rel="stylesheet" href="style.css">
</head>
<body>
<div class="bg" aria-hidden="true">
  <div class="geo ring r1"></div><div class="geo ring r2"></div><div class="geo ring r3"></div>
  <div class="geo line l1"></div><div class="geo line l2"></div>
  <div class="geo pt d1"></div><div class="geo pt d2"></div><div class="geo pt d3"></div>
</div>
<div class="wrap">
  <section id="loader" class="view active">
    <div class="card">
      <div class="spinner"></div>
      <h2 id="stage-title">Starting</h2>
      <p id="stage-detail" class="detail">Preparing secure channel…</p>
      <div class="progress"><div id="bar"></div></div>
      <span id="pct" class="pct">0%</span>
      <div id="trust" hidden>
        <p class="q">Do you trust this public key?</p>
        <code id="fp" class="fp"></code>
        <code id="pubkey" class="pub"></code>
        <button id="trustbtn" class="primary">Trust &amp; continue</button>
      </div>
    </div>
  </section>
  <section id="app" class="view">
    <header>
      <h1>ccenter</h1>
      <div class="status"><span id="dot" class="dot"></span><code id="tunnel"></code></div>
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
  </section>
</div>
<script src="app.js"></script>
</body>
</html>
EOF

cat > frontend/static/style.css <<'EOF'
:root{--page:#000;--win:#fff;--fg:#000;--muted:#666;--line:#e6e6e6;--accent:#3b82f6;--ok:#2e9e4f;--bad:#d64550;--btn-fg:#fff}
@media (prefers-color-scheme: light){:root{--page:#fff;--win:#000;--fg:#fff;--muted:#9a9a9a;--line:#222;--accent:#89b4fa;--ok:#7fd962;--bad:#f26d78;--btn-fg:#000}}
*{box-sizing:border-box}
body{margin:0;min-height:100vh;background:var(--page);color:var(--fg);font:14px/1.55 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;display:grid;place-items:center;padding:1.5rem}
.bg{position:fixed;inset:0;overflow:hidden;pointer-events:none;z-index:0}
.geo{position:absolute;will-change:transform;transition:transform .3s cubic-bezier(.2,.8,.2,1);transform:translate3d(calc(var(--mx,0)*var(--d)*1px),calc(var(--my,0)*var(--d)*1px),0)}
.ring{border-radius:50%;border:1px solid var(--accent);opacity:.14}
.r1{width:440px;height:440px;top:-130px;left:-110px;--d:26}
.r2{width:320px;height:320px;bottom:-100px;right:-80px;--d:-34;border-color:var(--muted);opacity:.16}
.r3{width:180px;height:180px;top:42%;right:10%;--d:18;opacity:.1}
.line{height:1px;background:var(--accent);opacity:.14}
.l1{width:240px;top:22%;left:8%;--d:-22}
.l2{width:160px;bottom:18%;left:30%;--d:30;background:var(--muted)}
.pt{width:6px;height:6px;border-radius:50%;background:var(--accent);opacity:.3}
.d1{top:30%;left:46%;--d:40}
.d2{top:64%;right:24%;--d:-28;background:var(--muted)}
.d3{top:14%;right:34%;--d:22}
.wrap{position:relative;z-index:1;display:grid;width:100%;max-width:600px}
.view{grid-area:1/1;opacity:0;pointer-events:none;transition:opacity .45s ease}
.view.active{opacity:1;pointer-events:auto}
#loader{display:grid;place-items:center}
.card{background:var(--win);border:1px solid var(--line);border-radius:14px;padding:2rem;display:flex;flex-direction:column;align-items:center;gap:.9rem;text-align:center;width:100%}
.spinner{width:30px;height:30px;border-radius:50%;border:3px solid var(--line);border-top-color:var(--accent);animation:spin .8s linear infinite}
@keyframes spin{to{transform:rotate(360deg)}}
h2{font-size:1rem;font-weight:600;margin:0}
.detail{color:var(--muted);font-size:.8rem;margin:0;min-height:1.2em;max-width:400px;word-break:break-word}
.detail.err{color:var(--bad)}
.progress{width:100%;max-width:300px;height:4px;background:var(--line);border-radius:3px;overflow:hidden}
#bar{height:100%;width:0;background:var(--accent);transition:width .2s ease}
.pct{color:var(--muted);font-size:.75rem}
.q{margin:.4rem 0 0;font-size:.85rem}
.fp{color:var(--accent);font-size:.8rem;letter-spacing:.04em}
.pub{color:var(--muted);font-size:.66rem;word-break:break-all;max-width:400px}
#app{background:var(--win);border:1px solid var(--line);border-radius:14px;padding:1.5rem}
header{display:flex;align-items:center;justify-content:space-between;gap:1rem;margin-bottom:1.25rem}
h1{font-size:1.05rem;font-weight:600;letter-spacing:.06em;margin:0}
.status{display:flex;align-items:center;gap:.5rem;min-width:0}
.status code{color:var(--muted);font-size:.72rem;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:280px}
.dot{width:8px;height:8px;border-radius:50%;background:var(--muted);flex:none}
.dot.up{background:var(--ok)}.dot.down{background:var(--bad)}
.controls{display:flex;flex-wrap:wrap;gap:.7rem;align-items:end;margin-bottom:1.1rem}
label{display:flex;flex-direction:column;gap:.25rem;font-size:.66rem;color:var(--muted);text-transform:uppercase;letter-spacing:.06em}
input{background:var(--win);border:1px solid var(--line);color:var(--fg);border-radius:7px;padding:.4rem .5rem;width:5.2rem;font:inherit}
input:focus{outline:none;border-color:var(--accent)}
button{background:var(--win);border:1px solid var(--line);color:var(--fg);border-radius:7px;padding:.45rem .9rem;font:inherit;cursor:pointer;transition:border-color .15s}
button:hover{border-color:var(--accent)}
button.primary{background:var(--accent);border-color:var(--accent);color:var(--btn-fg);font-weight:600}
button:disabled{opacity:.5;cursor:default}
.metrics{display:grid;grid-template-columns:repeat(6,1fr);gap:.5rem;margin-bottom:1.1rem}
.metrics div{border:1px solid var(--line);border-radius:9px;padding:.55rem .35rem;text-align:center}
.metrics span{display:block;font-size:1rem;font-weight:600}
.metrics small{color:var(--muted);font-size:.6rem;text-transform:uppercase;letter-spacing:.05em}
.tests{display:flex;align-items:center;gap:.7rem;margin-bottom:1.1rem}
#secresult{font-size:.75rem;color:var(--muted)}
#log{border:1px solid var(--line);border-radius:9px;padding:.7rem;font-size:.72rem;color:var(--muted);height:140px;overflow:auto;white-space:pre-wrap;margin:0}
@media(max-width:560px){.metrics{grid-template-columns:repeat(3,1fr)}}
@media (prefers-reduced-motion: reduce){.geo{transition:none;transform:none}.spinner{animation:none}}
EOF

cat > frontend/src/app.mjs <<'EOF'
import { init, newSession, seal, open, certInfo } from "./secure.mjs";
import { RAW_URL } from "./config.mjs";
const $ = (id) => document.getElementById(id);
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
let sess, tunnel = "";

const bg = document.querySelector(".bg");
if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
  let r = 0;
  addEventListener("mousemove", e => {
    if (r) return;
    r = requestAnimationFrame(() => {
      bg.style.setProperty("--mx", (e.clientX / innerWidth - .5) * 2);
      bg.style.setProperty("--my", (e.clientY / innerHeight - .5) * 2);
      r = 0;
    });
  }, { passive: true });
}

let cur = 0, target = 0, raf = 0;
function tick() {
  cur += (target - cur) * .14;
  if (Math.abs(target - cur) < .5) cur = target;
  $("bar").style.width = cur + "%";
  $("pct").textContent = Math.round(cur) + "%";
  raf = cur !== target ? requestAnimationFrame(tick) : 0;
}
const progress = t => { target = t; if (!raf) raf = requestAnimationFrame(tick); };
const stage = (t, d) => { $("stage-title").textContent = t; $("stage-detail").textContent = d; };

async function retry(fn, what) {
  let n = 0;
  for (;;) {
    try { return await fn(); }
    catch (e) {
      n++;
      const delay = Math.min(1000 * 2 ** (n - 1), 30000);
      const title = $("stage-title").textContent;
      for (let s = Math.round(delay / 1000); s > 0; s--) {
        stage(title, `${what}: ${e.message} · retry ${n} in ${s}s`);
        await sleep(1000);
      }
    }
  }
}
async function discover() {
  stage("Connecting to jsDelivr", "Fetching tunnel.txt");
  progress(15);
  tunnel = await retry(async () => {
    const r = await fetch(RAW_URL + "?v=" + Date.now());
    if (r.status === 404) throw new Error("not published yet (404)");
    if (r.status === 403) throw new Error("forbidden (403)");
    if (!r.ok) throw new Error("HTTP " + r.status);
    const t = (await r.text()).trim();
    if (!t.startsWith("https://")) throw new Error("malformed tunnel.txt");
    return t;
  }, "jsDelivr");
  progress(50);
}
async function trust() {
  const { pub, fp } = certInfo();
  if (localStorage.getItem("ccenter.pin") === fp) return;
  stage("Connecting to tunnel", "First connection — verify the laptop key");
  $("fp").textContent = fp;
  $("pubkey").textContent = pub;
  $("trust").hidden = false;
  await new Promise(res => { $("trustbtn").onclick = () => { localStorage.setItem("ccenter.pin", fp); $("trust").hidden = true; res(); }; });
}
async function verify() {
  stage("Connecting to tunnel", "Verifying connection");
  progress(65);
  await retry(async () => {
    const wire = seal(sess, { path: "/echo", i: 0, pad: "x" });
    const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(wire) });
    if (!res.ok) throw new Error("HTTP " + res.status);
    open(sess, await res.json(), wire.n);
  }, "tunnel");
  progress(100);
}

const log = s => { const el = $("log"); el.textContent += s + "\n"; el.scrollTop = el.scrollHeight; };
const pctile = (s, p) => s[Math.min(s.length - 1, Math.floor(p * s.length))] || 0;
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
  const lat = []; let ok = 0, fail = 0, next = 0;
  const t0 = performance.now();
  async function worker() {
    for (;;) {
      const i = next++; if (i >= N) return;
      try {
        const r = await rpc({ path: "/echo", i, pad: "x".repeat(size) });
        if (r.msg.data.i !== i) throw new Error("echo mismatch");
        lat.push(r.ms); ok++;
      } catch (e) { fail++; log("fail: " + e.message); $("dot").className = "dot down"; }
      $("ok").textContent = ok; $("fail").textContent = fail;
    }
  }
  await Promise.all(Array.from({ length: C }, worker));
  const secs = (performance.now() - t0) / 1000;
  lat.sort((a, b) => a - b);
  $("rps").textContent = (ok / secs).toFixed(1);
  $("p50").textContent = pctile(lat, .5).toFixed(1);
  $("p95").textContent = pctile(lat, .95).toFixed(1);
  $("max").textContent = (lat[lat.length - 1] || 0).toFixed(1);
  $("dot").className = fail ? "dot down" : "dot up";
  log(`done: ${ok} ok / ${fail} fail in ${secs.toFixed(2)}s`);
  $("start").disabled = false;
}
async function tamper() {
  const wire = seal(sess, { path: "/echo", i: -1, pad: "x" });
  const bad = wire.c.slice(0, -2) + (wire.c.slice(-2, -1) === "A" ? "B" : "A") + wire.c.slice(-1);
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify({ e: wire.e, n: wire.n, c: bad }) });
  $("secresult").textContent = res.status === 400 ? "tamper: rejected ✓" : "tamper: UNEXPECTED " + res.status;
}
async function replay() {
  const wire = seal(sess, { path: "/echo", i: -2, pad: "x" });
  const body = JSON.stringify(wire);
  const a = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body });
  const b = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body });
  $("secresult").textContent = a.ok && b.status === 400 ? "replay: rejected ✓" : "replay: UNEXPECTED " + a.status + "/" + b.status;
}
async function boot() {
  try {
    await init();
    sess = newSession();
    await discover();
    await trust();
    await verify();
    await sleep(400);
    $("tunnel").textContent = tunnel.replace("https://", "");
    $("dot").className = "dot up";
    $("loader").classList.remove("active");
    $("app").classList.add("active");
    $("start").onclick = () => run().catch(e => { log("error: " + e.message); $("start").disabled = false; });
    $("tamper").onclick = () => tamper().catch(e => log("error: " + e.message));
    $("replay").onclick = () => replay().catch(e => log("error: " + e.message));
  } catch (e) {
    stage("Failed", e.message);
    $("stage-detail").classList.add("err");
  }
}
boot();
EOF

npm run build
git add -A && git commit -m "hex key; inverted window per theme; GPU mouse-parallax geometry" && git push
echo "DONE — hard-refresh"
