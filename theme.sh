#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cat > frontend/static/index.html <<'EOF'
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<meta http-equiv="Content-Security-Policy"
      content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self';
               connect-src 'self' https://cdn.jsdelivr.net https://cloudflare-dns.com https://dns.google https://*.trycloudflare.com;
               img-src 'self' data:; base-uri 'none'; form-action 'none';
               upgrade-insecure-requests; require-trusted-types-for 'script'">
<title>ccenter</title>
<link rel="stylesheet" href="style.css">
</head>
<body>
<div class="bg" aria-hidden="true">
  <div class="geo ring r1"></div><div class="geo ring r2"></div><div class="geo ring r3"></div><div class="geo ring r4"></div>
  <div class="geo line l1"></div><div class="geo line l2"></div><div class="geo line l3"></div>
  <div class="geo pt d1"></div><div class="geo pt d2"></div><div class="geo pt d3"></div><div class="geo pt d4"></div><div class="geo pt d5"></div>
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

cat > frontend/src/app.mjs <<'EOF'
import { init, newSession, seal, open, certInfo } from "./secure.mjs";
import { RAW_URL } from "./config.mjs";
const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));
let sess, tunnel = "";

/* ---- parallax: mouse + touch (no deprecated orientation sensor) ---- */
const bg = document.querySelector(".bg");
const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
let pr = 0;
const queue = (x, y) => { if (pr || reduce) return; pr = requestAnimationFrame(() => { bg.style.setProperty("--mx", x); bg.style.setProperty("--my", y); pr = 0; }); };
addEventListener("mousemove", e => queue((e.clientX / innerWidth - .5) * 2, (e.clientY / innerHeight - .5) * 2), { passive: true });
addEventListener("touchmove", e => { const t = e.touches[0]; if (t) queue((t.clientX / innerWidth - .5) * 2, (t.clientY / innerHeight - .5) * 2); }, { passive: true });

/* ---- fluid box resize ---- */
const wrap = document.querySelector(".wrap");
const sizeWrap = () => { const a = document.querySelector(".view.active"); if (a) wrap.style.height = a.offsetHeight + "px"; };
new ResizeObserver(sizeWrap).observe($("loader"));
new ResizeObserver(sizeWrap).observe($("app"));
addEventListener("resize", sizeWrap, { passive: true });
sizeWrap();

/* ---- progress + smooth countdown ---- */
let cur = 0, target = 0, raf = 0;
function tick() {
  cur += (target - cur) * .14;
  if (Math.abs(target - cur) < .5) cur = target;
  $("bar").style.width = cur + "%"; $("pct").textContent = Math.round(cur) + "%";
  raf = cur !== target ? requestAnimationFrame(tick) : 0;
}
const progress = t => { target = t; if (!raf) raf = requestAnimationFrame(tick); };
const stage = (t, d) => { $("stage-title").textContent = t; $("stage-detail").textContent = d; };
async function countdown(ms, prefix) {
  const title = $("stage-title").textContent, end = performance.now() + ms;
  await new Promise(res => { const f = () => { const left = Math.max(0, end - performance.now()); stage(title, `${prefix} ${(left / 1000).toFixed(3)}s`); left <= 0 ? res() : requestAnimationFrame(f); }; f(); });
}
async function retry(fn, what) {
  let n = 0;
  for (;;) {
    try { return await fn(); }
    catch (e) { n++; const delay = Math.min(1000 * 2 ** (n - 1), 30000); await countdown(delay, `${what}: ${e.message} · retry ${n} in`); }
  }
}

/* ---- true DoH DNS: Cloudflare → Google fallback; TTL-aware; 15s default ---- */
const DNS_DEFAULT = 15000;
let dns = { host: "", ip: "", expires: 0 };
const pick = j => { const a = (j.Answer || []).find(x => x.type === 1); return (j.Status === 0 && a) ? { ip: a.data, ttl: (a.TTL || 15) * 1000 } : null; };
async function doh(host) {
  try {
    const r = await fetch(`https://cloudflare-dns.com/dns-query?name=${encodeURIComponent(host)}&type=A`, { headers: { Accept: "application/dns-json" } });
    if (r.ok) return pick(await r.json());
  } catch (_) {}
  const r2 = await fetch(`https://dns.google/resolve?name=${encodeURIComponent(host)}&type=A`);
  if (!r2.ok) throw new Error("DoH unreachable");
  return pick(await r2.json());
}
async function dnsReady(host) {
  stage("Connecting to tunnel", "Resolving DNS (DoH)");
  for (;;) {
    if (dns.host === host && dns.expires > Date.now()) return;
    let res;
    try { res = await doh(host); }
    catch (_) { return; }                       // resolvers blocked → can't check, proceed to real test
    if (res) { dns = { host, ip: res.ip, expires: Date.now() + res.ttl }; return; }
    await countdown(DNS_DEFAULT, "DNS not propagated · re-query in");  // explicit NXDOMAIN → wait
  }
}
async function refreshDns() {
  const host = tunnel.replace("https://", "");
  if (dns.host === host && dns.expires > Date.now()) return;
  try { const r = await doh(host); if (r) dns = { host, ip: r.ip, expires: Date.now() + r.ttl }; } catch (_) {}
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
  progress(45);
}
async function trust() {
  const { pub, fp } = certInfo();
  if (localStorage.getItem("ccenter.pin") === fp) return;
  stage("Connecting to tunnel", "First connection — verify the laptop key");
  $("fp").textContent = fp; $("pubkey").textContent = pub; $("trust").hidden = false; sizeWrap();
  await new Promise(res => { $("trustbtn").onclick = () => { localStorage.setItem("ccenter.pin", fp); $("trust").hidden = true; sizeWrap(); res(); }; });
}
async function verify() {
  stage("Connecting to tunnel", "Verifying connection");
  progress(75);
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
  await refreshDns();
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
    await init(); sess = newSession();
    await discover();
    await trust();
    await dnsReady(tunnel.replace("https://", ""));
    await verify();
    await sleep(400);
    $("tunnel").textContent = tunnel.replace("https://", "");
    $("dot").className = "dot up";
    $("loader").classList.remove("active");
    $("app").classList.add("active");
    sizeWrap();
    $("start").onclick = () => run().catch(e => { log("error: " + e.message); $("start").disabled = false; });
    $("tamper").onclick = () => tamper().catch(e => log("error: " + e.message));
    $("replay").onclick = () => replay().catch(e => log("error: " + e.message));
  } catch (e) { stage("Failed", e.message); $("stage-detail").classList.add("err"); }
}
boot();
EOF

npm run build
git add -A && git commit -m "DoH: CF->Google fallback + best-effort; drop deprecated orientation; CSP dns.google" && git push
echo "DONE — hard-refresh"
