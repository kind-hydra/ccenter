#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# ---- backend: chat state (re-add) ----
cat > backend/src/chat.rs <<'EOF'
use serde_json::{json, Value};
use sodiumoxide::crypto::hash;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64 }
fn token_hash(t: &str) -> String { hash::hash(t.as_bytes()).as_ref().iter().map(|b| format!("{:02x}", b)).collect() }
fn rid() -> u32 { let b = sodiumoxide::randombytes::randombytes(4); u32::from_le_bytes([b[0], b[1], b[2], b[3]]) }
pub struct Chat { users: Mutex<HashMap<String,String>>, messages: Mutex<Vec<Value>>, media: Mutex<HashMap<String,(String,Vec<u8>)>>, queues: Mutex<HashMap<String,VecDeque<Value>>>, next_allowed: Mutex<HashMap<String,i64>>, next_id: Mutex<u64> }
impl Chat {
    pub fn new() -> Self { Self { users: Mutex::new(HashMap::new()), messages: Mutex::new(Vec::new()), media: Mutex::new(HashMap::new()), queues: Mutex::new(HashMap::new()), next_allowed: Mutex::new(HashMap::new()), next_id: Mutex::new(0) } }
    pub fn register(&self, user: &str, token: &str) -> Result<(), String> {
        let u = user.trim().to_string();
        if u.is_empty() || u.len() > 24 || !u.chars().all(|c| c.is_alphanumeric() || c=='_' || c=='-') { return Err("bad username (1-24, a-z0-9_-)".into()); }
        let mut users = self.users.lock().unwrap();
        if users.contains_key(&u) { return Err("username taken".into()); }
        users.insert(u, token_hash(token)); Ok(())
    }
    pub fn verify(&self, user: &str, token: &str) -> bool { self.users.lock().unwrap().get(user).map(|h| h==&token_hash(token)).unwrap_or(false) }
    fn append(&self, user: &str, text: &str, media: &str, kind: &str) { let mut id=self.next_id.lock().unwrap(); *id+=1; let mut m=self.messages.lock().unwrap(); m.push(json!({"id":*id,"user":user,"text":text,"media":media,"kind":kind,"ts":now_ms()})); if m.len()>2000 { let n=m.len()-2000; m.drain(0..n); } }
    pub fn enqueue(&self, user: &str, text: &str, media: &str, kind: &str) { let now=now_ms(); let mut q=self.queues.lock().unwrap(); let mut na=self.next_allowed.lock().unwrap(); let e=q.entry(user.to_string()).or_default(); let a=*na.get(user).unwrap_or(&0); if e.is_empty() && now>=a { self.append(user,text,media,kind); na.insert(user.to_string(),now+1000); } else { e.push_back(json!({"text":text,"media":media,"kind":kind})); } }
    pub fn flush(&self) { let now=now_ms(); let mut q=self.queues.lock().unwrap(); let mut na=self.next_allowed.lock().unwrap(); for (u,queue) in q.iter_mut() { if now>=*na.get(u).unwrap_or(&0) { if let Some(m)=queue.pop_front() { self.append(u,m["text"].as_str().unwrap_or(""),m["media"].as_str().unwrap_or(""),m["kind"].as_str().unwrap_or("text")); na.insert(u.clone(),now+1000); } } } }
    pub fn since(&self, since: u64) -> Vec<Value> { self.messages.lock().unwrap().iter().filter(|m| m["id"].as_u64().unwrap_or(0)>since).cloned().collect() }
    pub fn store_media(&self, mime: &str, bytes: Vec<u8>) -> String { let id=format!("{}{:x}",now_ms(),rid()); self.media.lock().unwrap().insert(id.clone(),(mime.to_string(),bytes)); id }
    pub fn get_media(&self, id: &str) -> Option<(String,Vec<u8>)> { self.media.lock().unwrap().get(id).cloned() }
}
EOF

