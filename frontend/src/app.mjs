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
.filechip .ficon{font-size:20px;line-height:1}
.filechip .fname{font-weight:600;word-break:break-all}
.filechip .fext{font-size:11px;text-transform:uppercase;background:#eaeef2;border-radius:4px;padding:1px 5px;color:#57606a}
.msg .deleted{font-style:italic;color:#9aa0a6;opacity:.75}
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
const c = await (await vf("/challenge")).json();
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
const FILE_ICONS = { txt:"📄", md:"📄", log:"📄", pdf:"📕", rtf:"📄", csv:"📊", xls:"📊", xlsx:"📊", doc:"📝", docx:"📝", ppt:"📽️", pptx:"📽️", lua:"🌙", luau:"🌙", js:"🟨", mjs:"🟨", cjs:"🟨", jsx:"🟨", ts:"🟦", tsx:"🟦", java:"☕", jar:"☕", class:"☕", zig:"⚡", c:"🔧", h:"🔧", cpp:"🔧", cc:"🔧", cxx:"🔧", hpp:"🔧", rs:"🦀", go:"🐹", py:"🐍", rb:"💎", php:"🐘", swift:"🐦", kt:"🟪", json:"🧾", xml:"🧾", yml:"🧾", yaml:"🧾", toml:"🧾", ini:"🧾", zip:"🗜️", gz:"🗜️", tar:"🗜️", "7z":"🗜️", rar:"🗜️", exe:"⚙️", dll:"⚙️", so:"⚙️", bin:"⚙️", iso:"💿", png:"🖼️", jpg:"🖼️", jpeg:"🖼️", gif:"🖼️", webp:"🖼️", svg:"🖼️", bmp:"🖼️", mp3:"🎵", wav:"🎵", ogg:"🎵", flac:"🎵", m4a:"🎵", mp4:"🎬", webm:"🎬", mkv:"🎬", mov:"🎬", avi:"🎬", html:"🌐", htm:"🌐", css:"🎨", scss:"🎨", sh:"🖥️", bash:"🖥️", ps1:"🖥️", bat:"🖥️", sql:"🗃️", db:"🗃️", sqlite:"🗃️", wasm:"🧩", ipynb:"📓" };
const fileIcon = name => FILE_ICONS[(name.split(".").pop() || "").toLowerCase()] || "📦";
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
function render(m) {
if (nodes.has(m.id)) return;
const d = document.createElement("div");
d.className = "msg" + (m.user === me?.user ? " me" : "");
d.dataset.id = m.id; d.dataset.kind = m.kind || "";
const u = document.createElement("span"); u.className = "u"; u.textContent = m.user;
const t = document.createElement("span"); t.className = "t"; t.textContent = new Date(m.ts).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
d.append(u, t);
if (m.user === me?.user) { const del = document.createElement("button"); del.className = "del"; del.textContent = "🗑"; del.title = "delete message"; del.onclick = () => deleteMsg(m.id); d.appendChild(del); }
if (m.text) { const x = document.createElement("div"); x.className = "body"; x.textContent = m.text; d.appendChild(x); }
if (m.media && MEDIA_ID_RE.test(m.media)) {
const url = tunnel + "/media/" + m.media; let el;
if (m.kind === "image") { el = document.createElement("img"); el.src = url; el.alt = ""; el.className = "media"; }
else if (m.kind === "voice") { el = document.createElement("audio"); el.controls = true; el.src = url; el.className = "media"; }
else if (m.kind === "video") { el = document.createElement("video"); el.controls = true; el.src = url; el.className = "media"; }
else {
el = document.createElement("a"); el.href = url; el.target = "_blank"; el.rel = "noopener noreferrer"; el.className = "filechip";
const name = (typeof m.name === "string" && m.name.trim()) ? m.name.trim() : "";
el.download = name || "download";
const ic = document.createElement("span"); ic.className = "ficon"; ic.textContent = fileIcon(name || "file.bin");
const lb = document.createElement("span"); lb.className = "fname"; lb.textContent = name || "download";
el.append(ic, lb);
if (name) { const ext = (name.split(".").pop() || "").toLowerCase(); if (ext && ext !== name.toLowerCase()) { const b = document.createElement("span"); b.className = "fext"; b.textContent = ext; el.appendChild(b); } }
}
d.appendChild(el);
}
nodes.set(m.id, d);
$("msgs").appendChild(d); $("msgs").scrollTop = $("msgs").scrollHeight;
}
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
} catch (_) {}
}
async function send(text, media = "", kind = "text", name = "") { if (!text && !media) return; const payload = { user: me.user, token: me.token, text, media, kind }; if (name) payload.name = name; const r = await rpc("/send", payload); if (!r.ok) { $("pending").textContent = r.error === "auth" ? "auth failed — logout & recreate" : (r.error || "send failed"); return; } $("pending").textContent = "queued (3 / 3s)"; setTimeout(() => $("pending").textContent = "", 1200); }
async function upload(file, kind) { if (file.size > 1_500_000) { $("pending").textContent = "file too large (max 1.5MB)"; return null; } const r = await rpc("/upload", { user: me.user, token: me.token, data: b64(await file.arrayBuffer()), mime: file.type || "application/octet-stream", name: file.name || "", kind }); if (!r.ok) { $("pending").textContent = r.error || "upload failed"; return null; } return { media: r.media, name: r.name || file.name || "" }; }
let rec, chunks = [];
async function mic() { if (rec && rec.state === "recording") { rec.stop(); return; } try { const stream = await navigator.mediaDevices.getUserMedia({ audio: true }); rec = new MediaRecorder(stream); chunks = []; $("mic").classList.add("rec"); rec.ondataavailable = e => chunks.push(e.data); rec.onstop = async () => { $("mic").classList.remove("rec"); stream.getTracks().forEach(t => t.stop()); const blob = new Blob(chunks, { type: "audio/webm" }); const up = await upload(blob, "voice"); if (up) send("", up.media, "voice", up.name); }; rec.start(); } catch (_) { $("pending").textContent = "mic denied"; } }
function enterChat() { $("setup").classList.remove("active"); $("loader").classList.remove("active"); $("app").classList.add("active"); $("who").textContent = me.user; sizeWrap(); poll(); setInterval(poll, 1000); $("send").onclick = () => { const t = $("text").value.trim(); $("text").value = ""; send(t).catch(e => $("pending").textContent = e.message); }; $("text").addEventListener("keydown", e => { if (e.key === "Enter") $("send").click(); }); $("attach").onclick = () => $("file").click(); $("file").onchange = async () => { const f = $("file").files[0]; if (!f) return; const kind = f.type.startsWith("image") ? "image" : f.type.startsWith("video") ? "video" : f.type.startsWith("audio") ? "voice" : "file"; const up = await upload(f, kind); if (up) send("", up.media, kind, up.name); $("file").value = ""; }; $("mic").onclick = mic; if ($("backup")) $("backup").onclick = () => { exportIdentityFile(me).then(r => { if (r !== "cancelled") $("pending").textContent = "backup saved"; }).catch(() => { $("pending").textContent = "backup failed"; }); }; $("logout").onclick = async () => { await clearIdentity(); location.reload(); }; }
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
