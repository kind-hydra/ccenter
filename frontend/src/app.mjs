import { init, newSession, seal, open } from "./secure.mjs";
import { solvePow } from "./guard.obf.mjs";
import { STABLE_URL } from "./config.mjs";
const $ = id => document.getElementById(id);
const tunnel = STABLE_URL;
let sess, tok = "", me = null, lastId = 0;
const b64 = buf => { const b = new Uint8Array(buf); let s = ""; for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode.apply(null, b.subarray(i, i + 0x8000)); return btoa(s); };
async function rpc(path, payload) {
  const wire = seal(sess, { path, ...payload });
  const res = await fetch(tunnel + path, { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify({ ...wire, tok }) });
  if (!res.ok) throw new Error("HTTP " + res.status);
  return open(sess, await res.json(), wire.n);
}
async function getTok() {
  const c = await (await fetch(tunnel + "/challenge")).json();
  const sol = await solvePow(c.challenge, c.difficulty);
  tok = (await (await fetch(tunnel + "/pow", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(sol) })).json()).token;
}
function load() { const s = localStorage.getItem("chaos_acct") || sessionStorage.getItem("chaos_acct"); if (s) { me = JSON.parse(s); return true; } return false; }
async function create() {
  const u = $("username").value.trim(); if (!u) return;
  $("create").disabled = true; $("setuperr").textContent = "";
  try {
    const token = [...crypto.getRandomValues(new Uint8Array(32))].map(b => b.toString(16).padStart(2, "0")).join("");
    const r = await rpc("/register", { user: u, token });
    if (!r.ok) throw new Error(r.error || "register failed");
    me = { user: u, token };
    const save = confirm("Save your identity to persistent storage?\n\nYour token IS your account — lose it and it is gone forever (no recovery).\n\nOK = save in this browser (survives cookie clearing).\nCancel = this session only.");
    (save ? localStorage : sessionStorage).setItem("chaos_acct", JSON.stringify(me));
    enter();
  } catch (e) { $("setuperr").textContent = e.message; $("create").disabled = false; }
}
function esc(s) { return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c])); }
function render(m) {
  const d = document.createElement("div"); d.className = "msg" + (m.user === me?.user ? " me" : "");
  const time = new Date(m.ts).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  let body = "";
  if (m.kind === "image" && m.media) body = `<img src="${tunnel}/media/${m.media}" alt="">`;
  else if (m.kind === "voice" && m.media) body = `<audio controls src="${tunnel}/media/${m.media}"></audio>`;
  else if (m.kind === "video" && m.media) body = `<video controls src="${tunnel}/media/${m.media}"></video>`;
  else if (m.media) body = `<a href="${tunnel}/media/${m.media}" target="_blank">attachment</a>`;
  d.innerHTML = `<span class="u">${esc(m.user)}</span><span class="t">${time}</span>${m.text ? `<div>${esc(m.text)}</div>` : ""}${body}`;
  $("msgs").appendChild(d); $("msgs").scrollTop = $("msgs").scrollHeight;
}
async function poll() { try { const msgs = await (await fetch(tunnel + "/messages?since=" + lastId)).json(); for (const m of msgs) { render(m); lastId = Math.max(lastId, m.id); } } catch (_) {} }
async function send(text, media = "", kind = "text") {
  if (!text && !media) return;
  const r = await rpc("/send", { user: me.user, token: me.token, text, media, kind });
  if (!r.ok) { $("pending").textContent = r.error === "auth" ? "auth failed — logout & recreate" : "send failed"; return; }
  $("pending").textContent = "queued (1 msg/sec)"; setTimeout(() => $("pending").textContent = "", 1200);
}
async function upload(file, kind) {
  if (file.size > 1_500_000) { $("pending").textContent = "file too large (max 1.5MB)"; return null; }
  const r = await rpc("/upload", { user: me.user, token: me.token, data: b64(await file.arrayBuffer()), mime: file.type || "application/octet-stream", kind });
  return r.ok ? r.media : null;
}
let rec, chunks = [];
async function mic() {
  if (rec && rec.state === "recording") { rec.stop(); return; }
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    rec = new MediaRecorder(stream); chunks = []; $("mic").classList.add("rec");
    rec.ondataavailable = e => chunks.push(e.data);
    rec.onstop = async () => { $("mic").classList.remove("rec"); stream.getTracks().forEach(t => t.stop()); const blob = new Blob(chunks, { type: "audio/webm" }); const id = await upload(blob, "voice"); if (id) send("", id, "voice"); };
    rec.start();
  } catch (_) { $("pending").textContent = "mic denied"; }
}
function enter() {
  $("setup").classList.remove("active"); $("chat").classList.add("active"); $("who").textContent = me.user;
  poll(); setInterval(poll, 1000);
  $("send").onclick = () => { const t = $("text").value.trim(); $("text").value = ""; send(t).catch(e => $("pending").textContent = e.message); };
  $("text").addEventListener("keydown", e => { if (e.key === "Enter") $("send").click(); });
  $("attach").onclick = () => $("file").click();
  $("file").onchange = async () => { const f = $("file").files[0]; if (!f) return; const kind = f.type.startsWith("image") ? "image" : f.type.startsWith("video") ? "video" : f.type.startsWith("audio") ? "voice" : "file"; const id = await upload(f, kind); if (id) send("", id, kind); $("file").value = ""; };
  $("mic").onclick = mic;
  $("logout").onclick = () => { localStorage.removeItem("chaos_acct"); sessionStorage.removeItem("chaos_acct"); location.reload(); };
}
async function boot() {
  await init(); sess = newSession(); await getTok();
  if (load()) enter(); else { $("setup").classList.add("active"); $("create").onclick = create; $("username").addEventListener("keydown", e => { if (e.key === "Enter") create(); }); }
}
boot().catch(e => { const el = $("setuperr"); if (el) el.textContent = "connect failed: " + e.message; });
