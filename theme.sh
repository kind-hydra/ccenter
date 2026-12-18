#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# CSP: allow Cloudflare DoH
sed -i 's#connect-src '\''self'\'' https://cdn.jsdelivr.net https://\*.trycloudflare.com;#connect-src '\''self'\'' https://cdn.jsdelivr.net https://cloudflare-dns.com https://*.trycloudflare.com;#' frontend/static/index.html

cat > frontend/static/style.css <<'EOF'
:root{
  --page:#000;--win:#f5f4f2;--fg:#0c0c0c;--muted:#5c5c5c;--line:#e4e3e0;--tint:#edece9;--border:#d9d8d4;
  --accent:#2563eb;--ok:#1f8f43;--bad:#cf3f4a;--btn-fg:#fff;
  --sp1:.5rem;--sp2:.75rem;--sp3:1rem;--sp4:1.5rem;--rad:10px;--rad-lg:20px;--geo:2.5px;--ease:cubic-bezier(.2,.8,.2,1)
}
@media (prefers-color-scheme: light){:root{--page:#fff;--win:#101013;--fg:#f4f4f5;--muted:#a2a2a8;--line:#26262b;--tint:#1a1a1f;--border:#2c2c33;--accent:#89b4fa;--ok:#7fd962;--bad:#f26d78;--btn-fg:#000}}
*{box-sizing:border-box}
body{margin:0;min-height:100vh;background:var(--page);color:var(--fg);font:14px/1.5 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;display:grid;place-items:center;padding:var(--sp4)}
.bg{position:fixed;inset:0;overflow:hidden;pointer-events:none;z-index:0}
.geo{position:absolute;will-change:transform,opacity;translate:calc(var(--mx,0)*var(--d)*1px) calc(var(--my,0)*var(--d)*1px);transition:translate .35s var(--ease);animation:drift var(--dur,16s) ease-in-out infinite alternate,flicker var(--fl,7s) ease-in-out infinite}
@keyframes drift{from{transform:translate(0,0) rotate(0deg)}to{transform:translate(20px,-24px) rotate(12deg)}}
@keyframes flicker{0%,100%{opacity:var(--o)}42%{opacity:calc(var(--o)*.5)}68%{opacity:calc(var(--o)*.85)}}
.ring{border-radius:50%;border:var(--geo) solid var(--accent)}
.r1{width:460px;height:460px;top:-140px;left:-120px;--o:.34;--d:26;--dur:18s;--fl:6s}
.r2{width:340px;height:340px;bottom:-110px;right:-90px;--o:.36;--d:-34;--dur:22s;--fl:8s;border-color:var(--muted)}
.r3{width:190px;height:190px;top:40%;right:9%;--o:.3;--d:18;--dur:14s;--fl:5s}
.r4{width:280px;height:280px;top:54%;left:-70px;--o:.26;--d:-16;--dur:24s;--fl:7.5s;border-color:var(--muted)}
.line{height:var(--geo);background:var(--accent)}
.l1{width:260px;top:20%;left:7%;--o:.34;--d:-22;--dur:20s;--fl:7s}
.l2{width:180px;bottom:16%;left:28%;--o:.32;--d:30;--dur:16s;--fl:9s;background:var(--muted)}
.l3{width:130px;top:72%;right:13%;--o:.34;--d:24;--dur:17s;--fl:6.5s}
.pt{width:8px;height:8px;border-radius:50%;background:var(--accent)}
.d1{top:28%;left:45%;--o:.55;--d:40;--dur:12s;--fl:4s}
.d2{top:62%;right:22%;--o:.5;--d:-28;--dur:19s;--fl:6s;background:var(--muted)}
.d3{top:12%;right:33%;--o:.55;--d:22;--dur:15s;--fl:5s}
.d4{top:47%;left:16%;--o:.55;--d:-36;--dur:13s;--fl:4.5s}
.d5{top:82%;left:54%;--o:.5;--d:30;--dur:21s;--fl:5.5s;background:var(--muted)}
.wrap{position:relative;z-index:1;width:100%;max-width:520px;transition:height .45s var(--ease)}
.view{position:absolute;left:0;right:0;top:0;opacity:0;pointer-events:none;transition:opacity .45s var(--ease)}
.view.active{opacity:1;pointer-events:auto}
.card,#app{background:var(--win);border:1px solid var(--border);border-radius:var(--rad-lg);box-shadow:0 8px 32px rgba(0,0,0,.22)}
.card{padding:var(--sp4);display:flex;flex-direction:column;align-items:center;gap:var(--sp1);text-align:center}
.spinner{width:26px;height:26px;border-radius:50%;border:3px solid var(--line);border-top-color:var(--accent);animation:spin .8s linear infinite}
@keyframes spin{to{transform:rotate(360deg)}}
h2{font-size:.95rem;font-weight:600;margin:0}
.detail{color:var(--muted);font-size:.9rem;font-weight:500;margin:0;min-height:1.25em;max-width:400px;word-break:break-word;font-variant-numeric:tabular-nums}
.detail.err{color:var(--bad)}
.progress{width:100%;max-width:260px;height:4px;background:var(--line);border-radius:3px;overflow:hidden}
#bar{height:100%;width:0;background:var(--accent);transition:width .2s var(--ease)}
.pct{color:var(--muted);font-size:.78rem;font-weight:500;font-variant-numeric:tabular-nums}
.q{margin:var(--sp1) 0 0;font-size:.84rem}
.fp{color:var(--accent);font-size:.78rem;letter-spacing:.04em}
.pub{color:var(--muted);font-size:.64rem;word-break:break-all;max-width:380px}
#app{padding:var(--sp4)}
header{display:flex;align-items:center;justify-content:space-between;gap:var(--sp3);margin-bottom:var(--sp3)}
h1{font-size:1.05rem;font-weight:600;letter-spacing:.06em;margin:0}
.status{display:flex;align-items:center;gap:var(--sp1);min-width:0}
.status code{color:var(--muted);font-size:.72rem;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:250px}
.dot{width:8px;height:8px;border-radius:50%;background:var(--muted);flex:none}
.dot.up{background:var(--ok)}.dot.down{background:var(--bad)}
.controls{display:flex;flex-wrap:wrap;gap:var(--sp2);align-items:end;margin-bottom:var(--sp3)}
label{display:flex;flex-direction:column;gap:.25rem;font-size:.66rem;color:var(--muted);text-transform:uppercase;letter-spacing:.06em}
input{background:var(--tint);border:1px solid var(--line);color:var(--fg);border-radius:var(--rad);padding:.4rem .5rem;width:5.2rem;font:inherit}
input:focus{outline:none;border-color:var(--accent)}
button{background:var(--tint);border:1px solid var(--line);color:var(--fg);border-radius:var(--rad);padding:.45rem .9rem;font:inherit;cursor:pointer;transition:border-color .15s var(--ease)}
button:hover{border-color:var(--accent)}
button.primary{background:var(--accent);border-color:var(--accent);color:var(--btn-fg);font-weight:600}
button:disabled{opacity:.5;cursor:default}
.metrics{display:grid;grid-template-columns:repeat(6,1fr);gap:var(--sp1);margin-bottom:var(--sp3)}
.metrics div{background:var(--tint);border:1px solid var(--line);border-radius:var(--rad);padding:.55rem .35rem;text-align:center}
.metrics span{display:block;font-size:1rem;font-weight:600}
.metrics small{color:var(--muted);font-size:.6rem;text-transform:uppercase;letter-spacing:.05em}
.tests{display:flex;align-items:center;gap:var(--sp2);margin-bottom:var(--sp3)}
#secresult{font-size:.75rem;color:var(--muted)}
#log{background:var(--tint);border:1px solid var(--line);border-radius:var(--rad);padding:var(--sp2);font-size:.72rem;color:var(--muted);height:140px;overflow:auto;white-space:pre-wrap;margin:0}
@media(max-width:560px){.metrics{grid-template-columns:repeat(3,1fr)}body{padding:var(--sp3)}}
@media (prefers-reduced-motion: reduce){.geo{animation:none;transition:none;translate:none}.spinner{animation:none}.wrap,.view{transition:none}}
EOF

cat > frontend/src/app.mjs <<'EOF'
import { init, newSession, seal, open, certInfo } from "./secure.mjs";
import { RAW_URL } from "./config.mjs";
const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));
let sess, tunnel = "";

