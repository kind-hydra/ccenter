use crate::config;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex};
use std::time::Duration;
pub fn run(port: u16, shared: Arc<Mutex<Option<u32>>>) {
    let backend = std::env::var("TUNNEL").unwrap_or_else(|_| "se".into());
    let tunnel_log = std::path::PathBuf::from("logs/tunnel.log"); let _ = std::fs::create_dir_all("logs");
    std::thread::spawn(move || loop {
        if crate::STOP.load(SeqCst) { break; }
        let _ = std::fs::create_dir_all(config::state_dir());
        let logf = match std::fs::OpenOptions::new().create(true).append(true).open(&tunnel_log) { Ok(f) => f, Err(_) => { std::thread::sleep(Duration::from_secs(3)); continue; } };
        let mut cmd = if backend == "cf" {
            let mut c = Command::new("cloudflared");
            c.args(["tunnel", "--url", &format!("http://127.0.0.1:{port}"), "--no-autoupdate", "--edge-ip-version", "4", "--ha-connections", "1", "--protocol", "auto"]); c
        } else {
            let mut c = Command::new("ssh");
            c.args(["-F", "/dev/null", "-i", &format!("{}/.ssh/serveo_ccenter", std::env::var("HOME").unwrap_or_default()), "-n",
                "-R", &format!("{}:80:localhost:{}", std::env::var("SERVEO_NAME").unwrap_or_else(|_| "ccenter".into()),
                    std::env::var("CCENTER_TUNNEL_TARGET").ok().and_then(|x| x.parse::<u16>().ok()).unwrap_or(port)),
                "-o", "StrictHostKeyChecking=yes",
                "-o", &format!("UserKnownHostsFile={}/keys/serveo_known_hosts", std::env::current_dir().unwrap().display()),
                "-o", "ServerAliveInterval=15", "-o", "ExitOnForwardFailure=yes", "serveo.net"]); c
        };
        cmd.process_group(0).stdin(Stdio::null()).stdout(Stdio::from(logf.try_clone().unwrap())).stderr(Stdio::from(logf));
        match cmd.spawn() {
            Ok(c) => { let pid = c.id(); std::mem::forget(c); *shared.lock().unwrap_or_else(|e| e.into_inner()) = Some(pid);
                       let mut ws = 0; unsafe { libc::waitpid(pid as i32, &mut ws, 0); }
                       *shared.lock().unwrap_or_else(|e| e.into_inner()) = None; }
            Err(_) => { std::thread::sleep(Duration::from_secs(3)); continue; }
        }
        if crate::STOP.load(SeqCst) { break; }
        std::thread::sleep(Duration::from_secs(3));
    });
}
