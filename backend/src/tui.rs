use crate::{log, tunnel::SharedChild};
use anyhow::Result;
use crossterm::{event::{self, Event, KeyCode, KeyModifiers, MouseEvent, MouseEventKind, EnableMouseCapture, DisableMouseCapture}, execute, terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen}};
use ratatui::{backend::CrosstermBackend, layout::{Constraint, Direction, Layout}, style::{Color, Modifier, Style}, text::{Line, Span}, widgets::{Paragraph, Tabs}, Terminal};
use std::io;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::sync::{atomic::{AtomicBool, AtomicI32, Ordering::SeqCst}, Arc, Mutex};
use std::time::{Duration, Instant};

/// In-flight `reload` build. cargo runs on a background thread so the TUI keeps
/// drawing, streaming build logs, and honoring keys while it compiles.
struct Reload {
    finished: AtomicBool,
    success: AtomicBool,
    cancelled: AtomicBool,
    child_pid: AtomicI32,
    exe: Mutex<Option<PathBuf>>,
}

fn start_reload() -> Arc<Reload> {
    let r = Arc::new(Reload {
        finished: AtomicBool::new(false),
        success: AtomicBool::new(false),
        cancelled: AtomicBool::new(false),
        child_pid: AtomicI32::new(0),
        exe: Mutex::new(None),
    });
    let spawn = std::process::Command::new("cargo")
        .args(["build", "--release", "--manifest-path", "backend/Cargo.toml", "--message-format=json-render-diagnostics"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .process_group(0) // own group so cancel kills cargo + its rustc children
        .spawn();
    let mut child = match spawn {
        Ok(c) => c,
        Err(e) => {
            log::log("fail", &format!("cargo spawn: {e}"));
            r.success.store(false, SeqCst);
            r.finished.store(true, SeqCst);
            return r;
        }
    };
    r.child_pid.store(child.id() as i32, SeqCst);
    let stderr = match child.stderr.take() {
        Some(s) => s,
        None => {
            r.success.store(false, SeqCst);
            r.finished.store(true, SeqCst);
            return r;
        }
    };
    let stdout = child.stdout.take();
    // stdout carries JSON artifacts; capture the freshly linked executable path.
    // (current_exe() becomes "…ccenter (deleted)" once cargo relinks the binary.)
    let rr2 = r.clone();
    let out_reader = std::thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        if let Some(so) = stdout {
            for line in BufReader::new(so).lines().flatten() {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                    if v["reason"] == "compiler-artifact" {
                        if let Some(exe) = v["executable"].as_str() {
                            *rr2.exe.lock().unwrap_or_else(|e| e.into_inner()) = Some(PathBuf::from(exe));
                        }
                    }
                }
            }
        }
    });
    let rr = r.clone();
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        let reader = BufReader::new(stderr);
        for line in reader.lines() {
            if rr.cancelled.load(SeqCst) { break; }
            match line {
                Ok(l) => { let t = l.trim(); if !t.is_empty() { log::log("build", t); } }
                Err(_) => break,
            }
        }
        let ok = matches!(child.wait(), Ok(s) if s.success()) && !rr.cancelled.load(SeqCst);
        let _ = out_reader.join();
        if ok { log::log("build", "build ok — restarting…"); }
        rr.success.store(ok, SeqCst);
        rr.finished.store(true, SeqCst);
    });
    r
}

fn cancel_reload(r: &Reload) {
    r.cancelled.store(true, SeqCst);
    let pid = r.child_pid.load(SeqCst);
    if pid > 0 { unsafe { libc::kill(-pid, libc::SIGKILL); } }
}

/// Pick a path that actually exists: the fresh cargo artifact first, then
/// current_exe with the " (deleted)" suffix stripped, then known build paths.
fn resolve_exe(hint: Option<PathBuf>) -> PathBuf {
    if let Some(p) = hint { if p.exists() { return p; } }
    if let Ok(p) = std::env::current_exe() {
        let s = p.to_string_lossy().into_owned();
        if let Some(clean) = s.strip_suffix(" (deleted)") {
            let cp = PathBuf::from(clean);
            if cp.exists() { return cp; }
        }
        if p.exists() { return p; }
    }
    for cand in ["backend/target/release/ccenter", "target/release/ccenter"] {
        let pb = PathBuf::from(cand);
        if pb.exists() { return pb; }
    }
    PathBuf::from("backend/target/release/ccenter")
}

