use serde_json::{json, Value};
use sodiumoxide::crypto::hash;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64 }
fn token_hash(t: &str) -> String { hash::hash(t.as_bytes()).as_ref().iter().map(|b| format!("{:02x}", b)).collect() }
fn rid() -> u32 { let b = sodiumoxide::randombytes::randombytes(4); u32::from_le_bytes([b[0], b[1], b[2], b[3]]) }
pub struct Chat {
    users: Mutex<HashMap<String, String>>,
    messages: Mutex<Vec<Value>>,
    media: Mutex<HashMap<String, (String, Vec<u8>)>>,
    queues: Mutex<HashMap<String, VecDeque<Value>>>,
    next_allowed: Mutex<HashMap<String, i64>>,
    next_id: Mutex<u64>,
}
impl Chat {
    pub fn new() -> Self { Self { users: Mutex::new(HashMap::new()), messages: Mutex::new(Vec::new()), media: Mutex::new(HashMap::new()), queues: Mutex::new(HashMap::new()), next_allowed: Mutex::new(HashMap::new()), next_id: Mutex::new(0) } }
    pub fn register(&self, user: &str, token: &str) -> Result<(), String> {
        let u = user.trim().to_string();
        if u.is_empty() || u.len() > 24 || !u.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') { return Err("bad username (1-24, a-z0-9_-)".into()); }
        let mut users = self.users.lock().unwrap();
        if users.contains_key(&u) { return Err("username taken".into()); }
        users.insert(u, token_hash(token)); Ok(())
    }
    pub fn verify(&self, user: &str, token: &str) -> bool { self.users.lock().unwrap().get(user).map(|h| h == &token_hash(token)).unwrap_or(false) }
    fn append(&self, user: &str, text: &str, media: &str, kind: &str) {
        let mut id = self.next_id.lock().unwrap(); *id += 1;
        let mut msgs = self.messages.lock().unwrap();
        msgs.push(json!({"id": *id, "user": user, "text": text, "media": media, "kind": kind, "ts": now_ms()}));
        if msgs.len() > 2000 { let n = msgs.len() - 2000; msgs.drain(0..n); }
    }
    pub fn enqueue(&self, user: &str, text: &str, media: &str, kind: &str) {
        let now = now_ms();
        let mut q = self.queues.lock().unwrap(); let mut na = self.next_allowed.lock().unwrap();
        let entry = q.entry(user.to_string()).or_default();
        let allowed = *na.get(user).unwrap_or(&0);
        if entry.is_empty() && now >= allowed { self.append(user, text, media, kind); na.insert(user.to_string(), now + 1000); }
        else { entry.push_back(json!({"text": text, "media": media, "kind": kind})); }
    }
    pub fn flush(&self) {
        let now = now_ms(); let mut q = self.queues.lock().unwrap(); let mut na = self.next_allowed.lock().unwrap();
        for (user, queue) in q.iter_mut() {
            if now >= *na.get(user).unwrap_or(&0) {
                if let Some(m) = queue.pop_front() {
                    self.append(user, m["text"].as_str().unwrap_or(""), m["media"].as_str().unwrap_or(""), m["kind"].as_str().unwrap_or("text"));
                    na.insert(user.clone(), now + 1000);
                }
            }
        }
    }
    pub fn since(&self, since: u64) -> Vec<Value> { self.messages.lock().unwrap().iter().filter(|m| m["id"].as_u64().unwrap_or(0) > since).cloned().collect() }
    pub fn store_media(&self, mime: &str, bytes: Vec<u8>) -> String { let id = format!("{}{:x}", now_ms(), rid()); self.media.lock().unwrap().insert(id.clone(), (mime.to_string(), bytes)); id }
    pub fn get_media(&self, id: &str) -> Option<(String, Vec<u8>)> { self.media.lock().unwrap().get(id).cloned() }
}
