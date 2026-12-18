mod config; mod crypto; mod log; mod rpc; mod tunnel;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use config::Config;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tunnel::{Github, SharedChild};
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
        Cmd::Url => { print!("{}", std::fs::read_to_string("tunnel.txt").unwrap_or_default()); Ok(()) }
    }
}
fn token() -> Result<String> {
    if let Ok(t) = std::env::var("GH_TOKEN") { if !t.is_empty() { return Ok(t); } }
    let out = Command::new("gh").args(["auth", "token"]).output().context("gh auth token (run: gh auth login)")?;
    anyhow::ensure!(out.status.success(), "gh auth token failed — run: gh auth login");
    Ok(String::from_utf8(out.stdout)?.trim().to_string())
}
fn run(cfg: Config) -> Result<()> {
    crypto::init();
    let sk = crypto::load_secret()?;
    let gh = Arc::new(Github { owner: cfg.owner.clone(), repo: cfg.repo.clone(), token: token()? });
    let shared: SharedChild = Arc::new(Mutex::new(None));
    let shutdown = Arc::new(AtomicBool::new(false));
    { let sh = shutdown.clone(); let ch = shared.clone();
      ctrlc::set_handler(move || {
          sh.store(true, SeqCst);
          if let Some(c) = ch.lock().unwrap().as_mut() { let _ = c.kill(); }
          log::log("sys", "shutting down");
          std::process::exit(0);
      })?; }
    { let origin = cfg.origin(); let port = cfg.port;
      std::thread::spawn(move || { if let Err(e) = rpc::serve(port, origin, sk) { log::log("fail", &format!("rpc: {e}")); std::process::exit(1); } }); }
    tunnel::run(cfg.port, shared.clone(), shutdown.clone(), gh, cfg.site());
    log::log("sys", "up — Ctrl+C stops everything");
    loop { if shutdown.load(SeqCst) { break; } std::thread::sleep(Duration::from_secs(1)); }
    Ok(())
}
fn keygen() -> Result<()> {
    crypto::init();
    let (pk, sk) = crypto::keygen();
    std::fs::create_dir_all("keys")?;
    std::fs::write("keys/laptop.key", format!("{sk}\n"))?;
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
    check("git remote", Command::new("git").args(["remote", "get-url", "origin"]).output().map(|o| o.status.success()).unwrap_or(false), "git remote add origin …");
    log::log("sys", &format!("site → {}", cfg.site()));
    Ok(())
}