# ---- backend: rpc keeps verification + adds chat ----
cat > backend/src/rpc.rs <<'EOF'
use crate::{crypto, log, chat::Chat};
use anyhow::Result;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use sodiumoxide::crypto::box_;
use std::collections::HashMap;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Response, Server};
struct State { sk: box_::SecretKey, origin: String, seen: Mutex<HashMap<String,i64>>, pow: Mutex<HashMap<String,(i64,u32)>>, tokens: Mutex<HashMap<String,i64>>, rate: Mutex<HashMap<String,(f64,i64)>>, chat: Arc<Chat> }
fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64 }
fn hdr(k:&[u8],v:&[u8])->Header{Header::from_bytes(k,v).unwrap()}
fn header(req:&tiny_http::Request,name:&str)->String{for h in req.headers(){if h.field.as_str().as_str().eq_ignore_ascii_case(name){return h.value.as_str().to_string();}}String::new()}
fn client_ip(req:&tiny_http::Request)->String{let cf=header(req,"CF-Connecting-IP");if !cf.is_empty(){return cf;}let xf=header(req,"X-Forwarded-For");if !xf.is_empty(){return xf.split(',').next().unwrap_or("").trim().to_string();}"unknown".to_string()}
fn cors(o:&str)->Vec<Header>{vec![hdr(b"Access-Control-Allow-Origin",o.as_bytes()),hdr(b"Access-Control-Allow-Methods",b"GET, POST, OPTIONS"),hdr(b"Access-Control-Allow-Headers",b"Content-Type")]}
fn respond(req:tiny_http::Request,code:u16,body:String,o:&str){let mut r=Response::from_string(body).with_status_code(code).with_header(hdr(b"Content-Type",b"application/json")).with_header(hdr(b"Cache-Control",b"no-store"));for h in cors(o){r=r.with_header(h);}let _=req.respond(r);}
fn respond_media(req:tiny_http::Request,mime:&str,bytes:Vec<u8>,o:&str){let mut r=Response::from_data(bytes).with_status_code(200).with_header(hdr(b"Content-Type",mime.as_bytes())).with_header(hdr(b"Cache-Control",b"public, max-age=31536000"));for h in cors(o){r=r.with_header(h);}let _=req.respond(r);}
pub fn serve(port:u16,origin:String,sk:box_::SecretKey)->Result<()>{let server=Server::http(("127.0.0.1",port)).map_err(|e|anyhow::anyhow!("bind: {e}"))?;log::log("rpc",&format!("listening on http://127.0.0.1:{port}"));let chat=Arc::new(Chat::new());{let c=chat.clone();std::thread::spawn(move||loop{c.flush();std::thread::sleep(std::time::Duration::from_millis(200));});}let st=Arc::new(State{sk,origin,seen:Mutex::new(HashMap::new()),pow:Mutex::new(HashMap::new()),tokens:Mutex::new(HashMap::new()),rate:Mutex::new(HashMap::new()),chat});for req in server.incoming_requests(){let s=st.clone();std::thread::spawn(move||handle(req,s));}Ok(())}
fn handle(mut req:tiny_http::Request,st:Arc<State>){
    let ip=client_ip(&req);let url=req.url().to_string();let path=url.split('?').next().unwrap_or("").to_string();
    match req.method(){
        Method::Options=>{let mut r=Response::empty(204);for h in cors(&st.origin){r=r.with_header(h);}let _=req.respond(r);return;}
        Method::Get if path=="/health"=>{respond(req,200,"{\"ok\":true}".into(),&st.origin);return;}
        Method::Get if path=="/pubkey"=>{respond(req,200,json!({"pub":B64.encode(st.sk.public_key().as_ref())}).to_string(),&st.origin);return;}
        Method::Get if path=="/challenge"=>{let ch=crypto::rand_hex16();st.pow.lock().unwrap().insert(ch.clone(),(now_ms(),16));respond(req,200,json!({"challenge":ch,"difficulty":16}).to_string(),&st.origin);return;}
        Method::Get if path=="/messages"=>{let since=url.split("since=").nth(1).and_then(|s|s.parse::<u64>().ok()).unwrap_or(0);respond(req,200,Value::Array(st.chat.since(since)).to_string(),&st.origin);return;}
        Method::Get if path.starts_with("/media/")=>{match st.chat.get_media(&path[7..]){Some((mime,bytes))=>respond_media(req,&mime,bytes,&st.origin),None=>respond(req,404,"{}".into(),&st.origin)}return;}
        Method::Post if path=="/pow"=>{let mut b=String::new();let _=req.as_reader().take(4096).read_to_string(&mut b);let v:Value=serde_json::from_str(&b).unwrap_or(Value::Null);let ch=v["challenge"].as_str().unwrap_or("");let nonce=v["nonce"].as_u64().unwrap_or(0);let ok={let mut p=st.pow.lock().unwrap();match p.get(ch).map(|(t,d)|(*t,*d)){Some((t,d)) if now_ms()-t<120_000=>{p.remove(ch);crypto::lz_bits(&crypto::pow_hash(ch,nonce))>=d},_=>false}};if !ok{respond(req,403,"{}".into(),&st.origin);return;}let tok=crypto::rand_hex16();st.tokens.lock().unwrap().insert(tok.clone(),now_ms()+3_600_000);respond(req,200,json!({"token":tok}).to_string(),&st.origin);return;}
        Method::Post if path=="/attest"=>{let mut b=String::new();let _=req.as_reader().take(65536).read_to_string(&mut b);let v:Value=serde_json::from_str(&b).unwrap_or(Value::Null);log::log("attest",&format!("ip={ip} fp={} score={} hard={}",v["fp"].as_str().unwrap_or("?"),v["score"],v["hard"]));respond(req,200,"{}".into(),&st.origin);return;}
        Method::Post if path=="/register"||path=="/send"||path=="/upload"||path=="/rpc"=>{}
        _=>{respond(req,404,"{}".into(),&st.origin);return;}
    }
    let mut body=String::new();
    if req.as_reader().take(4_000_000).read_to_string(&mut body).is_err(){respond(req,400,"{}".into(),&st.origin);return;}
    let wire:Value=match serde_json::from_str(&body){Ok(v)=>v,Err(_)=>{respond(req,400,"{}".into(),&st.origin);return;}};
    let (e,n,c)=(wire["e"].as_str().unwrap_or(""),wire["n"].as_str().unwrap_or(""),wire["c"].as_str().unwrap_or(""));
    let tok=wire["tok"].as_str().unwrap_or("");
    let tok_ok={let t=st.tokens.lock().unwrap();match t.get(tok){Some(exp) if *exp>now_ms()=>true,_=>false}};
    if !tok_ok{let allow={let mut r=st.rate.lock().unwrap();let en=r.entry(ip.clone()).or_insert((20.0,now_ms()));let now=now_ms();en.0=(en.0+(now-en.1) as f64*0.01).min(20.0);en.1=now;if en.0>=1.0{en.0-=1.0;true}else{false}};if !allow{respond(req,429,"{}".into(),&st.origin);return;}respond(req,403,"{}".into(),&st.origin);return;}
    let plain=match crypto::open_wire(&st.sk,e,n,c){Ok(p)=>p,Err(_)=>{log::log("rpc",&format!("bad-mac ip={ip}"));respond(req,400,"{}".into(),&st.origin);return;}};
    let m:Value=match serde_json::from_slice(&plain){Ok(v)=>v,Err(_)=>{respond(req,400,"{}".into(),&st.origin);return;}};
    let reply:Value=match path.as_str(){
        "/register"=>match st.chat.register(m["user"].as_str().unwrap_or(""),m["token"].as_str().unwrap_or("")){Ok(())=>json!({"ok":true}),Err(e)=>json!({"ok":false,"error":e})},
        "/send"=>{let u=m["user"].as_str().unwrap_or("");if !st.chat.verify(u,m["token"].as_str().unwrap_or("")){json!({"ok":false,"error":"auth"})}else{st.chat.enqueue(u,m["text"].as_str().unwrap_or(""),m["media"].as_str().unwrap_or(""),m["kind"].as_str().unwrap_or("text"));json!({"ok":true})}},
        "/upload"=>{let u=m["user"].as_str().unwrap_or("");if !st.chat.verify(u,m["token"].as_str().unwrap_or("")){json!({"ok":false,"error":"auth"})}else{let data=B64.decode(m["data"].as_str().unwrap_or("")).unwrap_or_default();if data.len()>2_000_000{json!({"ok":false,"error":"too large"})}else{json!({"ok":true,"media":st.chat.store_media(m["mime"].as_str().unwrap_or("application/octet-stream"),data)})}}},
        _=>json!({"rid":n,"data":{"i":m["i"],"serverTs":now_ms()}}),
    };
    match crypto::seal_reply(&st.sk,e,&serde_json::to_vec(&reply).unwrap()){Ok((n2,c2))=>respond(req,200,json!({"n":n2,"c":c2}).to_string(),&st.origin),Err(_)=>respond(req,400,"{}".into(),&st.origin)}
}
EOF
grep -q 'mod chat;' backend/src/main.rs || sed -i 's/mod config; mod crypto; mod log;/mod config; mod crypto; mod log; mod chat;/' backend/src/main.rs

