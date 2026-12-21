use crate::{config, crypto};
use serde_json::Value;
use sodiumoxide::crypto::hash;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
fn token_hash(t: &str) -> String { hash::hash(t.as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect() }
fn valid_token(t: &str) -> bool { (32..=128).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_hexdigit()) }
pub struct Chat { state_file: PathBuf, users: Mutex<HashMap<String, String>> }
impl Chat {
    pub fn new() -> Self { Self::with_dir(config::state_dir(), true) }
    pub(crate) fn with_dir(dir: PathBuf, legacy_fallback: bool) -> Self {
        let state_file = dir.join("chat_state.zst");
        let c = Self { state_file, users: Mutex::new(HashMap::new()) };
        let raw = std::fs::read(&c.state_file).ok().and_then(|b| zstd::decode_all(&b[..]).ok())
            .or_else(|| if legacy_fallback { std::fs::read("chat_state.zst").ok().and_then(|b| zstd::decode_all(&b[..]).ok()).or_else(|| std::fs::read("chat_state.json").ok()) } else { None });
        if let Some(d) = raw { if let Ok(v) = serde_json::from_slice::<Value>(&d) {
            if let Some(u) = v["users"].as_object() { let mut users = lock(&c.users); for (k, val) in u { if let Some(h) = val.as_str() { users.insert(k.clone(), h.to_string()); } } }
        } }
        c
    }
    fn save(&self) {
        let u = lock(&self.users); let v = serde_json::json!({ "users": *u }); drop(u);
        if let Some(p) = self.state_file.parent() { let _ = std::fs::create_dir_all(p); }
        if let Ok(comp) = zstd::encode_all(v.to_string().as_bytes(), 3) {
            let tmp = self.state_file.with_extension("zst.tmp");
            if std::fs::write(&tmp, comp).is_ok() { let _ = std::fs::rename(&tmp, &self.state_file); }
        }
    }
    pub fn register(&self, user: &str, token: &str) -> Result<(), String> {
        let u = user.trim().to_string();
        if u.is_empty() || u.len() > 24 || !u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') { return Err("bad username (1-24, a-z0-9_-)".into()); }
        if !valid_token(token) { return Err("bad token".into()); }
        { let mut users = lock(&self.users); if users.contains_key(&u) { return Err("username taken".into()); } users.insert(u, token_hash(token)); }
        self.save(); Ok(())
    }
    pub fn verify(&self, user: &str, token: &str) -> bool {
        if !valid_token(token) { return false; }
        let got = token_hash(token);
        lock(&self.users).get(user).map(|h| crypto::ct_eq(h, &got)).unwrap_or(false)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn register_verify_and_invalid_inputs() {
        crypto::init();
        let dir = std::env::temp_dir().join(format!("cc-users-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); std::fs::create_dir_all(&dir).unwrap();
        let c = Chat::with_dir(dir.clone(), false); let good = "a".repeat(64);
        for bad in ["", " ", "has space", "a/b", &"x".repeat(25)] { assert!(c.register(bad, &good).is_err()); }
        for bad_t in ["", "short", &"z".repeat(64), &"a".repeat(31), &"a".repeat(129)] { assert!(c.register("alice", bad_t).is_err()); }
        c.register(" alice_1-2 ", &good).unwrap();
        assert!(c.verify("alice_1-2", &good)); assert!(!c.verify("alice_1-2", &"b".repeat(64)));
        assert!(c.register("alice_1-2", &"b".repeat(64)).is_err());
        assert!(Chat::with_dir(dir.clone(), false).verify("alice_1-2", &good));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
