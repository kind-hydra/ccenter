use serde_json::{json, Value};
use sodiumoxide::crypto::hash;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64 }
fn token_hash(t: &str) -> String { hash::hash(t.as_bytes()).as_ref().iter().map(|b| format!("{:02x}", b)).collect() }
fn rid() -> u32 { let b = sodiumoxide::randombytes::randombytes(4); u32::from_le_bytes([b[0], b[1], b[2], b[3]]) }
pub struct Chat { users: Mutex<HashMap<String,String>>, messages: Mutex<Vec<Value>>, media: Mutex<HashMap<String,(String,Vec<u8>)>>, queues: Mutex<HashMap<String,VecDeque<Value>>>, next_allowed: Mutex<HashMap<String,i64>>, next_id: Mutex<u64> }
impl Chat {
    pub fn new() -> Self {
        let c = Self { users: Mutex::new(HashMap::new()), messages: Mutex::new(Vec::new()), media: Mutex::new(HashMap::new()), queues: Mutex::new(HashMap::new()), next_allowed: Mutex::new(HashMap::new()), next_id: Mutex::new(0) };
        if let Ok(d) = std::fs::read_to_string("chat_state.json") {
            if let Ok(v) = serde_json::from_str::<Value>(&d) {
                if let Some(u) = v["users"].as_object() { for (k, val) in u { if let Some(h) = val.as_str() { c.users.lock().unwrap().insert(k.clone(), h.to_string()); } } }
                if let Some(m) = v["messages"].as_array() { *c.messages.lock().unwrap() = m.clone(); }
                if let Some(id) = v["next_id"].as_u64() { *c.next_id.lock().unwrap() = id; }
            }
        }
        c
    }
    fn save(&self) { let u = self.users.lock().unwrap(); let m = self.messages.lock().unwrap(); let id = self.next_id.lock().unwrap(); let v = json!({"users": *u, "messages": *m, "next_id": *id}); std::fs::write("chat_state.json", v.to_string()).ok(); }
    pub fn register(&self, user: &str, token: &str) -> Result<(), String> {
        let u = user.trim().to_string();
        if u.is_empty() || u.len() > 24 || !u.chars().all(|c| c.is_alphanumeric() || c=='_' || c=='-') { return Err("bad username (1-24, a-z0-9_-)".into()); }
        { let mut users = self.users.lock().unwrap(); if users.contains_key(&u) { return Err("username taken".into()); } users.insert(u, token_hash(token)); }
        self.save(); Ok(())
    }
    pub fn verify(&self, user: &str, token: &str) -> bool { self.users.lock().unwrap().get(user).map(|h| h==&token_hash(token)).unwrap_or(false) }
    fn append(&self, user: &str, text: &str, media: &str, kind: &str) { { let mut m = self.messages.lock().unwrap(); let mut id = self.next_id.lock().unwrap(); *id += 1; m.push(json!({"id":*id,"user":user,"text":text,"media":media,"kind":kind,"ts":now_ms()})); if m.len() > 2000 { let n = m.len()-2000; m.drain(0..n); } } self.save(); }
    pub fn enqueue(&self, user: &str, text: &str, media: &str, kind: &str) {
        let now = now_ms(); let immediate;
        { let mut q = self.queues.lock().unwrap(); let mut na = self.next_allowed.lock().unwrap();
          let e = q.entry(user.to_string()).or_default(); let a = *na.get(user).unwrap_or(&0);
          if e.is_empty() && now >= a { immediate = true; na.insert(user.to_string(), now + 1000); }
          else { e.push_back(json!({"text":text,"media":media,"kind":kind})); immediate = false; } }
        if immediate { self.append(user, text, media, kind); }
    }
        let now = now_ms(); let immediate;
        { let mut q = self.queues.lock().unwrap(); let mut na = self.next_allowed.lock().unwrap();
          let e = q.entry(user.to_string()).or_default(); let a = *na.get(user).unwrap_or(&0);
          if e.is_empty() && now >= a { immediate = true; na.insert(user.to_string(), now + 1000); }
          else { e.push_back(json!({"text":text,"media":media,"kind":kind})); immediate = false; } }
        if immediate { self.append(user, text, media, kind); }
    }
    pub fn flush(&self) {
        let now = now_ms();
        let mut batch = Vec::new();
        {
            let mut q = self.queues.lock().unwrap();
            let mut na = self.next_allowed.lock().unwrap();
            for (u, queue) in q.iter_mut() {
                if now >= *na.get(u).unwrap_or(&0) {
                    if let Some(m) = queue.pop_front() {
                        batch.push((u.clone(), m["text"].as_str().unwrap_or("").to_string(), m["media"].as_str().unwrap_or("").to_string(), m["kind"].as_str().unwrap_or("text").to_string()));
                        na.insert(u.clone(), now + 1000);
                    }
                }
            }
        }
        for (u, t, md, k) in batch {
            self.append(&u, &t, &md, &k);
        }
    }
        let now = now_ms(); let mut batch = Vec::new();
        { let mut q = self.queues.lock().unwrap(); let mut na = self.next_allowed.lock().unwrap();
          for (u, queue) in q.iter_mut() { if now >= *na.get(u).unwrap_or(&0) { if let Some(m) = queue.pop_front() {
              batch.push((u.clone(), m["text"].as_str().unwrap_or("").to_string(), m["media"].as_str().unwrap_or("").to_string(), m["kind"].as_str().unwrap_or("text").to_string()));
              na.insert(u.clone(), now + 1000); } } } }
        for (u, t, md, k) in batch { self.append(&u, &t, &md, &k); }
    }
    pub fn since(&self, since: u64) -> Vec<Value> { self.messages.lock().unwrap().iter().filter(|m| m["id"].as_u64().unwrap_or(0) > since).cloned().collect() }
    pub fn store_media(&self, mime: &str, bytes: Vec<u8>) -> String { let id = format!("{}{:x}", now_ms(), rid()); std::fs::create_dir_all("media").ok(); std::fs::write(format!("media/{id}"), &bytes).ok(); std::fs::write(format!("media/{id}.mime"), mime).ok(); self.media.lock().unwrap().insert(id.clone(), (mime.to_string(), bytes)); id }
    pub fn get_media(&self, id: &str) -> Option<(String, Vec<u8>)> { if let Some(m) = self.media.lock().unwrap().get(id) { return Some(m.clone()); } let bytes = std::fs::read(format!("media/{id}")).ok()?; let mime = std::fs::read_to_string(format!("media/{id}.mime")).unwrap_or_else(|_| "application/octet-stream".into()); Some((mime, bytes)) }
}
