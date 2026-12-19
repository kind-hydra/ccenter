#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

( cd backend && cargo add ratatui@0.29 crossterm@0.28 && cargo remove owo-colors ctrlc )

cat > backend/src/log.rs <<'EOF'
use std::sync::{Mutex, OnceLock};
#[derive(Clone, Copy, PartialEq)]
pub enum Level { Info, Warn, Error }
#[derive(Clone)]
pub struct Entry { pub tag: String, pub msg: String, pub level: Level }
static STORE: OnceLock<Mutex<Vec<Entry>>> = OnceLock::new();
static ALERT: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();
fn store() -> &'static Mutex<Vec<Entry>> { STORE.get_or_init(|| Mutex::new(Vec::new())) }
fn alert() -> &'static Mutex<Option<(String, String)>> { ALERT.get_or_init(|| Mutex::new(None)) }
pub fn log(tag: &str, msg: &str) {
    let msg = sanitize(msg);
    let level = classify(tag, &msg);
    if level == Level::Error { *alert().lock().unwrap() = Some((tag.to_string(), msg.clone())); }
    let mut s = store().lock().unwrap();
    s.push(Entry { tag: tag.to_string(), msg, level });
    if s.len() > 5000 { let n = s.len() - 5000; s.drain(0..n); }
}
pub fn snapshot() -> Vec<Entry> { store().lock().unwrap().clone() }
pub fn take_alert() -> Option<(String, String)> { alert().lock().unwrap().clone() }
pub fn clear() { store().lock().unwrap().clear(); *alert().lock().unwrap() = None; }
fn sanitize(msg: &str) -> String {
    let mut out = String::new(); let mut it = msg.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' { if it.peek() == Some(&'[') { it.next(); while let Some(&n) = it.peek() { it.next(); if n.is_ascii_alphabetic() { break; } } } continue; }
        if c == '\r' || c == '\n' || (c.is_control() && c != '\t') { continue; }
        out.push(c);
    }
    out.trim().to_string()
}
fn classify(tag: &str, msg: &str) -> Level {
    if tag == "fail" || msg.contains("bad-mac") || msg.contains("rate-limited") || msg.contains("pow-fail") || msg.contains("failed") || msg.contains("ERR") { Level::Error }
    else if msg.contains("WRN") || msg.contains("retry") || msg.contains("restarting") { Level::Warn }
    else { Level::Info }
}
EOF

