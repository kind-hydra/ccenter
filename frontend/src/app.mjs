import { init, newSession, seal, open } from "./secure.mjs";
import { solvePow, fingerprint, assess } from "./guard.mjs";
import { RAW_URL } from "./config.mjs";
const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const setError = on => document.body.classList.toggle("err", on);
let sess, tunnel = "", tok = "";

/* parallax */
const bg = document.querySelector(".bg");
const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
let pr = 0;
const queue = (x, y) => { if (pr || reduce) return; pr = requestAnimationFrame(() => { bg.style.setProperty("--mx", x); bg.style.setProperty("--my", y); pr = 0; }); };
addEventListener("mousemove", e => queue((e.clientX / innerWidth - .5) * 2, (e.clientY / innerHeight - .5) * 2), { passive: true });
addEventListener("touchmove", e => { const t = e.touches[0]; if (t) queue((t.clientX / innerWidth - .5) * 2, (t.clientY / innerHeight - .5) * 2); }, { passive: true });

/* fluid resize */
const wrap = document.querySelector(".wrap");
const sizeWrap = () => { const a = document.querySelector(".view.active"); if (a) wrap.style.height = a.offsetHeight + "px"; };
new ResizeObserver(sizeWrap).observe($("loader"));
new ResizeObserver(sizeWrap).observe($("app"));
addEventListener("resize", sizeWrap, { passive: true });
sizeWrap();

const log = s => { const el = $("log"); el.textContent += s + "\n"; el.scrollTop = el.scrollHeight; };
const stage = (t, d) => { $("stage-title").textContent = t; $("stage-detail").textContent = d; };
const setBar = p => { $("bar").style.width = p + "%"; $("pct").textContent = Math.round(p) + "%"; };

async function refreshTunnel() {
  const r = await fetch(RAW_URL + "?v=" + Date.now());
  if (!r.ok) throw new Error("discovery HTTP " + r.status);
  const t = (await r.text()).trim();
  if (!t.startsWith("https://")) throw new Error("bad tunnel.txt");
  tunnel = t;
}
async function rpc(payload) {
  const wire = seal(sess, payload);
  const t0 = performance.now();
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain", "serveo-skip-browser-warning": "true" }, body: JSON.stringify({ ...wire, tok }) });
  if (!res.ok) throw new Error("HTTP " + res.status);
  return { ms: performance.now() - t0, msg: open(sess, await res.json(), wire.n) };
}
/* the proven loop: re-fetch URL + verify, retry until it connects */
async function getTok() {
  stage("Connecting", "Solving challenge"); setBar(55);
  const c = await (await fetch(tunnel + "/challenge", { headers: { "serveo-skip-browser-warning": "true" } })).json();
  const sol = await solvePow(c.challenge, c.difficulty, n => { setBar(55 + Math.min(20, n / (2 ** c.difficulty) * 20)); stage("Connecting", "Solving challenge… " + (n / 1000).toFixed(0) + "k hashes"); });
  const r = await (await fetch(tunnel + "/pow", { method: "POST", headers: { "Content-Type": "text/plain", "serveo-skip-browser-warning": "true" }, body: JSON.stringify(sol) })).json();
  tok = r.token;
}
async function connect() {
  let n = 0;
  for (;;) {
    try {
      if (n === 0) { stage("Connecting", "Fetching tunnel"); setBar(30); }
      await refreshTunnel();
      if (n === 0) { stage("Connecting", "Verifying"); setBar(70); }
      await getTok();
      await rpc({ path: "/echo", i: 0, pad: "x" });
      setBar(100); setError(false);
      return;
    } catch (e) {
      n++; setError(true); log("connect: " + e.message);
      stage("Connecting", `${e.message} · retry ${n}`);
      await sleep(2000);
    }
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
      try {
        const r = await rpc({ path: "/echo", i, pad: "x".repeat(size) });
        if (r.msg.data.i !== i) throw new Error("echo mismatch");
        lat.push(r.ms); ok++;
      } catch (e) {
        fail++; setError(true); log("fail: " + e.message); $("dot").className = "dot down";
        try { await refreshTunnel(); } catch (_) {}
      }
      $("ok").textContent = ok; $("fail").textContent = fail;
    }
  }
  await Promise.all(Array.from({ length: C }, worker));
  const secs = (performance.now() - t0) / 1000; lat.sort((a, b) => a - b);
  $("rps").textContent = (ok / secs).toFixed(1);
  $("p50").textContent = pctile(lat, .5).toFixed(1);
  $("p95").textContent = pctile(lat, .95).toFixed(1);
  $("max").textContent = (lat[lat.length - 1] || 0).toFixed(1);
  $("dot").className = fail ? "dot down" : "dot up"; setError(fail > 0);
  log(`done: ${ok} ok / ${fail} fail in ${secs.toFixed(2)}s`);
  $("start").disabled = false;
}
async function tamper() {
  const wire = seal(sess, { path: "/echo", i: -1, pad: "x" });
  const bad = wire.c.slice(0, -2) + (wire.c.slice(-2, -1) === "A" ? "B" : "A") + wire.c.slice(-1);
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain", "serveo-skip-browser-warning": "true" }, body: JSON.stringify({ e: wire.e, n: wire.n, c: bad }) });
  $("secresult").textContent = res.status === 400 ? "tamper: rejected ✓" : "tamper: UNEXPECTED " + res.status;
}
async function replay() {
  const wire = seal(sess, { path: "/echo", i: -2, pad: "x" });
  const body = JSON.stringify(wire);
  const a = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain", "serveo-skip-browser-warning": "true" }, body });
  const b = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain", "serveo-skip-browser-warning": "true" }, body });
  $("secresult").textContent = a.ok && b.status === 400 ? "replay: rejected ✓" : "replay: UNEXPECTED " + a.status + "/" + b.status;
}
async function boot() {
  try {
    await init(); sess = newSession();
  assess(null); // advisory; pass "hang"/"loop"/"throw" to enable self-sabotage on hard signals
    await connect();
    await sleep(300);
    $("tunnel").textContent = tunnel.replace("https://", ""); $("dot").className = "dot up";
    $("loader").classList.remove("active"); $("app").classList.add("active"); sizeWrap();
    $("start").onclick = () => run().catch(e => { log("error: " + e.message); $("start").disabled = false; });
    $("tamper").onclick = () => tamper().catch(e => log("error: " + e.message));
    $("replay").onclick = () => replay().catch(e => log("error: " + e.message));
  } catch (e) { stage("Failed", e.message); $("stage-detail").classList.add("err"); setError(true); }
}
boot();
