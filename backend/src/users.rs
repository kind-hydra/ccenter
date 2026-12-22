use crate::{config, crypto};
use rusqlite::{Connection, OptionalExtension};
use sha3::{Digest, Sha3_256};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64 }
fn sha3_hex(t: &str) -> String {
let mut h = Sha3_256::new();
h.update(t.as_bytes());
h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
fn legacy_hex(t: &str) -> String {
sodiumoxide::crypto::hash::hash(t.as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}
fn valid_token(t: &str) -> bool { (32..=128).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_hexdigit()) }
fn set_private(p: &std::path::Path) {
#[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600)); }
#[cfg(not(unix))] { let _ = p; }
}
pub struct Users { db: Mutex<Connection> }
impl Users {
pub fn new() -> Self { Self::with_dir(config::state_dir(), true) }
pub(crate) fn with_dir(dir: PathBuf, legacy_fallback: bool) -> Self {
let _ = std::fs::create_dir_all(&dir);
let path = dir.join("users.db");
let conn = Connection::open(&path).expect("open users.db");
set_private(&path);
let _ = conn.busy_timeout(std::time::Duration::from_secs(5));
let _ = conn.execute_batch("PRAGMA journal_mode=WAL;");
conn.execute_batch("CREATE TABLE IF NOT EXISTS users (username TEXT PRIMARY KEY NOT NULL, token_hash TEXT NOT NULL, created INTEGER NOT NULL);").expect("create users table");
let u = Self { db: Mutex::new(conn) };
if legacy_fallback { u.migrate_legacy(&dir); }
u
}
fn migrate_legacy(&self, dir: &std::path::Path) {
for name in ["users.zst", "chat_state.zst"] {
let legacy = dir.join(name);
if !legacy.exists() { continue; }
let raw = std::fs::read(&legacy).ok().and_then(|b| zstd::decode_all(&b[..]).ok());
if let Some(d) = raw {
if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&d) {
if let Some(users) = v["users"].as_object() {
let db = lock(&self.db);
for (k, val) in users {
if let Some(h) = val.as_str() {
let marked = format!("legacy:{h}");
let _ = db.execute("INSERT OR IGNORE INTO users (username, token_hash, created) VALUES (?1, ?2, ?3)", rusqlite::params![k, marked, 0]);
}
}
}
}
}
let _ = std::fs::remove_file(&legacy);
}
}
pub fn register(&self, user: &str, token: &str) -> Result<(), String> {
let u = user.trim().to_string();
if u.is_empty() || u.len() > 24 || !u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') { return Err("bad username (1-24, a-z0-9_-)".into()); }
if !valid_token(token) { return Err("bad token".into()); }
let h = format!("sha3:{}", sha3_hex(token));
let db = lock(&self.db);
let n = db.execute("INSERT OR IGNORE INTO users (username, token_hash, created) VALUES (?1, ?2, ?3)",
rusqlite::params![u, h, now_ms()]).map_err(|e| e.to_string())?;
if n == 0 { return Err("username taken".into()); }
Ok(())
}
pub fn verify(&self, user: &str, token: &str) -> bool {
if !valid_token(token) { return false; }
let db = lock(&self.db);
let stored: Option<String> = db.query_row("SELECT token_hash FROM users WHERE username = ?1", rusqlite::params![user], |r| r.get(0)).optional().unwrap_or(None);
match stored {
Some(h) => {
if let Some(lh) = h.strip_prefix("legacy:") { crypto::ct_eq(lh, &legacy_hex(token)) }
else { let want = h.strip_prefix("sha3:").unwrap_or(&h); crypto::ct_eq(want, &sha3_hex(token)) }
}
None => false,
}
}
}
#[cfg(test)]
mod tests {
use super::*;
fn tmpdir(tag: &str) -> PathBuf {
let p = std::env::temp_dir().join(format!("cc-sqlite-{tag}-{}-{}", std::process::id(), crypto::rand_hex16()));
let _ = std::fs::remove_dir_all(&p); std::fs::create_dir_all(&p).unwrap(); p
}
#[test]
fn register_verify_sha3_and_invalid_inputs() {
crypto::init();
let dir = tmpdir("reg");
let c = Users::with_dir(dir.clone(), false);
let good = "a".repeat(64);
for bad in ["", " ", "has space", "a/b", &"x".repeat(25)] { assert!(c.register(bad, &good).is_err()); }
for bad_t in ["", "short", &"z".repeat(64), &"a".repeat(31), &"a".repeat(129)] { assert!(c.register("alice", bad_t).is_err()); }
c.register(" alice_1-2 ", &good).unwrap();
assert!(c.verify("alice_1-2", &good));
assert!(!c.verify("alice_1-2", &"b".repeat(64)));
assert!(c.register("alice_1-2", &"b".repeat(64)).is_err());
let re = Users::with_dir(dir.clone(), false);
assert!(re.verify("alice_1-2", &good));
let db = Connection::open(dir.join("users.db")).unwrap();
let h: String = db.query_row("SELECT token_hash FROM users WHERE username = ?1", rusqlite::params!["alice_1-2"], |r| r.get(0)).unwrap();
assert!(h.starts_with("sha3:"));
assert_eq!(h, format!("sha3:{}", sha3_hex(&good)));
let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn legacy_migration_imports_and_removes_zst() {
crypto::init();
let dir = tmpdir("mig");
let tok = "c".repeat(64);
let old = legacy_hex(&tok);
let v = serde_json::json!({"users": {"bob": old}});
std::fs::write(dir.join("chat_state.zst"), zstd::encode_all(v.to_string().as_bytes(), 3).unwrap()).unwrap();
let c = Users::with_dir(dir.clone(), true);
assert!(c.verify("bob", &tok));
assert!(!dir.join("chat_state.zst").exists());
let _ = std::fs::remove_dir_all(&dir);
}
}
