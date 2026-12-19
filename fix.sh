#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cat > frontend/src/app.mjs <<'EOF'
import { init, newSession, seal, open } from "./secure.mjs";
import { solvePow, assess } from "./guard.obf.mjs";
import { OWNER, REPO, RAW_URL } from "./config.mjs";
const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const setError = on => document.body.classList.toggle("err", on);
let sess, tunnel = "", tok = "";

const bg = document.querySelector(".bg");
const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
let pr = 0;
const queue = (x, y) => { if (pr || reduce) return; pr = requestAnimationFrame(() => { bg.style.setProperty("--mx", x); bg.style.setProperty("--my", y); pr = 0; }); };
addEventListener("mousemove", e => queue((e.clientX / innerWidth - .5) * 2, (e.clientY / innerHeight - .5) * 2), { passive: true });
addEventListener("touchmove", e => { const t = e.touches[0]; if (t) queue((t.clientX / innerWidth - .5) * 2, (t.clientY / innerHeight - .5) * 2); }, { passive: true });

const wrap = document.querySelector(".wrap");
const sizeWrap = () => { const a = document.querySelector(".view.active"); if (a) wrap.style.height = a.offsetHeight + "px"; };
new ResizeObserver(sizeWrap).observe($("loader"));
new ResizeObserver(sizeWrap).observe($("app"));
addEventListener("resize", sizeWrap, { passive: true });
sizeWrap();

const log = s => { const el = $("log"); el.textContent += s + "\n"; el.scrollTop = el.scrollHeight; };
const stage = (t, d) => { $("stage-title").textContent = t; $("stage-detail").textContent = d; };
const setBar = p => { $("bar").style.width = p + "%"; $("pct").textContent = Math.round(p) + "%"; };

