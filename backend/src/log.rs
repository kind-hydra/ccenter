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
