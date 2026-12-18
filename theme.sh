#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# ---- Rust: offer the public key at GET /pubkey ----
cat > backend/src/rpc.rs <<'EOF'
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
EOF

cat > frontend/src/app.mjs <<'EOF'
import { init, newSession, seal, open, certInfo } from "./secure.mjs";
import { LAPTOP_PUB_B64 } from "./pinned.mjs";
import { RAW_URL } from "./config.mjs";
const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const setError = on => document.body.classList.toggle("err", on);
let sess, tunnel = "";

const bg = document.querySelector(".bg");
const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
let pr = 0;
const queue = (x, y) => { if (pr || reduce) return; pr = requestAnimationFrame(() => { bg.style.setProperty("--mx", x); bg.style.setProperty("--my", y); pr = 0; }); };
addEventListener("mousemove", e => queue((e.clientX / innerWidth - .5) * 2, (e.clientY / innerHeight - .5) * 2), { passive: true });
addEventListener("touchmove", e => { const t = e.touches[0]; if (t) queue((t.clientX / innerWidth - .5) * 2, (t.clientY / innerHeight - .5) * 2); }, { passive: true });

const wrap = document.querySelector(".wrap");
const sizeWrap = () => { const a = document.querySelector(".view.active"); if (a) wrap.style.height = a.offsetHeight + "px"; };
new ResizeObserver(sizeWrap).observe($("loader"));
new ResizeObserver(sizeWrap).observe($("app"));
addEventListener("resize", sizeWrap, { passive: true });
sizeWrap();

let cur = 0, target = 0, raf = 0;
function tick() {
  cur += (target - cur) * .14;
  if (Math.abs(target - cur) < .5) cur = target;
  $("bar").style.width = cur + "%"; $("pct").textContent = Math.round(cur) + "%";
  raf = cur !== target ? requestAnimationFrame(tick) : 0;
}
const progress = t => { target = t; if (!raf) raf = requestAnimationFrame(tick); };
const stage = (t, d) => { $("stage-title").textContent = t; $("stage-detail").textContent = d; };
const log = s => { const el = $("log"); el.textContent += s + "\n"; el.scrollTop = el.scrollHeight; };
async function countdown(ms, prefix) {
  const title = $("stage-title").textContent, end = performance.now() + ms;
  await new Promise(res => { const f = () => { const left = Math.max(0, end - performance.now()); stage(title, `${prefix} ${(left / 1000).toFixed(1)}s`); left <= 0 ? res() : requestAnimationFrame(f); }; f(); });
}
async function retry(fn, what) {
  let n = 0;
  for (;;) {
    try { const r = await fn(); setError(false); return r; }
    catch (e) { n++; setError(true); log(`${what}: ${e.message}`); const delay = Math.min(1000 * 2 ** (n - 1), 30000); await countdown(delay, `${what}: ${e.message} · retry ${n} in`); }
  }
}

const DNS_DEFAULT = 15000;
let dns = { host: "", ip: "", expires: 0 }, dohBlocked = false;
const pick = j => { const a = (j.Answer || []).find(x => x.type === 1); return (j.Status === 0 && a) ? { ip: a.data, ttl: (a.TTL || 15) * 1000 } : null; };
async function doh(host) {
  if (dohBlocked) throw new Error("DoH blocked on this network");
  try { const r = await fetch(`https://cloudflare-dns.com/dns-query?name=${encodeURIComponent(host)}&type=A`, { headers: { Accept: "application/dns-json" } }); if (r.ok) return pick(await r.json()); } catch (_) {}
  try { const r2 = await fetch(`https://dns.google/resolve?name=${encodeURIComponent(host)}&type=A`); if (r2.ok) return pick(await r2.json()); } catch (_) {}
  dohBlocked = true; throw new Error("DoH unreachable");
}
async function dnsReady(host) {
  stage("Connecting to tunnel", "Resolving DNS (DoH)");
  let n = 0;
  for (;;) {
    if (dns.host === host && dns.expires > Date.now()) { setError(false); return; }
    let res = null, err = null;
    try { res = await doh(host); } catch (e) { err = e; }
    if (res) { dns = { host, ip: res.ip, expires: Date.now() + res.ttl }; setError(false); return; }
    n++; progress(Math.min(45 + n * 4, 70));
    log(`dns: attempt ${n} failed (${err ? "resolvers unreachable" : "NXDOMAIN"})`);
    setError(true);
    if (err) return;
    await countdown(DNS_DEFAULT, "DNS not propagated · re-query in");
  }
}
async function refreshDns() {
  const host = tunnel.replace("https://", "");
  if (dns.host === host && dns.expires > Date.now()) return;
  try { const r = await doh(host); if (r) dns = { host, ip: r.ip, expires: Date.now() + r.ttl }; } catch (_) {}
}

