use crate::{config, crypto};
use serde_json::{json, Value};
use sodiumoxide::crypto::hash;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
const MAX_MESSAGES: usize = 2000;
const MAX_QUEUE_PER_USER: usize = 20;
const MAX_MEDIA_CACHE_BYTES: usize = 32 * 1024 * 1024;
const MAX_MEDIA_CACHE_ITEMS: usize = 32;
const BURST: u32 = 3;
const BURST_WINDOW_MS: i64 = 3000;
const DELETED_RING: usize = 500;
const EDITED_RING: usize = 500;
const MAX_HISTORY: usize = 50;
/// Message text cap in MiB (default 1, override CCENTER_MAX_TEXT_MIB 1..=16).
pub fn max_text_bytes() -> usize {
    let mib = std::env::var("CCENTER_MAX_TEXT_MIB").ok().and_then(|v| v.parse::<u64>().ok()).filter(|&v| (1..=16).contains(&v)).unwrap_or(1);
    (mib as usize) * 1024 * 1024
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64 }
fn token_hash(t: &str) -> String { hash::hash(t.as_bytes()).as_ref().iter().map(|b| format!("{:02x}", b)).collect() }
fn rid() -> u32 { let b = sodiumoxide::randombytes::randombytes(4); u32::from_le_bytes([b[0], b[1], b[2], b[3]]) }
fn valid_token(t: &str) -> bool { t.len() >= 32 && t.len() <= 128 && t.bytes().all(|b| b.is_ascii_hexdigit()) }
pub fn sanitize_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ')).collect();
    let trimmed = cleaned.trim().trim_start_matches('.').trim();
    if trimmed.is_empty() { return "attachment".to_string(); }
    if trimmed.len() <= 100 { trimmed.to_string() }
    else { match trimmed.rfind('.') { Some(dot) if trimmed.len() - dot <= 16 && dot > 0 => { let ext = &trimmed[dot..]; let keep = 100 - ext.len(); format!("{}{}", &trimmed[..keep], ext) } _ => trimmed[..100].to_string() } }
}
fn set_private(path: &PathBuf, dir: bool) {
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let mode = if dir { 0o700 } else { 0o600 }; let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)); }
    #[cfg(not(unix))] { let _ = (path, dir); }
}
struct MediaCache { map: HashMap<String, (String, String, Vec<u8>)>, order: VecDeque<String>, bytes: usize }
impl MediaCache {
    fn new() -> Self { Self { map: HashMap::new(), order: VecDeque::new(), bytes: 0 } }
    fn get(&self, id: &str) -> Option<(String, String, Vec<u8>)> { self.map.get(id).cloned() }
    fn insert(&mut self, id: String, mime: String, name: String, data: Vec<u8>) {
        if data.len() > MAX_MEDIA_CACHE_BYTES { return; }
        if let Some((_, _, old)) = self.map.remove(&id) { self.bytes = self.bytes.saturating_sub(old.len()); self.order.retain(|k| k != &id); }
        while (self.bytes + data.len() > MAX_MEDIA_CACHE_BYTES || self.map.len() >= MAX_MEDIA_CACHE_ITEMS) && !self.order.is_empty() {
            if let Some(evict) = self.order.pop_front() { if let Some((_, _, old)) = self.map.remove(&evict) { self.bytes = self.bytes.saturating_sub(old.len()); } }
        }
        self.bytes += data.len(); self.order.push_back(id.clone()); self.map.insert(id, (mime, name, data));
    }
}
pub struct Chat {
    state_file: PathBuf, media_dir: PathBuf,
    users: Mutex<HashMap<String, String>>,
    messages: Mutex<Vec<Value>>,
    media: Mutex<MediaCache>,
    queues: Mutex<HashMap<String, VecDeque<Value>>>,
    next_allowed: Mutex<HashMap<String, i64>>,
    burst: Mutex<HashMap<String, (i64, u32)>>,
    act_queues: Mutex<HashMap<String, VecDeque<Value>>>,
    act_next: Mutex<HashMap<String, i64>>,
    act_burst: Mutex<HashMap<String, (i64, u32)>>,
    deleted: Mutex<VecDeque<u64>>,
    edited: Mutex<VecDeque<u64>>,
    next_id: Mutex<u64>,
}
impl Chat {
    pub fn new() -> Self { Self::with_dir(config::state_dir(), true) }
    pub(crate) fn with_dir(dir: PathBuf, legacy_fallback: bool) -> Self {
        let state_file = dir.join("chat_state.zst");
        let media_dir = dir.join("media");
        let c = Self {
            state_file: state_file.clone(), media_dir,
            users: Mutex::new(HashMap::new()), messages: Mutex::new(Vec::new()),
            media: Mutex::new(MediaCache::new()), queues: Mutex::new(HashMap::new()),
            next_allowed: Mutex::new(HashMap::new()), burst: Mutex::new(HashMap::new()),
            act_queues: Mutex::new(HashMap::new()), act_next: Mutex::new(HashMap::new()),
            act_burst: Mutex::new(HashMap::new()),
            deleted: Mutex::new(VecDeque::new()), edited: Mutex::new(VecDeque::new()),
            next_id: Mutex::new(0),
        };
        let raw = std::fs::read(&state_file).ok().and_then(|comp| zstd::decode_all(&comp[..]).ok())
            .or_else(|| { if legacy_fallback { std::fs::read("chat_state.zst").ok().and_then(|comp| zstd::decode_all(&comp[..]).ok()).or_else(|| std::fs::read("chat_state.json").ok()) } else { None } });
        if let Some(d) = raw {
            if let Ok(v) = serde_json::from_slice::<Value>(&d) {
                if let Some(u) = v["users"].as_object() { let mut users = lock(&c.users); for (k, val) in u { if let Some(h) = val.as_str() { users.insert(k.clone(), h.to_string()); } } }
                if let Some(m) = v["messages"].as_array() { *lock(&c.messages) = m.clone(); }
                if let Some(id) = v["next_id"].as_u64() { *lock(&c.next_id) = id; }
            }
        }
        c
    }
    fn save(&self) {
        let u = lock(&self.users); let m = lock(&self.messages); let id = lock(&self.next_id);
        let v = json!({"users": *u, "messages": *m, "next_id": *id});
        drop((u, m, id));
        if let Some(parent) = self.state_file.parent() { let _ = std::fs::create_dir_all(parent); }
        if let Ok(comp) = zstd::encode_all(v.to_string().as_bytes(), 3) {
            let tmp = self.state_file.with_extension("zst.tmp");
            if std::fs::write(&tmp, comp).is_ok() { set_private(&tmp, false); let _ = std::fs::rename(&tmp, &self.state_file); }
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
    fn append(&self, user: &str, text: &str, media: &str, kind: &str, name: &str) {
        {
            let mut m = lock(&self.messages); let mut id = lock(&self.next_id);
            *id += 1;
            let mut msg = json!({"id": *id, "user": user, "text": text, "media": media, "kind": kind, "ts": now_ms()});
            if !name.is_empty() { msg["name"] = json!(sanitize_filename(name)); }
            m.push(msg);
            if m.len() > MAX_MESSAGES { let n = m.len() - MAX_MESSAGES; m.drain(0..n); }
        }
        self.save();
    }
    pub fn enqueue(&self, user: &str, text: &str, media: &str, kind: &str, name: &str) -> Result<(), String> {
        if text.len() > max_text_bytes() { return Err("message too long".into()); }
        let safe_name = if name.is_empty() { String::new() } else { sanitize_filename(name) };
        let now = now_ms();
        let immediate;
        {
            let mut q = lock(&self.queues); let mut na = lock(&self.next_allowed); let mut b = lock(&self.burst);
            let e = q.entry(user.to_string()).or_default();
            let (ws, cnt) = b.entry(user.to_string()).or_insert((now, 0));
            if now - *ws >= BURST_WINDOW_MS { *ws = now; *cnt = 0; }
            if e.is_empty() && *cnt < BURST { *cnt += 1; immediate = true; }
            else if e.len() >= MAX_QUEUE_PER_USER { return Err("queue full".into()); }
            else { e.push_back(json!({"text": text, "media": media, "kind": kind, "name": safe_name})); na.entry(user.to_string()).or_insert(now + 1000); immediate = false; }
        }
        if immediate { self.append(user, text, media, kind, &safe_name); }
        Ok(())
    }
    fn act_gate(&self, user: &str, now: i64) -> bool {
        let mut b = lock(&self.act_burst);
        let (ws, cnt) = b.entry(user.to_string()).or_insert((now, 0));
        if now - *ws >= BURST_WINDOW_MS { *ws = now; *cnt = 0; }
        if *cnt < BURST { *cnt += 1; true } else { false }
    }
    fn apply_delete(&self, user: &str, id: u64) -> Result<(), String> {
        {
            let mut m = lock(&self.messages);
            let pos = m.iter().position(|x| x["id"].as_u64() == Some(id)).ok_or_else(|| "not found".to_string())?;
            if m[pos]["user"].as_str().unwrap_or("") != user { return Err("not your message".into()); }
            m.remove(pos);
            let mut d = lock(&self.deleted);
            d.push_back(id);
            if d.len() > DELETED_RING { let n = d.len() - DELETED_RING; d.drain(0..n); }
        }
        self.save(); Ok(())
    }
    fn apply_edit(&self, user: &str, id: u64, text: &str) -> Result<(), String> {
        if text.len() > max_text_bytes() { return Err("message too long".into()); }
        {
            let mut m = lock(&self.messages);
            let pos = m.iter().position(|x| x["id"].as_u64() == Some(id)).ok_or_else(|| "not found".to_string())?;
            if m[pos]["user"].as_str().unwrap_or("") != user { return Err("not your message".into()); }
            let now = now_ms();
            let old_text = m[pos]["text"].as_str().unwrap_or("").to_string();
            let old_ts = m[pos]["edit_ts"].as_i64().unwrap_or_else(|| m[pos]["ts"].as_i64().unwrap_or(now));
            let mut hist = m[pos]["history"].as_array().cloned().unwrap_or_default();
            hist.push(json!({"text": old_text, "ts": old_ts}));
            if hist.len() > MAX_HISTORY { let n = hist.len() - MAX_HISTORY; hist.drain(0..n); }
            m[pos]["history"] = Value::Array(hist);
            m[pos]["text"] = json!(text);
            m[pos]["edited"] = json!(true);
            m[pos]["edit_ts"] = json!(now);
            let mut e = lock(&self.edited);
            e.push_back(id);
            if e.len() > EDITED_RING { let n = e.len() - EDITED_RING; e.drain(0..n); }
        }
        self.save(); Ok(())
    }
    pub fn delete(&self, user: &str, id: u64) -> Result<(), String> {
        let now = now_ms();
        if self.act_gate(user, now) { return self.apply_delete(user, id); }
        let mut q = lock(&self.act_queues);
        let e = q.entry(user.to_string()).or_default();
        if e.len() >= MAX_QUEUE_PER_USER { return Err("queue full".into()); }
        e.push_back(json!({"op": "del", "id": id}));
        lock(&self.act_next).entry(user.to_string()).or_insert(now + 1000);
        Ok(())
    }
    pub fn edit(&self, user: &str, id: u64, text: &str) -> Result<(), String> {
        if text.len() > max_text_bytes() { return Err("message too long".into()); }
        let now = now_ms();
        if self.act_gate(user, now) { return self.apply_edit(user, id, text); }
        let mut q = lock(&self.act_queues);
        let e = q.entry(user.to_string()).or_default();
        if e.len() >= MAX_QUEUE_PER_USER { return Err("queue full".into()); }
        e.push_back(json!({"op": "edit", "id": id, "text": text}));
        lock(&self.act_next).entry(user.to_string()).or_insert(now + 1000);
        Ok(())
    }
    pub fn flush(&self) {
        let now = now_ms();
        let mut batch = Vec::new();
        {
            let mut q = lock(&self.queues); let mut na = lock(&self.next_allowed);
            for (u, queue) in q.iter_mut() {
                if queue.is_empty() { continue; }
                if now >= *na.get(u).unwrap_or(&0) {
                    if let Some(m) = queue.pop_front() {
                        batch.push((u.clone(), m["text"].as_str().unwrap_or("").to_string(), m["media"].as_str().unwrap_or("").to_string(), m["kind"].as_str().unwrap_or("text").to_string(), m["name"].as_str().unwrap_or("").to_string()));
                        na.insert(u.clone(), now + 1000);
                    }
                }
            }
        }
        for (u, t, md, k, nm) in batch { self.append(&u, &t, &md, &k, &nm); }
        let mut acts = Vec::new();
        {
            let mut q = lock(&self.act_queues); let mut na = lock(&self.act_next);
            for (u, queue) in q.iter_mut() {
                if queue.is_empty() { continue; }
                if now >= *na.get(u).unwrap_or(&0) {
                    if let Some(a) = queue.pop_front() { acts.push((u.clone(), a)); na.insert(u.clone(), now + 1000); }
                }
            }
        }
        for (u, a) in acts {
            let id = a["id"].as_u64().unwrap_or(0);
            let _ = if a["op"].as_str() == Some("del") { self.apply_delete(&u, id) } else { self.apply_edit(&u, id, a["text"].as_str().unwrap_or("")) };
        }
    }
    pub fn since(&self, since: u64) -> Vec<Value> { lock(&self.messages).iter().filter(|m| m["id"].as_u64().unwrap_or(0) > since).cloned().collect() }
    pub fn get(&self, id: u64) -> Option<Value> { lock(&self.messages).iter().find(|m| m["id"].as_u64() == Some(id)).cloned() }
    pub fn deleted_ids(&self) -> Vec<u64> { lock(&self.deleted).iter().copied().collect() }
    pub fn updates(&self) -> Vec<Value> {
        let ids: Vec<u64> = { let e = lock(&self.edited); let mut seen = std::collections::HashSet::new(); e.iter().copied().filter(|id| seen.insert(*id)).collect() };
        let m = lock(&self.messages);
        ids.iter().filter_map(|id| m.iter().find(|x| x["id"].as_u64() == Some(*id)).cloned()).collect()
    }
    /// Volatile (non-persisted) state for the reload memory package.
    pub fn export_volatile(&self) -> Value {
        json!({
            "queues": lock(&self.queues).clone(),
            "next_allowed": lock(&self.next_allowed).clone(),
            "burst": lock(&self.burst).clone(),
            "act_queues": lock(&self.act_queues).clone(),
            "act_next": lock(&self.act_next).clone(),
            "act_burst": lock(&self.act_burst).clone(),
            "deleted": lock(&self.deleted).clone(),
            "edited": lock(&self.edited).clone(),
        })
    }
    pub fn import_volatile(&self, v: &Value) {
        if let Ok(x) = serde_json::from_value(v["queues"].clone()) { *lock(&self.queues) = x; }
        if let Ok(x) = serde_json::from_value(v["next_allowed"].clone()) { *lock(&self.next_allowed) = x; }
        if let Ok(x) = serde_json::from_value(v["burst"].clone()) { *lock(&self.burst) = x; }
        if let Ok(x) = serde_json::from_value(v["act_queues"].clone()) { *lock(&self.act_queues) = x; }
        if let Ok(x) = serde_json::from_value(v["act_next"].clone()) { *lock(&self.act_next) = x; }
        if let Ok(x) = serde_json::from_value(v["act_burst"].clone()) { *lock(&self.act_burst) = x; }
        if let Ok(x) = serde_json::from_value(v["deleted"].clone()) { *lock(&self.deleted) = x; }
        if let Ok(x) = serde_json::from_value(v["edited"].clone()) { *lock(&self.edited) = x; }
    }
    #[cfg(test)]
    pub fn store_media(&self, mime: &str, bytes: Vec<u8>) -> String { self.store_media_with_name(mime, "", bytes) }
    pub fn store_media_with_name(&self, mime: &str, name: &str, bytes: Vec<u8>) -> String {
        const OK: &[&str] = &[
        "image/png", "image/jpeg", "image/jpg", "image/pjpeg", "image/gif", "image/webp", "image/avif", "image/apng",
        "image/bmp", "image/x-icon", "image/vnd.microsoft.icon", "image/tiff", "image/heic", "image/heif",
        "image/heic-sequence", "image/heif-sequence", "image/jxl", "image/jpeg-xl", "image/x-jxl", "image/svg+xml",
        "audio/webm", "audio/ogg", "audio/mpeg", "audio/mp4", "audio/aac", "audio/flac", "audio/wav", "audio/x-wav",
        "video/mp4", "video/webm", "video/ogg", "video/quicktime", "video/x-matroska",
    ];
        let mime = if OK.contains(&mime) { mime } else { "application/octet-stream" };
        let safe_name = sanitize_filename(name);
        let id = format!("{}{:x}", now_ms(), rid());
        let _ = std::fs::create_dir_all(&self.media_dir); set_private(&self.media_dir, true);
        let data_path = self.media_dir.join(&id); let mime_path = self.media_dir.join(format!("{id}.mime")); let name_path = self.media_dir.join(format!("{id}.name"));
        let _ = std::fs::write(&data_path, &bytes); set_private(&data_path, false);
        let _ = std::fs::write(&mime_path, mime); set_private(&mime_path, false);
        let _ = std::fs::write(&name_path, &safe_name); set_private(&name_path, false);
        lock(&self.media).insert(id.clone(), mime.to_string(), safe_name, bytes);
        id
    }
    #[cfg(test)]
    pub fn get_media(&self, id: &str) -> Option<(String, Vec<u8>)> { self.get_media_info(id).map(|(mime, _, bytes)| (mime, bytes)) }
    pub fn get_media_info(&self, id: &str) -> Option<(String, String, Vec<u8>)> {
        if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_hexdigit()) { return None; }
        if let Some(m) = lock(&self.media).get(id) { return Some(m); }
        let bytes = std::fs::read(self.media_dir.join(id)).ok()?;
        let mime = std::fs::read_to_string(self.media_dir.join(format!("{id}.mime"))).unwrap_or_else(|_| "application/octet-stream".into());
        let name = std::fs::read_to_string(self.media_dir.join(format!("{id}.name"))).map(|s| sanitize_filename(&s)).unwrap_or_else(|_| "attachment".into());
        Some((mime, name, bytes))
    }
    #[cfg(test)]
    fn cache_stats(&self) -> (usize, usize) { let mc = lock(&self.media); (mc.map.len(), mc.bytes) }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct TempDir(PathBuf);
    impl TempDir { fn new(label: &str) -> Self { let p = std::env::temp_dir().join(format!("ccenter-chat-{label}-{}-{}", std::process::id(), rid())); let _ = std::fs::remove_dir_all(&p); std::fs::create_dir_all(&p).unwrap(); Self(p) } }
    impl Drop for TempDir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    fn good_tok() -> String { "a".repeat(64) }
    #[test]
    fn register_verify_and_invalid_inputs() {
        crypto::init();
        let td = TempDir::new("reg");
        let c = Chat::with_dir(td.0.clone(), false);
        for bad in ["", "   ", "has space", "a/b", "é", &"x".repeat(25)] { assert!(c.register(bad, &good_tok()).is_err()); }
        for bad_t in ["", "short", &"z".repeat(64), &"a".repeat(31), &"a".repeat(129)] { assert!(c.register("alice", bad_t).is_err()); }
        c.register("  alice_1-2  ", &good_tok()).unwrap();
        assert!(c.verify("alice_1-2", &good_tok()));
        assert!(!c.verify("alice_1-2", &"b".repeat(64)));
        assert!(c.register("alice_1-2", &"b".repeat(64)).is_err());
        let reloaded = Chat::with_dir(td.0.clone(), false);
        assert!(reloaded.verify("alice_1-2", &good_tok()));
    }
    #[test]
    fn enqueue_burst3_then_queue_cap_and_text_limit() {
        crypto::init();
        let td = TempDir::new("q");
        let c = Chat::with_dir(td.0.clone(), false);
        c.register("alice", &good_tok()).unwrap();
        assert!(c.enqueue("alice", &"x".repeat(max_text_bytes() + 1), "", "text", "").is_err());
        for i in 0..3 { c.enqueue("alice", &format!("msg{i}"), "", "text", "").unwrap(); }
        assert_eq!(c.since(0).len(), 3);
        for i in 3..=22 { c.enqueue("alice", &format!("msg{i}"), "", "text", "").unwrap(); }
        assert!(c.enqueue("alice", "overflow", "", "text", "").is_err());
        c.flush();
        assert_eq!(c.since(0).len(), 3);
        *lock(&c.next_allowed).get_mut("alice").unwrap() = 0;
        c.flush();
        assert_eq!(c.since(0).len(), 4);
    }
    #[test]
    fn edit_stacks_history_owner_only_and_rate_burst() {
        crypto::init();
        let td = TempDir::new("edit");
        let c = Chat::with_dir(td.0.clone(), false);
        c.register("alice", &good_tok()).unwrap();
        c.register("bob", &"b".repeat(64)).unwrap();
        c.enqueue("alice", "v0", "", "text", "").unwrap();
        let id = c.since(0)[0]["id"].as_u64().unwrap();
        assert!(c.edit("bob", id, "hack").is_err());
        assert!(c.edit("alice", id, &"x".repeat(max_text_bytes() + 1)).is_err());
        c.edit("alice", id, "v1").unwrap();
        c.edit("alice", id, "v2").unwrap();
        let m = c.get(id).unwrap();
        assert_eq!(m["text"], "v2");
        assert_eq!(m["edited"], true);
        let h = m["history"].as_array().unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0]["text"], "v0");
        assert_eq!(h[1]["text"], "v1");
        assert!(c.updates().iter().any(|u| u["id"].as_u64() == Some(id)));
        // 4th action within window queues (burst=3 used by 2 edits + 1 delete below)
        c.delete("alice", id).unwrap();
        assert!(c.get(id).is_none());
        assert!(c.deleted_ids().contains(&id));
        let reloaded = Chat::with_dir(td.0.clone(), false);
        assert!(reloaded.get(id).is_none());
    }
    #[test]
    fn delete_own_message_only_and_tombstone_ring() {
        crypto::init();
        let td = TempDir::new("del");
        let c = Chat::with_dir(td.0.clone(), false);
        c.register("alice", &good_tok()).unwrap();
        c.register("bob", &"b".repeat(64)).unwrap();
        c.enqueue("alice", "secret", "", "text", "").unwrap();
        let id = c.since(0)[0]["id"].as_u64().unwrap();
        assert!(c.delete("bob", id).is_err());
        assert!(c.delete("alice", 99999).is_err());
        assert!(c.delete("alice", id).is_ok());
        assert!(c.since(0).is_empty());
        assert!(c.deleted_ids().contains(&id));
    }
    #[test]
    fn media_mime_sanitization_traversal_and_cache_eviction() {
        crypto::init();
        let td = TempDir::new("media");
        let c = Chat::with_dir(td.0.clone(), false);
        assert_eq!(sanitize_filename("../../evil.exe"), "evil.exe");
        assert_eq!(sanitize_filename("C:\\temp\\notes.txt"), "notes.txt");
        assert_eq!(sanitize_filename("...hidden"), "hidden");
        assert_eq!(sanitize_filename(""), "attachment");
        let id_html = c.store_media("text/html", b"<script>alert(1)</script>".to_vec());
        assert_eq!(c.get_media(&id_html).unwrap().0, "application/octet-stream");
        let id_png = c.store_media("image/png", b"fakepng".to_vec());
        assert_eq!(c.get_media(&id_png).unwrap().0, "image/png");
        for bad in ["", "../chat_state.zst", "a/b", "not-hex!"] { assert!(c.get_media(bad).is_none()); }
        for i in 0..(MAX_MEDIA_CACHE_ITEMS + 5) { c.store_media("image/png", vec![i as u8; 16]); }
        let (items, bytes) = c.cache_stats();
        assert!(items <= MAX_MEDIA_CACHE_ITEMS); assert!(bytes <= MAX_MEDIA_CACHE_BYTES);
        assert_eq!(c.get_media(&id_html).unwrap().0, "application/octet-stream");
    }
    #[test]
    fn message_ring_caps_at_max_messages() {
        crypto::init();
        let td = TempDir::new("ring");
        let c = Chat::with_dir(td.0.clone(), false);
        for i in 0..(MAX_MESSAGES + 10) { lock(&c.messages).push(json!({"id": i + 1, "user": "a", "text": "t", "media": "", "kind": "text", "ts": 0})); }
        *lock(&c.next_id) = (MAX_MESSAGES + 10) as u64;
        c.append("a", "last", "", "text", "");
        let all = c.since(0);
        assert_eq!(all.len(), MAX_MESSAGES);
        assert_eq!(all.last().unwrap()["text"], "last");
    }
}

pub fn sanitize_filename_strict(name: &str) -> String {
    let base = sanitize_filename(name);
    let s: String = base.chars().filter(|c| !c.is_control() && *c != '"' && *c != '\\').collect();
    let s = s.trim().to_string();
    if s.is_empty() { "attachment".to_string() } else { s }
}

#[cfg(test)]
mod fixes_tests {
    use super::*;
    #[test] fn strict_filename_strips_quotes_and_controls() {
        assert_eq!(sanitize_filename_strict("a\"b\r\n.txt"), "ab.txt");
        assert_eq!(sanitize_filename_strict("../../evil.exe"), "evil.exe");
        assert_eq!(sanitize_filename_strict(""), "attachment");
        assert_eq!(sanitize_filename_strict("\r\n"), "attachment");
        // base sanitize_filename keeps only ASCII alnum + . _ - space
        assert_eq!(sanitize_filename_strict("ünïcø∂é.txt"), "nc.txt");
    }
}
