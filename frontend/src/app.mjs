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
      const prefix = `${what}: ${e.message} · retry ${n} in `;
      const end = performance.now() + delay;
      await new Promise(res => {
        const frame = () => {
          const left = Math.max(0, end - performance.now());
          stage(title, prefix + (left / 1000).toFixed(3) + "s");
          if (left <= 0) res(); else requestAnimationFrame(frame);
        };
        frame();
      });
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
