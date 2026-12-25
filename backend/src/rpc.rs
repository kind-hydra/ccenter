use crate::{captcha::Captcha, users::Users, config, crypto};
use anyhow::Result;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use sodiumoxide::crypto::box_;
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::net::IpAddr;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use crate::http::{Header, Method, Request, Response};
const MAX_WORKERS: usize = 32; const MAX_QUEUE: usize = 128;
const MAX_MAP: usize = 10_000; const MAX_SEEN: usize = 20_000;
const POW_BITS: u32 = 16; const POW_TTL_MS: i64 = 120_000; const TOKEN_TTL_MS: i64 = 900_000;
const REPLAY_WINDOW_MS: i64 = 120_000; const SEEN_TTL_MS: i64 = 260_000; const RATE_STALE_MS: i64 = 600_000;
const REG_MAX: u32 = 5; const REG_WINDOW_MS: i64 = 600_000; const MAX_BODY_BYTES: u64 = 64 * 1024;
const FP_TTL_MS: i64 = 86_400_000; const DRIFT_WINDOW_MS: i64 = 900_000; const DRIFT_LIMIT: u32 = 2;
pub struct State {
    sk: box_::SecretKey, origin: String, trust_cf: bool, app_hash: String, core_hash: Mutex<String>,
    seen: Mutex<HashMap<String, i64>>, pow: Mutex<HashMap<String, (i64, u32)>>, tokens: Mutex<HashMap<String, i64>>,
    rate: Mutex<HashMap<String, (f64, i64)>>, pub_rate: Mutex<HashMap<String, (f64, i64)>>,
    tok_rate: Mutex<HashMap<String, (f64, i64)>>, capt_rate: Mutex<HashMap<String, (f64, i64)>>,
    reg_rate: Mutex<HashMap<String, (u32, i64)>>, pow_ok: Mutex<HashMap<String, i64>>, attested: Mutex<HashMap<String, i64>>, attest_nonces: Mutex<HashMap<String, (String, i64)>>, baseline: Mutex<HashMap<String, String>>, drift_streak: Mutex<HashMap<String, (u32, i64)>>, fp_users: Mutex<HashMap<String, Vec<(String, i64)>>>, captcha: Arc<Captcha>, users: Arc<Users>,
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64 }
fn make_state(origin: String, sk: box_::SecretKey, trust_cf: bool, users: Arc<Users>, captcha: Arc<Captcha>, app_hash: String) -> Arc<State> {
    Arc::new(State { sk, origin, trust_cf, app_hash, core_hash: Mutex::new(core_version()),
        seen: Mutex::new(HashMap::new()), pow: Mutex::new(HashMap::new()), tokens: Mutex::new(HashMap::new()),
        rate: Mutex::new(HashMap::new()), pub_rate: Mutex::new(HashMap::new()), tok_rate: Mutex::new(HashMap::new()),
        capt_rate: Mutex::new(HashMap::new()), reg_rate: Mutex::new(HashMap::new()), pow_ok: Mutex::new(HashMap::new()), attested: Mutex::new(HashMap::new()), attest_nonces: Mutex::new(HashMap::new()), baseline: Mutex::new(HashMap::new()), drift_streak: Mutex::new(HashMap::new()), fp_users: Mutex::new(HashMap::new()), captcha, users })
}
fn hdr_safe(k: &[u8], v: &[u8]) -> Header {
    let clean: Vec<u8> = v.iter().copied().filter(|b| *b >= 0x20 && *b != 0x7f).collect();
    Header::from_bytes(k, clean).unwrap_or_else(|_| Header::from_bytes(b"X-Header-Sanitized", b"1").unwrap())
}
fn cors(o: &str) -> Vec<Header> { vec![
    hdr_safe(b"Access-Control-Allow-Origin", o.as_bytes()),
    hdr_safe(b"Access-Control-Allow-Methods", b"GET, POST, OPTIONS"),
    hdr_safe(b"Access-Control-Allow-Headers", b"Content-Type, X-App-Hash"),
    hdr_safe(b"Access-Control-Expose-Headers", b"X-App-Hash"),
    hdr_safe(b"Vary", b"Origin")] }