# ---- frontend: keep loader/design, swap debug panel -> setup + chat ----
python3 - <<'PY'
import re
p="frontend/static/index.html"; s=open(p).read()
views='''<section id="setup" class="view">
  <h1>#chaos</h1>
  <p class="sub">one public channel · pick a name · your browser makes a permanent token. <b>lose it = gone forever.</b></p>
  <input id="username" maxlength="24" placeholder="username" autocomplete="off">
  <button id="create" class="primary">create identity</button>
  <p id="setuperr" class="err"></p>
</section>
<section id="app" class="view chat">
  <header class="chathead"><span class="chan">#chaos</span><span id="who" class="who"></span><button id="logout" class="link">logout</button></header>
  <div id="msgs"></div>
  <div id="pending" class="pending"></div>
  <footer class="chatfoot">
    <button id="attach" title="attach">📎</button><button id="mic" title="voice">🎤</button>
    <input id="text" placeholder="message…" autocomplete="off"><button id="send" class="primary">send</button>
    <input id="file" type="file" accept="image/*,audio/*,video/*" hidden>
  </footer>
</section>'''
s=re.sub(r'<section id="app" class="view">.*?</section>', views, s, count=1, flags=re.S)
if "img-src" not in s:
    s=s.replace("default-src 'self';","default-src 'self'; img-src 'self' https://*.serveousercontent.com data: blob:; media-src 'self' https://*.serveousercontent.com blob:;",1)
