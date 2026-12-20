use crate::{config, log};
use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Seek};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
pub type SharedChild = Arc<Mutex<Option<u32>>>;
pub struct Github { pub owner: String, pub repo: String, pub token: String }
fn extract_url(s: &str) -> Option<String> {
    let mut rest = s;
    while let Some(start) = rest.find("https://") {
        let cand = &rest[start..];
        for dom in [".trycloudflare.com", ".serveousercontent.com"] {
            if let Some(end) = cand.find(dom) {
                let url = &cand[..end + dom.len()];
                let sub = &url[8..end];
                if !sub.is_empty()
                    && sub != "api"
                    && !sub.starts_with("api.")
                    && sub != "console"
                    && !sub.starts_with("console.")
                    && !sub.contains('/')
                    && sub.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
                {
                    return Some(url.to_string());
                }
            }
        }
        rest = &cand[8..];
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
        let state = config::state_dir();
        let _ = std::fs::create_dir_all(&state);
        std::fs::write(state.join("tunnel.txt"), format!("{url}\n")).ok();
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
    if !l.trim().is_empty() { log::log("tunnel", l); }
    if let Some(url) = extract_url(l) {
        if !published.swap(true, SeqCst) {
            match gh.publish(&url) {
                Ok(_) => { if !opened.swap(true, SeqCst) { log::log("sys", &format!("site → {site}")); } }
                Err(e) => { log::log("github", &format!("publish failed: {e}")); published.store(false, SeqCst); }
            }
        }
    }
}
pub fn run(port: u16, shared: SharedChild, shutdown: Arc<AtomicBool>, gh: Arc<Github>, site: String) {
    let backend = std::env::var("TUNNEL").unwrap_or_else(|_| "se".into());
    let inherited: Option<u32> = std::env::var("CCENTER_SSH_PID").ok().and_then(|p| p.parse().ok());
    log::log("tunnel", &format!("backend: {backend}"));
    let tunnel_log = config::state_path("tunnel.log");
    { let (g, s, sh) = (gh.clone(), site.clone(), shutdown.clone());
      let log_path = tunnel_log.clone();
      let published = Arc::new(AtomicBool::new(false)); let opened = Arc::new(AtomicBool::new(false));
      std::thread::spawn(move || {
          let mut pos = std::fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);
          while !sh.load(SeqCst) {
              if let Ok(f) = std::fs::File::open(&log_path) {
                  let mut r = BufReader::new(f); if std::fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0) < pos { pos = 0; }let _ = r.seek(std::io::SeekFrom::Start(pos));
                  let mut l = String::new();
                  loop { l.clear(); match r.read_line(&mut l) { Ok(0) => break, Ok(n) => { pos += n as u64; line(&l, &g, &s, &published, &opened); } Err(_) => break } }
              }
              std::thread::sleep(Duration::from_millis(300));
          }
      }); }
    std::thread::spawn(move || {
        let mut use_inherited = inherited;
        while !shutdown.load(SeqCst) {
            let pid = if let Some(p) = use_inherited.take() {
                *shared.lock().unwrap_or_else(|e| e.into_inner()) = Some(p); log::log("tunnel", "adopted existing tunnel"); p
            } else {
                let _ = std::fs::create_dir_all(config::state_dir());
                let logf = match std::fs::OpenOptions::new().create(true).append(true).open(&tunnel_log) { Ok(f) => f, Err(e) => { log::log("tunnel", &format!("log: {e}")); std::thread::sleep(Duration::from_secs(3)); continue; } };
                let mut cmd = if backend == "cf" {
                    let mut c = Command::new("cloudflared");
                    c.args(["tunnel", "--url", &format!("http://127.0.0.1:{port}"), "--no-autoupdate", "--edge-ip-version", "4", "--ha-connections", "1", "--protocol", "auto"]); c
                } else {
                    let mut c = Command::new("ssh");
                    c.args(["-F", "/dev/null", "-i", &format!("{}/.ssh/serveo_ccenter", std::env::var("HOME").unwrap_or_default()), "-n", "-R", &format!("{}:80:localhost:{}", std::env::var("SERVEO_NAME").unwrap_or_else(|_| "ccenter".into()), std::env::var("CCENTER_TUNNEL_TARGET").ok().and_then(|x| x.parse::<u16>().ok()).unwrap_or(port)), "-o", "StrictHostKeyChecking=yes", "-o", &format!("UserKnownHostsFile={}/serveo_known_hosts", std::env::current_dir().unwrap().display()), "-o", "ServerAliveInterval=15", "-o", "ExitOnForwardFailure=yes", "serveo.net"]); c
                };
                cmd.stdin(Stdio::null()).stdout(Stdio::from(logf.try_clone().unwrap())).stderr(Stdio::from(logf));
                match cmd.spawn() { Ok(c) => { let p = c.id(); std::mem::forget(c); *shared.lock().unwrap_or_else(|e| e.into_inner()) = Some(p); p } Err(e) => { log::log("tunnel", &format!("spawn failed: {e}")); std::thread::sleep(Duration::from_secs(3)); continue; } }
            };
            let mut wstatus: i32 = 0; unsafe { { let __wr = libc::waitpid(pid as i32, &mut wstatus, 0); if __wr < 0 { log::log("tunnel", "WRN stale inherited tunnel pid — killing before respawn"); libc::kill(pid as i32, libc::SIGKILL); } __wr }; } let xcode = if libc::WIFEXITED(wstatus) { libc::WEXITSTATUS(wstatus) } else { -1 };
            *shared.lock().unwrap_or_else(|e| e.into_inner()) = None;
            if shutdown.load(SeqCst) { break; }
            log::log("tunnel", &format!("exited code={xcode} — restarting in 3s")); std::thread::sleep(Duration::from_secs(3));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_url_valid_and_decoy() {
        assert_eq!(
            extract_url("INF +  https://cool-cat-123.trycloudflare.com  +"),
            Some("https://cool-cat-123.trycloudflare.com".into())
        );
        assert_eq!(
            extract_url("Forwarding HTTP traffic from https://ccenter.serveousercontent.com"),
            Some("https://ccenter.serveousercontent.com".into())
        );
        // Decoy URL first, valid tunnel URL second
        assert_eq!(
            extract_url("see https://example.com then https://my-app.serveousercontent.com ok"),
            Some("https://my-app.serveousercontent.com".into())
        );
        // Disallowed subdomains / malformed
        assert_eq!(extract_url("https://api.trycloudflare.com"), None);
        assert_eq!(extract_url("https://console.trycloudflare.com"), None);
        assert_eq!(extract_url("https://.trycloudflare.com"), None);
        assert_eq!(extract_url("https://bad/path.trycloudflare.com"), None);
        assert_eq!(extract_url("https://bad host.trycloudflare.com"), None);
        assert_eq!(extract_url("no urls here"), None);
        assert_eq!(extract_url("https://example.org/test"), None);
    }
}