fn respond(req: Request, code: u16, body: String, st: &State) {
    let mut r = Response::from_string(body).with_status_code(code)
        .with_header(hdr_safe(b"Content-Type", b"application/json"))
        .with_header(hdr_safe(b"X-App-Hash", st.app_hash.as_bytes()))
        .with_header(hdr_safe(b"X-Content-Type-Options", b"nosniff"))
        .with_header(hdr_safe(b"Referrer-Policy", b"no-referrer"))
        .with_header(hdr_safe(b"Cache-Control", b"no-store"))
.with_header(hdr_safe(b"Connection", b"close"));
    for h in cors(&st.origin) { r = r.with_header(h); }
    let _ = req.respond(r);
}
fn read_limited(req: &mut Request, max: u64) -> Result<Vec<u8>> {
    if let Some(cl) = header_val(req, "Content-Length") { if cl.parse::<u64>().unwrap_or(0) > max { anyhow::bail!("body too large"); } }
let mut b = Vec::new(); req.as_reader().take(max + 1).read_to_end(&mut b)?;
    anyhow::ensure!(b.len() as u64 <= max, "body too large"); Ok(b)
}
fn header_val(req: &Request, name: &str) -> Option<String> {
    req.headers().iter().find(|h| h.field.as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
}
fn resolve_ip(peer: Option<IpAddr>, trust_cf: bool, cf: &str, xff: &str) -> String {
    if trust_cf && !cf.is_empty() { return cf.to_string(); }
    if let Some(p) = peer {
        if p.is_loopback() { if let Some(last) = xff.rsplit(',').next() { let t = last.trim(); if !t.is_empty() { return t.to_string(); } } }
        return p.to_string();
    }
    "0.0.0.0".into()
}
fn client_ip(req: &Request, trust_cf: bool) -> String {
    resolve_ip(req.remote_addr().map(|s| s.ip()), trust_cf,
        &header_val(req, "CF-Connecting-IP").unwrap_or_default(), &header_val(req, "X-Forwarded-For").unwrap_or_default())
}
fn take_bucket(m: &Mutex<HashMap<String, (f64, i64)>>, key: &str, burst: f64, per_ms: f64, now: i64) -> bool {
    let mut g = lock(m);
    static SWEEP: AtomicI64 = AtomicI64::new(0);
if now - SWEEP.load(SeqCst) > 5000 { SWEEP.store(now, SeqCst); g.retain(|_, (_, ts)| now - *ts < RATE_STALE_MS); }
    if g.len() >= MAX_MAP { let mut v: Vec<(String,i64)> = g.iter().map(|(k,(_,ts))|(k.clone(),*ts)).collect();
v.sort_unstable_by_key(|(_,ts)|*ts); for (k,_) in v.iter().take(MAX_MAP/10) { g.remove(k); } }
    let e = g.entry(key.to_string()).or_insert((burst, now));
    let (t, last) = e;
    *t = (*t + (now - *last).max(0) as f64 * per_ms).min(burst); *last = now;
    if *t >= 1.0 { *t -= 1.0; true } else { false }
}
fn version_ok(st: &State, v: &str) -> bool { if v == st.app_hash { return true; } let cv = lock(&st.core_hash); !cv.is_empty() && v == *cv }
fn core_version() -> String {
if let Ok(v) = std::env::var("CCENTER_CORE_VERSION") { if !v.is_empty() { return v; } }
static C: Mutex<Option<(SystemTime, String)>> = Mutex::new(None);
let mt = std::fs::metadata(config::state_path("core.version")).and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH);
let mut g = lock(&C);
if let Some((cmt, v)) = g.as_ref() { if *cmt == mt { return v.clone(); } }
let v = std::fs::read_to_string(config::state_path("core.version")).map(|s| s.trim().to_string()).unwrap_or_default();
*g = Some((mt, v.clone())); v
}
fn sha256_hex(b: &[u8]) -> String { sodiumoxide::crypto::hash::sha256::hash(b).as_ref().iter().map(|x| format!("{x:02x}")).collect() }
fn main_cached() -> (Vec<u8>, String) {
static C: Mutex<Option<(SystemTime, u64, Vec<u8>, String)>> = Mutex::new(None);
let (mt, len) = match std::fs::metadata(config::state_path("main.js")) { Ok(m) => (m.modified().unwrap_or(UNIX_EPOCH), m.len()), Err(_) => (UNIX_EPOCH, 0) };
let mut g = lock(&C);
if let Some((cmt, clen, b, h)) = g.as_ref() { if *cmt == mt && *clen == len { return (b.clone(), h.clone()); } }
match std::fs::read(config::state_path("main.js")) { Ok(b) => { let h = sha256_hex(&b); *g = Some((mt, len, b.clone(), h.clone())); (b, h) } Err(_) => (Vec::new(), String::new()) }
}
fn main_hash() -> String { main_cached().1 }
fn main_signature() -> String {
    let signature = std::fs::read_to_string(config::state_path("main.sig"))
        .unwrap_or_default().trim().to_string();
    if B64.decode(&signature).map(|s| s.len() == 64).unwrap_or(false) { signature } else { String::new() }
}
fn hexdec(s:&str)->Option<Vec<u8>>{ if s.len()%2!=0{return None;} (0..s.len()).step_by(2).map(|i|u8::from_str_radix(&s[i..i+2],16).ok()).collect() }
fn decode_payload(v:&Value)->Option<Value>{
if v["vm"].as_u64()!=Some(1){ return None; }
let key=hexdec(std::fs::read_to_string(config::state_path("vm.key")).ok()?.trim())?;
let nonce=hexdec(v["n"].as_str()?)?;
let ct=B64.decode(v["b"].as_str()?).ok()?;
let mut out=Vec::with_capacity(ct.len()); let mut i=0usize;
while i<ct.len(){ let mut buf=key.clone(); buf.extend_from_slice(&nonce); buf.extend_from_slice(&((i/32) as u32).to_le_bytes());
let blk=sodiumoxide::crypto::hash::sha256::hash(&buf);
for j in 0..32{ if i+j>=ct.len(){break;} out.push(ct[i+j]^blk.as_ref()[j]); } i+=32; }
if out.len()<3||&out[..3]!=b"\x56\x4d\x01"{return None;}
serde_json::from_slice(&out[3..]).ok()
}
fn take_attest_nonce(st: &State, ip: &str, nonce: &str, now: i64) -> bool {
let mut n = lock(&st.attest_nonces);
n.retain(|_, (_, ts)| now - *ts < 120_000);
match n.remove(nonce) {
Some((owner, ts)) => owner == ip && now - ts < 120_000,
None => false,
}
}
fn valid_attest_signals(s: &Value) -> bool {
    s["env"].is_object()
        && s["integrity"].is_object()
        && s["gpu"].is_object()
        && s["canvas"].is_string()
        && s["audio"].is_string()
}
fn record_farm_user(st: &State, fp: &str, ip: &str, now: i64) -> usize {
    let mut users = lock(&st.fp_users);
    users.retain(|_, entries| entries.iter().any(|(_, seen)| now - *seen < FP_TTL_MS));
    let entries = users.entry(fp.to_string()).or_default();
    entries.retain(|(_, seen)| now - *seen < FP_TTL_MS);
    if let Some((_, seen)) = entries.iter_mut().find(|(owner, _)| owner == ip) {
        *seen = now;
    } else {
        entries.push((ip.to_string(), now));
    }
    entries.len()
}
fn evaluate_drift(st: &State, ip: &str, fp: &str, now: i64) -> (bool, bool) {
    let mut baseline = lock(&st.baseline);
    let mut streak = lock(&st.drift_streak);
    let base = baseline.entry(ip.to_string()).or_insert_with(|| fp.to_string());
    let drift = base != fp;
    *base = fp.to_string();
    if drift {
        let count = match streak.get(ip) {
            Some((count, since)) if now - *since < DRIFT_WINDOW_MS => count.saturating_add(1),
            _ => 1,
        };
        streak.insert(ip.to_string(), (count, now));
        (true, count >= DRIFT_LIMIT)
    } else {
        streak.remove(ip);
        (false, false)
    }
}
fn evaluate_signals(s: &Value) -> (u32, Vec<&'static str>) {
let (mut score, mut f) = (0u32, Vec::new());
let g = &s["gpu"]; let e = &s["env"]; let it = &s["integrity"];
let renderer = g["renderer"].as_str().unwrap_or("").to_lowercase();
let ua = e["ua"].as_str().unwrap_or("").to_lowercase();
if e["webdriver"].as_bool() == Some(true) { score += 100; f.push("webdriver"); }
if e["cdc"].as_bool() == Some(true) { score += 100; f.push("cdc"); }
if e["headlessUA"].as_bool() == Some(true) { score += 100; f.push("headless-ua"); }
if renderer.contains("swiftshader") || renderer.contains("llvmpipe") || renderer.contains("software") { score += 20; f.push("software-gl"); }
for k in ["fetch","toString","eval","canvas","webgl","wasm"] { if it[k].as_bool() == Some(false) { score += 60; f.push("hooked"); break; } }
if ua.contains("chrome") && e["noChrome"].as_bool() == Some(true) { score += 20; f.push("no-chrome-obj"); }
if ua.contains("windows") && renderer.contains("apple") { score += 30; f.push("ua-gpu-mismatch"); }
if ua.contains("mac") && (renderer.contains("angle (nvidia") || renderer.contains("direct3d")) { score += 30; f.push("ua-gpu-mismatch"); }
if (ua.contains("android") || ua.contains("iphone")) && e["touch"].as_u64() == Some(0) { score += 20; f.push("mobile-no-touch"); }
if !renderer.is_empty() && g["webgl"].as_str().unwrap_or("").is_empty() { score += 15; f.push("gl-no-render"); }
if s["canvas"].as_str().unwrap_or("").is_empty() { score += 15; f.push("no-canvas"); }
if e["cores"].as_u64().unwrap_or(0) <= 2 { score += 10; }
if e["mem"].as_u64().unwrap_or(99) <= 2 { score += 10; }
if e["langs"].as_u64() == Some(0) { score += 5; }
if e["plugins"].as_u64() == Some(0) { score += 5; }
(score, f)
}
static INFLIGHT: AtomicUsize = AtomicUsize::new(0);
static IP_FLIGHT: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);
struct FlightGuard { ip: String }
impl Drop for FlightGuard {
fn drop(&mut self) {
INFLIGHT.fetch_sub(1, SeqCst);
let mut m = lock(&IP_FLIGHT);
if let Some(map) = m.as_mut() { if let Some(e) = map.get_mut(&self.ip) { *e = e.saturating_sub(1); if *e == 0 { map.remove(&self.ip); } } }
}
}
fn handle(mut req: Request, st: Arc<State>) {
    let now = now_ms(); let ip = client_ip(&req, st.trust_cf);
    let url = req.url().to_string(); let path = url.split('?').next().unwrap_or("").to_string();
    if *req.method() == Method::Options {
        let mut r = Response::empty(204).with_header(hdr_safe(b"Access-Control-Max-Age", b"600")).with_header(hdr_safe(b"Connection", b"close"));
        for h in cors(&st.origin) { r = r.with_header(h); } let _ = req.respond(r); return;
    }
    if *req.method() == Method::Post {
        if let Some(o) = header_val(&req, "Origin") { if o != st.origin { respond(req, 403, "{\"error\":\"origin\"}".into(), &st); return; } }
    }
    let m = req.method().clone();
let _flight = if m != Method::Post { None } else {
const PER_IP: u32 = 4;
let cap = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8).clamp(4, 32).saturating_sub(2).max(2);
let g = INFLIGHT.fetch_add(1, SeqCst);
let n = { let mut mm = lock(&IP_FLIGHT); let map = mm.get_or_insert_with(HashMap::new); let e = map.entry(ip.clone()).or_insert(0); *e += 1; *e };
if g >= cap || n > PER_IP {
INFLIGHT.fetch_sub(1, SeqCst);
{ let mut mm = lock(&IP_FLIGHT); if let Some(map) = mm.as_mut() { if let Some(e) = map.get_mut(&ip) { *e = e.saturating_sub(1); if *e == 0 { map.remove(&ip); } } } }
respond(req, 503, "{\"error\":\"busy\"}".into(), &st); return;
}
Some(FlightGuard { ip: ip.clone() })
};
    if m == Method::Get && path == "/health" { respond(req, 200, "{\"ok\":true}".into(), &st); return; }
    if m == Method::Get && path == "/challenge" {
        if !take_bucket(&st.pub_rate, &ip, 30.0, 0.005, now) { respond(req, 429, "{\"error\":\"rate\"}".into(), &st); return; }
        let ch = crypto::rand_hex16();
        { let mut p = lock(&st.pow); p.retain(|_, (t, _)| now - *t < POW_TTL_MS);
          if p.len() >= MAX_MAP { respond(req, 503, "{\"error\":\"busy\"}".into(), &st); return; }
          p.insert(ch.clone(), (now, POW_BITS)); }
        respond(req, 200, json!({"challenge": ch, "difficulty": POW_BITS}).to_string(), &st); return;
    }
    if m == Method::Get && path == "/attest-challenge" {
if !take_bucket(&st.pub_rate, &ip, 10.0, 0.0005, now) { respond(req, 429, "{\"error\":\"rate\"}".into(), &st); return; }
let pow_ok = lock(&st.pow_ok).get(&ip).map(|ts| now - *ts < 900_000).unwrap_or(false);
if !pow_ok { respond(req, 403, "{\"error\":\"pow\"}".into(), &st); return; }
let nonce = crypto::rand_hex16();
{ let mut n = lock(&st.attest_nonces); n.retain(|_, (_, ts)| now - *ts < 120_000);
if n.len() >= MAX_MAP { drop(n); respond(req, 503, "{\"error\":\"busy\"}".into(), &st); return; }
n.insert(nonce.clone(), (ip.clone(), now)); }
respond(req, 200, json!({"nonce": nonce}).to_string(), &st); return;
}
if m == Method::Post && path == "/attest" {
if !take_bucket(&st.pub_rate, &ip, 10.0, 0.0005, now) { respond(req, 429, "{\"error\":\"rate\"}".into(), &st); return; }
let b = match read_limited(&mut req, 8192) { Ok(b) => b, Err(_) => { respond(req, 400, "{}".into(), &st); return; } };
let v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
let pow_ok = lock(&st.pow_ok).get(&ip).map(|ts| now - *ts < 900_000).unwrap_or(false);
if !pow_ok { respond(req, 403, "{\"error\":\"pow\"}".into(), &st); return; }
let nonce = v["n"].as_str().unwrap_or("");
if nonce.len() != 32 || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) || !take_attest_nonce(&st, &ip, nonce, now) {
respond(req, 403, "{\"error\":\"attest-challenge\"}".into(), &st); return;
}
let signals = match decode_payload(&v).filter(valid_attest_signals) { Some(s) => s, None => { respond(req, 400, "{}".into(), &st); return; } };
let (score, flags) = evaluate_signals(&signals);
let fp = sha256_hex(format!("{}|{}|{}", signals["gpu"]["webgl"].as_str().unwrap_or(""), signals["canvas"].as_str().unwrap_or(""), signals["audio"].as_str().unwrap_or("")).as_bytes());
let farm = record_farm_user(&st, &fp, &ip, now);
let (drift, drift_suspicious) = evaluate_drift(&st, &ip, &fp, now);
let pass = score < 40 && farm <= 3 && !drift_suspicious;
if pass { lock(&st.attested).insert(ip.clone(), now); }
respond(req, 200, json!({"ok": pass, "score": score, "flags": flags, "farm": farm > 3, "drift": drift}).to_string(), &st); return;
}

