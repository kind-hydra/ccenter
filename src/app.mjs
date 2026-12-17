import { newSession, seal, open } from "./secure.mjs";
import { RAW_URL } from "../config.mjs";

const eph = newSession();
let tunnel = "";
const $ = (id) => document.getElementById(id);
const log = (s) => { $("log").textContent += s + "\n"; $("log").scrollTop = 1e9; };

let lastRefresh = 0;
async function refreshTunnel(throttle) {
  const now = Date.now();
  if (throttle && now - lastRefresh < 15000) return;
  lastRefresh = now;
  const r = await fetch(RAW_URL + "&v=" + now, {
    cache: "no-store",
    headers: { "Accept": "application/vnd.github.raw+json" }
  });
  if (!r.ok) throw new Error("tunnel file not published yet (HTTP " + r.status + ")");
  tunnel = (await r.text()).trim();
  $("tunnel").textContent = tunnel;
  log("tunnel: " + tunnel);
}

async function rpc(payload) {
  const wire = seal(eph, payload);
  const t0 = performance.now();
  const res = await fetch(tunnel + "/rpc", {
    method: "POST",
    headers: { "Content-Type": "text/plain" },
    body: JSON.stringify(wire)
  });
  if (!res.ok) throw new Error("HTTP " + res.status);
  const msg = open(eph, await res.json(), wire.n);
  return { ms: performance.now() - t0, msg: msg, wire: wire };
}

function pct(sorted, p) { return sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))]; }

async function run() {
  const N = +$("n").value, C = +$("c").value, size = +$("size").value;
  $("start").disabled = true;
  await refreshTunnel();
  const lat = []; let ok = 0, fail = 0, next = 0;
  const t0 = performance.now();
  async function worker() {
    for (;;) {
      const i = next++;
      if (i >= N) return;
      try {
        const r = await rpc({ path: "/echo", i: i, pad: "x".repeat(size) });
        if (r.msg.data.i !== i) throw new Error("wrong echo index");
        lat.push(r.ms); ok++;
      } catch (e) {
        fail++; log("req fail: " + e.message);
        if (/fetch|network|HTTP 5/i.test(e.message)) { try { await refreshTunnel(true); } catch (_) {} }
      }
      $("stats").textContent = "progress " + (ok + fail) + "/" + N;
    }
  }
  await Promise.all(Array.from({ length: C }, worker));
  const secs = (performance.now() - t0) / 1000;
  lat.sort((a, b) => a - b);
  $("stats").textContent =
    "ok " + ok + "  fail " + fail + "  time " + secs.toFixed(2) + "s  rps " + (ok / secs).toFixed(1) +
    "\nlatency ms  min " + (lat[0] || 0).toFixed(1) +
    "  p50 " + (pct(lat, .5) || 0).toFixed(1) +
    "  p95 " + (pct(lat, .95) || 0).toFixed(1) +
    "  max " + (lat[lat.length - 1] || 0).toFixed(1);
  log("done: " + ok + " ok / " + fail + " fail");
  $("start").disabled = false;
}

async function tamper() {
  await refreshTunnel();
  const wire = seal(eph, { path: "/echo", i: -1, pad: "x" });
  const bad = wire.c.slice(0, -2) + (wire.c.slice(-2, -1) === "A" ? "B" : "A") + wire.c.slice(-1);
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" },
    body: JSON.stringify({ e: wire.e, n: wire.n, c: bad }) });
  log(res.status === 400 ? "tamper test: forgery REJECTED (400) ✓" : "tamper test: UNEXPECTED " + res.status);
}

async function replay() {
  await refreshTunnel();
  const wire = seal(eph, { path: "/echo", i: -2, pad: "x" });
  const body = JSON.stringify(wire);
  const a = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: body });
  const b = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: body });
  log(a.ok && b.status === 400 ? "replay test: first OK, replay REJECTED (400) ✓"
                                 : "replay test: UNEXPECTED " + a.status + "/" + b.status);
}

$("start").onclick = () => run().catch(e => { log("error: " + e.message); $("start").disabled = false; });
$("tamper").onclick = () => tamper().catch(e => log("error: " + e.message));
$("replay").onclick = () => replay().catch(e => log("error: " + e.message));
refreshTunnel().catch(e => log("waiting for tunnel: " + e.message));