/// Replace the process with the freshly built binary. Only returns on failure.
fn try_exec(listen_fd: i32, shared: &SharedChild, hint: Option<PathBuf>) -> io::Error {
    unsafe { libc::fcntl(listen_fd, libc::F_SETFD, 0); }
    let exe = resolve_exe(hint);
    log::log("sys", &format!("exec {}", exe.display()));
    let pid = *shared.lock().unwrap_or_else(|e| e.into_inner());
    let mut cmd = std::process::Command::new(&exe);
    cmd.arg("run").env("CCENTER_LISTEN_FD", listen_fd.to_string());
    if let Some(p) = pid { cmd.env("CCENTER_SSH_PID", p.to_string()); }
    let _ = disable_raw_mode();
    let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
    cmd.exec()
}

pub fn run(shutdown: Arc<AtomicBool>, shared: SharedChild, port: u16, listen_fd: i32, handoff: Arc<crate::rpc::Handoff>) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let mut term = Terminal::new(CrosstermBackend::new(stdout))?;
    let (mut input, mut back) = (String::new(), 0u16);
    let mut sel = String::from("all");
    let mut alert: Option<(String, String)> = None;
    let mut reload: Option<Arc<Reload>> = None;
    let mut handoff_pending = false;
    let mut handoff_deadline = Instant::now();
    let mut pending_exe: Option<std::path::PathBuf> = None;
    let res = loop {
        if shutdown.load(SeqCst) { break Ok(()); }
        // Finish a background reload without ever blocking the draw loop.
        let st = reload.as_ref().map(|r| (
            r.finished.load(SeqCst),
            r.success.load(SeqCst),
            r.cancelled.load(SeqCst),
            r.exe.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        ));
        if let Some((fin, ok, cancelled, exe_hint)) = st {
            if fin {
                if ok {
                    pending_exe = exe_hint;
                    handoff.request.store(true, SeqCst);
                    handoff_pending = true;
                    handoff_deadline = Instant::now() + Duration::from_secs(7);
                    log::log("sys", "draining requests (<=5s) then handing off memory…");
                } else if !cancelled {
                    log::log("fail", "reload build failed — staying on current binary");
                }
                reload = None;
            }
        }
        if handoff_pending && (handoff.ready.load(SeqCst) || Instant::now() >= handoff_deadline) {
            handoff_pending = false;
            let err = try_exec(listen_fd, &shared, pending_exe.take());
            let _ = enable_raw_mode();
            let _ = execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture);
            let _ = term.clear();
            handoff.request.store(false, SeqCst);
            handoff.ready.store(false, SeqCst);
            log::log("fail", &format!("exec failed: {err}"));
        }
        if let Some(a) = log::take_alert() { alert = Some(a); }
        let entries = log::snapshot();
        let mut tags: Vec<String> = entries.iter().map(|e| e.tag.clone()).collect(); tags.sort(); tags.dedup();
        let mut tabs: Vec<String> = vec!["all".into()]; tabs.extend(tags);
        let idx = tabs.iter().position(|t| *t == sel).unwrap_or(0);
        let filtered: Vec<&log::Entry> = if idx == 0 { entries.iter().collect() } else { entries.iter().filter(|e| e.tag == sel).collect() };
        let reloading = reload.is_some();
        let hint = if reloading { "  (rebuilding… Esc cancels)" } else { "  (←/→ logs · wheel/↑↓ scroll)" };
        term.draw(|f| {
            let area = f.area();
            let ha = alert.is_some();
            let ch = Layout::default().direction(Direction::Vertical)
                .constraints([Constraint::Length(1), Constraint::Length(if ha { 1 } else { 0 }), Constraint::Min(3), Constraint::Length(1)]).split(area);
            let titles: Vec<Line> = tabs.iter().map(|t| Line::from(t.clone())).collect();
            f.render_widget(Tabs::new(titles).select(idx).style(Style::default().fg(Color::DarkGray))
                .highlight_style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)), ch[0]);
            if let Some((ctx, msg)) = &alert {
                f.render_widget(Paragraph::new(Line::from(Span::styled(format!(" ⚠ [{}] {}", ctx, msg),
                    Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)))), ch[1]);
            }
            let h = ch[2].height as usize; let total = filtered.len();
            let off = if back == 0 { total.saturating_sub(h) } else { total.saturating_sub(h).saturating_sub(back as usize) };
            let lines: Vec<Line> = filtered.iter().skip(off).take(h).map(|e| {
                let c = match e.level { log::Level::Error => Color::Red, log::Level::Warn => Color::Yellow, _ => Color::Gray };
                Line::from(vec![Span::styled(format!("{} [{}] ", log::fmt_time(e.ts), e.tag), Style::default().fg(Color::DarkGray)), Span::styled(e.msg.clone(), Style::default().fg(c))])
            }).collect();
            f.render_widget(Paragraph::new(lines), ch[2]);
            f.render_widget(Paragraph::new(Line::from(vec![Span::styled("> ", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)), Span::raw(input.clone()),
                Span::styled(hint, Style::default().fg(Color::DarkGray))])), ch[3]);
            f.set_cursor_position((ch[3].x + 2 + input.len() as u16, ch[3].y));
        })?;
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(k) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
                        if let Some(r) = &reload { cancel_reload(r); }
                        break Ok(());
                    }
                    match k.code {
                        KeyCode::Left => { sel = tabs[(idx + tabs.len() - 1) % tabs.len()].clone(); back = 0; }
                        KeyCode::Right => { sel = tabs[(idx + 1) % tabs.len()].clone(); back = 0; }
                        KeyCode::Up => back = back.saturating_add(1),
                        KeyCode::Down => back = back.saturating_sub(1),
                        KeyCode::PageUp => back = back.saturating_add(10),
                        KeyCode::PageDown => back = back.saturating_sub(10),
                        KeyCode::Home => back = u16::MAX,
                        KeyCode::End => back = 0,
                        KeyCode::Enter => { if command(&input, &shared, port, listen_fd, &mut reload) { break Ok(()); } input.clear(); }
                        KeyCode::Backspace => { input.pop(); }
                        KeyCode::Char(c) => input.push(c),
                        KeyCode::Esc => {
                            if reload.is_some() {
                                if let Some(r) = &reload { cancel_reload(r); }
                                reload = None;
                                log::log("sys", "reload cancelled");
                            } else { break Ok(()); }
                        }
                        _ => {}
                    }
                }
                Event::Mouse(MouseEvent { kind: MouseEventKind::ScrollUp, .. }) => back = back.saturating_add(3),
                Event::Mouse(MouseEvent { kind: MouseEventKind::ScrollDown, .. }) => back = back.saturating_sub(3),
                _ => {}
            }
        }
    };
    if let Some(r) = &reload { cancel_reload(r); }
    disable_raw_mode()?;
    execute!(term.backend_mut(), LeaveAlternateScreen, DisableMouseCapture)?;
    res
}

