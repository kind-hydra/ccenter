#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cat > backend/src/tui.rs <<'EOF'
use crate::{log, tunnel::SharedChild};
use anyhow::Result;
use crossterm::{event::{self, Event, KeyCode, KeyModifiers}, execute, terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen}};
use ratatui::{backend::CrosstermBackend, layout::{Constraint, Direction, Layout}, style::{Color, Modifier, Style}, text::{Line, Span}, widgets::Paragraph, Terminal};
use std::io;
use std::sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc};
use std::time::Duration;
pub fn run(shutdown: Arc<AtomicBool>, shared: SharedChild, port: u16) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let mut term = Terminal::new(CrosstermBackend::new(stdout))?;
    let (mut input, mut back) = (String::new(), 0u16);
    let mut alert: Option<(String, String)> = None;
    let res = loop {
        if shutdown.load(SeqCst) { break Ok(()); }
        if let Some(a) = log::take_alert() { alert = Some(a); }
        let entries = log::snapshot(); // ALL logs, unfiltered
        term.draw(|f| {
            let area = f.area();
            let ha = alert.is_some();
            let ch = Layout::default().direction(Direction::Vertical)
                .constraints([Constraint::Length(1), Constraint::Length(if ha { 1 } else { 0 }), Constraint::Min(3), Constraint::Length(1)]).split(area);
            f.render_widget(Paragraph::new(Line::from(Span::styled(
                format!(" ccenter — raw console · {} logs · ↑/↓ scroll · 'help' · Esc quit", entries.len()),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)))), ch[0]);
            if let Some((ctx, msg)) = &alert {
                f.render_widget(Paragraph::new(Line::from(Span::styled(format!(" ⚠ [{}] {}", ctx, msg),
                    Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)))), ch[1]);
            }
            let h = ch[2].height as usize; let total = entries.len();
            let off = if back == 0 { total.saturating_sub(h) } else { total.saturating_sub(h).saturating_sub(back as usize) };
            let lines: Vec<Line> = entries.iter().skip(off).take(h).map(|e| {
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
                    KeyCode::Up => back = back.saturating_add(1),
                    KeyCode::Down => back = back.saturating_sub(1),
                    KeyCode::PageUp => back = back.saturating_add(10),
                    KeyCode::PageDown => back = back.saturating_sub(10),
                    KeyCode::Home => back = u16::MAX,
                    KeyCode::End => back = 0,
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

cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "raw console: single unfiltered log stream (all contexts), keep prompt/scroll/alert" && git push
echo "DONE — npm start"
