use std::sync::{Mutex, OnceLock};
#[derive(Clone, Copy, PartialEq)]
pub enum Level { Info, Warn, Error }
#[derive(Clone)]
pub struct Entry { pub tag: String, pub msg: String, pub level: Level }
static STORE: OnceLock<Mutex<Vec<Entry>>> = OnceLock::new();
static ALERT: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();
fn store() -> &'static Mutex<Vec<Entry>> { STORE.get_or_init(|| Mutex::new(Vec::new())) }
fn alert() -> &'static Mutex<Option<(String, String)>> { ALERT.get_or_init(|| Mutex::new(None)) }
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
pub fn log(tag: &str, msg: &str) {
    let msg = sanitize(msg);
    let level = classify(tag, &msg);
    if level == Level::Error { *lock(alert()) = Some((tag.to_string(), msg.clone())); }
    let mut s = lock(store());
    s.push(Entry { tag: tag.to_string(), msg, level });
    if s.len() > 5000 { let n = s.len() - 5000; s.drain(0..n); }
}
pub fn snapshot() -> Vec<Entry> { lock(store()).clone() }
pub fn take_alert() -> Option<(String, String)> { lock(alert()).clone() }
pub fn clear() { lock(store()).clear(); *lock(alert()) = None; }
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

pub fn tail_file(path: &'static str, tag: &'static str) {
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader, Seek, SeekFrom};
        let mut pos = 0u64;
        loop {
            if let Ok(f) = std::fs::File::open(path) {
                let mut r = BufReader::new(f);
                let _ = r.seek(SeekFrom::Start(pos));
                let mut line = String::new();
                loop {
                    line.clear();
                    match r.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(n) => { pos += n as u64; let t = line.trim(); if !t.is_empty() { log(tag, t); } }
                        Err(_) => break,
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_ansi_and_controls() {
        assert_eq!(sanitize("\x1b[31mred\x1b[0m\r\nline\x07\tindent  "), "redline\tindent");
        assert_eq!(sanitize("   clean   "), "clean");
        assert_eq!(sanitize("\x1b[2J\n\r"), "");
    }

    #[test]
    fn classify_levels() {
        assert!(matches!(classify("fail", "anything"), Level::Error));
        assert!(matches!(classify("rpc", "bad-mac ip=1.2.3.4"), Level::Error));
        assert!(matches!(classify("rpc", "pow-fail"), Level::Error));
        assert!(matches!(classify("tunnel", "WRN retrying"), Level::Warn));
        assert!(matches!(classify("tunnel", "restarting in 3s"), Level::Warn));
        assert!(matches!(classify("sys", "ready"), Level::Info));
    }

    #[test]
    fn log_store_alert_and_clear() {
        // Test via direct local behavior without colliding with other threads if any.
        log("sys", "info-msg");
        log("fail", "boom-err");
        let a = take_alert();
        assert!(a.is_some());
        assert!(snapshot().iter().any(|e| e.msg == "boom-err"));
        clear();
        assert!(take_alert().is_none());
        assert!(snapshot().is_empty());
    }
}
