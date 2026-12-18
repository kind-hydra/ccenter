#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# 1) discovery → jsDelivr CDN
sed -i 's#^export const RAW_URL = .*#export const RAW_URL = "https://cdn.jsdelivr.net/gh/" + OWNER + "/" + REPO + "@state/tunnel.txt";#' config.mjs
grep -q 'cdn.jsdelivr.net' docs/index.html || sed -i 's#https://api.github.com#https://api.github.com https://cdn.jsdelivr.net#' docs/index.html

# 2) frontend: plain CDN fetch (purge handles freshness, no API header)
cat > src/app.mjs <<'EOF'
import { newSession, seal, open } from "./secure.mjs";
import { RAW_URL } from "../config.mjs";

const eph = newSession();
let tunnel = "";
const $ = (id) => document.getElementById(id);
const log = (s) => { $("log").textContent += s + "\n"; $("log").scrollTop = 1e9; };

let lastRefresh = 0;
async function refreshTunnel(throttle) {
  const now = Date.now();
  if (throttle && now - lastRefresh < 5000) return;
  lastRefresh = now;
  const r = await fetch(RAW_URL, { cache: "no-store" });
  if (!r.ok) throw new Error("tunnel file not published yet (HTTP " + r.status + ")");
  tunnel = (await r.text()).trim();
  $("tunnel").textContent = tunnel;
  log("tunnel: " + tunnel);
}

async function rpc(payload) {
  const wire = seal(eph, payload);
  const t0 = performance.now();
  const res = await fetch(tunnel + "/rpc", {
    method: "POST", headers: { "Content-Type": "text/plain" }, body: JSON.stringify(wire)
  });
  if (!res.ok) throw new Error("HTTP " + res.status);
  const msg = open(eph, await res.json(), wire.n);
  return { ms: performance.now() - t0, msg: msg, wire: wire };
}
function pct(sorted, p) { return sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))]; }

async function run() {
  const N = +$("n").value, C = +$("c").value, size = +$("size").value;
  $("start").disabled = true;
  await refreshTunnel();
  const lat = []; let ok = 0, fail = 0, next = 0;
  const t0 = performance.now();
  async function worker() {
    for (;;) {
      const i = next++;
      if (i >= N) return;
      try {
        const r = await rpc({ path: "/echo", i: i, pad: "x".repeat(size) });
        if (r.msg.data.i !== i) throw new Error("wrong echo index");
        lat.push(r.ms); ok++;
      } catch (e) {
        fail++; log("req fail: " + e.message);
        if (/fetch|network|HTTP 5/i.test(e.message)) { try { await refreshTunnel(true); } catch (_) {} }
      }
      $("stats").textContent = "progress " + (ok + fail) + "/" + N;
    }
  }
  await Promise.all(Array.from({ length: C }, worker));
  const secs = (performance.now() - t0) / 1000;
  lat.sort((a, b) => a - b);
  $("stats").textContent =
    "ok " + ok + "  fail " + fail + "  time " + secs.toFixed(2) + "s  rps " + (ok / secs).toFixed(1) +
    "\nlatency ms  min " + (lat[0] || 0).toFixed(1) +
    "  p50 " + (pct(lat, .5) || 0).toFixed(1) +
    "  p95 " + (pct(lat, .95) || 0).toFixed(1) +
    "  max " + (lat[lat.length - 1] || 0).toFixed(1);
  log("done: " + ok + " ok / " + fail + " fail");
  $("start").disabled = false;
}

async function tamper() {
  await refreshTunnel();
  const wire = seal(eph, { path: "/echo", i: -1, pad: "x" });
  const bad = wire.c.slice(0, -2) + (wire.c.slice(-2, -1) === "A" ? "B" : "A") + wire.c.slice(-1);
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" },
    body: JSON.stringify({ e: wire.e, n: wire.n, c: bad }) });
  log(res.status === 400 ? "tamper test: forgery REJECTED (400) ✓" : "tamper test: UNEXPECTED " + res.status);
}
async function replay() {
  await refreshTunnel();
  const wire = seal(eph, { path: "/echo", i: -2, pad: "x" });
  const body = JSON.stringify(wire);
  const a = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: body });
  const b = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: body });
  log(a.ok && b.status === 400 ? "replay test: first OK, replay REJECTED (400) ✓"
                                 : "replay test: UNEXPECTED " + a.status + "/" + b.status);
}
$("start").onclick = () => run().catch(e => { log("error: " + e.message); $("start").disabled = false; });
$("tamper").onclick = () => tamper().catch(e => log("error: " + e.message));
$("replay").onclick = () => replay().catch(e => log("error: " + e.message));
refreshTunnel().catch(e => log("waiting for tunnel: " + e.message));
EOF

