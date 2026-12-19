import sodium from "../node_modules/libsodium-wrappers/dist/modules/libsodium-wrappers.js";

/* ---- WASM proof-of-work (Hashcash SHA-256) ---- */
function lzBits(h) { let n = 0; for (const b of h) { if (b === 0) { n += 8; continue; } n += Math.clz32(b) - 24; break; } return n; }
export async function solvePow(challengeHex, difficulty, onProgress) {
  await sodium.ready;
  const ch = sodium.from_hex(challengeHex);
  const buf = new Uint8Array(ch.length + 4); buf.set(ch);
  const dv = new DataView(buf.buffer);
  for (let nonce = 0; ; nonce++) {
    dv.setUint32(ch.length, nonce, true);
    if (lzBits(sodium.crypto_hash_sha256(buf)) >= difficulty) return { challenge: challengeHex, nonce };
    if ((nonce & 0x3fff) === 0) { onProgress?.(nonce); await new Promise(r => setTimeout(r, 0)); }
    if (nonce === 0xffffffff) throw new Error("pow exhausted");
  }
}

/* ---- environment / automation signals (advisory) ---- */
export function envSignals() {
  const s = {};
  s.webdriver = navigator.webdriver === true;
  s.noChrome = !window.chrome;
  s.noPlugins = navigator.plugins && navigator.plugins.length === 0;
  s.noLangs = !navigator.languages || navigator.languages.length === 0;
  s.headlessUA = /HeadlessChrome|PhantomJS|Selenium|puppeteer|playwright/i.test(navigator.userAgent);
  try { const gl = document.createElement("canvas").getContext("webgl");
    const dbg = gl.getExtension("WEBGL_debug_renderer_info");
    s.renderer = dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : "";
    s.swiftshader = /swiftshader|llvmpipe|software/i.test(s.renderer || "");
  } catch (_) { s.swiftshader = true; }
  s.cores = navigator.hardwareConcurrency || 0;
  s.mem = navigator.deviceMemory || 0;
  s.screen0 = screen.width === 0 || screen.height === 0;
  return s;
}

/* ---- hardware fingerprint (canvas + webgl + audio + navigator) ---- */
export async function fingerprint() {
  await sodium.ready;
  const parts = [];
  try { const c = document.createElement("canvas"); c.width = 200; c.height = 50;
    const x = c.getContext("2d"); x.textBaseline = "top"; x.font = "14px Arial";
    x.fillStyle = "#f60"; x.fillRect(0, 0, 100, 20); x.fillStyle = "#069"; x.fillText("ccenter_fp", 2, 15);
    parts.push(c.toDataURL()); } catch (_) {}
  try { const gl = document.createElement("canvas").getContext("webgl");
    const d = gl.getExtension("WEBGL_debug_renderer_info");
    parts.push(gl.getParameter(d.UNMASKED_VENDOR_WEBGL) + "|" + gl.getParameter(d.UNMASKED_RENDERER_WEBGL)); } catch (_) {}
  try { const ac = new (window.OfflineAudioContext || window.webkitOfflineAudioContext)(1, 44100, 44100);
    const o = ac.createOscillator(); o.type = "triangle"; o.frequency.value = 10000;
    const comp = ac.createDynamicsCompressor(); o.connect(comp); comp.connect(ac.destination); o.start(0);
    const buf = await ac.startRendering(); let sum = 0; for (let i = 4500; i < 5000; i++) sum += Math.abs(buf.getChannelData(0)[i]);
    parts.push(String(sum)); } catch (_) {}
  parts.push([navigator.userAgent, navigator.language, (navigator.languages||[]).join(), navigator.platform,
    navigator.hardwareConcurrency, navigator.deviceMemory, screen.width + "x" + screen.height + "x" + screen.colorDepth,
    new Date().getTimezoneOffset(), Intl.DateTimeFormat().resolvedOptions().timeZone].join("|"));
  return sodium.to_hex(sodium.crypto_hash_sha256(sodium.from_string(parts.join("§"))).slice(0, 16));
}

/* ---- integrity: native-code + WASM self-test ---- */
export function integrity() {
  const native = f => /\{\s*\[native code\]\s*\}/.test(Function.prototype.toString.call(f));
  const checks = {
    fetchNative: native(window.fetch),
    toStringNative: native(Function.prototype.toString),
    wasmOk: (() => { try { return sodium.crypto_hash_sha256(sodium.from_string("abc")).length === 32; } catch (_) { return false; } })(),
  };
  return checks;
}

/* ---- anti-debug: timing side-channel (advisory; false-positives on slow machines) ---- */
export function devtoolsTiming() {
  const t = performance.now();
  (function(){}).constructor("debugger")();   // no-op unless DevTools open
  return performance.now() - t > 50;            // >50ms suggests a debugger paused us
}

/* ---- self-sabotage (OPT-IN, hard signals only). mode: "hang"|"loop"|"recurse"|"throw" ---- */
export function selfDestruct(mode = "throw") {
  if (mode === "hang") { while (true) {} }
  if (mode === "loop") { for (;;) { Math.random(); } }
  if (mode === "recurse") { (function f(){ f(); })(); }
  throw new Error("integrity violation");
}

/* ---- aggregate: hard signals trip; soft signals just score ---- */
export function assess(sabotageMode = null) {
  const env = envSignals(), integ = integrity();
  const hard = env.webdriver || env.headlessUA || !integ.fetchNative || !integ.toStringNative || !integ.wasmOk;
  const soft = (env.noChrome?1:0)+(env.noPlugins?1:0)+(env.noLangs?1:0)+(env.swiftshader?1:0)+(env.screen0?1:0)+(env.cores<=2?1:0);
  if (hard && sabotageMode) selfDestruct(sabotageMode);
  return { hard, soft, env, integ };
}
