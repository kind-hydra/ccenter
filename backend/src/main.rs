mod config; mod crypto; mod users; mod captcha; mod http;
mod rpc; mod tunnel;
use anyhow::Result;
use clap::{ArgAction, Parser, Subcommand};
use config::Config;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zeroize::Zeroize;

pub static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn on_sig(_: libc::c_int) { STOP.store(true, SeqCst); }

#[derive(Parser)]
#[command(name = "ccenter", version, about = "verification tunnel server")]
struct Cli {
    /// Increase diagnostic output
    #[arg(short = 'v', long = "verbose", global = true, action = ArgAction::Count)]
    verbose: u8,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}
#[derive(Subcommand)]
enum Cmd {
    /// Start the verification tunnel server
    Run,
    /// Generate a laptop keypair
    Keygen,
    /// Check the local configuration and state
    Doctor,
}
fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd.unwrap_or(Cmd::Run) {
        Cmd::Run => run(Config::load()?, cli.verbose),
        Cmd::Keygen => keygen(),
        Cmd::Doctor => doctor(),
    }
}
fn run(cfg: Config, verbose: u8) -> Result<()> {
    if verbose > 0 { eprintln!("ccenter verbose level: {verbose}"); }
    crypto::init();
    unsafe {
        let mut lim = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) == 0 {
            let want = lim.rlim_max.min(65536).max(lim.rlim_cur);
            lim.rlim_cur = want;
            libc::setrlimit(libc::RLIMIT_NOFILE, &lim);
            eprintln!("nofile limit: {want}");
        }
    }
    unsafe {
        libc::signal(libc::SIGTERM, on_sig as extern "C" fn(libc::c_int) as libc::sighandler_t);
        libc::signal(libc::SIGINT,  on_sig as extern "C" fn(libc::c_int) as libc::sighandler_t);
    }
    let sk = crypto::load_secret()?;
    let port = std::env::var("CCENTER_RPC_PORT").ok().and_then(|x| x.parse().ok()).unwrap_or(cfg.port);
    let listener = std::net::TcpListener::bind(("127.0.0.1", port))?;
    let app_hash = config::app_hash();
    let origin = cfg.origin();
    let shared: Arc<Mutex<Option<u32>>> = Arc::new(Mutex::new(None));
    {
      std::thread::spawn(move || { if let Err(e) = rpc::serve(listener, origin, sk, app_hash) { eprintln!("rpc: {e}"); } }); }
    tunnel::run(port, shared.clone());
    while !STOP.load(SeqCst) { std::thread::sleep(Duration::from_millis(200)); }
    if let Some(pid) = *shared.lock().unwrap_or_else(|e| e.into_inner()) {
        unsafe { libc::kill(-(pid as libc::pid_t), libc::SIGTERM); }
    }
    std::thread::sleep(Duration::from_millis(400));
    Ok(())
}
fn doctor() -> Result<()> {
    let cfg = Config::load()?;
    println!("config: ccenter.toml");
    println!("owner: {}", cfg.owner);
    println!("repo: {}", cfg.repo);
    println!("port: {}", cfg.port);
    println!("origin: {}", cfg.origin());
    println!("state: {}", config::state_dir().display());
    Ok(())
}
fn keygen() -> Result<()> {
    crypto::init();
    let (pk, mut sk) = crypto::keygen();
    std::fs::create_dir_all("keys")?;
    let mut contents = format!("{sk}"); sk.zeroize();
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions("keys/laptop.key", std::fs::Permissions::from_mode(0o600)); }
    let res = (|| -> std::io::Result<()> { use std::io::Write; let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
        let mut f = o.open("keys/laptop.key")?; f.write_all(contents.as_bytes()) })();
    contents.zeroize(); res?;
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions("keys/laptop.key", std::fs::Permissions::from_mode(0o600))?; }
    let _ = std::fs::create_dir_all("frontend/src");
    std::fs::write("frontend/src/pinned.mjs", format!("export const LAPTOP_PUB_B64 = \"{pk}\";\n"))?;
    println!("public key: {pk}");
    println!("wrote keys/laptop.key + frontend/src/pinned.mjs — rebuild & push frontend");
    Ok(())
}

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_accepts_verbose_flag() {
        let cli = Cli::try_parse_from(["ccenter", "-vv", "run"]).unwrap();
        assert_eq!(cli.verbose, 2);
        assert!(matches!(cli.cmd, Some(Cmd::Run)));
    }

    #[test]
    fn cli_accepts_verbose_before_subcommand() {
        let cli = Cli::try_parse_from(["ccenter", "--verbose", "keygen"]).unwrap();
        assert_eq!(cli.verbose, 1);
        assert!(matches!(cli.cmd, Some(Cmd::Keygen)));
    }
}
