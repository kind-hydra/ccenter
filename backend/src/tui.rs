use crate::{log, tunnel::SharedChild};
use anyhow::Result;
use crossterm::{event::{self, Event, KeyCode, KeyModifiers, MouseEvent, MouseEventKind, EnableMouseCapture, DisableMouseCapture}, execute, terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen}};
use ratatui::{backend::CrosstermBackend, layout::{Constraint, Direction, Layout}, style::{Color, Modifier, Style}, text::{Line, Span}, widgets::{Paragraph, Tabs}, Terminal};
use std::io;
use std::sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc};
use std::time::Duration;
pub fn run(shutdown: Arc<AtomicBool>, shared: SharedChild, port: u16, listen_fd: i32) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let mut term = Terminal::new(CrosstermBackend::new(stdout))?;
    let (mut input, mut back) = (String::new(), 0u16);
    let mut sel = String::from("all");
    let mut alert: Option<(String, String)> = None;
    let res = loop {
        if shutdown.load(SeqCst) { break Ok(()); }
        if let Some(a) = log::take_alert() { alert = Some(a); }
        let entries = log::snapshot();
        let mut tags: Vec<String> = entries.iter().map(|e| e.tag.clone()).collect(); tags.sort(); tags.dedup();
        let mut tabs: Vec<String> = vec!["all".into()]; tabs.extend(tags);
        let idx = tabs.iter().position(|t| *t == sel).unwrap_or(0);
        let filtered: Vec<&log::Entry> = if idx == 0 { entries.iter().collect() } else { entries.iter().filter(|e| e.tag == sel).collect() };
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
                Line::from(vec![Span::styled(format!("[{}] ", e.tag), Style::default().fg(Color::DarkGray)), Span::styled(e.msg.clone(), Style::default().fg(c))])
            }).collect();
            f.render_widget(Paragraph::new(lines), ch[2]);
            f.render_widget(Paragraph::new(Line::from(vec![Span::styled("> ", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)), Span::raw(input.clone()),
                Span::styled("  (←/→ logs · wheel/↑↓ scroll)", Style::default().fg(Color::DarkGray))])), ch[3]);
            f.set_cursor_position((ch[3].x + 2 + input.len() as u16, ch[3].y));
        })?;
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(k) => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') { break Ok(()); }
                    match k.code {
                        KeyCode::Left => { sel = tabs[(idx + tabs.len() - 1) % tabs.len()].clone(); back = 0; }
                        KeyCode::Right => { sel = tabs[(idx + 1) % tabs.len()].clone(); back = 0; }
                        KeyCode::Up => back = back.saturating_add(1),
                        KeyCode::Down => back = back.saturating_sub(1),
                        KeyCode::PageUp => back = back.saturating_add(10),
                        KeyCode::PageDown => back = back.saturating_sub(10),
                        KeyCode::Home => back = u16::MAX,
                        KeyCode::End => back = 0,
                        KeyCode::Enter => { if command(&input, &shared, port, listen_fd) { break Ok(()); } input.clear(); }
                        KeyCode::Backspace => { input.pop(); }
                        KeyCode::Char(c) => input.push(c),
                        KeyCode::Esc => break Ok(()),
                        _ => {}
                    }
                }
                Event::Mouse(MouseEvent { kind: MouseEventKind::ScrollUp, .. }) => back = back.saturating_add(3),
                Event::Mouse(MouseEvent { kind: MouseEventKind::ScrollDown, .. }) => back = back.saturating_sub(3),
                _ => {}
            }
        }
    };
    disable_raw_mode()?;
    execute!(term.backend_mut(), LeaveAlternateScreen, DisableMouseCapture)?;
    res
}
fn command(cmd: &str, shared: &SharedChild, port: u16, listen_fd: i32) -> bool {
    match cmd.trim() {
        "" => {}
        "help" => log::log("sys", "commands: help | url | status | clear | restart | reload | quit"),
        "url" => {
            let s = std::fs::read_to_string(crate::config::state_path("tunnel.txt"))
                .or_else(|_| std::fs::read_to_string("tunnel.txt"))
                .unwrap_or_default();
            log::log("sys", &format!("tunnel: {}", s.trim()));
        }
        "status" => log::log("sys", &format!("backend={} port={} logs={}", std::env::var("TUNNEL").unwrap_or_else(|_| "se".into()), port, log::snapshot().len())),
        "clear" => log::clear(),
        "restart" => { if let Some(pid) = *shared.lock().unwrap_or_else(|e| e.into_inner()) { unsafe { libc::kill(pid as i32, libc::SIGTERM); } } log::log("tunnel", "restarting…"); }
        "reload" => {
            log::log("sys", "rebuilding…");
            let out = std::process::Command::new("cargo").args(["build", "--release", "--manifest-path", "backend/Cargo.toml"]).output();
            match out { Ok(o) if o.status.success() => {}, Ok(o) => { log::log("fail", &format!("build failed: {}", String::from_utf8_lossy(&o.stderr).chars().take(300).collect::<String>())); return false; } Err(e) => { log::log("fail", &format!("cargo: {e}")); return false; } }
            if listen_fd < 3 { log::log("fail", "invalid listen fd"); return false; }
            unsafe { libc::fcntl(listen_fd, libc::F_SETFD, 0); }
            let exe = std::env::current_exe().unwrap();
            let pid = *shared.lock().unwrap_or_else(|e| e.into_inner());
            let mut cmd = std::process::Command::new(exe);
            cmd.arg("run").env("CCENTER_LISTEN_FD", listen_fd.to_string());
            if let Some(p) = pid { cmd.env("CCENTER_SSH_PID", p.to_string()); }
            let _ = disable_raw_mode();
            let _ = execute!(std::io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
            use std::os::unix::process::CommandExt;
            let e = cmd.exec();
            log::log("fail", &format!("exec failed: {e}"));
            return false;
        }
        "quit" | "exit" => return true,
        c => log::log("sys", &format!("unknown command: {c} (try 'help')")),
    }
    false
}