async function discover() {
  stage("Connecting to jsDelivr", "Fetching tunnel.txt");
  progress(15);
  tunnel = await retry(async () => {
    const r = await fetch(RAW_URL + "?v=" + Date.now());
    if (r.status === 404) throw new Error("not published yet (404)");
    if (r.status === 403) throw new Error("forbidden (403)");
    if (!r.ok) throw new Error("HTTP " + r.status);
    const t = (await r.text()).trim();
    if (!t.startsWith("https://")) throw new Error("malformed tunnel.txt");
    return t;
  }, "jsDelivr");
  progress(45);
}
async function keyCheck() {
  stage("Connecting to tunnel", "Fetching server key");
  const offered = await retry(async () => {
    const r = await fetch(tunnel + "/pubkey");
    if (!r.ok) throw new Error("HTTP " + r.status);
    return (await r.json()).pub;
  }, "pubkey");
  if (offered !== LAPTOP_PUB_B64) throw new Error("server key ≠ pinned key (possible MITM)");
  return offered;
}
async function trust() {
  const { pub, fp } = certInfo();
  if (localStorage.getItem("ccenter.pin") === fp) return;
  stage("Connecting to tunnel", "First connection — verify the laptop key");
  $("fp").textContent = fp; $("pubkey").textContent = pub; $("trust").hidden = false; sizeWrap();
  await new Promise(res => { $("trustbtn").onclick = () => { localStorage.setItem("ccenter.pin", fp); $("trust").hidden = true; sizeWrap(); res(); }; });
}
async function verify() {
  stage("Connecting to tunnel", "Verifying connection");
  progress(80);
  await retry(async () => {
    const wire = seal(sess, { path: "/echo", i: 0, pad: "x" });
    const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(wire) });
    if (!res.ok) throw new Error("HTTP " + res.status);
    open(sess, await res.json(), wire.n);
  }, "tunnel");
  progress(100);
}

const pctile = (s, p) => s[Math.min(s.length - 1, Math.floor(p * s.length))] || 0;
async function rpc(payload) {
  const wire = seal(sess, payload);
  const t0 = performance.now();
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(wire) });
  if (!res.ok) throw new Error("HTTP " + res.status);
  return { ms: performance.now() - t0, msg: open(sess, await res.json(), wire.n) };
}
async function run() {
  await refreshDns();
  const N = +$("n").value, C = +$("c").value, size = +$("size").value;
  $("start").disabled = true;
  const lat = []; let ok = 0, fail = 0, next = 0;
  const t0 = performance.now();
  async function worker() {
    for (;;) {
      const i = next++; if (i >= N) return;
      try {
        const r = await rpc({ path: "/echo", i, pad: "x".repeat(size) });
        if (r.msg.data.i !== i) throw new Error("echo mismatch");
        lat.push(r.ms); ok++;
      } catch (e) { fail++; setError(true); log("fail: " + e.message); $("dot").className = "dot down"; }
      $("ok").textContent = ok; $("fail").textContent = fail;
    }
  }
  await Promise.all(Array.from({ length: C }, worker));
  const secs = (performance.now() - t0) / 1000;
  lat.sort((a, b) => a - b);
  $("rps").textContent = (ok / secs).toFixed(1);
  $("p50").textContent = pctile(lat, .5).toFixed(1);
  $("p95").textContent = pctile(lat, .95).toFixed(1);
  $("max").textContent = (lat[lat.length - 1] || 0).toFixed(1);
  $("dot").className = fail ? "dot down" : "dot up";
  setError(fail > 0);
  log(`done: ${ok} ok / ${fail} fail in ${secs.toFixed(2)}s`);
  $("start").disabled = false;
}
async function tamper() {
  const wire = seal(sess, { path: "/echo", i: -1, pad: "x" });
  const bad = wire.c.slice(0, -2) + (wire.c.slice(-2, -1) === "A" ? "B" : "A") + wire.c.slice(-1);
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify({ e: wire.e, n: wire.n, c: bad }) });
  $("secresult").textContent = res.status === 400 ? "tamper: rejected ✓" : "tamper: UNEXPECTED " + res.status;
}
async function replay() {
  const wire = seal(sess, { path: "/echo", i: -2, pad: "x" });
  const body = JSON.stringify(wire);
  const a = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body });
  const b = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body });
  $("secresult").textContent = a.ok && b.status === 400 ? "replay: rejected ✓" : "replay: UNEXPECTED " + a.status + "/" + b.status;
}
async function boot() {
  try {
    await init(); sess = newSession();
    await discover();
    await dnsReady(tunnel.replace("https://", ""));
    await keyCheck();
    await trust();
    await verify();
    await sleep(400);
    $("tunnel").textContent = tunnel.replace("https://", "");
    $("dot").className = "dot up";
    $("loader").classList.remove("active");
    $("app").classList.add("active");
    sizeWrap();
    $("start").onclick = () => run().catch(e => { log("error: " + e.message); $("start").disabled = false; setError(true); });
    $("tamper").onclick = () => tamper().catch(e => log("error: " + e.message));
    $("replay").onclick = () => replay().catch(e => log("error: " + e.message));
  } catch (e) { stage("Failed", e.message); $("stage-detail").classList.add("err"); setError(true); }
}
boot();
EOF

cargo build --release --manifest-path backend/Cargo.toml
npm run build
git add -A && git commit -m "x.x countdown; tunnel offers /pubkey (verified vs pin); DoH skip-after-block" && git push
echo "DONE — restart npm start, hard-refresh"