/* ---- cross-platform parallax: mouse + touch + tilt ---- */
const bg = document.querySelector(".bg");
const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
let pr = 0;
const queue = (x, y) => { if (pr || reduce) return; pr = requestAnimationFrame(() => { bg.style.setProperty("--mx", x); bg.style.setProperty("--my", y); pr = 0; }); };
addEventListener("mousemove", e => queue((e.clientX / innerWidth - .5) * 2, (e.clientY / innerHeight - .5) * 2), { passive: true });
addEventListener("touchmove", e => { const t = e.touches[0]; if (t) queue((t.clientX / innerWidth - .5) * 2, (t.clientY / innerHeight - .5) * 2); }, { passive: true });
if (window.DeviceOrientationEvent) addEventListener("deviceorientation", e => {
  if (e.gamma == null || e.beta == null) return;
  queue(Math.max(-1, Math.min(1, e.gamma / 30)), Math.max(-1, Math.min(1, (e.beta - 45) / 30)));
}, { passive: true });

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

/* ---- true DoH DNS, TTL-aware, 15s default ---- */
const DNS_DEFAULT = 15000;
let dns = { host: "", ip: "", expires: 0 };
async function doh(host) {
  const r = await fetch(`https://cloudflare-dns.com/dns-query?name=${encodeURIComponent(host)}&type=A`, { headers: { Accept: "application/dns-json" } });
  if (!r.ok) throw new Error("DoH HTTP " + r.status);
  const j = await r.json();
  const a = (j.Answer || []).find(x => x.type === 1);
  return (j.Status === 0 && a) ? { ip: a.data, ttl: (a.TTL || 15) * 1000 } : null;
}
async function dnsReady(host) {
  stage("Connecting to tunnel", "Resolving DNS (DoH)");
  for (;;) {
    if (dns.host === host && dns.expires > Date.now()) return;
    let res = null; try { res = await doh(host); } catch (_) {}
    if (res) { dns = { host, ip: res.ip, expires: Date.now() + res.ttl }; return; }
    await countdown(DNS_DEFAULT, "DNS not propagated · re-query in");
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
git add -A && git commit -m "fluid resize, spacing tokens, mobile parallax, +1px geometry, TTL-aware DoH (15s default)" && git push
echo "DONE — hard-refresh"
