function __setStaticSVG(el, markup) {
  const s = String(markup);
  try {
    const doc = new DOMParser().parseFromString(s, "image/svg+xml");
    const root = doc.documentElement;
    if (doc.querySelector("parsererror") || !root || root.nodeName.toLowerCase() !== "svg") { el.textContent = s; return; }
    doc.querySelectorAll("script,foreignObject").forEach(n => n.remove());
    const w = doc.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);
    while (w.nextNode()) {
      const n = w.currentNode;
      for (const a of [...n.attributes]) {
        const nm = a.name.toLowerCase();
        if (nm.startsWith("on") || (/^(href|xlink:href|src)$/.test(nm) && /^\s*javascript:/i.test(a.value))) n.removeAttribute(a.name);
      }
    }
    el.replaceChildren(document.importNode(root, true));
  } catch (_) { el.textContent = s; }
}
// LEGACY: superseded by core.mjs + main.mjs (kept for reference; live gate accepts both versions).
import { init, newSession, seal, open } from "./secure.mjs";
import { solvePow, assess } from "./guard.mjs";
import { STABLE_URL } from "./config.mjs";
import { APP_HASH, gate, watch, reloadLoop } from "./sync.mjs";
import { isValidIdentity, saveIdentity, loadIdentity, clearIdentity, exportIdentityFile, requestBrowserPersist } from "./persist.mjs";
const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const tunnel = STABLE_URL;
let sess, tok = "", me = null, lastId = 0;
const nodes = new Map();
const bg = document.querySelector(".bg");
const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
let pr = 0;
const queue = (x, y) => { if (pr || reduce) return; pr = requestAnimationFrame(() => { bg.style.setProperty("--mx", x); bg.style.setProperty("--my", y); pr = 0; }); };
addEventListener("mousemove", e => queue((e.clientX / innerWidth - .5) * 2, (e.clientY / innerHeight - .5) * 2), { passive: true });
addEventListener("touchmove", e => { const t = e.touches[0]; if (t) queue((t.clientX / innerWidth - .5) * 2, (t.clientY / innerHeight - .5) * 2); }, { passive: true });
const wrap = document.querySelector(".wrap");
const sizeWrap = () => { const a = document.querySelector(".view.active"); if (a) wrap.style.height = a.offsetHeight + "px"; };
["loader", "setup", "app"].forEach(id => { const el = $(id); if (el) new ResizeObserver(sizeWrap).observe(el); });
addEventListener("resize", sizeWrap, { passive: true });
let maxBar = 0;
const stage = (t, d) => { $("stage-title").textContent = t; $("stage-detail").textContent = d; };
const setBar = p => { const v = Math.max(0, Math.min(100, p)); if (v < maxBar) return; maxBar = v; $("bar").style.width = maxBar + "%"; $("pct").textContent = Math.round(maxBar) + "%"; };
const log = s => { const el = $("log"); if (el) { el.textContent += s + "\n"; el.scrollTop = el.scrollHeight; } };
const b64 = buf => { const b = new Uint8Array(buf); let s = ""; for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode.apply(null, b.subarray(i, i + 0x8000)); return btoa(s); };
function crash() { const c = $("crash"); if (c) c.hidden = false; addEventListener("keydown", e => { if (e.key === "Escape") { window.close(); location.href = "about:blank"; } }); }
const onStage = d => stage("Updating", d);
function injectStyle() {
if (document.getElementById("cc-extra-style")) return;
const s = document.createElement("style"); s.id = "cc-extra-style";
s.textContent = `#captcha-img{width:100%;height:auto;display:block;border-radius:8px}
.msg .del{background:none;border:none;cursor:pointer;opacity:.45;font-size:12px;margin-left:6px}
.msg .del:hover{opacity:1}
.filechip{display:inline-flex;align-items:center;gap:8px;padding:8px 10px;border:1px solid #d0d7de;border-radius:8px;text-decoration:none;color:inherit;background:#f6f8fa;margin-top:4px;max-width:100%}
.filechip .ficon{width:22px;height:22px;display:inline-flex;align-items:center;justify-content:center;flex:0 0 auto}.filechip .ficon svg{width:22px;height:22px;display:block}
.filechip .fname{font-weight:600;word-break:break-all}
.filechip .fext{font-size:11px;text-transform:uppercase;background:#eaeef2;border-radius:4px;padding:1px 5px;color:#57606a}
.msg .deleted{font-style:italic;color:#9aa0a6;opacity:.75}
.ctx{position:fixed;z-index:99;background:#fff;border:1px solid #d0d7de;border-radius:8px;box-shadow:0 6px 20px rgba(0,0,0,.15);padding:4px;display:flex;flex-direction:column;min-width:130px}
.ctx button{background:none;border:none;text-align:left;padding:7px 10px;border-radius:6px;cursor:pointer;font:inherit}
.ctx button:hover{background:#f0f3f6}
.hist-ov{position:fixed;inset:0;background:rgba(0,0,0,.35);z-index:100;display:flex;align-items:center;justify-content:center}
.hist{background:#fff;border-radius:10px;max-width:560px;width:92%;max-height:75vh;overflow:auto;padding:14px}
.hist h3{margin:0 0 8px}
.hist-v{border-top:1px solid #eaeef2;padding:8px 0}
.hist-v.cur{background:#f6f8fa}
.hist-v .t{font-size:11px;color:#57606a;display:block;margin-bottom:4px}
.hist-v div{white-space:pre-wrap;word-break:break-word}
.editor{width:100%;min-height:70px;font:inherit;box-sizing:border-box}
.msg .deleted.img{background:#e6e6e6;padding:10px;border-radius:6px;display:inline-block}`;
document.head.appendChild(s);
}
async function vf(path, opts = {}) {
const res = await fetch(tunnel + path, { ...opts, headers: { ...(opts.headers || {}), "X-App-Hash": APP_HASH } });
watch(res, onStage);
return res;
}
async function rpc(path, payload) {
const wire = seal(sess, { path, v: APP_HASH, ...payload });
const res = await vf(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ ...wire, tok }) });
if (res.status === 409) { const b = await res.json().catch(() => ({})); reloadLoop("version mismatch", b.expect, onStage); throw new Error("version mismatch"); }
if (res.status === 403) { const b = await res.json().catch(() => ({})); if (b.error === "security") crash(); throw new Error("HTTP 403"); }
if (!res.ok) throw new Error("HTTP " + res.status);
try { return open(sess, await res.json(), wire.n); } catch (e) { crash(); throw e; }
}
async function getTok(first) {
if (first) { stage("Connecting", "Requesting challenge"); setBar(25); }
const c = await (async () => { const r = await vf("/challenge"); if (!r.ok) throw new Error("challenge HTTP " + r.status); return r.json(); })();
if (first) { stage("Connecting", "Solving challenge"); setBar(35); }
const sol = await solvePow(c.challenge, c.difficulty, n => {
setBar(35 + Math.min(30, n / (2 ** c.difficulty) * 30));
if (first) stage("Connecting", "Solving challenge… " + (n / 1000).toFixed(0) + "k hashes");
});
if (first) { stage("Connecting", "Submitting challenge"); setBar(70); }
tok = (await (await vf("/pow", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(sol) })).json()).token;
}
async function connect() {
let n = 0;
for (;;) {
try {
await getTok(n === 0);
if (n === 0) { stage("Connecting", "Verifying channel"); setBar(80); }
await rpc("/rpc", { i: 0 });
return;
} catch (e) {
n++; log("connect: " + e.message); stage("Connecting", `${e.message} · retry ${n}`); await sleep(2000);
}
}
}
async function load() { const acct = await loadIdentity(); if (acct) { me = acct; return true; } return false; }
let captchaId = "", captchaTimer = 0, lastRefresh = 0;
function styleCaptcha() {
const ci = $("captcha-img");
if (ci) { ci.style.width = "100%"; ci.style.height = "auto"; ci.style.display = "block"; ci.style.cursor = "pointer"; ci.title = "Click for a new captcha"; ci.onclick = () => refreshCaptcha(); }
const inp = $("captcha"); if (inp) inp.placeholder = "Input CAPTCHA text";
}
async function loadCaptcha() {
try {
const c = await (await vf("/captcha")).json();
captchaId = c.id;
$("captcha-img").src = "data:image/png;base64," + c.img;
$("captcha").value = "";
clearTimeout(captchaTimer);
captchaTimer = setTimeout(() => { captchaId = ""; const i = $("captcha"); if (i) i.value = ""; }, 30000);
} catch (_) {}
}
async function refreshCaptcha() {
const now = Date.now();
if (now - lastRefresh < 1000) return;
lastRefresh = now;
await loadCaptcha();
}
async function create() {
const u = $("username").value.trim(); if (!u) return;
const capt = $("captcha").value.trim(); if (!capt) { $("setuperr").textContent = "solve the captcha"; return; }
$("create").disabled = true; $("setuperr").textContent = "";
const persist = confirm("Persist your identity across browser sessions?\nYour token IS your account — lose it and it is gone forever (no recovery).\nOK = persist (cookie + localStorage + IndexedDB + request persistent storage permission).\nCancel = this session only (session cookie + sessionStorage).");
let granted = false;
if (persist) granted = await requestBrowserPersist();
try {
const token = [...crypto.getRandomValues(new Uint8Array(32))].map(b => b.toString(16).padStart(2, "0")).join("");
const r = await rpc("/register", { user: u, token, cid: captchaId, capt });
if (!r.ok) {
if (r.error === "captcha") { $("setuperr").textContent = "captcha wrong — try again"; refreshCaptcha(); $("create").disabled = false; return; }
throw new Error(r.error || "register failed");
}
me = { user: u, token };
const saved = await saveIdentity(me, persist, granted);
if (persist) {
const saveFile = confirm("Also save a recovery backup file outside the browser?\nBrowsers wipe cookies, localStorage, and IndexedDB when you manually clear all site data. A saved file is the only copy that survives a full wipe.");
if (saveFile) await exportIdentityFile(me).catch(() => {});
}
enterChat();
if (persist && !saved.storageGranted) $("pending").textContent = "storage not persistent — keep a backup file";
} catch (e) {
$("setuperr").textContent = e.message; $("create").disabled = false;
}
}
async function restoreFromFile(file) {
try {
const parsed = JSON.parse(await file.text());
if (!isValidIdentity(parsed)) { $("setuperr").textContent = "invalid identity file"; return; }
me = { user: parsed.user, token: parsed.token };
await saveIdentity(me, true);
enterChat();
} catch (_) {
$("setuperr").textContent = "could not read identity file";
}
}
const MEDIA_ID_RE = /^[0-9a-f]{1,64}$/i;
const IMAGE_EXTS = new Set(["png","jpg","jpeg","jfif","pjpeg","pjp","gif","webp","avif","apng","bmp","dib","ico","cur","svg","svgz","jxl","heic","heif","tif","tiff"]);
const EXT_MIME = { svg:"image/svg+xml", svgz:"image/svg+xml", jxl:"image/jxl", avif:"image/avif", heic:"image/heic", heif:"image/heif", apng:"image/apng", bmp:"image/bmp", dib:"image/bmp", ico:"image/x-icon", cur:"image/x-icon", tif:"image/tiff", tiff:"image/tiff", jfif:"image/jpeg", pjpeg:"image/jpeg", pjp:"image/jpeg", jpg:"image/jpeg", jpeg:"image/jpeg", png:"image/png", gif:"image/gif", webp:"image/webp" };
const fileExt = f => (f.name.split(".").pop() || "").toLowerCase();
function detectKind(f){ const t = (f.type || "").toLowerCase(); if (t.startsWith("image/") || IMAGE_EXTS.has(fileExt(f))) return "image"; if (t.startsWith("video/")) return "video"; if (t.startsWith("audio/")) return "voice"; return "file"; }
const MAX_TEXT_BYTES = 1024 * 1024;
const byId = new Map();
let menuEl = null;
function closeMenu(){ if (menuEl){ menuEl.remove(); menuEl = null; } }
addEventListener("click", closeMenu);
addEventListener("contextmenu", e => { if (!e.target.closest(".msg")) closeMenu(); });
function showMenu(x, y, items){
closeMenu();
menuEl = document.createElement("div");
menuEl.className = "ctx";
menuEl.style.position = "fixed";
menuEl.style.zIndex = "2147483647";
menuEl.style.margin = "0";
for (const [label, fn] of items){ const b = document.createElement("button"); b.textContent = label; b.onclick = ev => { ev.stopPropagation(); closeMenu(); fn(); }; menuEl.appendChild(b); }
document.body.appendChild(menuEl);
const w = menuEl.offsetWidth, h = menuEl.offsetHeight;
let left = x, top = y;
if (left + w > innerWidth - 4) left = Math.max(4, innerWidth - w - 4);
if (top + h > innerHeight - 4) top = Math.max(4, y - h);
menuEl.style.left = left + "px";
menuEl.style.top = top + "px";
}
function showHistory(id){ const m = byId.get(id); if (!m) return; const ov = document.createElement("div"); ov.className = "hist-ov"; const box = document.createElement("div"); box.className = "hist"; const h = document.createElement("h3"); h.textContent = "Edit history"; box.appendChild(h); const vers = [{ text: m.text, ts: m.edit_ts || m.ts, cur: true }, ...(m.history || []).slice().reverse()]; for (const v of vers){ const d = document.createElement("div"); d.className = "hist-v" + (v.cur ? " cur" : ""); const t = document.createElement("span"); t.className = "t"; t.textContent = new Date(v.ts).toLocaleString() + (v.cur ? " (current)" : ""); const x = document.createElement("div"); x.textContent = v.text; d.append(t, x); box.appendChild(d); } const c = document.createElement("button"); c.textContent = "close"; c.onclick = () => ov.remove(); box.appendChild(c); ov.appendChild(box); ov.onclick = e => { if (e.target === ov) ov.remove(); }; document.body.appendChild(ov); }
function applyUpdate(m){ if (!m || m.id == null) return; byId.set(m.id, m); const old = nodes.get(m.id); const fresh = buildMsg(m); if (old) old.replaceWith(fresh); else { $("msgs").appendChild(fresh); } nodes.set(m.id, fresh); }
function startEdit(id){ const m = byId.get(id); const node = nodes.get(id); if (!m || !node) return; const body = node.querySelector(".body") || node.appendChild(document.createElement("div")); const ta = document.createElement("textarea"); ta.className = "editor"; ta.value = m.text; const bar = document.createElement("div"); const save = document.createElement("button"); save.textContent = "save"; const cancel = document.createElement("button"); cancel.textContent = "cancel"; bar.append(save, cancel); body.replaceChildren(ta, bar); cancel.onclick = () => applyUpdate(m); save.onclick = async () => { const text = ta.value; if (new TextEncoder().encode(text).length > MAX_TEXT_BYTES){ $("pending").textContent = "message too large (max 1 MiB)"; return; } save.disabled = true; try { const r = await rpc("/edit", { user: me.user, token: me.token, id, text }); if (r.ok) applyUpdate(r.msg || { ...m, text, edited: true, edit_ts: Date.now(), history: [...(m.history || []), { text: m.text, ts: m.edit_ts || m.ts }] }); else { $("pending").textContent = r.error || "edit failed"; applyUpdate(m); } } catch (e){ $("pending").textContent = e.message; applyUpdate(m); } }; }
const badgeSvg = (bg, label, fg = "#fff", fs = 8) => `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect x="2.5" y="2.5" width="19" height="19" rx="4" fill="${bg}"/><text x="12" y="15.5" text-anchor="middle" font-family="ui-sans-serif,system-ui,Segoe UI,Roboto,Arial,sans-serif" font-size="${fs}" font-weight="700" fill="${fg}">${label}</text></svg>`;
const docSvg = (accent, inner) => `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M6 2h8l4 4v16H6z" fill="#f6f8fa" stroke="${accent}" stroke-width="1.3"/><path d="M14 2v4h4" fill="none" stroke="${accent}" stroke-width="1.3"/>${inner}</svg>`;
const docLines = a => `<g stroke="${a}" stroke-width="1.2" stroke-linecap="round"><line x1="9" y1="11" x2="15" y2="11"/><line x1="9" y1="14" x2="15" y2="14"/><line x1="9" y1="17" x2="13" y2="17"/></g>`;
const SVG = {
code: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg" fill="none" stroke="#57606a" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 6l-5 6 5 6M16 6l5 6-5 6"/><line x1="13.5" y1="4" x2="10.5" y2="20" stroke="#9aa0a6" stroke-width="1.6"/></svg>`,
image: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect x="3" y="4" width="18" height="16" rx="2" fill="#e8f0fe" stroke="#4285f4" stroke-width="1.3"/><circle cx="8.5" cy="9" r="1.8" fill="#fbbc04"/><path d="M4.5 18.5l5-6 4 4 3-3 4 5z" fill="#34a853"/></svg>`,
audio: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M9 17.5V6l9-2v11.5" fill="none" stroke="#7b1fa2" stroke-width="1.8" stroke-linejoin="round"/><circle cx="6.8" cy="17.5" r="2.6" fill="#7b1fa2"/><circle cx="15.8" cy="15.5" r="2.6" fill="#7b1fa2"/></svg>`,
video: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect x="3" y="5" width="18" height="14" rx="2.5" fill="#263238"/><path d="M10 9l6 3-6 3z" fill="#fff"/><g fill="#90a4ae"><rect x="4.5" y="6.5" width="2" height="2"/><rect x="4.5" y="15.5" width="2" height="2"/><rect x="17.5" y="6.5" width="2" height="2"/><rect x="17.5" y="15.5" width="2" height="2"/></g></svg>`,
archive: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect x="3" y="4" width="18" height="4.5" rx="1" fill="#8d6e63"/><rect x="4.5" y="8.5" width="15" height="12" rx="1.5" fill="#a1887f"/><rect x="11" y="9.5" width="2" height="2" fill="#5d4037"/><rect x="11" y="12.5" width="2" height="2" fill="#5d4037"/><rect x="10.5" y="15" width="3" height="3.5" rx="0.6" fill="#5d4037"/></svg>`,
chip: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect x="6.5" y="6.5" width="11" height="11" rx="2" fill="#57606a"/><rect x="9.5" y="9.5" width="5" height="5" rx="1" fill="#9aa0a6"/><g stroke="#57606a" stroke-width="1.6" stroke-linecap="round"><line x1="9" y1="3.5" x2="9" y2="6"/><line x1="12" y1="3.5" x2="12" y2="6"/><line x1="15" y1="3.5" x2="15" y2="6"/><line x1="9" y1="18" x2="9" y2="20.5"/><line x1="12" y1="18" x2="12" y2="20.5"/><line x1="15" y1="18" x2="15" y2="20.5"/><line x1="3.5" y1="9" x2="6" y2="9"/><line x1="3.5" y1="12" x2="6" y2="12"/><line x1="3.5" y1="15" x2="6" y2="15"/><line x1="18" y1="9" x2="20.5" y2="9"/><line x1="18" y1="12" x2="20.5" y2="12"/><line x1="18" y1="15" x2="20.5" y2="15"/></g></svg>`,
term: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect x="2.5" y="4" width="19" height="16" rx="2" fill="#1e1e1e"/><path d="M6.5 9l3 3-3 3" fill="none" stroke="#4af626" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/><line x1="12" y1="15" x2="17" y2="15" stroke="#4af626" stroke-width="1.7" stroke-linecap="round"/></svg>`,
db: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M5 6v12c0 1.66 3.13 3 7 3s7-1.34 7-3V6" fill="#4a86b8"/><ellipse cx="12" cy="6" rx="7" ry="3" fill="#336791"/><path d="M5 12c0 1.66 3.13 3 7 3s7-1.34 7-3" fill="none" stroke="#336791" stroke-width="1.2"/></svg>`,
disc: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="9" fill="#cfd8dc" stroke="#90a4ae" stroke-width="1.2"/><circle cx="12" cy="12" r="3.2" fill="#eceff1" stroke="#90a4ae"/><circle cx="12" cy="12" r="1" fill="#78909c"/></svg>`,
sheet: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M6 2h8l4 4v16H6z" fill="#e6f4ea" stroke="#188038" stroke-width="1.3"/><path d="M14 2v4h4" fill="none" stroke="#188038" stroke-width="1.3"/><g stroke="#188038" stroke-width="1"><line x1="8.5" y1="11" x2="15.5" y2="11"/><line x1="8.5" y1="14" x2="15.5" y2="14"/><line x1="8.5" y1="17" x2="15.5" y2="17"/><line x1="12" y1="10" x2="12" y2="18"/></g></svg>`,
braces: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><text x="12" y="16.5" text-anchor="middle" font-family="ui-monospace,Menlo,Consolas,monospace" font-size="12" font-weight="700" fill="#57606a">{ }</text></svg>`,
lua: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="9.5" fill="#000080"/><circle cx="15" cy="9" r="3.4" fill="#fff"/><circle cx="15" cy="9" r="1.3" fill="#000080"/><circle cx="19.5" cy="4.5" r="1.6" fill="#000080"/></svg>`,
luau: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="9.5" fill="#3b3bff"/><circle cx="15" cy="9" r="3.4" fill="#fff"/><circle cx="15" cy="9" r="1.3" fill="#3b3bff"/><circle cx="19.5" cy="4.5" r="1.6" fill="#3b3bff"/></svg>`,
java: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M7.5 10.5h8v4.5a3.5 3.5 0 0 1-3.5 3.5h-1a3.5 3.5 0 0 1-3.5-3.5z" fill="#5382a1"/><path d="M15.5 11.5h1.2a2.1 2.1 0 0 1 0 4.2h-1.2" fill="none" stroke="#5382a1" stroke-width="1.5"/><path d="M10 3.5c-1.2 1.4 1.2 2 0 3.4M13 3c-1.2 1.4 1.2 2 0 3.4" fill="none" stroke="#f89820" stroke-width="1.5" stroke-linecap="round"/><line x1="6.5" y1="20.5" x2="16.5" y2="20.5" stroke="#5382a1" stroke-width="1.5" stroke-linecap="round"/></svg>`,
zig: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M13.5 2L5 13h6l-1.5 9L19 10h-6z" fill="#f7a41d"/></svg>`,
py: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect x="3" y="3" width="12.5" height="12.5" rx="3" fill="#3776ab"/><rect x="8.5" y="8.5" width="12.5" height="12.5" rx="3" fill="#ffd43b"/><circle cx="7" cy="7" r="1.1" fill="#fff"/><circle cx="17" cy="17" r="1.1" fill="#3776ab"/></svg>`,
rb: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M12 2.5l7 5-2 13H7l-2-13z" fill="#cc342d"/><path d="M12 2.5l-2.5 5h5zM7 20.5l2.5-13M17 20.5l-2.5-13M5 7.5h14" stroke="#a02020" stroke-width="0.9" fill="none"/></svg>`,
html: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M4 3h16l-1.5 17L12 22l-6.5-2z" fill="#e34f26"/><path d="M12 5.5v14.5l5-1.5 1.2-13z" fill="#ef652a"/><text x="12" y="15" text-anchor="middle" font-family="ui-sans-serif,system-ui,Arial,sans-serif" font-size="8.5" font-weight="700" fill="#fff">5</text></svg>`,
css: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M4 3h16l-1.5 17L12 22l-6.5-2z" fill="#1572b6"/><path d="M12 5.5v14.5l5-1.5 1.2-13z" fill="#33a9dc"/><text x="12" y="15" text-anchor="middle" font-family="ui-sans-serif,system-ui,Arial,sans-serif" font-size="8.5" font-weight="700" fill="#fff">3</text></svg>`,
pdf: `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M6 2h8l4 4v16H6z" fill="#fdecea" stroke="#d93025" stroke-width="1.3"/><path d="M14 2v4h4" fill="none" stroke="#d93025" stroke-width="1.3"/><text x="12" y="17" text-anchor="middle" font-family="ui-sans-serif,system-ui,Arial,sans-serif" font-size="6.5" font-weight="700" fill="#d93025">PDF</text></svg>`
};
const FILE_SVG = {
js: badgeSvg("#f7df1e","JS","#000"), mjs: badgeSvg("#f7df1e","JS","#000"), cjs: badgeSvg("#f7df1e","JS","#000"),
ts: badgeSvg("#3178c6","TS"), tsx: badgeSvg("#3178c6","TS"), jsx: badgeSvg("#61dafb","JSX","#000",6.5),
lua: SVG.lua, luau: SVG.luau,
java: SVG.java, jar: SVG.java, class: SVG.java,
zig: SVG.zig,
c: badgeSvg("#00599c","C"), h: badgeSvg("#00599c","H"),
cpp: badgeSvg("#00599c","C++","#fff",7), cc: badgeSvg("#00599c","C++","#fff",7), cxx: badgeSvg("#00599c","C++","#fff",7), hpp: badgeSvg("#00599c","H++","#fff",7),
rs: badgeSvg("#ce422b","RS"), go: badgeSvg("#00add8","GO"), py: SVG.py, rb: SVG.rb,
php: badgeSvg("#777bb4","PHP","#fff",6.5), kt: badgeSvg("#7f52ff","KT"), swift: badgeSvg("#f05138","SW"),
html: SVG.html, htm: SVG.html, css: SVG.css, scss: badgeSvg("#cc6699","SC"),
json: SVG.braces, xml: SVG.braces, yml: SVG.braces, yaml: SVG.braces, toml: SVG.braces, ini: SVG.braces,
sh: SVG.term, bash: SVG.term, ps1: SVG.term, bat: SVG.term,
sql: SVG.db, db: SVG.db, sqlite: SVG.db,
zip: SVG.archive, gz: SVG.archive, tar: SVG.archive, "7z": SVG.archive, rar: SVG.archive,
exe: SVG.chip, dll: SVG.chip, so: SVG.chip, bin: SVG.chip, iso: SVG.disc,
png: SVG.image, jpg: SVG.image, jpeg: SVG.image, gif: SVG.image, webp: SVG.image, svg: SVG.image, bmp: SVG.image,
mp3: SVG.audio, wav: SVG.audio, ogg: SVG.audio, flac: SVG.audio, m4a: SVG.audio,
mp4: SVG.video, webm: SVG.video, mkv: SVG.video, mov: SVG.video, avi: SVG.video,
pdf: SVG.pdf,
txt: docSvg("#9aa0a6", docLines("#9aa0a6")), md: docSvg("#9aa0a6", docLines("#9aa0a6")), log: docSvg("#9aa0a6", docLines("#9aa0a6")), rtf: docSvg("#9aa0a6", docLines("#9aa0a6")),
csv: SVG.sheet, xls: SVG.sheet, xlsx: SVG.sheet,
doc: docSvg("#1a73e8", docLines("#1a73e8")), docx: docSvg("#1a73e8", docLines("#1a73e8")),
ppt: docSvg("#e8710a", docLines("#e8710a")), pptx: docSvg("#e8710a", docLines("#e8710a")),
wasm: badgeSvg("#654ff0","WASM","#fff",5.5), ipynb: badgeSvg("#f37726","NB")
};
const CODE_SET = new Set(["pl","r","scala","hs","ml","ex","exs","dart","vue","svelte","astro","clj","lisp","el","vim","asm","s","graphql","proto","gradle","cmake","mk","tf","hcl"]);
function fileIcon(name) { const ext = (name.split(".").pop() || "").toLowerCase(); return FILE_SVG[ext] || (CODE_SET.has(ext) ? SVG.code : docSvg("#9aa0a6", "")); }
function tombstone(id) {
const d = nodes.get(id); if (!d || d.dataset.deleted) return;
d.dataset.deleted = "1";
const wasImage = d.dataset.kind === "image";
d.querySelectorAll(".body,.media,.filechip,.del,img,audio,video").forEach(e => e.remove());
const t = document.createElement("div");
t.className = "deleted" + (wasImage ? " img" : "");
t.textContent = "deleted";
d.appendChild(t);
}
function buildMsg(m) {
byId.set(m.id, m);
const d = document.createElement("div");
d.className = "msg" + (m.user === me?.user ? " me" : "");
d.dataset.id = m.id; d.dataset.kind = m.kind || "";
const u = document.createElement("span"); u.className = "u"; u.textContent = m.user;
const t = document.createElement("span"); t.className = "t"; t.textContent = new Date(m.ts).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
d.append(u, t);
if (m.edited) { const ed = document.createElement("span"); ed.className = "t"; ed.textContent = "(edited)"; d.appendChild(ed); }
d.addEventListener("contextmenu", e => { e.preventDefault(); const items = []; if (m.user === me?.user){ items.push(["Edit", () => startEdit(m.id)]); items.push(["Delete", () => deleteMsg(m.id)]); } if ((m.history || []).length) items.push(["History", () => showHistory(m.id)]); if (items.length) showMenu(e.clientX, e.clientY, items); });
if (m.text) { const x = document.createElement("div"); x.className = "body"; x.textContent = m.text; d.appendChild(x); }
if (m.media && MEDIA_ID_RE.test(m.media)) {
const url = tunnel + "/media/" + m.media; let el;
if (m.kind === "image") { el = document.createElement("img"); el.src = url; el.alt = ""; el.className = "media"; el.onerror = () => { const a2 = document.createElement("a"); a2.href = url; a2.target = "_blank"; a2.rel = "noopener noreferrer"; a2.className = "filechip"; a2.download = m.name || "image"; a2.textContent = (m.name || "image") + " — preview unavailable, download"; el.replaceWith(a2); }; }
else if (m.kind === "voice") { el = document.createElement("audio"); el.controls = true; el.src = url; el.className = "media"; }
else if (m.kind === "video") { el = document.createElement("video"); el.controls = true; el.src = url; el.className = "media"; }
else {
el = document.createElement("a"); el.href = url; el.target = "_blank"; el.rel = "noopener noreferrer"; el.className = "filechip";
const name = (typeof m.name === "string" && m.name.trim()) ? m.name.trim() : "";
el.download = name || "download";
const ic = document.createElement("span"); ic.className = "ficon"; __setStaticSVG(ic, fileIcon(name || "file.bin"));
const lb = document.createElement("span"); lb.className = "fname"; lb.textContent = name || "download";
el.append(ic, lb);
if (name) { const ext = (name.split(".").pop() || "").toLowerCase(); if (ext && ext !== name.toLowerCase()) { const b = document.createElement("span"); b.className = "fext"; b.textContent = ext; el.appendChild(b); } }
}
d.appendChild(el);
}
return d;
}
function render(m){ if (nodes.has(m.id)) return; const d = buildMsg(m); nodes.set(m.id, d); $("msgs").appendChild(d); $("msgs").scrollTop = $("msgs").scrollHeight; }
async function deleteMsg(id) {
try { const r = await rpc("/delete", { user: me.user, token: me.token, id }); if (r.ok) tombstone(id); else $("pending").textContent = r.error || "delete failed"; }
catch (e) { $("pending").textContent = e.message; }
}
async function poll() {
try {
const res = await vf("/messages?since=" + lastId);
if (res.status === 409) { const b = await res.json().catch(() => ({})); reloadLoop("version mismatch", b.expect, onStage); return; }
if (!res.ok) return;
const data = await res.json();
for (const m of (data.msgs || [])) { render(m); lastId = Math.max(lastId, m.id); }
for (const id of (data.deleted || [])) tombstone(id);
for (const m of (data.updates || [])) applyUpdate(m);
} catch (_) {}
}
async function send(text, media = "", kind = "text", name = "") { if (!text && !media) return; if (new TextEncoder().encode(text).length > MAX_TEXT_BYTES){ $("pending").textContent = "message too large (max 1 MiB)"; return; } const payload = { user: me.user, token: me.token, text, media, kind }; if (name) payload.name = name; const r = await rpc("/send", payload); if (!r.ok) { $("pending").textContent = r.error === "auth" ? "auth failed — logout & recreate" : (r.error || "send failed"); return; } $("pending").textContent = "queued (3 / 3s)"; setTimeout(() => $("pending").textContent = "", 1200); }
async function upload(file, kind) { if (file.size > 1_500_000) { $("pending").textContent = "file too large (max 1.5MB)"; return null; } const r = await rpc("/upload", { user: me.user, token: me.token, data: b64(await file.arrayBuffer()), mime: file.type || EXT_MIME[fileExt(file)] || "application/octet-stream", name: file.name || "", kind }); if (!r.ok) { $("pending").textContent = r.error || "upload failed"; return null; } return { media: r.media, name: r.name || file.name || "" }; }
let rec, chunks = [];
async function mic() { if (rec && rec.state === "recording") { rec.stop(); return; } try { const stream = await navigator.mediaDevices.getUserMedia({ audio: true }); rec = new MediaRecorder(stream); chunks = []; $("mic").classList.add("rec"); rec.ondataavailable = e => chunks.push(e.data); rec.onstop = async () => { $("mic").classList.remove("rec"); stream.getTracks().forEach(t => t.stop()); const blob = new Blob(chunks, { type: "audio/webm" }); const up = await upload(blob, "voice"); if (up) send("", up.media, "voice", up.name); }; rec.start(); } catch (_) { $("pending").textContent = "mic denied"; } }
function enterChat() { $("setup").classList.remove("active"); $("loader").classList.remove("active"); $("app").classList.add("active"); $("who").textContent = me.user; sizeWrap(); poll(); setInterval(poll, 1000); $("send").onclick = () => { const t = $("text").value.trim(); $("text").value = ""; send(t).catch(e => $("pending").textContent = e.message); }; $("text").addEventListener("keydown", e => { if (e.key === "Enter") $("send").click(); }); $("attach").onclick = () => $("file").click(); $("file").onchange = async () => { const f = $("file").files[0]; if (!f) return; const kind = detectKind(f); const up = await upload(f, kind); if (up) send("", up.media, kind, up.name); $("file").value = ""; }; $("mic").onclick = mic; if ($("backup")) $("backup").onclick = () => { exportIdentityFile(me).then(r => { if (r !== "cancelled") $("pending").textContent = "backup saved"; }).catch(() => { $("pending").textContent = "backup failed"; }); }; $("logout").onclick = async () => { await clearIdentity(); location.reload(); }; }
async function boot() {
try {
injectStyle();
stage("Starting", "Loading cryptography"); setBar(15);
await init();
sess = newSession();
stage("Connecting", "Checking version"); setBar(20);
await gate(onStage);
await connect();
stage("Connecting", "Checking environment"); setBar(90);
try { const att = await assess(); vf("/attest", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ ...att, v: APP_HASH }) }).catch(() => {}); } catch (_) {}
stage("Ready", "Opening workspace"); setBar(100);
await sleep(300);
$("loader").classList.remove("active");
if (await load()) enterChat();
else {
$("setup").classList.add("active");
styleCaptcha();
$("to-captcha").onclick = () => { const u = $("username").value.trim(); if (!u) { $("setuperr").textContent = "pick a username"; return; } $("step-user").hidden = true; $("step-captcha").hidden = false; loadCaptcha(); };
if ($("import-id") && $("import-file")) {
$("import-id").onclick = () => $("import-file").click();
$("import-file").onchange = () => { const f = $("import-file").files[0]; if (f) restoreFromFile(f); $("import-file").value = ""; };
}
const cr = $("captcha-refresh"); if (cr) cr.remove();
$("create").onclick = create;
$("username").addEventListener("keydown", e => { if (e.key === "Enter") $("to-captcha").click(); });
}
sizeWrap();
} catch (e) {
stage("Failed", e.message); $("stage-detail").classList.add("err");
}
}
boot();
