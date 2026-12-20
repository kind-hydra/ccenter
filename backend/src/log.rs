use std::sync::{Mutex, OnceLock};
#[derive(Clone, Copy, PartialEq)]
pub enum Level { Info, Warn, Error }
#[derive(Clone)]
pub struct Entry { pub tag: String, pub msg: String, pub level: Level, pub ts: i64 }
static STORE: OnceLock<Mutex<Vec<Entry>>> = OnceLock::new();
static ALERT: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();
fn store() -> &'static Mutex<Vec<Entry>> { STORE.get_or_init(|| Mutex::new(Vec::new())) }
fn alert() -> &'static Mutex<Option<(String, String)>> { ALERT.get_or_init(|| Mutex::new(None)) }
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
pub fn log(tag: &str, msg: &str) {
    let msg = sanitize(msg);
    if msg.is_empty() { return; }
    let level = classify(tag, &msg);
    let ts = now_ms();
    if level == Level::Error { *lock(alert()) = Some((tag.to_string(), msg.clone())); }
    { let mut t = lock(&TAGS); if !t.iter().any(|x| x.as_str() == tag) { t.push(tag.to_string()); } }
    let mut s = lock(store());
    s.push(Entry { tag: tag.to_string(), msg, level, ts });
    if s.len() > 5000 { let n = s.len() - 5000; s.drain(0..n); }
}
pub fn snapshot() -> Vec<Entry> { lock(store()).clone() }
pub fn take_alert() -> Option<(String, String)> { lock(alert()).take() }
static TAGS: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn tags() -> Vec<String> { let mut t = lock(&TAGS).clone(); t.sort(); t.dedup(); t }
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
fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as i64 }
pub fn fmt_time(ms: i64) -> String { let s = (ms / 1000).rem_euclid(86400); format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60) }
fn classify(tag: &str, msg: &str) -> Level {
const ERR: &[&str] = &["bad-mac", "replay", "stale-ts", "path-mismatch", "pow-fail", "failed", "ERR"];
const WARN: &[&str] = &["bad-token", "bad-origin", "tor-blocked", "reg-limit", "rate-limited", "mismatch", "unavailable", "mlockall", "WRN", "retry", "restarting", "denied"];
if tag == "fail" || ERR.iter().any(|k| msg.contains(k)) { Level::Error }
else if WARN.iter().any(|k| msg.contains(k)) { Level::Warn }
else { Level::Info }
}


pub fn tail_file(path: &'static str, tag: &'static str) {
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader, Seek, SeekFrom};
        let mut pos = 0u64;
        loop {
            if let Ok(f) = std::fs::File::open(path) {
                let mut r = BufReader::new(f);
                if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) < pos { pos = 0; }let _ = r.seek(SeekFrom::Start(pos));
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
    fn log_store_alert_and_clear() {let _g = super::fixes_tests::SERIAL.lock().unwrap_or_else(|e| e.into_inner());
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

    #[test]
    fn classify_security_and_degradation() {
        assert!(matches!(classify("rpc", "bad-token ip=1.2.3.4 path=/bootstrap"), Level::Warn));
        assert!(matches!(classify("sys", "mlockall unavailable (raise RLIMIT_MEMLOCK)"), Level::Warn));
        assert!(matches!(classify("rpc", "replay ip=1.2.3.4"), Level::Error));
        assert!(matches!(classify("rpc", "tor-blocked ip=1.2.3.4"), Level::Warn));
        assert!(matches!(classify("rpc", "bad-mac ip=1.2.3.4"), Level::Error));
    }
    #[test]
    fn fmt_time_utc() {
        assert_eq!(fmt_time(0), "00:00:00");
        assert_eq!(fmt_time(3_661_000), "01:01:01");
    }
}

#[cfg(test)]
pub mod fixes_tests {
    use super::*;
    pub static SERIAL: Mutex<()> = Mutex::new(());
    #[test] fn take_alert_consumes_and_replaces() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        *lock(alert()) = Some(("t".into(), "one".into()));
        assert_eq!(take_alert().unwrap().1, "one");
        assert!(take_alert().is_none(), "take_alert must consume");
        *lock(alert()) = Some(("t".into(), "a".into()));
        *lock(alert()) = Some(("t".into(), "b".into()));
        assert_eq!(take_alert().unwrap().1, "b");
        assert!(take_alert().is_none());
        clear();
    }
    #[test] fn classify_regress() {
        assert!(matches!(classify("rpc", "replay ip=1.2.3.4"), Level::Error));
        assert!(matches!(classify("sys", "mlockall unavailable"), Level::Warn));
    }
}
