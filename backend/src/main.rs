mod config; mod crypto; mod log; mod chat; mod captcha; mod security; mod rpc; mod tui; mod tunnel; mod memory;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use config::Config;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use tunnel::{Github, SharedChild};
use zeroize::Zeroize;
#[derive(Parser)]
#[command(name = "ccenter", version, about = "E2E-encrypted laptop tunnel + stress-test server")]
struct Cli { #[command(subcommand)] cmd: Option<Cmd> }
#[derive(Subcommand)]
enum Cmd { Run, Keygen, Doctor, Url }
fn main() -> Result<()> {
    let cfg = Config::load()?;
    match Cli::parse().cmd.unwrap_or(Cmd::Run) {
        Cmd::Run => run(cfg),
        Cmd::Keygen => keygen(),
        Cmd::Doctor => doctor(cfg),
        Cmd::Url => {
            let p = config::state_path("tunnel.txt");
            let s = std::fs::read_to_string(p).or_else(|_| std::fs::read_to_string("tunnel.txt")).unwrap_or_default();
            print!("{s}");
            Ok(())
        }
    }
}
fn token() -> Result<String> {
    if let Ok(t) = std::env::var("GH_TOKEN") { if !t.is_empty() { return Ok(t); } }
    let out = Command::new("gh").args(["auth", "token"]).output().context("gh auth token (run: gh auth login)")?;
    anyhow::ensure!(out.status.success(), "gh auth token failed — run: gh auth login");
    Ok(String::from_utf8(out.stdout)?.trim().to_string())
}
fn parse_listen_fd(raw: &str) -> Result<std::os::unix::io::RawFd> {
    let fd: std::os::unix::io::RawFd = raw.parse().context("invalid CCENTER_LISTEN_FD")?;
    anyhow::ensure!(fd >= 3, "CCENTER_LISTEN_FD must be >= 3");
    Ok(fd)
}
fn run(cfg: Config) -> Result<()> {
    crypto::init();security::harden()?;if config::state_path("captcha.off").exists() { log::log("sys", "WRN captcha disabled (captcha.off present)"); }
    log::tail_file("supervisor.log", "supervisor");
    let sk = crypto::load_secret()?;
    let gh = Arc::new(Github { owner: cfg.owner.clone(), repo: cfg.repo.clone(), token: token()? });
    let shared: SharedChild = Arc::new(Mutex::new(None));
    let shutdown = Arc::new(AtomicBool::new(false));
    let handoff = Arc::new(rpc::Handoff::new());
    let listener = match std::env::var("CCENTER_LISTEN_FD") {
        Ok(raw) => {
            let fd = parse_listen_fd(&raw)?;{ let mut s: libc::stat = unsafe { std::mem::zeroed() }; anyhow::ensure!(unsafe { libc::fstat(fd, &mut s) } == 0 && (s.st_mode & libc::S_IFMT) == libc::S_IFSOCK, "CCENTER_LISTEN_FD is not a socket"); }unsafe { <std::net::TcpListener as std::os::unix::io::FromRawFd>::from_raw_fd(fd) }
        }
        Err(_) => std::net::TcpListener::bind((
            "127.0.0.1",
            std::env::var("CCENTER_RPC_PORT").ok().and_then(|x| x.parse().ok()).unwrap_or(cfg.port),
        ))?,
    };
    let listen_fd = std::os::unix::io::AsRawFd::as_raw_fd(&listener);
    let app_hash = config::app_hash();
    log::log("sys", &format!("build hash: {app_hash}"));
    { let origin = cfg.origin(); let sh = shutdown.clone(); let ho = handoff.clone();
      std::thread::spawn(move || { if let Err(e) = rpc::serve(listener, origin, sk, app_hash, sh, ho) { log::log("fail", &format!("rpc: {e}")); } }); }
    tunnel::run(cfg.port, shared.clone(), shutdown.clone(), gh, cfg.site());
    log::log("sys", "console ready — 'help' for commands, Esc/Ctrl+C to quit");
    tui::run(shutdown.clone(), shared.clone(), cfg.port, listen_fd, handoff.clone())?;
    shutdown.store(true, SeqCst);
    // Give polling clients a brief grace window to observe X-Server-Shutdown: 1 and reload.
    std::thread::sleep(std::time::Duration::from_millis(1200));
    if let Some(pid) = *shared.lock().unwrap_or_else(|e| e.into_inner()) { unsafe { libc::kill(pid as i32, libc::SIGTERM); } }
    Ok(())
}
fn keygen() -> Result<()> {
    crypto::init();
    let (pk, mut sk) = crypto::keygen();
    std::fs::create_dir_all("keys")?;
    let mut contents = format!("{sk}\n");
    sk.zeroize();
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions("keys/laptop.key", std::fs::Permissions::from_mode(0o600)); }let res = (|| -> std::io::Result<()> { use std::io::Write; let mut o = std::fs::OpenOptions::new(); o.write(true).create(true).truncate(true); #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); } let mut f = o.open("keys/laptop.key")?; f.write_all(contents.as_bytes()) })();contents.zeroize();res?;
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions("keys/laptop.key", std::fs::Permissions::from_mode(0o600))?; }
    std::fs::write("frontend/src/pinned.mjs", format!("export const LAPTOP_PUB_B64 = \"{pk}\";\n"))?;
    log::log("ok", "keypair written — rebuild + push the frontend");
    Ok(())
}
fn doctor(cfg: Config) -> Result<()> {
    let check = |name: &str, ok: bool, hint: &str| {
        if ok { log::log("ok", name); } else { log::log("fail", &format!("{name} — {hint}")); }
    };
    check("keys/laptop.key", std::path::Path::new("keys/laptop.key").exists(), "run: ccenter keygen");
    check("cloudflared", Command::new("cloudflared").arg("--version").output().map(|o| o.status.success()).unwrap_or(false), "install cloudflared");
    check("gh token", token().is_ok(), "run: gh auth login");
    check("port free", std::net::TcpListener::bind(("127.0.0.1", cfg.port)).is_ok(), "old server holding the port?");
    { use base64::Engine as _; let pin_ok = (|| { let sk = crypto::load_secret().ok()?; let pk = sk.public_key(); let b64 = base64::engine::general_purpose::STANDARD.encode(pk.as_ref()); let pin = std::fs::read_to_string("frontend/src/pinned.mjs").ok()?; Some(pin.contains(&b64)) })().unwrap_or(false); check("pinned key matches laptop.key", pin_ok, "ccenter keygen, then rebuild + push frontend"); }check("git remote", Command::new("git").args(["remote", "get-url", "origin"]).output().map(|o| o.status.success()).unwrap_or(false), "git remote add origin …");
    log::log("sys", &format!("site → {}", cfg.site()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_listen_fd_rejects_bad_and_stdio_fds() {
        for bad in ["", "abc", "-1", "0", "1", "2", "999999999999"] {
            assert!(parse_listen_fd(bad).is_err(), "expected err for {bad:?}");
        }
        assert_eq!(parse_listen_fd("3").unwrap(), 3);
        assert_eq!(parse_listen_fd("42").unwrap(), 42);
    }
}