# 3) Rust: purge jsDelivr after each publish
cat > laptop/src/tunnel.rs <<'EOF'
use crate::log;
use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
pub type SharedChild = Arc<Mutex<Option<Child>>>;
pub struct Github { pub owner: String, pub repo: String, pub token: String }
fn extract_url(s: &str) -> Option<String> {
    let rest = &s[s.find("https://")?..];
    let end = rest.find(".trycloudflare.com")?;
    let url = &rest[..end + ".trycloudflare.com".len()];
    let host = &url[8..];
    if host.starts_with("api.") || !host.contains('-') { return None; }
    Some(url.to_string())
}
impl Github {
    fn req(&self, method: &str, path: &str, body: Option<Value>) -> Result<Option<Value>> {
        let url = format!("https://api.github.com/repos/{}/{}{}", self.owner, self.repo, path);
        let r = ureq::request(method, &url)
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Accept", "application/vnd.github+json")
            .set("User-Agent", "ccenter");
        let res = match body { Some(b) => r.send_json(b), None => r.call() };
        match res {
            Ok(resp) => Ok(Some(resp.into_json::<Value>()?)),
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(ureq::Error::Status(code, resp)) => Err(anyhow!("github {code}: {}", resp.into_string().unwrap_or_default().chars().take(200).collect::<String>())),
            Err(e) => Err(anyhow!("github transport: {e}")),
        }
    }
    pub fn publish(&self, url: &str) -> Result<()> {
        if self.req("GET", "/git/ref/heads/state", None)?.is_none() {
            let main = self.req("GET", "/git/ref/heads/main", None)?.ok_or_else(|| anyhow!("push main first"))?;
            let sha = main["object"]["sha"].as_str().ok_or_else(|| anyhow!("no main sha"))?;
            self.req("POST", "/git/refs", Some(json!({ "ref": "refs/heads/state", "sha": sha })))?;
        }
        let cur = self.req("GET", "/contents/tunnel.txt?ref=state", None)?;
        let mut body = json!({ "message": "tunnel url", "branch": "state", "content": B64.encode(format!("{url}\n")) });
        if let Some(sha) = cur.and_then(|c| c["sha"].as_str().map(String::from)) { body["sha"] = json!(sha); }
        self.req("PUT", "/contents/tunnel.txt", Some(body))?;
        std::fs::write("tunnel.txt", format!("{url}\n")).ok();
        let purge = format!("https://purge.jsdelivr.net/gh/{}/{}@state/tunnel.txt", self.owner, self.repo);
        match ureq::get(&purge).call() {
            Ok(_) => log::log("github", "purged jsDelivr"),
            Err(e) => log::log("github", &format!("purge failed (non-fatal): {e}")),
        }
        log::log("github", &format!("published {url}"));
        Ok(())
    }
}
fn line(l: &str, gh: &Github, site: &str, published: &AtomicBool, opened: &AtomicBool) {
    if ["trycloudflare", "ERR", "WRN", "Registered", "Connected"].iter().any(|k| l.contains(k)) { log::log("tunnel", l); }
    if let Some(url) = extract_url(l) {
        if !published.swap(true, SeqCst) {
            match gh.publish(&url) {
                Ok(_) => if !opened.swap(true, SeqCst) {
                    log::log("sys", &format!("site → {site}"));
                    let _ = Command::new("xdg-open").arg(site).spawn();
                },
                Err(e) => { log::log("github", &format!("publish failed: {e}")); published.store(false, SeqCst); }
            }
        }
    }
}
pub fn run(port: u16, shared: SharedChild, shutdown: Arc<AtomicBool>, gh: Arc<Github>, site: String) {
    std::thread::spawn(move || {
        let opened = Arc::new(AtomicBool::new(false));
        while !shutdown.load(SeqCst) {
            let mut child = match Command::new("cloudflared")
                .args(["tunnel", "--url", &format!("http://127.0.0.1:{port}"),
                       "--no-autoupdate", "--edge-ip-version", "4"])
                .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
            { Ok(c) => c, Err(e) => { log::log("tunnel", &format!("spawn failed: {e}")); std::thread::sleep(Duration::from_secs(3)); continue; } };
            let out = child.stdout.take().unwrap();
            let err = child.stderr.take().unwrap();
            *shared.lock().unwrap() = Some(child);
            let published = Arc::new(AtomicBool::new(false));
            let (g2, s2, p2, o2) = (gh.clone(), site.clone(), published.clone(), opened.clone());
            std::thread::spawn(move || { for l in BufReader::new(out).lines().flatten() { line(&l, &g2, &s2, &p2, &o2); } });
            for l in BufReader::new(err).lines().flatten() { line(&l, &gh, &site, &published, &opened); }
            { let mut g = shared.lock().unwrap(); if let Some(c) = g.as_mut() { let _ = c.wait(); } *g = None; }
            if shutdown.load(SeqCst) { break; }
            log::log("tunnel", "cloudflared exited — restarting in 3s");
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}
EOF

echo "==> build frontend (regenerates node_modules) + Rust"
npm install
npm run build
cargo build --release --manifest-path laptop/Cargo.toml

git add -A
git commit -m "discovery via jsDelivr CDN + purge (no API rate limit)" || true
git push
echo "DONE — npm start, then hard-refresh the page"
