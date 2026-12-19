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
    for dom in [".trycloudflare.com", ".serveousercontent.com"] {
        if let Some(end) = rest.find(dom) {
            let url = &rest[..end + dom.len()];
            let sub = &url[8..end];
            if sub.is_empty() || sub.starts_with("api.") || sub.starts_with("console.") || sub.contains('/') { continue; }
            return Some(url.to_string());
        }
    }
    None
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
    if ["trycloudflare", "serveo", "Forwarding", "ERR", "WRN", "Registered", "Connected"].iter().any(|k| l.contains(k)) { log::log("tunnel", l); }
    if let Some(url) = extract_url(l) {
        if !published.swap(true, SeqCst) {
            match gh.publish(&url) {
                Ok(_) => if !opened.swap(true, SeqCst) {
                    log::log("sys", &format!("site → {site}"));
                    match Command::new("xdg-open").arg(site).spawn() { Ok(_) => log::log("sys", "opened browser tab"), Err(e) => log::log("fail", &format!("auto-open failed: {e} — open the site manually")) }
                },
                Err(e) => { log::log("github", &format!("publish failed: {e}")); published.store(false, SeqCst); }
            }
        }
    }
}
pub fn run(port: u16, shared: SharedChild, shutdown: Arc<AtomicBool>, gh: Arc<Github>, site: String) {
    let backend = std::env::var("TUNNEL").unwrap_or_else(|_| "se".into());
    log::log("tunnel", &format!("backend: {backend}"));
    std::thread::spawn(move || {
        let opened = Arc::new(AtomicBool::new(false));
        while !shutdown.load(SeqCst) {
            let mut cmd = if backend == "cf" {
                let mut c = Command::new("cloudflared");
                c.args(["tunnel", "--url", &format!("http://127.0.0.1:{port}"),
                       "--no-autoupdate", "--edge-ip-version", "4", "--ha-connections", "1", "--protocol", "auto"]);
                c
            } else {
                let mut c = Command::new("ssh");
                c.args(["-i", &format!("{}/.ssh/serveo_ccenter", std::env::var("HOME").unwrap_or_default()), "-n", "-R", &format!("{}:80:localhost:{port}", std::env::var("SERVEO_NAME").unwrap_or_else(|_| "ccenter".into())), "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null", "-o", "ServerAliveInterval=15", "-o", "ExitOnForwardFailure=yes", "serveo.net"]);
                c
            };
            let mut child = match cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
            { Ok(c) => c, Err(e) => { log::log("tunnel", &format!("{backend} spawn failed: {e}")); std::thread::sleep(Duration::from_secs(3)); continue; } };
            let out = child.stdout.take().unwrap();
            let err = child.stderr.take().unwrap();
            *shared.lock().unwrap() = Some(child);
            let published = Arc::new(AtomicBool::new(false));
            let (g2, s2, p2, o2) = (gh.clone(), site.clone(), published.clone(), opened.clone());
            std::thread::spawn(move || { for l in BufReader::new(out).lines().flatten() { line(&l, &g2, &s2, &p2, &o2); } });
            for l in BufReader::new(err).lines().flatten() { line(&l, &gh, &site, &published, &opened); }
            { let mut g = shared.lock().unwrap(); if let Some(c) = g.as_mut() { let _ = c.wait(); } *g = None; }
            if shutdown.load(SeqCst) { break; }
            log::log("tunnel", &format!("{backend} exited — restarting in 3s"));
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}