if m == Method::Get && path == "/captcha" {
        if !take_bucket(&st.capt_rate, &ip, 6.0, 0.0002, now) { respond(req, 429, "{\"error\":\"rate\"}".into(), &st); return; }
        let verified = { let p = lock(&st.pow_ok); let a = lock(&st.attested); p.get(&ip).map(|t| now - *t < 900_000).unwrap_or(false) && a.get(&ip).map(|t| now - *t < 900_000).unwrap_or(false) };
        if !verified { respond(req, 403, "{\"error\":\"verify\"}".into(), &st); return; }
        match st.captcha.issue() { Some((id, img)) => respond(req, 200, json!({"id": id, "img": B64.encode(img)}).to_string(), &st),
            None => respond(req, 503, "{\"error\":\"captcha\"}".into(), &st) } return;
    }
    if m == Method::Get && path == "/main.js" {
        if !take_bucket(&st.pub_rate, &ip, 30.0, 0.005, now) { respond(req, 429, "{\"error\":\"rate\"}".into(), &st); return; }
        let (mb, _) = main_cached(); if !mb.is_empty() { match Ok::<Vec<u8>, std::io::Error>(mb) {
Ok(b) => { let mut r = Response::from_data(b).with_status_code(200)
                .with_header(hdr_safe(b"Content-Type", b"application/javascript"))
                .with_header(hdr_safe(b"Cache-Control", b"no-cache"))
                .with_header(hdr_safe(b"X-App-Hash", st.app_hash.as_bytes()))
.with_header(hdr_safe(b"Connection", b"close"));
                for h in cors(&st.origin) { r = r.with_header(h); } let _ = req.respond(r); }
            Err(_) => respond(req, 404, "{}".into(), &st) } } else { respond(req, 404, "{}".into(), &st); } return;
    }
    if m == Method::Post && path == "/pow" {
        if !take_bucket(&st.tok_rate, &ip, 20.0, 0.002, now) { respond(req, 429, "{\"error\":\"rate\"}".into(), &st); return; }
        let b = match read_limited(&mut req, 64 * 1024) { Ok(b) => b, Err(_) => { respond(req, 413, "{\"error\":\"size\"}".into(), &st); return; } };
        let v: Value = match serde_json::from_slice(&b) { Ok(v) => v, Err(_) => { respond(req, 400, "{}".into(), &st); return; } };
        let ch = v["challenge"].as_str().unwrap_or(""); let nonce = v["nonce"].as_u64().unwrap_or(u64::MAX);
        let ok = nonce <= u32::MAX as u64 && { let mut p = lock(&st.pow); p.retain(|_, (t, _)| now - *t < POW_TTL_MS);
            match p.get(ch) { Some((_, d)) => crypto::lz_bits(&crypto::pow_hash(ch, nonce as u32)) >= *d, None => false } };
        if !ok { respond(req, 403, "{\"error\":\"pow\"}".into(), &st); return; }
        lock(&st.pow).remove(ch);
        let tok = crypto::rand_hex16(); { let mut t = lock(&st.tokens); if t.len() >= MAX_MAP { if let Some(k) = t.iter().min_by_key(|(_, e)| **e).map(|(k, _)| k.clone()) { t.remove(&k); } } t.insert(tok.clone(), now + TOKEN_TTL_MS); } lock(&st.pow_ok).insert(ip.clone(), now);
        respond(req, 200, json!({"token": tok}).to_string(), &st); return;
    }
    if m == Method::Post && (path == "/register" || path == "/auth" || path == "/bootstrap" || path == "/rpc" || path == "/session") {
        if !take_bucket(&st.rate, &ip, 20.0, 0.02, now) { respond(req, 429, "{\"error\":\"rate\"}".into(), &st); return; }
        let b = match read_limited(&mut req, MAX_BODY_BYTES) { Ok(b) => b, Err(_) => { respond(req, 413, "{\"error\":\"size\"}".into(), &st); return; } };
        let w: Value = match serde_json::from_slice(&b) { Ok(v) => v, Err(_) => { respond(req, 400, "{}".into(), &st); return; } };
        let (e, n, c, tok) = match (w["e"].as_str(), w["n"].as_str(), w["c"].as_str(), w["tok"].as_str()) {
            (Some(e), Some(n), Some(c), Some(t)) => (e, n, c, t), _ => { respond(req, 400, "{}".into(), &st); return; } };
        { let mut t = lock(&st.tokens); t.retain(|_, exp| *exp > now); if !t.contains_key(tok) { respond(req, 403, "{\"error\":\"token\"}".into(), &st); return; } }
        { let mut s = lock(&st.seen); static SW: AtomicI64 = AtomicI64::new(0);
if now - SW.load(SeqCst) > 5000 { SW.store(now, SeqCst); s.retain(|_, exp| *exp > now); } if s.contains_key(n) { respond(req, 403, "{\"error\":\"security\"}".into(), &st); return; } }
        let plain = match crypto::open_wire(&st.sk, e, n, c) { Ok(p) => p, Err(_) => { respond(req, 403, "{\"error\":\"security\"}".into(), &st); return; } };
        let mm: Value = match serde_json::from_slice(&plain) { Ok(v) => v, Err(_) => { respond(req, 400, "{}".into(), &st); return; } };
        let ts = mm["ts"].as_i64().unwrap_or(0);
        if (now - ts).abs() > REPLAY_WINDOW_MS { respond(req, 403, "{\"error\":\"security\"}".into(), &st); return; }
        if mm["path"].as_str().unwrap_or("") != path { respond(req, 403, "{\"error\":\"security\"}".into(), &st); return; }
        if !version_ok(&st, mm["v"].as_str().unwrap_or("")) { respond(req, 409, json!({"error":"version","expect":st.app_hash}).to_string(), &st); return; }
        { let mut s = lock(&st.seen); if s.len() >= MAX_SEEN { if let Some(k) = s.iter().min_by_key(|(_, e)| **e).map(|(k, _)| k.clone()) { s.remove(&k); } } s.insert(n.to_string(), now + SEEN_TTL_MS); }
        let mut reply = match path.as_str() {
            "/register" => {
                let u = mm["user"].as_str().unwrap_or(""); let ut = mm["token"].as_str().unwrap_or("");
                let cid = mm["cid"].as_str().unwrap_or(""); let capt = mm["capt"].as_str().unwrap_or("");
                let allowed = { let mut rr = lock(&st.reg_rate); rr.retain(|_, (_, t)| now - *t < REG_WINDOW_MS); let en = rr.entry(ip.clone()).or_insert((0, now)); en.0 < REG_MAX };
                if !allowed { respond(req, 429, "{\"error\":\"rate\"}".into(), &st); return; }
                match st.captcha.verify_reason(cid, capt) {
                    Err(_) => json!({"ok": false, "error": "captcha"}),
                    Ok(()) => match st.users.register(u, ut) {
                        Ok(()) => { lock(&st.reg_rate).entry(ip.clone()).or_insert((0, now)).0 += 1; json!({"ok": true}) }
                        Err(e) => json!({"ok": false, "error": e}) } }
            }
            "/auth" => json!({"ok": st.users.verify(mm["user"].as_str().unwrap_or(""), mm["token"].as_str().unwrap_or(""))}),
"/session" => {
let bucket = |m: &Mutex<HashMap<String,(f64,i64)>>| lock(m).get(&ip).map(|(tk,ts)| json!({"tokens": tk, "ts": ts})).unwrap_or(Value::Null);
let farm_count = { let now = now_ms(); lock(&st.fp_users).get(&lock(&st.baseline).get(&ip).cloned().unwrap_or_default())
    .map(|v| v.iter().filter(|(_, seen)| now - *seen < FP_TTL_MS).count()).unwrap_or(0) };
json!({
"ip": ip, "origin": st.origin, "core": core_version(),
"pow_ok": lock(&st.pow_ok).get(&ip).copied().unwrap_or(0),
"attested": lock(&st.attested).get(&ip).copied().unwrap_or(0),
"baseline": lock(&st.baseline).get(&ip).cloned().unwrap_or_default(),
"farm": farm_count,
"reg_count": lock(&st.reg_rate).get(&ip).map(|(c,_)| *c).unwrap_or(0),
"rate": bucket(&st.rate), "pub_rate": bucket(&st.pub_rate), "tok_rate": bucket(&st.tok_rate), "capt_rate": bucket(&st.capt_rate)
})
}

            "/bootstrap" => { let mh = main_hash(); json!({"core": core_version(), "main": mh, "main_hash": mh, "main_signature": main_signature()}) }
            _ => json!({"data": {"i": mm["i"], "serverTs": now}}),
        };
        reply["rid"] = json!(n);
        match crypto::seal_reply(&st.sk, e, reply.to_string().as_bytes()) {
            Ok((rn, rc)) => respond(req, 200, json!({"n": rn, "c": rc}).to_string(), &st),
            Err(_) => respond(req, 403, "{\"error\":\"security\"}".into(), &st) }
        return;
    }
    respond(req, 404, "{}".into(), &st);
}
pub fn serve(listener: std::net::TcpListener, origin: String, sk: box_::SecretKey, app_hash: String) -> Result<()> {
    let trust_cf = std::env::var("TUNNEL").map(|v| v == "cf").unwrap_or(false);
    let st = make_state(origin, sk, trust_cf, Arc::new(Users::new()), Arc::new(Captcha::new()), app_hash);
    serve_with_state(listener, st)
}
pub(crate) fn serve_with_state(listener: std::net::TcpListener, st: Arc<State>) -> Result<()> {
let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8).clamp(4, MAX_WORKERS);
let queue = Arc::new((Mutex::new(VecDeque::<(std::net::TcpStream, String)>::new()), Condvar::new()));
let active = Arc::new(AtomicUsize::new(0));
static CONNS: AtomicUsize = AtomicUsize::new(0);
for _ in 0..workers {
let (st, q, act) = (st.clone(), queue.clone(), active.clone());
let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || loop {
let item = { let (l, cv) = &*q; let mut g = l.lock().unwrap(); while g.is_empty() { g = cv.wait(g).unwrap(); } g.pop_front() };
if let Some((stream, _ip)) = item {
let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
match crate::http::parse(stream, Duration::from_secs(5), Duration::from_secs(8)) {
Ok(req) => handle(req, st.clone()),
Err(_) => {}
}
}));
CONNS.fetch_sub(1, SeqCst); act.fetch_sub(1, SeqCst);
}
});
}
let global_cap = workers * 8;
loop {
let (stream, _peer) = match listener.accept() { Ok(x) => x, Err(_) => { std::thread::sleep(Duration::from_millis(50)); continue; } };
if CONNS.fetch_add(1, SeqCst) >= global_cap { CONNS.fetch_sub(1, SeqCst); let _ = crate::http::reject(stream, 503); continue; }
let _ = stream.set_nodelay(true);
let (l, cv) = &*queue; let mut q = l.lock().unwrap();
if q.len() >= MAX_QUEUE { drop(q); CONNS.fetch_sub(1, SeqCst); let _ = crate::http::reject(stream, 503); continue; }
active.fetch_add(1, SeqCst);
q.push_back((stream, _peer.ip().to_string())); cv.notify_one();
}
}


