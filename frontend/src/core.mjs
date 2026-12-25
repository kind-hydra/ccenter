import { init, newSession, seal, open } from "./secure.mjs";
import { solvePow } from "./guard.mjs";
import { STABLE_URL } from "./config.mjs";
import * as persist from "./persist.mjs";
import { CORE_VERSION } from "./coreversion.mjs";
import { initScene } from "./scene.mjs";
import { verifyBundle } from "./bundle-integrity.mjs";
const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const tunnel = STABLE_URL;
let sess, tok = "", maxBar = 0;
const stage = (t, d) => { $("stage-title").textContent = t; $("stage-detail").textContent = d; };
const setBar = p => { const v = Math.max(0, Math.min(100, p)); if (v < maxBar) return; maxBar = v; $("bar").style.width = v + "%"; $("pct").textContent = Math.round(v) + "%"; };
const log = s => { const el = $("log"); if (el) { el.textContent += s + "\n"; el.scrollTop = el.scrollHeight; } };
const b64 = buf => { const b = new Uint8Array(buf); let s = ""; for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode.apply(null, b.subarray(i, i + 0x8000)); return btoa(s); };
function crash() { const c = $("crash"); if (c) c.hidden = false; }
const onStage = d => stage("Updating", d);
const wrap = document.querySelector(".wrap");
const sizeWrap = () => { const a = document.querySelector(".view.active"); if (a && wrap) wrap.style.height = a.offsetHeight + "px"; };
addEventListener("resize", sizeWrap, { passive: true });
["loader", "setup", "app"].forEach(id => { const el = $(id); if (el) new ResizeObserver(sizeWrap).observe(el); });
async function vf(path, opts = {}) { return fetch(tunnel + path, { ...opts, headers: { ...(opts.headers || {}), "X-App-Hash": CORE_VERSION } }); }
async function wasmAvailable() {
if (typeof WebAssembly !== "object" || typeof WebAssembly.instantiate !== "function") return false;
try { await WebAssembly.instantiate(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0])); return true; } catch (_) { return false; }
}
function hardError(msg) {
  const o = document.createElement("div"); o.id = "cc-harderr";
  o.style.cssText = "position:fixed;inset:0;background:#0b0d10;color:#fff;display:flex;align-items:center;justify-content:center;z-index:2147483647;font:16px/1.5 system-ui;text-align:center;padding:24px";
  const box = document.createElement("div");
  const h = document.createElement("h2"); h.textContent = "Core outdated";
  const p = document.createElement("p"); p.textContent = msg;
  const k = document.createElement("p"); k.append("Press ", Object.assign(document.createElement("b"), { textContent: "Ctrl+Shift+R" }), " (hard refresh) to load the new core.");
  box.append(h, p, k); o.appendChild(box); document.body.appendChild(o);
}
async function rpc(path, payload, retried = false) {
  const wire = seal(sess, { path, v: CORE_VERSION, ...payload });
  const res = await vf(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ ...wire, tok }) });
  if (res.status === 409) { hardError("This page's core is older than the server requires."); throw new Error("core outdated"); }
  if (res.status === 403) { const b = await res.json().catch(() => ({})); if (b.error === "security") { crash(); throw new Error("HTTP 403"); } if (!retried) { await getTok(false); return rpc(path, payload, true); } throw new Error("HTTP 403"); }
  if (!res.ok) throw new Error("HTTP " + res.status);
  return open(sess, await res.json(), wire.n);
}
async function getTok(first) {
  if (first) { stage("Connecting", "Requesting challenge"); setBar(25); }
  const c = await (async () => { const r = await vf("/challenge"); if (!r.ok) throw new Error("challenge HTTP " + r.status); return r.json(); })();
  if (first) { stage("Connecting", "Solving challenge"); setBar(35); }
  const sol = await solvePow(c.challenge, c.difficulty, n => { setBar(35 + Math.min(30, n / (2 ** c.difficulty) * 30)); if (first) stage("Connecting", "Solving challenge… " + (n / 1000).toFixed(0) + "k hashes"); });
  if (first) { stage("Connecting", "Submitting challenge"); setBar(70); }
  tok = (await (await vf("/pow", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(sol) })).json()).token;
}
async function connect() { let n = 0; for (;;) { try { await getTok(n === 0); if (n === 0) { stage("Connecting", "Verifying channel"); setBar(80); } await rpc("/rpc", { i: 0 }); return; } catch (e) { if (e.message === "core outdated") throw e; n++; log("connect: " + e.message); stage("Connecting", `${e.message} retry ${n}`); await sleep(2000); } } }
async function sha256Hex(buf) { const h = await crypto.subtle.digest("SHA-256", buf); return [...new Uint8Array(h)].map(b => b.toString(16).padStart(2, "0")).join(""); }
const CC = { $, sleep, tunnel, stage, setBar, log, crash, sizeWrap, b64, onStage, rpc, vf, persist, CORE_VERSION };
let currentMain = null, currentMainVer = "", hardStopped = false;
async function loadMain(ver, hash, signature) {
  const res = await vf("/main.js?v=" + encodeURIComponent(ver));
  if (!res.ok) throw new Error("main fetch HTTP " + res.status);
  const buf = await res.arrayBuffer();
  if (hash && (await sha256Hex(buf)) !== hash) throw new Error("main hash mismatch");
  if (!(await verifyBundle(buf, signature))) throw new Error("main signature invalid");
  const url = URL.createObjectURL(new Blob([buf], { type: "text/javascript" }));
  const mod = await import(url);
  URL.revokeObjectURL(url);
  return mod;
}
async function applyBootstrap(b) {
  if (hardStopped) return;
  if (b.core && b.core !== CORE_VERSION) { hardStopped = true; hardError("Server requires core " + b.core + "; this page is " + CORE_VERSION + "."); return; }
  if (!b.main) return; if (b.main === currentMainVer && currentMain) return;
  const mod = await loadMain(b.main, b.main_hash, b.main_signature);
  if (currentMain && currentMain.unmount) { try { currentMain.unmount(); } catch (_) {} }
  try { await mod.mount(CC); } catch (e) { try { mod.unmount && mod.unmount(); } catch (_) {} throw e; } currentMain = mod; currentMainVer = b.main;
}
async function boot() {
  try {
    sizeWrap();
    stage("Starting", "Loading cryptography"); setBar(15);
    const wasmOk = await wasmAvailable();
if (!wasmOk) { log("WASM unavailable — pure-JS (asm.js) crypto fallback; PoW will be slower"); stage("Starting", "JS crypto fallback (slower)"); }
const started = await Promise.race([init().then(() => true).catch(() => false), sleep(20000).then(() => false)]);
if (!started) { hardError("Crypto engine failed to start: WebAssembly is blocked and the JS fallback did not load. Enable WebAssembly (or use a current browser), then Ctrl+Shift+R."); return; }
sess = newSession();
    await connect();
    stage("Connecting", "Bootstrapping UI"); setBar(85);
    
    const b = await rpc("/bootstrap", {});
    stage("Ready", "Opening workspace"); setBar(100);
    await sleep(250);
    setInterval(async () => { try { await applyBootstrap(await rpc("/bootstrap", {})); } catch (e) { console.warn("bootstrap poll failed:", e); } }, 15000); try { await applyBootstrap(b); } catch (e) { console.warn("initial main load failed:", e); stage("Updating", "Waiting for main.js…"); } sizeWrap();
  } catch (e) { if (e.message !== "core outdated") { stage("Failed", e.message); $("stage-detail").classList.add("err"); } }
}
boot();
initScene();
// scene rev2
// scene rev3
// scene rev4
// scene rev5
// scene rev6
// scene rev7
// devtools rev1
// perf rev9
// stats rev10
// focus rev11
// autoscale rev12
// nativehz rev13
// geo rev14
// geofallback rev15
// onetest rev17