cat > backend/src/tui.rs <<'EOF'
use crate::{log, tunnel::SharedChild};
use anyhow::Result;
use crossterm::{event::{self, Event, KeyCode, KeyModifiers}, execute, terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen}};
use ratatui::{backend::CrosstermBackend, layout::{Constraint, Direction, Layout}, style::{Color, Modifier, Style}, text::{Line, Span}, widgets::{Paragraph, Tabs}, Terminal};
use std::io;
use std::sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc};
use std::time::Duration;
const TABS: &[&str] = &["all", "tunnel", "rpc", "github", "sys", "attest"];
pub fn run(shutdown: Arc<AtomicBool>, shared: SharedChild, port: u16) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let mut term = Terminal::new(CrosstermBackend::new(stdout))?;
    let (mut tab, mut input, mut back) = (0usize, String::new(), 0u16);
    let mut alert: Option<(String, String)> = None;
    let res = loop {
        if shutdown.load(SeqCst) { break Ok(()); }
        if let Some(a) = log::take_alert() { alert = Some(a); }
        let entries = log::snapshot();
        let filtered: Vec<&log::Entry> = entries.iter().filter(|e| tab == 0 || e.tag == TABS[tab]).collect();
        term.draw(|f| {
            let area = f.area();
            let ha = alert.is_some();
            let ch = Layout::default().direction(Direction::Vertical)
                .constraints([Constraint::Length(1), Constraint::Length(if ha { 1 } else { 0 }), Constraint::Min(3), Constraint::Length(1)]).split(area);
            let titles: Vec<Line> = TABS.iter().map(|t| Line::from(*t)).collect();
            f.render_widget(Tabs::new(titles).select(tab).style(Style::default().fg(Color::DarkGray))
                .highlight_style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)), ch[0]);
            if let Some((ctx, msg)) = &alert {
                f.render_widget(Paragraph::new(Line::from(Span::styled(format!(" ⚠ [{}] {}", ctx, msg),
                    Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)))), ch[1]);
            }
            let h = ch[2].height as usize; let total = filtered.len();
            let off = if back == 0 { total.saturating_sub(h) } else { total.saturating_sub(h).saturating_sub(back as usize) };
            let lines: Vec<Line> = filtered.iter().skip(off).take(h).map(|e| {
                let c = match e.level { log::Level::Error => Color::Red, log::Level::Warn => Color::Yellow, _ => Color::Gray };
                Line::from(vec![Span::styled(format!("[{}] ", e.tag), Style::default().fg(Color::DarkGray)), Span::styled(e.msg.clone(), Style::default().fg(c))])
            }).collect();
            f.render_widget(Paragraph::new(lines), ch[2]);
            f.render_widget(Paragraph::new(Line::from(vec![Span::styled("> ", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)), Span::raw(input.clone())])), ch[3]);
            f.set_cursor_position((ch[3].x + 2 + input.len() as u16, ch[3].y));
        })?;
        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(k) = event::read()? {
                if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') { break Ok(()); }
                match k.code {
                    KeyCode::Left => { tab = (tab + TABS.len() - 1) % TABS.len(); back = 0; }
                    KeyCode::Right => { tab = (tab + 1) % TABS.len(); back = 0; }
                    KeyCode::Up => back = back.saturating_add(1),
                    KeyCode::Down => back = back.saturating_sub(1),
                    KeyCode::PageUp => back = back.saturating_add(10),
                    KeyCode::PageDown => back = back.saturating_sub(10),
                    KeyCode::Enter => { if command(&input, &shared, port) { break Ok(()); } input.clear(); }
                    KeyCode::Backspace => { input.pop(); }
                    KeyCode::Char(c) => input.push(c),
                    KeyCode::Esc => break Ok(()),
                    _ => {}
                }
            }
        }
    };
    disable_raw_mode()?;
    execute!(term.backend_mut(), LeaveAlternateScreen)?;
    res
}
fn command(cmd: &str, shared: &SharedChild, port: u16) -> bool {
    match cmd.trim() {
        "" => {}
        "help" => log::log("sys", "commands: help | url | status | clear | restart | quit"),
        "url" => log::log("sys", &format!("tunnel: {}", std::fs::read_to_string("tunnel.txt").unwrap_or_default().trim())),
        "status" => log::log("sys", &format!("backend={} port={} logs={}", std::env::var("TUNNEL").unwrap_or_else(|_| "se".into()), port, log::snapshot().len())),
        "clear" => log::clear(),
        "restart" => { if let Some(c) = shared.lock().unwrap().as_mut() { let _ = c.kill(); } log::log("tunnel", "restarting…"); }
        "quit" | "exit" => return true,
        c => log::log("sys", &format!("unknown command: {c} (try 'help')")),
    }
    false
}
EOF

python3 - <<'PY'
import re
p="backend/src/main.rs"; s=open(p).read()
s=s.replace("mod config; mod crypto; mod log; mod rpc; mod tunnel;","mod config; mod crypto; mod log; mod rpc; mod tui; mod tunnel;",1)
s=re.sub(r'    \{ let sh = shutdown\.clone\(\); let ch = shared\.clone\(\);\n      ctrlc::set_handler\(move \|\| \{.*?\}\)\?; \}\n','',s,flags=re.S)
s=s.replace('std::process::exit(1); } }); }','} }); }',1)
s=s.replace('''    log::log("sys", "up — Ctrl+C stops everything");
    loop { if shutdown.load(SeqCst) { break; } std::thread::sleep(Duration::from_secs(1)); }
    Ok(())''',
'''    log::log("sys", "console ready — 'help' for commands, Esc/Ctrl+C to quit");
    tui::run(shutdown.clone(), shared.clone(), cfg.port)?;
    shutdown.store(true, SeqCst);
    if let Some(c) = shared.lock().unwrap().as_mut() { let _ = c.kill(); }
    Ok(())''',1)
open(p,"w").write(s); print("main wired")
PY

cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "interactive TUI console: scrolling logs, > prompt, arrow-switch contexts, error alerts" && git push
echo "DONE — npm start"
