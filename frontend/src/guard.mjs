import sodium from "../node_modules/libsodium-wrappers/dist/modules/libsodium-wrappers.js";
import { VM_KEY } from "./vmkey.mjs";
const H = x => sodium.to_hex(sodium.crypto_hash(x).slice(0, 16));
const S = s => sodium.from_string(s);
const timeout = (p, ms) => Promise.race([p, new Promise(r => setTimeout(() => r(null), ms))]);

export async function solvePow(challengeHex, difficulty, onProgress) {
  await sodium.ready;
  const ch = sodium.from_hex(challengeHex), buf = new Uint8Array(ch.length + 4); buf.set(ch);
  const dv = new DataView(buf.buffer);
  const lz = h => { let n = 0; for (const b of h) { if (b === 0) { n += 8; continue; } n += Math.clz32(b) - 24; break; } return n; };
  for (let nonce = 0; ; nonce++) {
    dv.setUint32(ch.length, nonce, true);
    if (lz(sodium.crypto_hash(buf)) >= difficulty) return { challenge: challengeHex, nonce };
    if ((nonce & 0x3fff) === 0) { onProgress?.(nonce); await new Promise(r => setTimeout(r, 0)); }
    if (nonce === 0xffffffff) throw new Error("pow exhausted");
  }
}

