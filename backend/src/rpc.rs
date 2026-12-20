use crate::{captcha::Captcha, chat::Chat, config, crypto, log};
use anyhow::Result;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use sodiumoxide::crypto::box_;
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::IpAddr;
use std::time::Duration;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use serde::de::DeserializeOwned;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Response, Server};
const MAX_WORKERS: usize = 32;
const MAX_QUEUE: usize = 128;
const MAX_MAP: usize = 10_000;
const MAX_SEEN: usize = 20_000;
const POW_BITS: u32 = 16;
const POW_TTL_MS: i64 = 120_000;
const TOKEN_TTL_MS: i64 = 900_000; // 15 minutes
const REPLAY_WINDOW_MS: i64 = 120_000;
const SEEN_TTL_MS: i64 = 260_000; // > 2 * REPLAY_WINDOW_MS
const RATE_STALE_MS: i64 = 3_600_000;
const REG_WINDOW_MS: i64 = 600_000;
const REG_MAX: u32 = 5;
const MAX_BODY_BYTES: u64 = 12_000_000;
const MAX_MEDIA_BYTES: usize = 2_000_000;
struct State {
    core_hash: Mutex<String>,
sk: box_::SecretKey,
origin: String,
trust_cf: bool,
app_hash: String,
shutdown: Arc<AtomicBool>,
seen: Mutex<HashMap<String, i64>>,
pow: Mutex<HashMap<String, (i64, u32)>>,
tokens: Mutex<HashMap<String, i64>>,
rate: Mutex<HashMap<String, (f64, i64)>>,
pub_rate: Mutex<HashMap<String, (f64, i64)>>,
capt_rate: Mutex<HashMap<String, (f64, i64)>>,
tok_rate: Mutex<HashMap<String, (f64, i64)>>,
reg_rate: Mutex<HashMap<String, (u32, i64)>>,
captcha: Arc<Captcha>,
chat: Arc<Chat>,
    tor_exits: Mutex<HashSet<IpAddr>>,
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
m.lock().unwrap_or_else(|e| e.into_inner())
}
fn now_ms() -> i64 {
SystemTime::now()
.duration_since(UNIX_EPOCH)
.unwrap_or_default()
.as_millis() as i64
}
fn hdr(k: &[u8], v: &[u8]) -> Header {
hdr_safe(k, v)
}
fn header(req: &tiny_http::Request, name: &str) -> String {
for h in req.headers() {
if h.field.as_str().as_str().eq_ignore_ascii_case(name) {
return h.value.as_str().to_string();
}
}
String::new()
}
fn resolve_ip(peer: Option<std::net::IpAddr>, trust_cf: bool, cf: &str, xff: &str) -> String {
let is_loopback = peer.map(|ip| ip.is_loopback()).unwrap_or(false);
if is_loopback && trust_cf && !cf.trim().is_empty() {
return cf.trim().chars().take(64).collect();
}
if is_loopback {
if let Some(last) = xff.split(',').map(str::trim).filter(|s| !s.is_empty()).last() {
return last.chars().take(64).collect();
}
}
peer.map(|ip| ip.to_string()).unwrap_or_else(|| "unknown".to_string())
}
fn client_ip(req: &tiny_http::Request, trust_cf: bool) -> String {
let peer = req.remote_addr().map(|a| a.ip());
let cf = header(req, "CF-Connecting-IP");
let xf = header(req, "X-Forwarded-For");
resolve_ip(peer, trust_cf, &cf, &xf)
}
fn cors(o: &str) -> Vec<Header> {
vec![
hdr(b"Access-Control-Allow-Origin", o.as_bytes()),
hdr(b"Access-Control-Allow-Methods", b"GET, POST, OPTIONS"),
hdr(b"Access-Control-Allow-Headers", b"Content-Type, X-App-Hash"),
hdr(b"Access-Control-Expose-Headers", b"X-App-Hash, X-Server-Shutdown"),
hdr(b"Vary", b"Origin"),
]
}
fn respond(req: tiny_http::Request, code: u16, body: String, st: &State) {
let mut r = Response::from_string(body)
.with_status_code(code)
.with_header(hdr(b"Content-Type", b"application/json"))
.with_header(hdr(b"X-Content-Type-Options", b"nosniff"))
.with_header(hdr(b"Referrer-Policy", b"no-referrer"))
.with_header(hdr(b"Cache-Control", b"no-store"))
.with_header(hdr(b"X-App-Hash", st.app_hash.as_bytes()));
if st.shutdown.load(SeqCst) {
r = r.with_header(hdr(b"X-Server-Shutdown", b"1"));
}
for h in cors(&st.origin) {
r = r.with_header(h);
}
let _ = req.respond(r);
}
fn respond_media(req: tiny_http::Request, mime: &str, name: &str, bytes: Vec<u8>, st: &State) {
let base = if mime == "application/octet-stream" { "attachment" } else { "inline" };
let disp = if name.is_empty() {
base.to_string()
} else {
format!("{base}; filename=\"{}\"", crate::chat::sanitize_filename(name))
};
let mut r = Response::from_data(bytes)
.with_status_code(200)
.with_header(hdr(b"Content-Type", mime.as_bytes()))
.with_header(hdr(b"X-Content-Type-Options", b"nosniff"))
.with_header(hdr(b"Referrer-Policy", b"no-referrer"))
.with_header(hdr(b"Content-Disposition", disp.as_bytes()))
.with_header(hdr(b"Cache-Control", b"public, max-age=31536000"))
.with_header(hdr(b"Content-Security-Policy", b"sandbox"))
.with_header(hdr(b"X-App-Hash", st.app_hash.as_bytes()));
if st.shutdown.load(SeqCst) {
r = r.with_header(hdr(b"X-Server-Shutdown", b"1"));
}
for h in cors(&st.origin) {
r = r.with_header(h);
}
let _ = req.respond(r);
}
fn hdr_safe(k: &[u8], v: &[u8]) -> Header {
    let clean: Vec<u8> = v.iter().copied().filter(|b| *b >= 0x20 && *b != 0x7f).collect();
    Header::from_bytes(k, clean)
        .unwrap_or_else(|_| Header::from_bytes(b"X-Header-Sanitized", b"1").unwrap())
}
fn take_bucket(map: &Mutex<HashMap<String, (f64, i64)>>, key: &str, burst: f64, per_ms: f64, now: i64) -> bool {
let mut m = lock(map);
if m.len() >= MAX_MAP {
m.retain(|_, (_, ts)| now - *ts < RATE_STALE_MS);
if m.len() >= MAX_MAP {if let Some(k) = m.iter().min_by_key(|(_, (_, ts))| *ts).map(|(k, _)| k.clone()) {m.remove(&k);}}
}
let en = m.entry(key.to_string()).or_insert((burst, now));
let elapsed = (now - en.1).max(0) as f64;
en.0 = (en.0 + elapsed * per_ms).min(burst);
en.1 = now;
if en.0 >= 1.0 {
en.0 -= 1.0;
true
} else {
false
}
}
enum ReadErr {
TooLarge,
Invalid,
}
fn read_limited(req: &mut tiny_http::Request, limit: u64) -> Result<String, ReadErr> {
let mut buf = String::new();
let n = req.as_reader().take(limit + 1).read_to_string(&mut buf).map_err(|_| ReadErr::Invalid)?;
if n as u64 > limit {
return Err(ReadErr::TooLarge);
}
Ok(buf)
}
fn valid_hex_id(s: &str) -> bool {
s.is_empty() || (s.len() <= 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn query_param<'a>(url: &'a str, key: &str) -> Option<&'a str> {
let q = url.split_once('?')?.1;
for pair in q.split('&') {
if let Some((k, v)) = pair.split_once('=') {
if k == key {
return Some(v);
}
}
}
None
}
fn make_state(origin: String, sk: box_::SecretKey, trust_cf: bool, chat: Arc<Chat>, captcha: Arc<Captcha>, app_hash: String, shutdown: Arc<AtomicBool>) -> Arc<State> {
Arc::new(State {
sk,
origin,
trust_cf,
app_hash,
shutdown,
seen: Mutex::new(HashMap::new()),
pow: Mutex::new(HashMap::new()),
tokens: Mutex::new(HashMap::new()),
rate: Mutex::new(HashMap::new()),
pub_rate: Mutex::new(HashMap::new()),
capt_rate: Mutex::new(HashMap::new()),
tok_rate: Mutex::new(HashMap::new()),
reg_rate: Mutex::new(HashMap::new()),
captcha,
        chat,
        core_hash: Mutex::new(core_version()),tor_exits: Mutex::new(HashSet::new()),
    })
}
fn serve_with_state(listener: std::net::TcpListener, st: Arc<State>, handoff: Arc<Handoff>) -> Result<()> {
    let server = Server::from_listener(listener, None).map_err(|e| anyhow::anyhow!("server: {e}"))?;
    let queue: Arc<(Mutex<VecDeque<tiny_http::Request>>, Condvar)> = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
    let active = Arc::new(AtomicUsize::new(0));
    for _ in 0..MAX_WORKERS {
        let q = queue.clone(); let s = st.clone(); let a = active.clone();
        std::thread::spawn(move || loop {
            let req = {
                let mut guard = lock(&q.0);
                while guard.is_empty() { guard = q.1.wait(guard).unwrap_or_else(|e| e.into_inner()); }
                guard.pop_front()
            };
            if let Some(r) = req { handle(r, s.clone()); a.fetch_sub(1, SeqCst); }
        });
    }
    let mut drained = false;
    loop {
        if handoff.request.load(SeqCst) {
            if !drained {
                let deadline = now_ms() + 5000;
                while active.load(SeqCst) > 0 && now_ms() < deadline { std::thread::sleep(std::time::Duration::from_millis(20)); }
                let rules = crate::memory::rules();
                let pkg = crate::memory::sanitize(capture_package(&st), &rules);
                match crate::memory::save(&config::state_path("memory.pkg"), &pkg) {
                    Ok(_) => log::log("mem", &format!("handoff package ready (sanitize rules={})", rules.len())),
                    Err(e) => log::log("mem", &format!("package save failed: {e}")),
                }
                handoff.ready.store(true, SeqCst);
                drained = true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            continue;
        }
        drained = false;
        match server.try_recv() {
            Ok(Some(req)) => {
                let mut guard = lock(&queue.0);
                if guard.len() >= MAX_QUEUE { drop(guard); respond(req, 503, r#"{"error":"busy"}"#.into(), &st); continue; }
                active.fetch_add(1, SeqCst);
                guard.push_back(req);
                queue.1.notify_one();
            }
            Ok(None) | Err(_) => std::thread::sleep(std::time::Duration::from_millis(2)),
        }
    }
}
pub fn serve(listener: std::net::TcpListener, origin: String, sk: box_::SecretKey, app_hash: String, shutdown: Arc<AtomicBool>, handoff: Arc<Handoff>) -> Result<()> {
    log::log("rpc", &format!("listening on http://127.0.0.1 (app hash {app_hash})"));
    let chat = Arc::new(Chat::new());
    { let c = chat.clone(); std::thread::spawn(move || loop { c.flush(); std::thread::sleep(std::time::Duration::from_millis(200)); }); }
    let trust_cf = std::env::var("TUNNEL").map(|v| v == "cf").unwrap_or(false);
    let st = make_state(origin, sk, trust_cf, chat, Arc::new(Captcha::new()), app_hash, shutdown);
    spawn_tor_refresh(st.clone());
    let pkg_path = config::state_path("memory.pkg");
    if let Some(pkg) = crate::memory::load(&pkg_path) {
        restore_package(&st, &pkg);
        let _ = std::fs::remove_file(&pkg_path);
        log::log("mem", "memory package loaded — resumed prior state");
    }
    serve_with_state(listener, st, handoff)
}

fn spawn_tor_refresh(st: Arc<State>) {
    std::thread::spawn(move || loop {
        match ureq::get("https://check.torproject.org/torbulkexitlist")
            .timeout(Duration::from_secs(20))
            .call()
        {
            Ok(r) => match r.into_string() {
                Ok(body) => {
                    let set: HashSet<IpAddr> = body.lines().filter_map(|l| l.trim().parse().ok()).collect();
                    if set.is_empty() {
                        log::log("tor", "exit list empty — keeping previous");
                    } else {
                        let n = set.len();
                        *lock(&st.tor_exits) = set;
                        log::log("tor", &format!("exit list loaded: {n} nodes"));
                    }
                }
                Err(e) => log::log("tor", &format!("exit list read failed: {e}")),
            },
            Err(e) => log::log("tor", &format!("exit list fetch failed (keeping last): {e}")),
        }
        std::thread::sleep(Duration::from_secs(1800));
    });
}

fn version_ok(st: &State, v: &str) -> bool {
    if v == st.app_hash { return true; }
    let cv = lock(&st.core_hash);
    !cv.is_empty() && v == *cv
}
fn core_version() -> String {
    std::env::var("CCENTER_CORE_VERSION").ok().filter(|s| !s.is_empty())
        .or_else(|| std::fs::read_to_string(config::state_path("core.version")).ok())
        .map(|s| s.trim().to_string()).unwrap_or_default()
}
fn sha256_hex(b: &[u8]) -> String {
    sodiumoxide::crypto::hash::sha256::hash(b).as_ref().iter().map(|x| format!("{x:02x}")).collect()
}
fn main_hash() -> String {
    std::fs::read(config::state_path("main.js")).map(|b| sha256_hex(&b)).unwrap_or_default()
}


fn handle(mut req: tiny_http::Request, st: Arc<State>) {
let now = now_ms();
let ip = client_ip(&req, st.trust_cf);
    if let Ok(addr) = ip.parse::<IpAddr>() {
        if lock(&st.tor_exits).contains(&addr) {
            log::log("rpc", &format!("tor-blocked ip={ip}"));
            respond(req, 403, "{\"error\":\"tor\"}".into(), &st);
            return;
        }
    }
let url = req.url().to_string();
let path = url.split('?').next().unwrap_or("").to_string();
if *req.method() == Method::Options {
let mut r = Response::empty(204).with_header(hdr(b"Access-Control-Max-Age", b"600"));
for h in cors(&st.origin) {
r = r.with_header(h);
}
let _ = req.respond(r);
return;
}
// Grace window before exit: tell polling clients to refresh. /health and
// /version stay answerable so the client reload loop can track the shutdown.
if st.shutdown.load(SeqCst) && path != "/health" && path != "/version" {
respond(req, 503, "{\"error\":\"shutdown\"}".into(), &st);
return;
}
// Reject cross-origin browser POSTs when Origin header is present and mismatched.
if *req.method() == Method::Post {
let req_origin = header(&req, "Origin");
if !req_origin.is_empty() && req_origin != st.origin {
log::log("rpc", &format!("bad-origin ip={ip} path={path}"));
respond(req, 403, "{\"error\":\"origin\"}".into(), &st);
return;
}
}
match req.method() {
Method::Get if path == "/health" => {
respond(req, 200, "{\"ok\":true}".into(), &st);
return;
}
Method::Get if path == "/pubkey" => {
respond(req, 200, json!({"pub": B64.encode(st.sk.public_key().as_ref())}).to_string(), &st);
return;
}
Method::Get if path == "/version" => {
if !take_bucket(&st.pub_rate, &ip, 30.0, 0.005, now) {
respond(req, 429, "{\"error\":\"rate\"}".into(), &st);
return;
}
respond(req, 200, json!({"hash": st.app_hash, "shutdown": st.shutdown.load(SeqCst)}).to_string(), &st);
return;
}
Method::Get if path == "/main.js" => {
            if !take_bucket(&st.pub_rate, &ip, 30.0, 0.005, now) { respond(req, 429, "{\"error\":\"rate\"}".into(), &st); return; }
            match std::fs::read(config::state_path("main.js")) {
                Ok(bytes) => {
                    let mut r = Response::from_data(bytes).with_status_code(200)
                        .with_header(hdr(b"Content-Type", b"application/javascript"))
                        .with_header(hdr(b"Cache-Control", b"no-cache"))
                        .with_header(hdr(b"X-Content-Type-Options", b"nosniff"));
                    for h in cors(&st.origin) { r = r.with_header(h); }
                    let _ = req.respond(r);
                }
                Err(_) => respond(req, 404, "{}".into(), &st),
            }
            return;
        }
        Method::Get if path == "/captcha" => {
if !take_bucket(&st.capt_rate, &ip, 6.0, 0.0002, now) {
                log::log("captcha", &format!("rate-limited ip={ip}"));
                respond(req, 429, "{\"error\":\"rate\"}".into(), &st);
return;
}
match st.captcha.issue() {
Some((id, img)) => { log::log("captcha", &format!("issued ip={ip} id={}", &id[..8])); respond(req, 200, json!({"id": id, "img": B64.encode(img)}).to_string(), &st) },
None => respond(req, 503, "{\"error\":\"busy\"}".into(), &st),
}
return;
}
Method::Get if path == "/challenge" => {
if !take_bucket(&st.pub_rate, &ip, 30.0, 0.002, now) {
respond(req, 429, "{\"error\":\"rate\"}".into(), &st);
return;
}
let ch = crypto::rand_hex16();
{
let mut p = lock(&st.pow);
p.retain(|_, (t, _)| now - *t < POW_TTL_MS);
if p.len() >= MAX_MAP {
drop(p);
respond(req, 503, "{\"error\":\"busy\"}".into(), &st);
return;
}
p.insert(ch.clone(), (now, POW_BITS));
}
respond(req, 200, json!({"challenge": ch, "difficulty": POW_BITS}).to_string(), &st);
return;
}
Method::Get if path == "/messages" => {
if !take_bucket(&st.pub_rate, &ip, 30.0, 0.005, now) {
respond(req, 429, "{\"error\":\"rate\"}".into(), &st);
return;
}
// Clients that announce a hash must match; silent (legacy) clients fall through
// and get gated on their next encrypted RPC instead.
let client_hash = header(&req, "X-App-Hash");
if !client_hash.is_empty() && !version_ok(&st, &client_hash) {
respond(req, 409, json!({"error":"version","expect":st.app_hash}).to_string(), &st);
return;
}
let since = query_param(&url, "since").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
respond(req, 200, json!({"msgs": Value::Array(st.chat.since(since)), "deleted": st.chat.deleted_ids(), "updates": st.chat.updates()}).to_string(), &st);
return;
}
Method::Get if path.starts_with("/media/") => {
if !take_bucket(&st.pub_rate, &ip, 30.0, 0.005, now) {
respond(req, 429, "{\"error\":\"rate\"}".into(), &st);
return;
}
match st.chat.get_media_info(&path[7..]) {
Some((mime, name, bytes)) => respond_media(req, &mime, &name, bytes, &st),
None => { log::log("rpc", &format!("media-miss ip={ip} id={}", &path[7..])); respond(req, 404, "{}".into(), &st) },
            }
            return;
        }
        Method::Post if path == "/pow" => {
if !take_bucket(&st.pub_rate, &ip, 30.0, 0.002, now) {
respond(req, 429, "{\"error\":\"rate\"}".into(), &st);
return;
}
let b = match read_limited(&mut req, 4096) {
Ok(b) => b,
Err(ReadErr::TooLarge) => {
respond(req, 413, "{\"error\":\"too large\"}".into(), &st);
return;
}
Err(ReadErr::Invalid) => {
respond(req, 400, "{}".into(), &st);
return;
}
};
let v: Value = serde_json::from_str(&b).unwrap_or(Value::Null);
let ch = v["challenge"].as_str().unwrap_or("");
let Some(nonce_u32) = v["nonce"].as_u64().and_then(|x| u32::try_from(x).ok()) else {
            log::log("pow", &format!("FAIL ip={ip} reason=bad-nonce"));
            respond(req, 403, "{}".into(), &st);
return;
};
let ok = {
let mut p = lock(&st.pow);
p.retain(|_, (t, _)| now - *t < POW_TTL_MS);
match p.remove(ch) {
Some((t, d)) if now - t < POW_TTL_MS => crypto::lz_bits(&crypto::pow_hash(ch, nonce_u32)) >= d,
_ => false,
}
};
if !ok {
        log::log("pow", &format!("FAIL ip={ip} reason=bad-challenge-or-bits"));
        respond(req, 403, "{}".into(), &st);
return;
}
let tok = crypto::rand_hex16();
{
let mut tokens = lock(&st.tokens);
tokens.retain(|_, exp| *exp > now);
if tokens.len() >= MAX_MAP {
drop(tokens);
respond(req, 503, "{\"error\":\"busy\"}".into(), &st);
return;
}
tokens.insert(tok.clone(), now + TOKEN_TTL_MS);
}
respond(req, 200, json!({"token": tok}).to_string(), &st);
return;
}
Method::Post if path == "/attest" => {
if !take_bucket(&st.pub_rate, &ip, 10.0, 0.0005, now) {
respond(req, 429, "{\"error\":\"rate\"}".into(), &st);
return;
}
let b = match read_limited(&mut req, 4096) {
Ok(b) => b,
Err(ReadErr::TooLarge) => {
respond(req, 413, "{\"error\":\"too large\"}".into(), &st);
return;
}
Err(ReadErr::Invalid) => {
respond(req, 400, "{}".into(), &st);
return;
}
};
let v: Value = serde_json::from_str(&b).unwrap_or(Value::Null);
let fp: String = v["fp"]
.as_str()
.unwrap_or("?")
.chars()
.filter(|c| c.is_ascii_hexdigit())
.take(32)
.collect();
let score = v["score"].as_u64().unwrap_or(0).min(10_000);
let hard = v["hard"].as_bool().unwrap_or(false);
let vh = v["v"].as_str().unwrap_or("?");
log::log("attest", &format!("ip={ip} fp={} score={score} hard={hard} v={vh}", if fp.is_empty() { "?" } else { &fp }));
respond(req, 200, "{}".into(), &st);
return;
}
Method::Post if matches!(path.as_str(), "/register" | "/send" | "/upload" | "/delete" | "/edit" | "/bootstrap" | "/auth" | "/rpc") => {}
_ => {
respond(req, 404, "{}".into(), &st);
return;
}
}
let body = match read_limited(&mut req, MAX_BODY_BYTES) {
Ok(b) => b,
Err(ReadErr::TooLarge) => {
respond(req, 413, "{\"error\":\"too large\"}".into(), &st);
return;
}
Err(ReadErr::Invalid) => {
respond(req, 400, "{}".into(), &st);
return;
}
};
let wire: Value = match serde_json::from_str(&body) {
Ok(v) => v,
Err(_) => {
respond(req, 400, "{}".into(), &st);
return;
}
};
let (e, n, c) = (
wire["e"].as_str().unwrap_or(""),
wire["n"].as_str().unwrap_or(""),
wire["c"].as_str().unwrap_or(""),
);
let tok = wire["tok"].as_str().unwrap_or("");
let tok_ok = {
let mut t = lock(&st.tokens);
t.retain(|_, exp| *exp > now);
matches!(t.get(tok), Some(exp) if *exp > now)
};
if !tok_ok {
        if !take_bucket(&st.rate, &ip, 20.0, 0.01, now) {
            respond(req, 429, "{}".into(), &st);
            return;
        }
        log::log("rpc", &format!("bad-token ip={ip} path={path}"));
        respond(req, 403, "{}".into(), &st);
return;
}
if !take_bucket(&st.tok_rate, tok, 20.0, 0.01, now) {
respond(req, 429, "{}".into(), &st);
return;
}
// Fast-reject obvious replays before decrypting, but NEVER insert untrusted nonces into `seen`.
{
let mut seen = lock(&st.seen);
seen.retain(|_, exp| *exp > now);
if seen.contains_key(n) {
drop(seen);
log::log("rpc", &format!("replay ip={ip}"));
respond(req, 403, "{\"error\":\"security\"}".into(), &st);
return;
}
}
let plain = match crypto::open_wire(&st.sk, e, n, c) {
Ok(p) => p,
Err(_) => {
log::log("rpc", &format!("bad-mac ip={ip}"));
respond(req, 403, "{\"error\":\"security\"}".into(), &st);
return;
}
};
let m: Value = match serde_json::from_slice(&plain) {
Ok(v) => v,
Err(_) => {
respond(req, 400, "{}".into(), &st);
return;
}
};
// Enforce encrypted timestamp freshness and bound ciphertext to its target HTTP path.
let ts = m["ts"].as_i64().unwrap_or(0);
if (now - ts).abs() > REPLAY_WINDOW_MS {
log::log("rpc", &format!("stale-ts ip={ip}"));
respond(req, 403, "{\"error\":\"security\"}".into(), &st);
return;
}
if m["path"].as_str().unwrap_or("") != path {
log::log("rpc", &format!("path-mismatch ip={ip}"));
respond(req, 403, "{\"error\":\"security\"}".into(), &st);
return;
}
// Version gate: the client announces its build hash inside the sealed payload.
// Mismatch (or missing = legacy client) -> 409 with the expected hash so the
// client enters its 15s reload loop until the deployed frontend matches.
if !version_ok(&st, m["v"].as_str().unwrap_or("")) {
log::log("rpc", &format!("version-mismatch ip={ip}"));
respond(req, 409, json!({"error":"version","expect":st.app_hash}).to_string(), &st);
return;
}
// Record nonce only AFTER MAC, timestamp, and path checks pass.
{
let mut seen = lock(&st.seen);
seen.retain(|_, exp| *exp > now);
if seen.contains_key(n) {
drop(seen);
log::log("rpc", &format!("replay ip={ip}"));
respond(req, 403, "{\"error\":\"security\"}".into(), &st);
return;
}
if seen.len() >= MAX_SEEN {if let Some(k) = seen.iter().min_by_key(|(_, e)| **e).map(|(k, _)| k.clone()) {seen.remove(&k);}}
seen.insert(n.to_string(), now + SEEN_TTL_MS);
}
let mut reply: Value = match path.as_str() {
"/register" => {
{
let mut rr = lock(&st.reg_rate);
rr.retain(|_, (_, start)| now - *start < REG_WINDOW_MS);
if let Some((cnt, start)) = rr.get(&ip) {
if now - *start < REG_WINDOW_MS && *cnt >= REG_MAX {
drop(rr);
log::log("rpc", &format!("reg-limit ip={ip}"));
respond(req, 429, "{\"error\":\"rate\"}".into(), &st);
return;
}
}
}
let capt_reason = st.captcha.verify_reason(m["cid"].as_str().unwrap_or(""), m["capt"].as_str().unwrap_or(""));
            match &capt_reason { Ok(()) => log::log("captcha", &format!("ok ip={ip} user={}", m["user"].as_str().unwrap_or("?"))), Err(r) => log::log("captcha", &format!("FAIL ip={ip} user={} reason={r}", m["user"].as_str().unwrap_or("?"))) }
            if capt_reason.is_err() {
json!({"ok": false, "error": "captcha"})
} else {
match st.chat.register(m["user"].as_str().unwrap_or(""), m["token"].as_str().unwrap_or("")) {
Ok(()) => {
let mut rr = lock(&st.reg_rate);
rr.retain(|_, (_, start)| now - *start < REG_WINDOW_MS);
if rr.len() < MAX_MAP || rr.contains_key(&ip) {
let en = rr.entry(ip.clone()).or_insert((0, now));
if now - en.1 >= REG_WINDOW_MS {
*en = (0, now);
}
en.0 += 1;
                    }
                    log::log("register", &format!("ok ip={ip} user={}", m["user"].as_str().unwrap_or("?")));
                    json!({"ok": true})
}
Err(e) => { log::log("register", &format!("FAIL ip={ip} user={} reason={e}", m["user"].as_str().unwrap_or("?"))); json!({"ok": false, "error": e}) },
                }
            }
        }
        "/send" => {
let u = m["user"].as_str().unwrap_or("");
if !st.chat.verify(u, m["token"].as_str().unwrap_or("")) {
                log::log("auth", &format!("FAIL ip={ip} path={path} user={u}"));
                json!({"ok": false, "error": "auth"})
} else {
let text = m["text"].as_str().unwrap_or("");
let media = m["media"].as_str().unwrap_or("");
let kind = m["kind"].as_str().unwrap_or("text");
let name = m["name"].as_str().unwrap_or("");
if text.len() > crate::chat::max_text_bytes() {
                    log::log("send", &format!("FAIL ip={ip} user={u} reason=message-too-long"));
                    json!({"ok": false, "error": "message too long"})
} else if !valid_hex_id(media) {
                    log::log("send", &format!("FAIL ip={ip} user={u} reason=bad-media-id"));
                    json!({"ok": false, "error": "bad media id"})
} else if !matches!(kind, "text" | "image" | "voice" | "video" | "file") {
                    log::log("send", &format!("FAIL ip={ip} user={u} reason=bad-kind"));
                    json!({"ok": false, "error": "bad kind"})
} else {
match st.chat.enqueue(u, text, media, kind, name) {
                        Ok(()) => { log::log("send", &format!("ok ip={ip} user={u} kind={kind} bytes={} media={}", text.len(), if media.is_empty() { "-" } else { media })); json!({"ok": true}) },
                        Err(e) => { log::log("send", &format!("FAIL ip={ip} user={u} reason={e}")); json!({"ok": false, "error": e}) },
                    }
}
}
}
"/upload" => {
let u = m["user"].as_str().unwrap_or("");
if !st.chat.verify(u, m["token"].as_str().unwrap_or("")) {
                log::log("auth", &format!("FAIL ip={ip} path={path} user={u}"));
                json!({"ok": false, "error": "auth"})
} else {
let b64 = m["data"].as_str().unwrap_or("");
if b64.len() > (MAX_MEDIA_BYTES * 4 / 3) + 4 {
json!({"ok": false, "error": "too large"})
} else {
match B64.decode(b64) {
Ok(data) if !data.is_empty() && data.len() <= MAX_MEDIA_BYTES => {
let mime = m["mime"].as_str().unwrap_or("application/octet-stream");
let name = m["name"].as_str().unwrap_or("");
let safe_name = crate::chat::sanitize_filename_strict(name);
let nbytes = data.len();
                            let id = st.chat.store_media_with_name(mime, &safe_name, data);
                            log::log("upload", &format!("ok ip={ip} user={u} mime={mime} bytes={} id={id}", nbytes));
                            json!({"ok": true, "media": id, "name": safe_name})
}
Ok(data) if data.len() > MAX_MEDIA_BYTES => json!({"ok": false, "error": "too large"}),
_ => json!({"ok": false, "error": "bad data"}),
}
}
}
}
"/edit" => {
            let u = m["user"].as_str().unwrap_or("");
            if !st.chat.verify(u, m["token"].as_str().unwrap_or("")) {
                log::log("auth", &format!("FAIL ip={ip} path={path} user={u}"));
                json!({"ok": false, "error": "auth"})
            } else {
                let id = m["id"].as_u64().unwrap_or(0);
                let text = m["text"].as_str().unwrap_or("");
                match st.chat.edit(u, id, text) {
                    Ok(()) => { log::log("edit", &format!("ok ip={ip} user={u} id={id} bytes={}", text.len())); json!({"ok": true, "msg": st.chat.get(id)}) }
                    Err(e) => { log::log("edit", &format!("FAIL ip={ip} user={u} id={id} reason={e}")); json!({"ok": false, "error": e}) }
                }
            }
        }
        "/bootstrap" => json!({"core": core_version(), "main": main_hash(), "main_hash": main_hash()}),
        "/auth" => {
            let u = m["user"].as_str().unwrap_or("");
            if st.chat.verify(u, m["token"].as_str().unwrap_or("")) {
                json!({"ok": true})
            } else {
                log::log("auth", &format!("restore-check FAIL ip={ip} user={u}"));
                json!({"ok": false, "error": "auth"})
            }
        }
        "/delete" => {
            let u = m["user"].as_str().unwrap_or("");
            if !st.chat.verify(u, m["token"].as_str().unwrap_or("")) {
                log::log("auth", &format!("FAIL ip={ip} path={path} user={u}"));
                json!({"ok": false, "error": "auth"})
            } else {
                let id = m["id"].as_u64().unwrap_or(0);
                match st.chat.delete(u, id) {
                    Ok(()) => { log::log("delete", &format!("ok ip={ip} user={u} id={id}")); json!({"ok": true}) }
                    Err(e) => { log::log("delete", &format!("FAIL ip={ip} user={u} id={id} reason={e}")); json!({"ok": false, "error": e}) }
                }
            }
        }
        _ => json!({"rid": n, "data": {"i": m["i"], "serverTs": now}}),
};
reply["rid"] = json!(n);
match crypto::seal_reply(&st.sk, e, &serde_json::to_vec(&reply).unwrap_or_default()) {
Ok((n2, c2)) => respond(req, 200, json!({"n": n2, "c": c2}).to_string(), &st),
Err(_) => respond(req, 400, "{}".into(), &st),
}
}

/// Cross-thread reload handoff signal (TUI requests, rpc drains+captures+readies).
pub struct Handoff {
    pub request: AtomicBool,
    pub ready: AtomicBool,
}
impl Handoff {
    pub fn new() -> Self { Self { request: AtomicBool::new(false), ready: AtomicBool::new(false) } }
}
fn capture_package(st: &State) -> Value {
    json!({
        "pow": lock(&st.pow).clone(),
        "tokens": lock(&st.tokens).clone(),
        "seen": lock(&st.seen).clone(),
        "rate": lock(&st.rate).clone(),
        "pub_rate": lock(&st.pub_rate).clone(),
        "capt_rate": lock(&st.capt_rate).clone(),
        "tok_rate": lock(&st.tok_rate).clone(),
        "reg_rate": lock(&st.reg_rate).clone(),
        "captcha": st.captcha.export(),
        "chat": st.chat.export_volatile(),
    })
}
fn restore_map<T: DeserializeOwned>(pkg: &Value, key: &str, m: &Mutex<HashMap<String, T>>) {
    if let Some(v) = pkg.get(key) {
        if let Ok(map) = serde_json::from_value::<HashMap<String, T>>(v.clone()) { *lock(m) = map; }
    }
}
fn restore_package(st: &State, pkg: &Value) {
    restore_map(pkg, "pow", &st.pow);
    restore_map(pkg, "tokens", &st.tokens);
    restore_map(pkg, "seen", &st.seen);
    restore_map(pkg, "rate", &st.rate);
    restore_map(pkg, "pub_rate", &st.pub_rate);
    restore_map(pkg, "capt_rate", &st.capt_rate);
    restore_map(pkg, "tok_rate", &st.tok_rate);
    restore_map(pkg, "reg_rate", &st.reg_rate);
    if let Some(c) = pkg.get("captcha") { st.captcha.import(c); }
    if let Some(c) = pkg.get("chat") { st.chat.import_volatile(c); }
}

#[cfg(test)]
mod tests {
use super::*;
use std::io::Write;
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::PathBuf;
struct TempDir(PathBuf);
impl TempDir {
fn new(label: &str) -> Self {
let p = std::env::temp_dir().join(format!(
"ccenter-rpc-{label}-{}-{}",
std::process::id(),
crypto::rand_hex16()
));
let _ = std::fs::remove_dir_all(&p);
std::fs::create_dir_all(&p).unwrap();
Self(p)
}
}
impl Drop for TempDir {
fn drop(&mut self) {
let _ = std::fs::remove_dir_all(&self.0);
}
}
struct TestServer {
addr: std::net::SocketAddr,
server_pk: box_::PublicKey,
captcha: Arc<Captcha>,
app_hash: String,
shutdown: Arc<AtomicBool>,
        st: Arc<State>,
        _dir: TempDir,
}
impl TestServer {
fn start(label: &str, trust_cf: bool) -> Self {
crypto::init();
let dir = TempDir::new(label);
let (server_pk, server_sk) = box_::gen_keypair();
let chat = Arc::new(Chat::with_dir(dir.0.clone(), false));
let captcha = Arc::new(Captcha::new());
let app_hash = "deadbeefdeadbeef".to_string();
let shutdown = Arc::new(AtomicBool::new(false));
let st = make_state("https://kind-hydra.github.io".into(), server_sk, trust_cf, chat, captcha.clone(), app_hash.clone(), shutdown.clone());
let listener = TcpListener::bind("127.0.0.1:0").unwrap();
let addr = listener.local_addr().unwrap();
let st_keep = st.clone();
        std::thread::spawn(move || {
            let _ = serve_with_state(listener, st, Arc::new(Handoff::new()));
        });
Self { addr, server_pk, captcha, app_hash, shutdown, st: st_keep, _dir: dir }
}
fn raw_req(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String, String) {
let mut stream = TcpStream::connect(self.addr).unwrap();
stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
let mut req = format!(
"{method} {path} HTTP/1.1\r\nHost: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
self.addr,
body.len()
);
for (k, v) in headers {
req.push_str(&format!("{k}: {v}\r\n"));
}
req.push_str("\r\n");
req.push_str(body);
stream.write_all(req.as_bytes()).unwrap();
let mut resp = String::new();
let _ = stream.read_to_string(&mut resp);
let (head, resp_body) = resp.split_once("\r\n\r\n").unwrap_or((&resp, ""));
let head_lc = head.to_ascii_lowercase();
let status = head
.lines()
.next()
.and_then(|l| l.split_whitespace().nth(1))
.and_then(|s| s.parse::<u16>().ok())
.unwrap_or(0);
let decoded = if head_lc.contains("transfer-encoding: chunked") {
let mut out = String::new();
let mut rest = resp_body;
while let Some((sz_line, after)) = rest.split_once("\r\n") {
let sz = usize::from_str_radix(sz_line.split(';').next().unwrap_or("").trim(), 16).unwrap_or(0);
if sz == 0 || after.len() < sz {
break;
}
out.push_str(&after[..sz]);
rest = after[sz..].strip_prefix("\r\n").unwrap_or(&after[sz..]);
}
out
} else {
resp_body.to_string()
};
(status, head_lc, decoded)
}
fn get_pow_token(&self) -> (String, u32, String) {
let (st, _, b) = self.raw_req("GET", "/challenge", &[], "");
assert_eq!(st, 200);
let v: Value = serde_json::from_str(&b).unwrap();
let ch = v["challenge"].as_str().unwrap().to_string();
let diff = v["difficulty"].as_u64().unwrap() as u32;
let mut nonce = 0u32;
loop {
if crypto::lz_bits(&crypto::pow_hash(&ch, nonce)) >= diff {
break;
}
nonce += 1;
}
let (pst, _, pb) = self.raw_req(
"POST",
"/pow",
&[("Content-Type", "application/json")],
&json!({"challenge": ch, "nonce": nonce}).to_string(),
);
assert_eq!(pst, 200);
let tok = serde_json::from_str::<Value>(&pb).unwrap()["token"].as_str().unwrap().to_string();
(ch, nonce, tok)
}
fn seal_wire(&self, path: &str, mut payload: Value, ts: i64, tok: &str) -> (box_::PublicKey, box_::SecretKey, String, String) {
let (cpk, csk) = box_::gen_keypair();
let nonce = box_::gen_nonce();
let n_b64 = B64.encode(nonce.as_ref());
payload["path"] = json!(path);
payload["ts"] = json!(ts);
if payload.get("v").is_none() {
payload["v"] = json!(self.app_hash);
}
let plain = serde_json::to_vec(&payload).unwrap();
let ct = box_::seal(&plain, &nonce, &self.server_pk, &csk);
let body = json!({
"e": B64.encode(cpk.as_ref()),
"n": n_b64,
"c": B64.encode(ct),
"tok": tok,
})
.to_string();
(cpk, csk, n_b64, body)
}
fn open_reply(&self, csk: &box_::SecretKey, body: &str) -> Value {
let v: Value = serde_json::from_str(body).unwrap();
let n = box_::Nonce::from_slice(&B64.decode(v["n"].as_str().unwrap()).unwrap()).unwrap();
let ct = B64.decode(v["c"].as_str().unwrap()).unwrap();
let pt = box_::open(&ct, &n, &self.server_pk, csk).unwrap();
serde_json::from_slice(&pt).unwrap()
}
}
#[test]
fn unit_helpers_ip_query_hex_and_bucket() {
let loop_ip: IpAddr = "127.0.0.1".parse().unwrap();
let ext_ip: IpAddr = "203.0.113.5".parse().unwrap();
// Loopback with trust_cf = false ignores CF-Connecting-IP and uses rightmost X-Forwarded-For
assert_eq!(resolve_ip(Some(loop_ip), false, "1.2.3.4", "9.9.9.9, 8.8.8.8"), "8.8.8.8");
assert_eq!(resolve_ip(Some(loop_ip), false, "1.2.3.4", ""), "127.0.0.1");
// Loopback with trust_cf = true uses CF-Connecting-IP
assert_eq!(resolve_ip(Some(loop_ip), true, "1.2.3.4", "8.8.8.8"), "1.2.3.4");
// Non-loopback peer ignores all forwarded headers
assert_eq!(resolve_ip(Some(ext_ip), true, "1.2.3.4", "8.8.8.8"), "203.0.113.5");
assert_eq!(resolve_ip(None, true, "1.2.3.4", "8.8.8.8"), "unknown");
assert!(valid_hex_id(""));
assert!(valid_hex_id("0123abcdEF"));
assert!(!valid_hex_id("../x"));
assert!(!valid_hex_id(&"a".repeat(65)));
assert_eq!(query_param("/messages?since=42&extra=1", "since"), Some("42"));
assert_eq!(query_param("/messages?foo=1&since=9", "since"), Some("9"));
assert_eq!(query_param("/messages", "since"), None);
let bucket = Mutex::new(HashMap::new());
assert!(take_bucket(&bucket, "ip", 2.0, 0.001, 1000));
assert!(take_bucket(&bucket, "ip", 2.0, 0.001, 1000));
assert!(!take_bucket(&bucket, "ip", 2.0, 0.001, 1000));
// Refill after 1000 ms
assert!(take_bucket(&bucket, "ip", 2.0, 0.001, 2000));
}
#[test]
fn http_public_endpoints_cors_and_headers() {
let srv = TestServer::start("pub", false);
let (st, h, b) = srv.raw_req("GET", "/health", &[], "");
assert_eq!(st, 200);
assert_eq!(b, "{\"ok\":true}");
assert!(h.contains("x-content-type-options: nosniff"));
assert!(h.contains("referrer-policy: no-referrer"));
assert!(h.contains("cache-control: no-store"));
assert!(h.contains("vary: origin"));
let (st, _, b) = srv.raw_req("GET", "/pubkey", &[], "");
assert_eq!(st, 200);
let pub_b64 = serde_json::from_str::<Value>(&b).unwrap()["pub"].as_str().unwrap().to_string();
assert_eq!(pub_b64, B64.encode(srv.server_pk.as_ref()));
let (st, h, _) = srv.raw_req("OPTIONS", "/rpc", &[], "");
assert_eq!(st, 204);
assert!(h.contains("access-control-allow-origin: https://kind-hydra.github.io"));
let (st, _, _) = srv.raw_req("GET", "/nope", &[], "");
assert_eq!(st, 404);
// /captcha burst is 6; 7th request must be rate-limited
for i in 0..6 {
let (st, _, b) = srv.raw_req("GET", "/captcha", &[], "");
assert_eq!(st, 200, "captcha #{i} should succeed");
let v: Value = serde_json::from_str(&b).unwrap();
let png = B64.decode(v["img"].as_str().unwrap()).unwrap();
assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
}
let (st, _, _) = srv.raw_req("GET", "/captcha", &[], "");
assert_eq!(st, 429);
}
#[test]
fn http_origin_and_pow_edge_cases() {
let srv = TestServer::start("pow", false);
// Cross-origin POST rejected
let (st, _, b) = srv.raw_req("POST", "/pow", &[("Origin", "https://evil.example")], "{}");
assert_eq!(st, 403);
assert!(b.contains("origin"));
// Valid challenge solved once, then verify edge cases
let (st, _, b) = srv.raw_req("GET", "/challenge", &[], "");
assert_eq!(st, 200);
let v: Value = serde_json::from_str(&b).unwrap();
let ch = v["challenge"].as_str().unwrap().to_string();
let diff = v["difficulty"].as_u64().unwrap() as u32;
let mut nonce = 0u32;
while crypto::lz_bits(&crypto::pow_hash(&ch, nonce)) < diff {
nonce += 1;
}
// u32 overflow collision attempt rejected
let over_nonce = (1u64 << 32) + nonce as u64;
let (st, _, _) = srv.raw_req(
"POST",
"/pow",
&[("Origin", "https://kind-hydra.github.io")],
&json!({"challenge": ch, "nonce": over_nonce}).to_string(),
);
assert_eq!(st, 403);
// Valid nonce succeeds
let (st, _, b) = srv.raw_req(
"POST",
"/pow",
&[("Origin", "https://kind-hydra.github.io")],
&json!({"challenge": ch, "nonce": nonce}).to_string(),
);
assert_eq!(st, 200);
assert!(serde_json::from_str::<Value>(&b).unwrap()["token"].is_string());
// Reusing same challenge fails
let (st, _, _) = srv.raw_req("POST", "/pow", &[], &json!({"challenge": ch, "nonce": nonce}).to_string());
assert_eq!(st, 403);
}
#[test]
fn http_encrypted_rpc_replay_mac_ts_and_path() {
let srv = TestServer::start("rpc", false);
let (_, _, tok) = srv.get_pow_token();
// Bad JSON and missing token
let (st, _, _) = srv.raw_req("POST", "/rpc", &[], "not-json");
assert_eq!(st, 400);
let (st, _, _) = srv.raw_req("POST", "/rpc", &[], &json!({"tok": "bad"}).to_string());
assert_eq!(st, 403);
// Build valid wire request
let (cpk, csk, n_b64, body) = srv.seal_wire("/rpc", json!({"i": 7}), now_ms(), &tok);
// Send a BAD MAC carrying the same nonce first — must NOT poison `seen`
let bad_body = json!({"e": B64.encode(cpk.as_ref()), "n": n_b64, "c": B64.encode(b"junkjunkjunkjunkjunk"), "tok": tok}).to_string();
let (st, _, b) = srv.raw_req("POST", "/rpc", &[], &bad_body);
assert_eq!(st, 403);
assert!(b.contains("security"));
// Now the legitimate packet with the same nonce must still succeed!
let (st, _, rb) = srv.raw_req("POST", "/rpc", &[], &body);
assert_eq!(st, 200);
let reply = srv.open_reply(&csk, &rb);
assert_eq!(reply["rid"], n_b64);
assert_eq!(reply["data"]["i"], 7);
// Replaying the legitimate packet must fail
let (st, _, rb) = srv.raw_req("POST", "/rpc", &[], &body);
assert_eq!(st, 403);
assert!(rb.contains("security"));
// Stale past and future timestamps rejected
let (_, _, _, old_body) = srv.seal_wire("/rpc", json!({"i": 1}), now_ms() - 200_000, &tok);
assert_eq!(srv.raw_req("POST", "/rpc", &[], &old_body).0, 403);
let (_, _, _, fut_body) = srv.seal_wire("/rpc", json!({"i": 1}), now_ms() + 200_000, &tok);
assert_eq!(srv.raw_req("POST", "/rpc", &[], &fut_body).0, 403);
// Path mismatch rejected
let (_, _, _, mm_body) = srv.seal_wire("/send", json!({"i": 1}), now_ms(), &tok);
assert_eq!(srv.raw_req("POST", "/rpc", &[], &mm_body).0, 403);
// Oversized /attest rejected with 413; valid /attest succeeds
let (st, _, _) = srv.raw_req("POST", "/attest", &[], &"x".repeat(5000));
assert_eq!(st, 413);
let (st, _, b) = srv.raw_req(
"POST",
"/attest",
&[],
&json!({"fp": "deadbeef!@#", "score": 1, "hard": false}).to_string(),
);
assert_eq!(st, 200);
assert_eq!(b, "{}");
}
#[test]
fn http_version_handshake_and_shutdown_headers() {
let srv = TestServer::start("ver", false);
// Public /version endpoint + exposed headers
let (st, h, b) = srv.raw_req("GET", "/version", &[], "");
assert_eq!(st, 200);
let v: Value = serde_json::from_str(&b).unwrap();
assert_eq!(v["hash"].as_str().unwrap(), srv.app_hash);
assert_eq!(v["shutdown"], false);
assert!(h.contains("x-app-hash: deadbeefdeadbeef"));
assert!(h.contains("access-control-expose-headers: x-app-hash, x-server-shutdown"));
let (_, oh, _) = srv.raw_req("OPTIONS", "/rpc", &[], "");
assert!(oh.contains("access-control-allow-headers: content-type, x-app-hash"));
assert!(oh.contains("access-control-max-age: 600"));
let (_, _, tok) = srv.get_pow_token();
// Stale announced hash -> 409 with the expected hash
let (_, csk, _, stale_body) = srv.seal_wire("/rpc", json!({"i": 1, "v": "0000000000000000"}), now_ms(), &tok);
let (st, _, rb) = srv.raw_req("POST", "/rpc", &[], &stale_body);
assert_eq!(st, 409);
let e: Value = serde_json::from_str(&rb).unwrap();
assert_eq!(e["error"], "version");
assert_eq!(e["expect"].as_str().unwrap(), srv.app_hash);
let _ = csk;
// Missing v (legacy client) -> 409 as well
let (cpk, csk) = box_::gen_keypair();
let nonce = box_::gen_nonce();
let n_b64 = B64.encode(nonce.as_ref());
let plain = serde_json::to_vec(&json!({"path": "/rpc", "ts": now_ms(), "i": 1})).unwrap();
let ct = box_::seal(&plain, &nonce, &srv.server_pk, &csk);
let no_v_body = json!({"e": B64.encode(cpk.as_ref()), "n": n_b64, "c": B64.encode(ct), "tok": tok}).to_string();
assert_eq!(srv.raw_req("POST", "/rpc", &[], &no_v_body).0, 409);
// Matching hash succeeds
let (_, csk2, _, ok_body) = srv.seal_wire("/rpc", json!({"i": 2}), now_ms(), &tok);
let (st, _, rb) = srv.raw_req("POST", "/rpc", &[], &ok_body);
assert_eq!(st, 200);
assert_eq!(srv.open_reply(&csk2, &rb)["data"]["i"], 2);
// /messages header gate: mismatch 409, match 200, absent (legacy) 200
assert_eq!(srv.raw_req("GET", "/messages?since=0", &[("X-App-Hash", "0000000000000000")], "").0, 409);
assert_eq!(srv.raw_req("GET", "/messages?since=0", &[("X-App-Hash", srv.app_hash.as_str())], "").0, 200);
assert_eq!(srv.raw_req("GET", "/messages?since=0", &[], "").0, 200);
// Shutdown: normal paths 503 + header; /health and /version stay answerable
srv.shutdown.store(true, SeqCst);
let (st, h, _) = srv.raw_req("GET", "/messages?since=0", &[], "");
assert_eq!(st, 503);
assert!(h.contains("x-server-shutdown: 1"));
let (st, h, b) = srv.raw_req("GET", "/version", &[], "");
assert_eq!(st, 200);
assert!(h.contains("x-server-shutdown: 1"));
assert_eq!(serde_json::from_str::<Value>(&b).unwrap()["shutdown"], true);
let (st, h, _) = srv.raw_req("GET", "/health", &[], "");
assert_eq!(st, 200);
assert!(h.contains("x-server-shutdown: 1"));
assert_eq!(srv.raw_req("POST", "/rpc", &[], &ok_body).0, 503);
}
#[test]
fn http_register_send_upload_media_and_reg_rate_limit() {
let srv = TestServer::start("flow", false);
let (_, _, tok) = srv.get_pow_token();
let user_tok = "f".repeat(64);
let reg = |user: &str, utok: &str, cid: &str, capt: &str, ip: &str| -> Value {
let (_, csk, _, body) = srv.seal_wire(
"/register",
json!({"user": user, "token": utok, "cid": cid, "capt": capt}),
now_ms(),
&tok,
);
let (st, _, rb) = srv.raw_req("POST", "/register", &[("X-Forwarded-For", ip)], &body);
assert_eq!(st, 200);
srv.open_reply(&csk, &rb)
};
// Wrong captcha fails
let r = reg("alice", &user_tok, "bad-cid", "WRONG", "10.0.0.1");
assert_eq!(r["ok"], false);
assert_eq!(r["error"], "captcha");
// Weak token fails even with valid captcha
let (cid, _) = srv.captcha.issue().unwrap();
let ans = srv.captcha.answer_for(&cid).unwrap();
let r = reg("alice", "weak", &cid, &ans, "10.0.0.1");
assert_eq!(r["ok"], false);
assert_eq!(r["error"], "bad token");
// Valid registration succeeds
let (cid, _) = srv.captcha.issue().unwrap();
let ans = srv.captcha.answer_for(&cid).unwrap();
let r = reg("alice", &user_tok, &cid, &ans, "10.0.0.1");
assert_eq!(r["ok"], true);
// /send validations
let send = |payload: Value| -> Value {
let (_, csk, _, body) = srv.seal_wire("/send", payload, now_ms(), &tok);
let (st, _, rb) = srv.raw_req("POST", "/send", &[], &body);
assert_eq!(st, 200);
srv.open_reply(&csk, &rb)
};
assert_eq!(send(json!({"user": "alice", "token": "e".repeat(64), "text": "hi"}))["error"], "auth");
assert_eq!(send(json!({"user": "alice", "token": user_tok, "text": "x".repeat(crate::chat::max_text_bytes() + 1)}))["error"], "message too long");
assert_eq!(send(json!({"user": "alice", "token": user_tok, "text": "", "media": "../bad"}))["error"], "bad media id");
assert_eq!(send(json!({"user": "alice", "token": user_tok, "text": "hi", "kind": "html"}))["error"], "bad kind");
assert_eq!(send(json!({"user": "alice", "token": user_tok, "text": "hello room", "media": "", "kind": "text"}))["ok"], true);
let (st, _, mb) = srv.raw_req("GET", "/messages?since=0&ignored=yes", &[], "");
assert_eq!(st, 200);
let mv: Value = serde_json::from_str(&mb).unwrap();
        let msgs = mv["msgs"].as_array().unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["text"], "hello room");
// /upload MIME downgrade + sanitized filename + headers + traversal rejection
let (_, csk, _, ubody) = srv.seal_wire(
"/upload",
json!({"user": "alice", "token": user_tok, "mime": "text/html", "name": "../../notes\"\r\n.txt", "data": B64.encode(b"<b>hi</b>")}),
now_ms(),
&tok,
);
let (st, _, urb) = srv.raw_req("POST", "/upload", &[], &ubody);
assert_eq!(st, 200);
let ur = srv.open_reply(&csk, &urb);
assert_eq!(ur["ok"], true);
assert_eq!(ur["name"], "notes.txt");
let mid = ur["media"].as_str().unwrap();
let (st, h, mdata) = srv.raw_req("GET", &format!("/media/{mid}"), &[], "");
assert_eq!(st, 200);
assert_eq!(mdata, "<b>hi</b>");
assert!(h.contains("content-type: application/octet-stream"));
assert!(h.contains("content-disposition: attachment; filename=\"notes.txt\""));
assert!(h.contains("x-content-type-options: nosniff"));
assert_eq!(srv.raw_req("GET", "/media/../chat_state.zst", &[], "").0, 404);
// /upload arbitrary unknown extension (.exe / empty MIME)
let (_, csk, _, ebody) = srv.seal_wire(
"/upload",
json!({"user": "alice", "token": user_tok, "mime": "", "name": "setup.exe", "data": B64.encode(b"MZ1234")}),
now_ms(),
&tok,
);
let (st, _, erb) = srv.raw_req("POST", "/upload", &[], &ebody);
assert_eq!(st, 200);
let er = srv.open_reply(&csk, &erb);
assert_eq!(er["ok"], true);
assert_eq!(er["name"], "setup.exe");
let eid = er["media"].as_str().unwrap();
let (st, eh, edata) = srv.raw_req("GET", &format!("/media/{eid}"), &[], "");
assert_eq!(st, 200);
assert_eq!(edata, "MZ1234");
assert!(eh.contains("content-type: application/octet-stream"));
assert!(eh.contains("content-disposition: attachment; filename=\"setup.exe\""));
// /register rate limit: 4 more allowed from 10.0.0.1 (total 5), 6th hits 429 even if CF-Connecting-IP spoofed!
for i in 1..5 {
let (cid, _) = srv.captcha.issue().unwrap();
let ans = srv.captcha.answer_for(&cid).unwrap();
let r = reg(&format!("user{i}"), &user_tok, &cid, &ans, "10.0.0.1");
assert_eq!(r["ok"], true);
}
let (cid, _) = srv.captcha.issue().unwrap();
let ans = srv.captcha.answer_for(&cid).unwrap();
let (_, csk, _, body) = srv.seal_wire(
"/register",
json!({"user": "blocked", "token": user_tok, "cid": cid, "capt": ans}),
now_ms(),
&tok,
);
let (st, _, rb) = srv.raw_req(
"POST",
"/register",
&[("CF-Connecting-IP", "99.99.99.99"), ("X-Forwarded-For", "10.0.0.1")],
&body,
);
assert_eq!(st, 429);
assert!(rb.contains("rate"));
let _ = csk;
}

    #[test]
    fn http_blocks_tor_exit_nodes_only() {
        let srv = TestServer::start("tor", false);
        let tor_ip = "203.0.113.66";
        srv.st.tor_exits.lock().unwrap().insert(tor_ip.parse().unwrap());
        let (st, _, b) = srv.raw_req("GET", "/health", &[("X-Forwarded-For", tor_ip)], "");
        assert_eq!(st, 403);
        assert!(b.contains("tor"));
        assert_eq!(srv.raw_req("OPTIONS", "/rpc", &[("X-Forwarded-For", tor_ip)], "").0, 403);
        let (st, _, _) = srv.raw_req("GET", "/health", &[("X-Forwarded-For", "198.51.100.7")], "");
        assert_eq!(st, 200);
        srv.st.tor_exits.lock().unwrap().clear();
        assert_eq!(srv.raw_req("GET", "/health", &[("X-Forwarded-For", tor_ip)], "").0, 200);
    }

    #[test]
    fn http_delete_and_messages_shape() {
        let srv = TestServer::start("del", false);
        let (_, _, tok) = srv.get_pow_token();
        let utok = "a".repeat(64);
        let (cid, _) = srv.captcha.issue().unwrap();
        let ans = srv.captcha.answer_for(&cid).unwrap();
        let (_, csk, _, body) = srv.seal_wire("/register", json!({"user":"alice","token":utok,"cid":cid,"capt":ans}), now_ms(), &tok);
        assert_eq!(srv.raw_req("POST", "/register", &[], &body).0, 200);
        let _ = csk;
        let (_, csk, _, body) = srv.seal_wire("/send", json!({"user":"alice","token":utok,"text":"hi","media":"","kind":"text"}), now_ms(), &tok);
        let (st, _, rb) = srv.raw_req("POST", "/send", &[], &body);
        assert_eq!(st, 200);
        assert_eq!(srv.open_reply(&csk, &rb)["ok"], true);
        let (_, _, mb) = srv.raw_req("GET", "/messages?since=0", &[], "");
        let mv: Value = serde_json::from_str(&mb).unwrap();
        let id = mv["msgs"][0]["id"].as_u64().unwrap();
        assert!(mv["deleted"].as_array().unwrap().is_empty());
        let (_, csk, _, body) = srv.seal_wire("/delete", json!({"user":"alice","token":utok,"id":id}), now_ms(), &tok);
        let (st, _, rb) = srv.raw_req("POST", "/delete", &[], &body);
        assert_eq!(st, 200);
        assert_eq!(srv.open_reply(&csk, &rb)["ok"], true);
        let (_, _, mb) = srv.raw_req("GET", "/messages?since=0", &[], "");
        let mv: Value = serde_json::from_str(&mb).unwrap();
        assert!(mv["msgs"].as_array().unwrap().is_empty());
        assert!(mv["deleted"].as_array().unwrap().iter().any(|x| x.as_u64() == Some(id)));
    }

    #[test]
    fn memory_package_round_trip_preserves_volatile_state() {
        crypto::init();
        let td = TempDir::new("mem");
        let mk = || make_state("https://x.github.io".into(), box_::gen_keypair().1, false,
            Arc::new(Chat::with_dir(td.0.clone(), false)), Arc::new(Captcha::new()),
            "abcdabcdabcdabcd".into(), Arc::new(AtomicBool::new(false)));
        let st = mk();
        lock(&st.tokens).insert("tok123".into(), now_ms() + 900_000);
        lock(&st.seen).insert("nonce1".into(), now_ms() + 260_000);
        let pkg = capture_package(&st);
        let st2 = mk();
        restore_package(&st2, &pkg);
        assert!(lock(&st2.tokens).contains_key("tok123"));
        assert!(lock(&st2.seen).contains_key("nonce1"));
        let scrubbed = crate::memory::sanitize(pkg, &["tokens".into()]);
        let st3 = mk();
        restore_package(&st3, &scrubbed);
        assert!(!lock(&st3.tokens).contains_key("tok123"));
        assert!(lock(&st3.seen).contains_key("nonce1"));
    }

    #[test]
    fn http_bootstrap_and_main_endpoint() {
        let srv = TestServer::start("boot", false);
        let (_, _, tok) = srv.get_pow_token();
        let (_, csk, _, body) = srv.seal_wire("/bootstrap", json!({}), now_ms(), &tok);
        let (st, _, rb) = srv.raw_req("POST", "/bootstrap", &[], &body);
        assert_eq!(st, 200);
        let r = srv.open_reply(&csk, &rb);
        assert!(r.get("core").is_some());
        assert_eq!(r["main"], r["main_hash"]);
        let (st, h, _) = srv.raw_req("GET", "/main.js", &[], "");
        assert!(st == 200 || st == 404);
        if st == 200 { assert!(h.contains("application/javascript")); }
    }

    #[test]
    fn sha256_hex_matches_known_vector() {
        crate::crypto::init();
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_hex(b"").len(), 64);
    }

    #[test]
    fn http_auth_endpoint_verifies_token() {
        let srv = TestServer::start("auth", false);
        let (_, _, tok) = srv.get_pow_token();
        let utok = "c".repeat(64);
        let (cid, _) = srv.captcha.issue().unwrap();
        let ans = srv.captcha.answer_for(&cid).unwrap();
        let (_, csk, _, body) = srv.seal_wire("/register", json!({"user":"alice","token":utok,"cid":cid,"capt":ans}), now_ms(), &tok);
        assert_eq!(srv.raw_req("POST", "/register", &[], &body).0, 200);
        let _ = csk;
        let (_, csk, _, body) = srv.seal_wire("/auth", json!({"user":"alice","token":utok}), now_ms(), &tok);
        let (st, _, rb) = srv.raw_req("POST", "/auth", &[], &body);
        assert_eq!(st, 200);
        assert_eq!(srv.open_reply(&csk, &rb)["ok"], true);
        let (_, csk, _, body) = srv.seal_wire("/auth", json!({"user":"alice","token":"d".repeat(64)}), now_ms(), &tok);
        let (st, _, rb) = srv.raw_req("POST", "/auth", &[], &body);
        assert_eq!(st, 200);
        assert_eq!(srv.open_reply(&csk, &rb)["ok"], false);
    }
}

#[cfg(test)]
mod fixes_tests {
    use super::*;
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    fn mkst(app: &str) -> Arc<State> {
        make_state("https://x.github.io".into(), box_::gen_keypair().1, false,
            Arc::new(Chat::new()), Arc::new(Captcha::new()), app.into(),
            Arc::new(AtomicBool::new(false)))
    }
    #[test] fn version_ok_accepts_app_and_core() {
        let st = mkst("aaaaaaaaaaaaaaaa");
        *lock(&st.core_hash) = "cccccccccccccccc".into();
        assert!(version_ok(&st, "aaaaaaaaaaaaaaaa"));
        assert!(version_ok(&st, "cccccccccccccccc"));
        assert!(!version_ok(&st, "bbbbbbbbbbbbbbbb"));
        assert!(!version_ok(&st, ""));
    }
    #[test] fn version_ok_empty_core_rejects_other() {
        let st = mkst("aaaaaaaaaaaaaaaa");
        *lock(&st.core_hash) = "".into();
        assert!(version_ok(&st, "aaaaaaaaaaaaaaaa"));
        assert!(!version_ok(&st, "cccccccccccccccc"));
    }
    #[test] fn bucket_evicts_oldest_instead_of_lockout() {
        let m = Mutex::new(HashMap::new()); let now = 1_000_000i64;
        for i in 0..MAX_MAP { assert!(take_bucket(&m, &format!("k{i}"), 2.0, 0.001, now)); }
        assert!(take_bucket(&m, "newcomer", 2.0, 0.001, now), "must not fail closed at MAX_MAP");
        assert!(take_bucket(&m, "newcomer", 2.0, 0.001, now));
        assert!(!take_bucket(&m, "newcomer", 2.0, 0.001, now));
        assert!(take_bucket(&m, "newcomer", 2.0, 0.001, now + RATE_STALE_MS + 1));
    }
    #[test] fn bucket_burst_refill_regress() {
        let m = Mutex::new(HashMap::new());
        assert!(take_bucket(&m, "a", 2.0, 0.001, 1000));
        assert!(take_bucket(&m, "a", 2.0, 0.001, 1000));
        assert!(!take_bucket(&m, "a", 2.0, 0.001, 1000));
        assert!(take_bucket(&m, "a", 2.0, 0.001, 2000));
    }
    #[test] fn hdr_safe_never_panics_and_strips_controls() {
        let h = hdr_safe(b"X-T", b"ok\r\nEvil: 1\x00\x7f");
        let s = format!("{h}");
        let line = s.trim_end_matches(['\r', '\n']);
        assert!(!line.contains('\r') && !line.contains('\n'), "CRLF must be stripped: {line:?}");
        assert!(line.contains("okEvil: 1"), "controls stripped, text preserved: {line:?}");
        assert!(format!("{}", hdr_safe(b"X-T", b"plain")).contains("plain"));
    }
    fn raw(addr: &str, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String, String) {
        let mut s = TcpStream::connect(addr).unwrap();
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
        for (k, v) in headers { req += &format!("{k}: {v}\r\n"); }
        req += "\r\n"; req += body;
        s.write_all(req.as_bytes()).unwrap();
        let mut buf = Vec::new(); s.read_to_end(&mut buf).unwrap();
        let txt = String::from_utf8_lossy(&buf).into_owned();
        let (head, body) = txt.split_once("\r\n\r\n").unwrap_or((txt.as_str(), ""));
        let status: u16 = head.lines().next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, head.to_lowercase(), body.to_string())
    }
    fn pow_tok(addr: &str) -> String {
        let (_, _, b) = raw(addr, "GET", "/challenge", &[], "");
        let v: Value = serde_json::from_str(&b).unwrap();
        let ch = v["challenge"].as_str().unwrap().to_string();
        let diff = v["difficulty"].as_u64().unwrap() as u32;
        let mut nonce = 0u32;
        while crypto::lz_bits(&crypto::pow_hash(&ch, nonce)) < diff { nonce += 1; }
        let (st, _, b) = raw(addr, "POST", "/pow", &[("Content-Type", "application/json")],
            &json!({"challenge": ch, "nonce": nonce}).to_string());
        assert_eq!(st, 200);
        serde_json::from_str::<Value>(&b).unwrap()["token"].as_str().unwrap().to_string()
    }
    fn spawn(st: Arc<State>) -> String {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let a = l.local_addr().unwrap().to_string();
        let h = Arc::new(Handoff::new());
        std::thread::spawn(move || { let _ = serve_with_state(l, st, h); });
        std::thread::sleep(Duration::from_millis(80)); a
    }
    fn seal(server_pk: &box_::PublicKey, path: &str, v: &str, tok: &str) -> (box_::SecretKey, String) {
        let (cpk, csk) = box_::gen_keypair();
        let n = box_::gen_nonce(); let nb = B64.encode(n.as_ref());
        let plain = json!({"path": path, "v": v, "i": 7, "ts": now_ms(), "rid": nb}).to_string();
        let ct = box_::seal(plain.as_bytes(), &n, server_pk, &csk);
        (csk, json!({"e": B64.encode(cpk.as_ref()), "n": nb, "c": B64.encode(ct), "tok": tok}).to_string())
    }
    #[test] fn http_sealed_gate_accepts_core_version_and_rejects_other() {
        let st = mkst("deadbeefdeadbeef");
        *lock(&st.core_hash) = "cafebabecafebabe".into();
        let pk = st.sk.public_key();
        let addr = spawn(st);
        let tok = pow_tok(&addr);
        let (csk, body) = seal(&pk, "/rpc", "cafebabecafebabe", &tok);
        let (status, _, b) = raw(&addr, "POST", "/rpc", &[("Content-Type", "application/json")], &body);
        assert_eq!(status, 200, "core version must pass sealed gate: {b}");
        let r: Value = serde_json::from_str(&b).unwrap();
        let rn = box_::Nonce::from_slice(&B64.decode(r["n"].as_str().unwrap()).unwrap()).unwrap();
        let pt = box_::open(&B64.decode(r["c"].as_str().unwrap()).unwrap(), &rn, &pk, &csk).unwrap();
        let rv: Value = serde_json::from_slice(&pt).unwrap();
        assert_eq!(rv["data"]["i"], 7);
        let (_, body2) = seal(&pk, "/rpc", "0000000000000000", &tok);
        let (st2, _, b2) = raw(&addr, "POST", "/rpc", &[("Content-Type", "application/json")], &body2);
        assert_eq!(st2, 409);
        assert!(b2.contains("deadbeefdeadbeef"));
    }
    #[test] fn http_messages_header_gate_accepts_core_and_app_and_absent() {
        let st = mkst("deadbeefdeadbeef");
        *lock(&st.core_hash) = "cafebabecafebabe".into();
        let addr = spawn(st);
        assert_eq!(raw(&addr, "GET", "/messages?since=0", &[("X-App-Hash", "cafebabecafebabe")], "").0, 200);
        assert_eq!(raw(&addr, "GET", "/messages?since=0", &[("X-App-Hash", "deadbeefdeadbeef")], "").0, 200);
        assert_eq!(raw(&addr, "GET", "/messages?since=0", &[("X-App-Hash", "ffffffffffffffff")], "").0, 409);
        assert_eq!(raw(&addr, "GET", "/messages?since=0", &[], "").0, 200);
    }
}