open(p,"w").write(s); print("index swapped")
PY

cat >> frontend/static/style.css <<'EOF'
/* chat (fits the centered card) */
.sub{color:var(--mut,#8b949e);font-size:13px;margin:8px 0 16px}
#setup input{width:100%;margin:10px 0;background:var(--bg,#0e1116);border:1px solid var(--line,#232a33);color:var(--txt,#e6edf3);border-radius:8px;padding:11px;font-size:15px}
.primary{background:var(--acc,#1f6feb);color:#fff;border:0;border-radius:8px;padding:10px 16px;cursor:pointer}
.err{color:#f85149;font-size:13px;min-height:18px}
.chat{height:min(72vh,640px);display:flex;flex-direction:column}
.chathead{display:flex;align-items:center;gap:10px;padding:10px 14px;border-bottom:1px solid var(--line,#232a33)}
.chan{font-weight:700;color:var(--acc,#58a6ff)}.who{flex:1;color:var(--mut,#8b949e);font-size:13px}.link{background:none;color:var(--mut,#8b949e);font-size:13px;padding:4px;cursor:pointer}
#msgs{flex:1;overflow-y:auto;padding:14px;display:flex;flex-direction:column;gap:8px}
.msg{max-width:78%;padding:7px 11px;border-radius:12px;background:var(--panel,#161b22);border:1px solid var(--line,#232a33);align-self:flex-start;font-size:14px}
.msg.me{align-self:flex-end;background:var(--acc,#1f6feb);border-color:transparent;color:#fff}
.msg .u{font-size:11px;font-weight:600;color:var(--acc,#58a6ff)}.msg.me .u{color:#dbeafe}
.msg .t{font-size:10px;color:var(--mut,#8b949e);margin-left:6px}.msg.me .t{color:#dbeafe}
.msg img,.msg video{max-width:220px;border-radius:8px;margin-top:6px;display:block}.msg audio{max-width:220px;margin-top:6px}
.pending{padding:2px 14px;color:var(--mut,#8b949e);font-size:12px;min-height:18px}
.chatfoot{display:flex;gap:6px;padding:10px 14px;border-top:1px solid var(--line,#232a33)}
.chatfoot input{flex:1;margin:0;background:var(--bg,#0e1116);border:1px solid var(--line,#232a33);color:var(--txt,#e6edf3);border-radius:8px;padding:10px}
.chatfoot button{padding:9px 12px}#attach,#mic{background:var(--line,#232a33);border:0;border-radius:8px;cursor:pointer}#mic.rec{background:#f85149}
EOF

cat > frontend/src/app.mjs <<'EOF'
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
async function rpc(path, payload) { const wire = seal(sess, { path, ...payload }); const res = await fetch(tunnel + path, { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify({ ...wire, tok }) }); if (!res.ok) throw new Error("HTTP " + res.status); return open(sess, await res.json(), wire.n); }
async function getTok(first) { if (first) { stage("Connecting", "Solving challenge"); setBar(55); } const c = await (await fetch(tunnel + "/challenge")).json(); const sol = await solvePow(c.challenge, c.difficulty, n => { setBar(55 + Math.min(20, n / (2 ** c.difficulty) * 20)); if (first) stage("Connecting", "Solving challenge… " + (n / 1000).toFixed(0) + "k hashes"); }); tok = (await (await fetch(tunnel + "/pow", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(sol) })).json()).token; }
async function connect() { let n = 0; for (;;) { try { if (n === 0) { stage("Connecting", "Fetching tunnel"); setBar(30); } await getTok(n === 0); if (n === 0) { stage("Connecting", "Verifying"); setBar(70); } await rpc("/rpc", { i: 0 }); setBar(100); return; } catch (e) { n++; log("connect: " + e.message); stage("Connecting", `${e.message} · retry ${n}`); await sleep(2000); } } }
function load() { const s = localStorage.getItem("chaos_acct") || sessionStorage.getItem("chaos_acct"); if (s) { me = JSON.parse(s); return true; } return false; }
async function create() { const u = $("username").value.trim(); if (!u) return; $("create").disabled = true; $("setuperr").textContent = ""; try { const token = [...crypto.getRandomValues(new Uint8Array(32))].map(b => b.toString(16).padStart(2, "0")).join(""); const r = await rpc("/register", { user: u, token }); if (!r.ok) throw new Error(r.error || "register failed"); me = { user: u, token }; const save = confirm("Save your identity to persistent storage?\n\nYour token IS your account — lose it and it is gone forever (no recovery).\n\nOK = save in this browser (survives cookie clearing).\nCancel = this session only."); (save ? localStorage : sessionStorage).setItem("chaos_acct", JSON.stringify(me)); enterChat(); } catch (e) { $("setuperr").textContent = e.message; $("create").disabled = false; } }
const esc = s => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
function render(m) { const d = document.createElement("div"); d.className = "msg" + (m.user === me?.user ? " me" : ""); const time = new Date(m.ts).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }); let body = ""; if (m.kind === "image" && m.media) body = `<img src="${tunnel}/media/${m.media}" alt="">`; else if (m.kind === "voice" && m.media) body = `<audio controls src="${tunnel}/media/${m.media}"></audio>`; else if (m.kind === "video" && m.media) body = `<video controls src="${tunnel}/media/${m.media}"></video>`; else if (m.media) body = `<a href="${tunnel}/media/${m.media}" target="_blank">attachment</a>`; d.innerHTML = `<span class="u">${esc(m.user)}</span><span class="t">${time}</span>${m.text ? `<div>${esc(m.text)}</div>` : ""}${body}`; $("msgs").appendChild(d); $("msgs").scrollTop = $("msgs").scrollHeight; }
async function poll() { try { const msgs = await (await fetch(tunnel + "/messages?since=" + lastId)).json(); for (const m of msgs) { render(m); lastId = Math.max(lastId, m.id); } } catch (_) {} }
async function send(text, media = "", kind = "text") { if (!text && !media) return; const r = await rpc("/send", { user: me.user, token: me.token, text, media, kind }); if (!r.ok) { $("pending").textContent = r.error === "auth" ? "auth failed — logout & recreate" : "send failed"; return; } $("pending").textContent = "queued (1 msg/sec)"; setTimeout(() => $("pending").textContent = "", 1200); }
async function upload(file, kind) { if (file.size > 1_500_000) { $("pending").textContent = "file too large (max 1.5MB)"; return null; } const r = await rpc("/upload", { user: me.user, token: me.token, data: b64(await file.arrayBuffer()), mime: file.type || "application/octet-stream", kind }); return r.ok ? r.media : null; }
let rec, chunks = [];
async function mic() { if (rec && rec.state === "recording") { rec.stop(); return; } try { const stream = await navigator.mediaDevices.getUserMedia({ audio: true }); rec = new MediaRecorder(stream); chunks = []; $("mic").classList.add("rec"); rec.ondataavailable = e => chunks.push(e.data); rec.onstop = async () => { $("mic").classList.remove("rec"); stream.getTracks().forEach(t => t.stop()); const blob = new Blob(chunks, { type: "audio/webm" }); const id = await upload(blob, "voice"); if (id) send("", id, "voice"); }; rec.start(); } catch (_) { $("pending").textContent = "mic denied"; } }
function enterChat() { $("setup").classList.remove("active"); $("loader").classList.remove("active"); $("app").classList.add("active"); $("who").textContent = me.user; sizeWrap(); poll(); setInterval(poll, 1000); $("send").onclick = () => { const t = $("text").value.trim(); $("text").value = ""; send(t).catch(e => $("pending").textContent = e.message); }; $("text").addEventListener("keydown", e => { if (e.key === "Enter") $("send").click(); }); $("attach").onclick = () => $("file").click(); $("file").onchange = async () => { const f = $("file").files[0]; if (!f) return; const kind = f.type.startsWith("image") ? "image" : f.type.startsWith("video") ? "video" : f.type.startsWith("audio") ? "voice" : "file"; const id = await upload(f, kind); if (id) send("", id, kind); $("file").value = ""; }; $("mic").onclick = mic; $("logout").onclick = () => { localStorage.removeItem("chaos_acct"); sessionStorage.removeItem("chaos_acct"); location.reload(); }; }
async function boot() { try { await init(); sess = newSession(); await connect(); stage("Connecting", "Checking environment"); setBar(90); try { const att = await assess(); fetch(tunnel + "/attest", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(att) }).catch(() => {}); } catch (_) {} await sleep(300); $("loader").classList.remove("active"); if (load()) enterChat(); else { $("setup").classList.add("active"); $("create").onclick = create; $("username").addEventListener("keydown", e => { if (e.key === "Enter") create(); }); } sizeWrap(); } catch (e) { stage("Failed", e.message); $("stage-detail").classList.add("err"); } }
boot();
EOF

cargo build --release --manifest-path backend/Cargo.toml
npm run build
git add -A && git commit -m "chat panel within existing centered design; keep verification/loader/parallax" && git push
echo "DONE — npm start, hard-refresh"