async function gpu() {
  await sodium.ready;
  const out = { webgl: null, webgpu: null, renderer: "", vendor: "" };
  try {
    const c = document.createElement("canvas"); c.width = c.height = 64;
    const gl = c.getContext("webgl");
    out.renderer = gl.getParameter(gl.RENDERER); out.vendor = gl.getParameter(gl.VENDOR);
    const sh = (t, s) => { const o = gl.createShader(t); gl.shaderSource(o, s); gl.compileShader(o); return o; };
    const pr = gl.createProgram();
    gl.attachShader(pr, sh(gl.VERTEX_SHADER, "attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}"));
    gl.attachShader(pr, sh(gl.FRAGMENT_SHADER, "precision mediump float;void main(){gl_FragColor=vec4(gl_FragCoord.x/64.,gl_FragCoord.y/64.,0.5,1.);}"));
    gl.linkProgram(pr); gl.useProgram(pr);
    const b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1,-1,3,-1,-1,3]), gl.STATIC_DRAW);
    const loc = gl.getAttribLocation(pr, "p"); gl.enableVertexAttribArray(loc); gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    const px = new Uint8Array(64 * 64 * 4); gl.readPixels(0, 0, 64, 64, gl.RGBA, gl.UNSIGNED_BYTE, px);
    out.webgl = H(px);
  } catch (_) {}
  try {
    if (navigator.gpu) { const ad = await navigator.gpu.requestAdapter();
      if (ad) { const lim = {}; for (const k in ad.limits) lim[k] = ad.limits[k];
        out.webgpu = H(S(JSON.stringify({ info: ad.info || {}, lim, feat: [...ad.features] }))); } }
  } catch (_) {}
  return out;
}
async function canvas2d() {
  await sodium.ready;
  const c = document.createElement("canvas"); c.width = 220; c.height = 60; const x = c.getContext("2d");
  x.textBaseline = "alphabetic"; x.fillStyle = "#f60"; x.fillRect(10, 10, 100, 20);
  x.fillStyle = "#069"; x.font = "11pt no-real-font-123"; x.fillText("Cwm fjordbank glyphs vext quiz, 😃", 2, 15);
  x.fillStyle = "rgba(102,204,0,0.7)"; x.font = "18pt Arial"; x.fillText("Cwm fjordbank glyphs vext quiz, 😃", 4, 45);
  x.globalCompositeOperation = "multiply";
  x.fillStyle = "rgb(255,0,255)"; x.beginPath(); x.arc(50, 30, 20, 0, Math.PI * 2); x.fill();
  x.fillStyle = "rgb(0,255,255)"; x.beginPath(); x.arc(70, 30, 20, 0, Math.PI * 2); x.fill();
  const g = x.createLinearGradient(0, 0, 220, 0); g.addColorStop(0, "red"); g.addColorStop(1, "blue");
  x.fillStyle = g; x.fillRect(120, 10, 90, 40);
  return H(S(c.toDataURL()));
}
async function audio() {
  try {
    const ac = new (window.OfflineAudioContext || window.webkitOfflineAudioContext)(1, 5000, 44100);
    const o = ac.createOscillator(); o.type = "triangle"; o.frequency.value = 10000;
    const comp = ac.createDynamicsCompressor();
    comp.threshold.value = -50; comp.knee.value = 40; comp.ratio.value = 12; comp.attack.value = 0; comp.release.value = 0.25;
    o.connect(comp); comp.connect(ac.destination); o.start(0);
    const buf = await ac.startRendering(); let sum = 0; for (let i = 4500; i < 5000; i++) sum += Math.abs(buf.getChannelData(0)[i]);
    await sodium.ready; return H(S(String(sum)));
  } catch (_) { return null; }
}
function env() {
  const e = {};
e.ua = navigator.userAgent; e.platform = navigator.platform;
  e.webdriver = navigator.webdriver === true;
  e.headlessUA = /HeadlessChrome|PhantomJS|Selenium|puppeteer|playwright/i.test(navigator.userAgent);
  e.noChrome = !window.chrome;
  e.plugins = navigator.plugins ? navigator.plugins.length : -1;
  e.langs = navigator.languages ? navigator.languages.length : 0;
  e.cdc = Object.keys(window).some(k => /cdc_|domAutomation|__selenium|__webdriver/.test(k));
  e.cores = navigator.hardwareConcurrency || 0; e.mem = navigator.deviceMemory || 0;
  e.screen = [screen.width, screen.height, screen.colorDepth]; e.touch = navigator.maxTouchPoints || 0;
  e.tz = Intl.DateTimeFormat().resolvedOptions().timeZone;
  return e;
}
function integrity() {
  const native = f => /\{\s*\[native code\]\s*\}/.test(Function.prototype.toString.call(f));
  return { fetch: native(window.fetch), toString: native(Function.prototype.toString), eval: native(window.eval),
    canvas: native(HTMLCanvasElement.prototype.toDataURL), webgl: native(WebGLRenderingContext.prototype.getParameter),
    wasm: (() => { try { return sodium.crypto_hash(S("abc")).length === 64; } catch (_) { return false; } })() };
}
const mathfp = () => [Math.tan(-1e300), Math.sin(1e300), Math.acos(0.123456789), Math.expm1(1e-10)].join(",");
export function selfDestruct(mode = "throw") {
  if (mode === "hang") { while (true) {} }
  if (mode === "loop") { for (;;) { Math.random(); } }
  if (mode === "recurse") { (function f() { f(); })(); }
  throw new Error("integrity violation");
}
export async function assess(sabotageMode = null) {
  await sodium.ready;
  const g = (await timeout(gpu(), 3000)) || { webgl: null, webgpu: null, renderer: "", vendor: "" };
  const c2 = (await timeout(canvas2d(), 2000)) || "";
  const a = await timeout(audio(), 2000);
  const e = env(), integ = integrity(), m = mathfp();
  const hard = e.webdriver || e.headlessUA || e.cdc || !integ.fetch || !integ.toString || !integ.eval || !integ.canvas || !integ.webgl || !integ.wasm;
  let soft = 0;
  if (e.plugins === 0) soft++; if (e.langs === 0) soft++;
  if (e.cores <= 2) soft++; if (e.mem && e.mem <= 2) soft++;
  if (/swiftshader|llvmpipe|software/i.test(g.renderer || "")) soft += 2;
  if (!g.webgl) soft++; if (!a) soft++;
  const fp = H(S(JSON.stringify({ g, c2, a, m, d: [e.cores, e.mem, e.screen, e.tz, e.touch] })));
  if (hard && sabotageMode) selfDestruct(sabotageMode);
  return { fp, hard, soft, score: soft + (hard ? 100 : 0), signals: { env: e, integrity: integ, gpu: g, canvas: c2, audio: a } };
}

export function attestNonce(){ return sodium.to_hex(sodium.randombytes_buf(16)); }
export async function encodeAttest(signals, nonceHex){
await sodium.ready;
const key=sodium.from_hex(VM_KEY), nonce=sodium.from_hex(nonceHex);
const plain=sodium.from_string(JSON.stringify(signals));
const data=new Uint8Array(3+plain.length); data.set([0x56,0x4d,0x01]); data.set(plain,3);
const out=new Uint8Array(data.length);
for(let i=0;i<data.length;i+=32){ const ctr=new Uint8Array(4); new DataView(ctr.buffer).setUint32(0,i/32,true);
const blk=sodium.crypto_hash_sha256(new Uint8Array([...key,...nonce,...ctr]));
for(let j=0;j<32&&i+j<data.length;j++) out[i+j]=data[i+j]^blk[j]; }
return sodium.to_base64(out, sodium.base64_variants.ORIGINAL);
}