const SOURCES = [
  { u: `https://raw.githubusercontent.com/${OWNER}/${REPO}/state/tunnel.txt`, h: {} },
  { u: RAW_URL, h: {} },
];
async function refreshTunnel() {
  for (const s of SOURCES) {
    try {
      const r = await fetch(s.u + (s.u.includes("?") ? "&" : "?") + "v=" + Date.now(), { cache: "no-store", headers: s.h });
      if (!r.ok) continue;
      const t = (await r.text()).trim();
      if (t.startsWith("https://") && !t.includes("console.serveo")) { tunnel = t; return; }
    } catch (_) {}
  }
  throw new Error("discovery failed");
}
async function getTok(first) {
  if (first) { stage("Connecting", "Solving challenge"); setBar(55); }
  const c = await (await fetch(tunnel + "/challenge")).json();   // simple GET, no preflight
  const sol = await solvePow(c.challenge, c.difficulty, n => {
    setBar(55 + Math.min(20, n / (2 ** c.difficulty) * 20));
    if (first) stage("Connecting", "Solving challenge… " + (n / 1000).toFixed(0) + "k hashes");
  });
  const r = await (await fetch(tunnel + "/pow", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(sol) })).json();
  tok = r.token;
}
async function rpc(payload) {
  const wire = seal(sess, payload);
  const t0 = performance.now();
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify({ ...wire, tok }) });
  if (!res.ok) throw new Error("HTTP " + res.status);
  return { ms: performance.now() - t0, msg: open(sess, await res.json(), wire.n) };
}
async function connect() {
  let n = 0;
  for (;;) {
    try {
      if (n === 0) { stage("Connecting", "Fetching tunnel"); setBar(30); }
      await refreshTunnel();
      await getTok(n === 0);
      if (n === 0) { stage("Connecting", "Verifying"); setBar(70); }
      await rpc({ path: "/echo", i: 0, pad: "x" });
      setBar(100); setError(false); return;
    } catch (e) { n++; setError(true); log("connect: " + e.message); stage("Connecting", `${e.message} · retry ${n}`); await sleep(2000); }
  }
}
const pctile = (s, p) => s[Math.min(s.length - 1, Math.floor(p * s.length))] || 0;
async function run() {
  const N = +$("n").value, C = +$("c").value, size = +$("size").value;
  $("start").disabled = true;
  const lat = []; let ok = 0, fail = 0, next = 0; const t0 = performance.now();
  async function worker() {
    for (;;) {
      const i = next++; if (i >= N) return;
      try { const r = await rpc({ path: "/echo", i, pad: "x".repeat(size) }); if (r.msg.data.i !== i) throw new Error("echo mismatch"); lat.push(r.ms); ok++; }
      catch (e) { fail++; setError(true); log("fail: " + e.message); $("dot").className = "dot down"; try { await refreshTunnel(); } catch (_) {} }
      $("ok").textContent = ok; $("fail").textContent = fail;
    }
  }
  await Promise.all(Array.from({ length: C }, worker));
  const secs = (performance.now() - t0) / 1000; lat.sort((a, b) => a - b);
  $("rps").textContent = (ok / secs).toFixed(1); $("p50").textContent = pctile(lat, .5).toFixed(1);
  $("p95").textContent = pctile(lat, .95).toFixed(1); $("max").textContent = (lat[lat.length - 1] || 0).toFixed(1);
  $("dot").className = fail ? "dot down" : "dot up"; setError(fail > 0);
  log(`done: ${ok} ok / ${fail} fail in ${secs.toFixed(2)}s`); $("start").disabled = false;
}
async function tamper() {
  const wire = seal(sess, { path: "/echo", i: -1, pad: "x" });
  const bad = wire.c.slice(0, -2) + (wire.c.slice(-2, -1) === "A" ? "B" : "A") + wire.c.slice(-1);
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify({ e: wire.e, n: wire.n, c: bad, tok }) });
  $("secresult").textContent = res.status === 400 ? "tamper: rejected ✓" : "tamper: UNEXPECTED " + res.status;
}
async function replay() {
  const wire = seal(sess, { path: "/echo", i: -2, pad: "x" });
  const body = JSON.stringify({ ...wire, tok });
  const a = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body });
  const b = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body });
  $("secresult").textContent = a.ok && b.status === 400 ? "replay: rejected ✓" : "replay: UNEXPECTED " + a.status + "/" + b.status;
}
async function boot() {
  try {
    await init(); sess = newSession();
    await connect();
    stage("Connecting", "Checking environment"); setBar(90);
    try { const att = await assess(); fetch(tunnel + "/attest", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(att) }).catch(() => {}); } catch (_) {}
    await sleep(300);
    $("tunnel").textContent = tunnel.replace("https://", ""); $("dot").className = "dot up";
    $("loader").classList.remove("active"); $("app").classList.add("active"); sizeWrap();
    $("start").onclick = () => run().catch(e => { log("error: " + e.message); $("start").disabled = false; });
    $("tamper").onclick = () => tamper().catch(e => log("error: " + e.message));
    $("replay").onclick = () => replay().catch(e => log("error: " + e.message));
  } catch (e) { stage("Failed", e.message); $("stage-detail").classList.add("err"); setError(true); }
}
boot();
EOF

# auto-open: log success/failure so we can see why a tab may not open
python3 - <<'PY'
p="backend/src/tunnel.rs"; s=open(p).read()
s=s.replace('let _ = Command::new("xdg-open").arg(site).spawn();',
            'match Command::new("xdg-open").arg(site).spawn() { Ok(_) => log::log("sys", "opened browser tab"), Err(e) => log::log("fail", &format!("auto-open failed: {e} — open the site manually")) }',1)
open(p,"w").write(s); print("auto-open logged")
PY

cargo build --release --manifest-path backend/Cargo.toml
npm run build
git add -A && git commit -m "simple requests (no preflight); no Solving flash on retry; log auto-open" && git push
echo "DONE — restart npm start, hard-refresh"
