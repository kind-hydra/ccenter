import { init, newSession, seal, open } from "./secure.mjs";
import { solvePow, assess } from "./guard.obf.mjs";
import { STABLE_URL } from "./config.mjs";
const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const tunnel = STABLE_URL;
let sess, tok = "", me = null, lastId = 0;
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
const stage = (t, d) => { $("stage-title").textContent = t; $("stage-detail").textContent = d; };
const setBar = p => { $("bar").style.width = p + "%"; $("pct").textContent = Math.round(p) + "%"; };
const log = s => { const el = $("log"); if (el) { el.textContent += s + "\n"; el.scrollTop = el.scrollHeight; } };
const b64 = buf => { const b = new Uint8Array(buf); let s = ""; for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode.apply(null, b.subarray(i, i + 0x8000)); return btoa(s); };
function crash() { const c = $("crash"); if (c) c.hidden = false; addEventListener("keydown", e => { if (e.key === "Escape") { window.close(); location.href = "about:blank"; } }); }
async function rpc(path, payload) { const wire = seal(sess, { path, ...payload }); const res = await fetch(tunnel + path, { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify({ ...wire, tok }) }); if (res.status === 403) { const b = await res.json().catch(() => ({})); if (b.error === "security") crash(); throw new Error("HTTP 403"); } if (!res.ok) throw new Error("HTTP " + res.status); try { return open(sess, await res.json(), wire.n); } catch (e) { crash(); throw e; } }
async function getTok(first) { if (first) { stage("Connecting", "Solving challenge"); setBar(55); } const c = await (await fetch(tunnel + "/challenge")).json(); const sol = await solvePow(c.challenge, c.difficulty, n => { setBar(55 + Math.min(20, n / (2 ** c.difficulty) * 20)); if (first) stage("Connecting", "Solving challenge… " + (n / 1000).toFixed(0) + "k hashes"); }); tok = (await (await fetch(tunnel + "/pow", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(sol) })).json()).token; }
async function connect() { let n = 0; for (;;) { try { if (n === 0) { stage("Connecting", "Fetching tunnel"); setBar(30); } await getTok(n === 0); if (n === 0) { stage("Connecting", "Verifying"); setBar(70); } await rpc("/rpc", { i: 0 }); setBar(100); return; } catch (e) { n++; log("connect: " + e.message); stage("Connecting", `${e.message} · retry ${n}`); await sleep(2000); } } }
function load() { const s = localStorage.getItem("chaos_acct") || sessionStorage.getItem("chaos_acct"); if (s) { me = JSON.parse(s); return true; } return false; }
let captchaId = "";
async function loadCaptcha() { try { const c = await (await fetch(tunnel + "/captcha")).json(); captchaId = c.id; $("captcha-img").src = "data:image/png;base64," + c.img; $("captcha").value = ""; } catch (_) {} }
async function create() { const u = $("username").value.trim(); if (!u) return; const capt = $("captcha").value.trim(); if (!capt) { $("setuperr").textContent = "solve the captcha"; return; } $("create").disabled = true; $("setuperr").textContent = ""; try { const token = [...crypto.getRandomValues(new Uint8Array(32))].map(b => b.toString(16).padStart(2, "0")).join(""); const r = await rpc("/register", { user: u, token, cid: captchaId, capt }); if (!r.ok) { if (r.error === "captcha") { $("setuperr").textContent = "captcha wrong — try again"; loadCaptcha(); $("create").disabled = false; return; } throw new Error(r.error || "register failed"); } me = { user: u, token }; const save = confirm("Save your identity to persistent storage?\n\nYour token IS your account — lose it and it is gone forever (no recovery).\n\nOK = save in this browser (survives cookie clearing).\nCancel = this session only."); (save ? localStorage : sessionStorage).setItem("chaos_acct", JSON.stringify(me)); enterChat(); } catch (e) { $("setuperr").textContent = e.message; $("create").disabled = false; } }
const esc = s => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
function render(m) {
  const d = document.createElement("div");
  d.className = "msg" + (m.user === me?.user ? " me" : "");
  const u = document.createElement("span"); u.className = "u"; u.textContent = m.user;
  const t = document.createElement("span"); t.className = "t"; t.textContent = new Date(m.ts).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  d.append(u, t);
  if (m.text) { const x = document.createElement("div"); x.textContent = m.text; d.appendChild(x); }
  if (m.media) {
    const url = tunnel + "/media/" + m.media; let el;
    if (m.kind === "image") { el = document.createElement("img"); el.src = url; el.alt = ""; }
    else if (m.kind === "voice") { el = document.createElement("audio"); el.controls = true; el.src = url; }
    else if (m.kind === "video") { el = document.createElement("video"); el.controls = true; el.src = url; }
    else { el = document.createElement("a"); el.href = url; el.target = "_blank"; el.textContent = "attachment"; }
    d.appendChild(el);
  }
  $("msgs").appendChild(d); $("msgs").scrollTop = $("msgs").scrollHeight;
}
async function poll() { try { const msgs = await (await fetch(tunnel + "/messages?since=" + lastId)).json(); for (const m of msgs) { render(m); lastId = Math.max(lastId, m.id); } } catch (_) {} }
async function send(text, media = "", kind = "text") { if (!text && !media) return; const r = await rpc("/send", { user: me.user, token: me.token, text, media, kind }); if (!r.ok) { $("pending").textContent = r.error === "auth" ? "auth failed — logout & recreate" : "send failed"; return; } $("pending").textContent = "queued (1 msg/sec)"; setTimeout(() => $("pending").textContent = "", 1200); }
async function upload(file, kind) { if (file.size > 1_500_000) { $("pending").textContent = "file too large (max 1.5MB)"; return null; } const r = await rpc("/upload", { user: me.user, token: me.token, data: b64(await file.arrayBuffer()), mime: file.type || "application/octet-stream", kind }); return r.ok ? r.media : null; }
let rec, chunks = [];
async function mic() { if (rec && rec.state === "recording") { rec.stop(); return; } try { const stream = await navigator.mediaDevices.getUserMedia({ audio: true }); rec = new MediaRecorder(stream); chunks = []; $("mic").classList.add("rec"); rec.ondataavailable = e => chunks.push(e.data); rec.onstop = async () => { $("mic").classList.remove("rec"); stream.getTracks().forEach(t => t.stop()); const blob = new Blob(chunks, { type: "audio/webm" }); const id = await upload(blob, "voice"); if (id) send("", id, "voice"); }; rec.start(); } catch (_) { $("pending").textContent = "mic denied"; } }
function enterChat() { $("setup").classList.remove("active"); $("loader").classList.remove("active"); $("app").classList.add("active"); $("who").textContent = me.user; sizeWrap(); poll(); setInterval(poll, 1000); $("send").onclick = () => { const t = $("text").value.trim(); $("text").value = ""; send(t).catch(e => $("pending").textContent = e.message); }; $("text").addEventListener("keydown", e => { if (e.key === "Enter") $("send").click(); }); $("attach").onclick = () => $("file").click(); $("file").onchange = async () => { const f = $("file").files[0]; if (!f) return; const kind = f.type.startsWith("image") ? "image" : f.type.startsWith("video") ? "video" : f.type.startsWith("audio") ? "voice" : "file"; const id = await upload(f, kind); if (id) send("", id, kind); $("file").value = ""; }; $("mic").onclick = mic; $("logout").onclick = () => { localStorage.removeItem("chaos_acct"); sessionStorage.removeItem("chaos_acct"); location.reload(); }; }
async function boot() { try { await init(); sess = newSession(); await connect(); stage("Connecting", "Checking environment"); setBar(90); try { const att = await assess(); fetch(tunnel + "/attest", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(att) }).catch(() => {}); } catch (_) {} await sleep(300); $("loader").classList.remove("active"); if (load()) enterChat(); else { $("setup").classList.add("active"); $("to-captcha").onclick = () => { const u = $("username").value.trim(); if (!u) { $("setuperr").textContent = "pick a username"; return; } $("step-user").hidden = true; $("step-captcha").hidden = false; loadCaptcha(); }; $("captcha-refresh").onclick = loadCaptcha; $("create").onclick = create; $("username").addEventListener("keydown", e => { if (e.key === "Enter") $("to-captcha").click(); }); } sizeWrap(); } catch (e) { stage("Failed", e.message); $("stage-detail").classList.add("err"); } }
boot();
