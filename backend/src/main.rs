mod config; mod crypto; mod log; mod chat; mod rpc; mod tui; mod tunnel;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use config::Config;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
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
    let listener = match std::env::var("CCENTER_LISTEN_FD") { Ok(fd) => unsafe { <std::net::TcpListener as std::os::unix::io::FromRawFd>::from_raw_fd(fd.parse().unwrap_or(0)) }, Err(_) => std::net::TcpListener::bind(("127.0.0.1", cfg.port))? };
    let listen_fd = std::os::unix::io::AsRawFd::as_raw_fd(&listener);
    let listener = match std::env::var("CCENTER_LISTEN_FD") { Ok(fd) => unsafe { <std::net::TcpListener as std::os::unix::io::FromRawFd>::from_raw_fd(fd.parse().unwrap_or(0)) }, Err(_) => std::net::TcpListener::bind(("127.0.0.1", cfg.port))? };
    let listen_fd = std::os::unix::io::AsRawFd::as_raw_fd(&listener);
    { let origin = cfg.origin();
      std::thread::spawn(move || { if let Err(e) = rpc::serve(listener, origin, sk) { log::log("fail", &format!("rpc: {e}")); } }); }
    tunnel::run(cfg.port, shared.clone(), shutdown.clone(), gh, cfg.site());
    log::log("sys", "console ready — 'help' for commands, Esc/Ctrl+C to quit");
    tui::run(shutdown.clone(), shared.clone(), cfg.port, listen_fd)?;
    shutdown.store(true, SeqCst);
    if let Some(pid) = *shared.lock().unwrap() { unsafe { libc::kill(pid as i32, libc::SIGTERM); } }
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