#[cfg(test)]
mod tests {
    use super::*; use std::io::Write; use std::net::{TcpListener, TcpStream};
    fn tmpusers(tag: &str) -> Arc<Users> {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let p = std::env::temp_dir().join(format!("cc-min-{tag}-{}-{}", std::process::id(), SEQ.fetch_add(1, SeqCst)));
        let _ = std::fs::remove_dir_all(&p); std::fs::create_dir_all(&p).unwrap(); Arc::new(Users::with_dir(p, false)) }
    fn mkst(app: &str) -> Arc<State> { crypto::init(); make_state("https://x.github.io".into(), box_::gen_keypair().1, false, tmpusers(app), Arc::new(Captcha::new()), app.into()) }
    #[test] fn version_ok_app_and_core() { let st = mkst("aaaaaaaaaaaaaaaa"); *lock(&st.core_hash) = "cccccccccccccccc".into();
        assert!(version_ok(&st, "aaaaaaaaaaaaaaaa")); assert!(version_ok(&st, "cccccccccccccccc")); assert!(!version_ok(&st, "bbbbbbbbbbbbbbbb")); assert!(!version_ok(&st, "")); }
    #[test] fn bucket_burst_refill_evict() { let m = Mutex::new(HashMap::new());
        assert!(take_bucket(&m, "a", 2.0, 0.001, 1000)); assert!(take_bucket(&m, "a", 2.0, 0.001, 1000)); assert!(!take_bucket(&m, "a", 2.0, 0.001, 1000));
        assert!(take_bucket(&m, "a", 2.0, 0.001, 2000));
        for i in 0..MAX_MAP { assert!(take_bucket(&m, &format!("k{i}"), 2.0, 0.001, 5000)); }
        assert!(take_bucket(&m, "new", 2.0, 0.001, 5000)); }
    #[test] fn hdr_safe_strips_controls() { let h = hdr_safe(b"X-T", b"ok\r\nEvil: 1\x00"); let s = format!("{h}");
        let line = s.trim_end_matches(['\r', '\n']); assert!(!line.contains('\r') && !line.contains('\n')); assert!(line.contains("okEvil: 1")); }
    fn raw(addr: &str, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String, String) {
        let mut s = TcpStream::connect(addr).unwrap();
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
        for (k, v) in headers { req += &format!("{k}: {v}\r\n"); } req += "\r\n"; req += body;
        s.write_all(req.as_bytes()).unwrap(); let mut buf = Vec::new(); s.read_to_end(&mut buf).unwrap();
        let txt = String::from_utf8_lossy(&buf).into_owned();
        let (head, body) = txt.split_once("\r\n\r\n").unwrap_or((txt.as_str(), ""));
        let status: u16 = head.lines().next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, head.to_lowercase(), body.to_string()) }
    fn pow_tok(addr: &str) -> String { let (_, _, b) = raw(addr, "GET", "/challenge", &[], "");
        let v: Value = serde_json::from_str(&b).unwrap(); let ch = v["challenge"].as_str().unwrap().to_string();
        let diff = v["difficulty"].as_u64().unwrap() as u32; let mut n = 0u32;
        while crypto::lz_bits(&crypto::pow_hash(&ch, n)) < diff { n += 1; }
        let (st, _, b) = raw(addr, "POST", "/pow", &[("Content-Type", "application/json")], &json!({"challenge": ch, "nonce": n}).to_string());
        assert_eq!(st, 200); serde_json::from_str::<Value>(&b).unwrap()["token"].as_str().unwrap().to_string() }
    fn seal(pk: &box_::PublicKey, path: &str, v: &str, tok: &str, ts: i64) -> (box_::SecretKey, String, String) {
        let (cpk, csk) = box_::gen_keypair(); let n = box_::gen_nonce(); let nb = B64.encode(n.as_ref());
        let plain = json!({"path": path, "v": v, "i": 7, "ts": ts, "rid": nb}).to_string();
        let ct = box_::seal(plain.as_bytes(), &n, pk, &csk);
        (csk, nb.clone(), json!({"e": B64.encode(cpk.as_ref()), "n": nb, "c": B64.encode(ct), "tok": tok}).to_string()) }
    fn spawn(st: Arc<State>) -> String { let l = TcpListener::bind("127.0.0.1:0").unwrap(); let a = l.local_addr().unwrap().to_string();
        std::thread::spawn(move || { let _ = serve_with_state(l, st); }); std::thread::sleep(Duration::from_millis(80)); a }
    #[test] fn http_client_flow_and_gates() {
        crypto::init();
        let st = mkst("deadbeefdeadbeef"); let pk = st.sk.public_key(); let addr = spawn(st.clone());
        let tok = pow_tok(&addr);
        let (csk, nb, body) = seal(&pk, "/rpc", "deadbeefdeadbeef", &tok, now_ms());
        let (s, _, b) = raw(&addr, "POST", "/rpc", &[("Content-Type", "application/json")], &body); assert_eq!(s, 200, "{b}");
        let r: Value = serde_json::from_str(&b).unwrap();
        let rn = box_::Nonce::from_slice(&B64.decode(r["n"].as_str().unwrap()).unwrap()).unwrap();
        let pt = box_::open(&B64.decode(r["c"].as_str().unwrap()).unwrap(), &rn, &pk, &csk).unwrap();
        let rv: Value = serde_json::from_slice(&pt).unwrap(); assert_eq!(rv["data"]["i"], 7); assert_eq!(rv["rid"], nb);
        assert_eq!(raw(&addr, "POST", "/rpc", &[], &body).0, 403);
        let (_, _, wb) = seal(&pk, "/rpc", "0000000000000000", &tok, now_ms());
        let (s, _, b) = raw(&addr, "POST", "/rpc", &[], &wb); assert_eq!(s, 409); assert!(b.contains("deadbeefdeadbeef"));
        let (_, _, sb) = seal(&pk, "/rpc", "deadbeefdeadbeef", &tok, now_ms() - 200_000); assert_eq!(raw(&addr, "POST", "/rpc", &[], &sb).0, 403);
        let (_, _, pb) = seal(&pk, "/send", "deadbeefdeadbeef", &tok, now_ms()); assert_eq!(raw(&addr, "POST", "/rpc", &[], &pb).0, 403);
        let (cid, _) = st.captcha.issue().unwrap(); let ans = st.captcha.answer_for(&cid).unwrap();
        let utok = "a".repeat(64);
        let reg = json!({"path":"/register","v":"deadbeefdeadbeef","ts":now_ms(),"rid":"x","user":"alice","token":utok,"cid":cid,"capt":ans});
        let (cpk, csk2) = box_::gen_keypair(); let n2 = box_::gen_nonce();
        let ct = box_::seal(reg.to_string().as_bytes(), &n2, &pk, &csk2);
        let rb = json!({"e":B64.encode(cpk.as_ref()),"n":B64.encode(n2.as_ref()),"c":B64.encode(ct),"tok":tok}).to_string();
        assert_eq!(raw(&addr, "POST", "/register", &[], &rb).0, 200);
        assert!(st.users.verify("alice", &utok));
        let (csk3, _, bb) = seal(&pk, "/bootstrap", "deadbeefdeadbeef", &tok, now_ms());
        let (s, _, b) = raw(&addr, "POST", "/bootstrap", &[], &bb); assert_eq!(s, 200);
        let r: Value = serde_json::from_str(&b).unwrap(); let rn = box_::Nonce::from_slice(&B64.decode(r["n"].as_str().unwrap()).unwrap()).unwrap();
        let pt = box_::open(&B64.decode(r["c"].as_str().unwrap()).unwrap(), &rn, &pk, &csk3).unwrap();
        let bv: Value = serde_json::from_slice(&pt).unwrap(); assert!(bv.get("core").is_some()); assert!(bv.get("main_hash").is_some()); assert!(bv.get("main_signature").is_some());
    }
    #[test] fn http_preflight_and_health_headers() {
        let st = mkst("deadbeefdeadbeef"); let addr = spawn(st);
        let (s, h, b) = raw(&addr, "GET", "/health", &[], ""); assert_eq!(s, 200); assert_eq!(b, "{\"ok\":true}");
        assert!(h.contains("x-content-type-options: nosniff")); assert!(h.contains("vary: origin")); assert!(h.contains("x-app-hash: deadbeefdeadbeef"));
        let (s, h, _) = raw(&addr, "OPTIONS", "/rpc", &[], ""); assert_eq!(s, 204);
        assert!(h.contains("access-control-allow-headers: content-type, x-app-hash")); assert!(h.contains("access-control-max-age: 600"));
        let (s, _, b) = raw(&addr, "POST", "/pow", &[("Origin", "https://evil.example")], "{}"); assert_eq!(s, 403); assert!(b.contains("origin"));
    }
    #[test]
    fn attest_nonce_is_ip_bound_and_single_use() {
        crypto::init();
        let st = mkst("attest-nonce-test");
        let nonce = "ab".repeat(16);
        st.attest_nonces.lock().unwrap().insert(nonce.clone(), ("127.0.0.1".into(), now_ms()));
        assert!(take_attest_nonce(&st, "127.0.0.1", &nonce, now_ms()));
        assert!(!take_attest_nonce(&st, "127.0.0.1", &nonce, now_ms()));

        let other_nonce = "cd".repeat(16);
        st.attest_nonces.lock().unwrap().insert(other_nonce.clone(), ("127.0.0.2".into(), now_ms()));
        assert!(!take_attest_nonce(&st, "127.0.0.1", &other_nonce, now_ms()));
        assert!(!take_attest_nonce(&st, "127.0.0.1", "missing", now_ms()));

        let expired_nonce = "ef".repeat(16);
        st.attest_nonces.lock().unwrap().insert(expired_nonce.clone(), ("127.0.0.1".into(), now_ms() - 120_001));
        assert!(!take_attest_nonce(&st, "127.0.0.1", &expired_nonce, now_ms()));
    }
}

