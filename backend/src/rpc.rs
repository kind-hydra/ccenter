use crate::{crypto, log};
use anyhow::Result;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use sodiumoxide::crypto::box_;
use std::collections::HashMap;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Response, Server};
struct State { sk: box_::SecretKey, origin: String, seen: Mutex<HashMap<String, i64>> }
fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64 }
fn hdr(k: &[u8], v: &[u8]) -> Header { Header::from_bytes(k, v).unwrap() }
fn respond(req: tiny_http::Request, code: u16, body: String, origin: &str) {
    let r = Response::from_string(body).with_status_code(code)
        .with_header(hdr(b"Content-Type", b"application/json"))
        .with_header(hdr(b"Access-Control-Allow-Origin", origin.as_bytes()))
        .with_header(hdr(b"Cache-Control", b"no-store"));
    let _ = req.respond(r);
}
pub fn serve(port: u16, origin: String, sk: box_::SecretKey) -> Result<()> {
    let server = Server::http(("127.0.0.1", port)).map_err(|e| anyhow::anyhow!("bind 127.0.0.1:{port}: {e}"))?;
    log::log("rpc", &format!("listening on http://127.0.0.1:{port}"));
    let st = Arc::new(State { sk, origin, seen: Mutex::new(HashMap::new()) });
    for req in server.incoming_requests() { let s = st.clone(); std::thread::spawn(move || handle(req, s)); }
    Ok(())
}
fn handle(mut req: tiny_http::Request, st: Arc<State>) {
    match req.method() {
        Method::Options => {
            let r = Response::empty(204)
                .with_header(hdr(b"Access-Control-Allow-Origin", st.origin.as_bytes()))
                .with_header(hdr(b"Access-Control-Allow-Methods", b"GET, POST, OPTIONS"))
                .with_header(hdr(b"Access-Control-Allow-Headers", b"Content-Type"));
            let _ = req.respond(r); return;
        }
        Method::Get if req.url() == "/health" => { respond(req, 200, "{\"ok\":true}".into(), &st.origin); return; }
        Method::Get if req.url() == "/pubkey" => {
            let pk = st.sk.public_key();
            respond(req, 200, json!({ "pub": B64.encode(pk.as_ref()) }).to_string(), &st.origin); return;
        }
        Method::Post if req.url() == "/rpc" => {}
        _ => { respond(req, 404, "{}".into(), &st.origin); return; }
    }
    let mut body = String::new();
    if req.as_reader().take(2_000_000).read_to_string(&mut body).is_err() { respond(req, 400, "{}".into(), &st.origin); return; }
    let wire: Value = match serde_json::from_str(&body) { Ok(v) => v, Err(_) => { respond(req, 400, "{}".into(), &st.origin); return; } };
    let (e, n, c) = (wire["e"].as_str().unwrap_or(""), wire["n"].as_str().unwrap_or(""), wire["c"].as_str().unwrap_or(""));
    let plain = match crypto::open_wire(&st.sk, e, n, c) { Ok(p) => p, Err(_) => { respond(req, 400, "{}".into(), &st.origin); return; } };
    let m: Value = match serde_json::from_slice(&plain) { Ok(v) => v, Err(_) => { respond(req, 400, "{}".into(), &st.origin); return; } };
    if (now_ms() - m["ts"].as_i64().unwrap_or(0)).abs() > 60_000 { respond(req, 400, "{}".into(), &st.origin); return; }
    { let mut seen = st.seen.lock().unwrap();
      if seen.contains_key(n) { respond(req, 400, "{}".into(), &st.origin); return; }
      seen.insert(n.to_string(), now_ms());
      if seen.len() > 5000 { let now = now_ms(); seen.retain(|_, t| now - *t < 120_000); } }
    let reply = json!({ "rid": n, "data": { "i": m["i"], "bytes": m["pad"].as_str().unwrap_or("").len(), "serverTs": now_ms() } });
    match crypto::seal_reply(&st.sk, e, &serde_json::to_vec(&reply).unwrap()) {
        Ok((n2, c2)) => respond(req, 200, json!({ "n": n2, "c": c2 }).to_string(), &st.origin),
        Err(_) => respond(req, 400, "{}".into(), &st.origin),
    }
}