fn command(cmd: &str, shared: &SharedChild, port: u16, listen_fd: i32, reload: &mut Option<Arc<Reload>>) -> bool {
    match cmd.trim() {
        "" => {}
        "help" => log::log("sys", "commands: help | url | status | captcha | clear | restart | reload | quit"),
        "url" => {
            let s = std::fs::read_to_string(crate::config::state_path("tunnel.txt"))
                .or_else(|_| std::fs::read_to_string("tunnel.txt"))
                .unwrap_or_default();
            log::log("sys", &format!("tunnel: {}", s.trim()));
        }
        "status" => log::log("sys", &format!("backend={} port={} logs={} reloading={}", std::env::var("TUNNEL").unwrap_or_else(|_| "se".into()), port, log::snapshot().len(), reload.is_some())),
        "clear" => log::clear(),
        "restart" => { if let Some(pid) = *shared.lock().unwrap_or_else(|e| e.into_inner()) { unsafe { libc::kill(pid as i32, libc::SIGTERM); } } log::log("tunnel", "restarting…"); }
        "reload" => {
            if reload.is_some() { log::log("sys", "already rebuilding — Esc to cancel"); return false; }
            if listen_fd < 3 { log::log("fail", "invalid listen fd"); return false; }
            log::log("sys", "rebuilding in background — watch the build tab, Esc to cancel");
            *reload = Some(start_reload());
        }
        "captcha" => {
let p = std::path::Path::new("captcha.off");
if p.exists() { let _ = std::fs::remove_file(p); log::log("sys", "captchas ENABLED (strict checking)"); }
else { let _ = std::fs::write(p, b""); log::log("sys", "captchas DISABLED (any answer accepted)"); }
}
"quit" | "exit" => return true,
        c => log::log("sys", &format!("unknown command: {c} (try 'help')")),
    }
    false
}