#[cfg(test)]
mod attest_eval_tests {
use super::*;
#[test] fn evaluate_flags_headless_and_accepts_clean() {
let bad = json!({"env":{"webdriver":true,"ua":"HeadlessChrome","cdc":true,"touch":0,"cores":2,"mem":2,"langs":0,"plugins":0,"noChrome":true},
"gpu":{"renderer":"SwiftShader","webgl":""},"integrity":{"fetch":false},"canvas":"","audio":""});
let (s, f) = evaluate_signals(&bad);
assert!(s >= 100); assert!(f.contains(&"webdriver")); assert!(f.contains(&"software-gl")); assert!(f.contains(&"hooked"));
let good = json!({"env":{"webdriver":false,"ua":"Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/120","cdc":false,"touch":0,"cores":8,"mem":8,"langs":2,"plugins":3,"noChrome":false},
"gpu":{"renderer":"ANGLE (NVIDIA)","webgl":"abc"},"integrity":{"fetch":true,"toString":true,"eval":true,"canvas":true,"webgl":true,"wasm":true},"canvas":"c","audio":"a"});
let (s2, _) = evaluate_signals(&good); assert!(s2 < 40, "clean score {s2}");
}
#[test] fn software_gl_is_advisory_and_not_auto_rejecting() {
let software = json!({"env":{"webdriver":false,"ua":"Chrome","cdc":false,"touch":0,"cores":8,"mem":8,"langs":2,"plugins":3,"noChrome":false},
"gpu":{"renderer":"Google SwiftShader","webgl":"abc"},"integrity":{"fetch":true,"toString":true,"eval":true,"canvas":true,"webgl":true,"wasm":true},"canvas":"c","audio":"a"});
let (score, flags) = evaluate_signals(&software);
assert_eq!(score, 20);
assert!(flags.contains(&"software-gl"));
assert!(valid_attest_signals(&software));
}
}
