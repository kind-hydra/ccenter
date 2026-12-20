use crate::{config, crypto};
use serde_json::{json, Value};
use sodiumoxide::crypto::hash;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_MESSAGES: usize = 2000;
const MAX_TEXT_BYTES: usize = 16_000;
const MAX_QUEUE_PER_USER: usize = 20;
const MAX_MEDIA_CACHE_BYTES: usize = 32 * 1024 * 1024;
const MAX_MEDIA_CACHE_ITEMS: usize = 32;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}
fn token_hash(t: &str) -> String {
    hash::hash(t.as_bytes()).as_ref().iter().map(|b| format!("{:02x}", b)).collect()
}
fn rid() -> u32 {
    let b = sodiumoxide::randombytes::randombytes(4);
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}
fn valid_token(t: &str) -> bool {
    t.len() >= 32 && t.len() <= 128 && t.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn sanitize_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' '))
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.').trim();
    if trimmed.is_empty() {
        return "attachment".to_string();
    }
    if trimmed.len() <= 100 {
        trimmed.to_string()
    } else {
        // Preserve extension when truncating long filenames.
        match trimmed.rfind('.') {
            Some(dot) if trimmed.len() - dot <= 16 && dot > 0 => {
                let ext = &trimmed[dot..];
                let keep = 100 - ext.len();
                format!("{}{}", &trimmed[..keep], ext)
            }
            _ => trimmed[..100].to_string(),
        }
    }
}
fn set_private(path: &PathBuf, dir: bool) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if dir { 0o700 } else { 0o600 };
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    {
        let _ = (path, dir);
    }
}

struct MediaCache {
    map: HashMap<String, (String, String, Vec<u8>)>,
    order: VecDeque<String>,
    bytes: usize,
}

impl MediaCache {
    fn new() -> Self {
        Self { map: HashMap::new(), order: VecDeque::new(), bytes: 0 }
    }
    fn get(&self, id: &str) -> Option<(String, String, Vec<u8>)> {
        self.map.get(id).cloned()
    }
    fn insert(&mut self, id: String, mime: String, name: String, data: Vec<u8>) {
        if data.len() > MAX_MEDIA_CACHE_BYTES {
            return;
        }
        if let Some((_, _, old)) = self.map.remove(&id) {
            self.bytes = self.bytes.saturating_sub(old.len());
            self.order.retain(|k| k != &id);
        }
        while (self.bytes + data.len() > MAX_MEDIA_CACHE_BYTES || self.map.len() >= MAX_MEDIA_CACHE_ITEMS)
            && !self.order.is_empty()
        {
            if let Some(evict) = self.order.pop_front() {
                if let Some((_, _, old)) = self.map.remove(&evict) {
                    self.bytes = self.bytes.saturating_sub(old.len());
                }
            }
        }
        self.bytes += data.len();
        self.order.push_back(id.clone());
        self.map.insert(id, (mime, name, data));
    }
}

pub struct Chat {
    state_file: PathBuf,
    media_dir: PathBuf,
    users: Mutex<HashMap<String, String>>,
    messages: Mutex<Vec<Value>>,
    media: Mutex<MediaCache>,
    queues: Mutex<HashMap<String, VecDeque<Value>>>,
    next_allowed: Mutex<HashMap<String, i64>>,
    next_id: Mutex<u64>,
}

impl Chat {
    pub fn new() -> Self {
        Self::with_dir(config::state_dir(), true)
    }
    pub(crate) fn with_dir(dir: PathBuf, legacy_fallback: bool) -> Self {
        let state_file = dir.join("chat_state.zst");
        let media_dir = dir.join("media");
        let c = Self {
            state_file: state_file.clone(),
            media_dir,
            users: Mutex::new(HashMap::new()),
            messages: Mutex::new(Vec::new()),
            media: Mutex::new(MediaCache::new()),
            queues: Mutex::new(HashMap::new()),
            next_allowed: Mutex::new(HashMap::new()),
            next_id: Mutex::new(0),
        };
        let raw = std::fs::read(&state_file)
            .ok()
            .and_then(|comp| zstd::decode_all(&comp[..]).ok())
            .or_else(|| {
                if legacy_fallback {
                    std::fs::read("chat_state.zst")
                        .ok()
                        .and_then(|comp| zstd::decode_all(&comp[..]).ok())
                        .or_else(|| std::fs::read("chat_state.json").ok())
                } else {
                    None
                }
            });
        if let Some(d) = raw {
            if let Ok(v) = serde_json::from_slice::<Value>(&d) {
                if let Some(u) = v["users"].as_object() {
                    let mut users = lock(&c.users);
                    for (k, val) in u {
                        if let Some(h) = val.as_str() {
                            users.insert(k.clone(), h.to_string());
                        }
                    }
                }
                if let Some(m) = v["messages"].as_array() {
                    *lock(&c.messages) = m.clone();
                }
                if let Some(id) = v["next_id"].as_u64() {
                    *lock(&c.next_id) = id;
                }
            }
        }
        c
    }
    fn save(&self) {
        let u = lock(&self.users);
        let m = lock(&self.messages);
        let id = lock(&self.next_id);
        let v = json!({"users": *u, "messages": *m, "next_id": *id});
        drop((u, m, id));
        if let Some(parent) = self.state_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(comp) = zstd::encode_all(v.to_string().as_bytes(), 3) {
            let tmp = self.state_file.with_extension("zst.tmp");
            if std::fs::write(&tmp, comp).is_ok() {
                set_private(&tmp, false);
                let _ = std::fs::rename(&tmp, &self.state_file);
            }
        }
    }
    pub fn register(&self, user: &str, token: &str) -> Result<(), String> {
        let u = user.trim().to_string();
        if u.is_empty() || u.len() > 24 || !u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            return Err("bad username (1-24, a-z0-9_-)".into());
        }
        if !valid_token(token) {
            return Err("bad token".into());
        }
        {
            let mut users = lock(&self.users);
            if users.contains_key(&u) {
                return Err("username taken".into());
            }
            users.insert(u, token_hash(token));
        }
        self.save();
        Ok(())
    }
    pub fn verify(&self, user: &str, token: &str) -> bool {
        if !valid_token(token) {
            return false;
        }
        let got = token_hash(token);
        lock(&self.users).get(user).map(|h| crypto::ct_eq(h, &got)).unwrap_or(false)
    }
    fn append(&self, user: &str, text: &str, media: &str, kind: &str, name: &str) {
        {
            let mut m = lock(&self.messages);
            let mut id = lock(&self.next_id);
            *id += 1;
            let mut msg = json!({"id": *id, "user": user, "text": text, "media": media, "kind": kind, "ts": now_ms()});
            if !name.is_empty() {
                msg["name"] = json!(sanitize_filename(name));
            }
            m.push(msg);
            if m.len() > MAX_MESSAGES {
                let n = m.len() - MAX_MESSAGES;
                m.drain(0..n);
            }
        }
        self.save();
    }
    pub fn enqueue(&self, user: &str, text: &str, media: &str, kind: &str, name: &str) -> Result<(), String> {
        if text.len() > MAX_TEXT_BYTES {
            return Err("message too long".into());
        }
        let safe_name = if name.is_empty() { String::new() } else { sanitize_filename(name) };
        let now = now_ms();
        let immediate;
        {
            let mut q = lock(&self.queues);
            let mut na = lock(&self.next_allowed);
            let e = q.entry(user.to_string()).or_default();
            let a = *na.get(user).unwrap_or(&0);
            if e.is_empty() && now >= a {
                immediate = true;
                na.insert(user.to_string(), now + 1000);
            } else if e.len() >= MAX_QUEUE_PER_USER {
                return Err("queue full".into());
            } else {
                e.push_back(json!({"text": text, "media": media, "kind": kind, "name": safe_name}));
                immediate = false;
            }
        }
        if immediate {
            self.append(user, text, media, kind, &safe_name);
        }
        Ok(())
    }
    pub fn flush(&self) {
        let now = now_ms();
        let mut batch = Vec::new();
        {
            let mut q = lock(&self.queues);
            let mut na = lock(&self.next_allowed);
            for (u, queue) in q.iter_mut() {
                if now >= *na.get(u).unwrap_or(&0) {
                    if let Some(m) = queue.pop_front() {
                        batch.push((
                            u.clone(),
                            m["text"].as_str().unwrap_or("").to_string(),
                            m["media"].as_str().unwrap_or("").to_string(),
                            m["kind"].as_str().unwrap_or("text").to_string(),
                            m["name"].as_str().unwrap_or("").to_string(),
                        ));
                        na.insert(u.clone(), now + 1000);
                    }
                }
            }
        }
        for (u, t, md, k, nm) in batch {
            self.append(&u, &t, &md, &k, &nm);
        }
    }
    pub fn since(&self, since: u64) -> Vec<Value> {
        lock(&self.messages).iter().filter(|m| m["id"].as_u64().unwrap_or(0) > since).cloned().collect()
    }
    #[cfg(test)]
    pub fn store_media(&self, mime: &str, bytes: Vec<u8>) -> String {
        self.store_media_with_name(mime, "", bytes)
    }
    pub fn store_media_with_name(&self, mime: &str, name: &str, bytes: Vec<u8>) -> String {
        const OK: &[&str] = &[
            "image/png", "image/jpeg", "image/gif", "image/webp",
            "audio/webm", "audio/ogg", "audio/mpeg", "video/mp4", "video/webm",
        ];
        let mime = if OK.contains(&mime) { mime } else { "application/octet-stream" };
        let safe_name = sanitize_filename(name);
        let id = format!("{}{:x}", now_ms(), rid());
        let _ = std::fs::create_dir_all(&self.media_dir);
        set_private(&self.media_dir, true);
        let data_path = self.media_dir.join(&id);
        let mime_path = self.media_dir.join(format!("{id}.mime"));
        let name_path = self.media_dir.join(format!("{id}.name"));
        let _ = std::fs::write(&data_path, &bytes);
        set_private(&data_path, false);
        let _ = std::fs::write(&mime_path, mime);
        set_private(&mime_path, false);
        let _ = std::fs::write(&name_path, &safe_name);
        set_private(&name_path, false);
        lock(&self.media).insert(id.clone(), mime.to_string(), safe_name, bytes);
        id
    }
    #[cfg(test)]
    pub fn get_media(&self, id: &str) -> Option<(String, Vec<u8>)> {
        self.get_media_info(id).map(|(mime, _, bytes)| (mime, bytes))
    }
    pub fn get_media_info(&self, id: &str) -> Option<(String, String, Vec<u8>)> {
        if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        if let Some(m) = lock(&self.media).get(id) {
            return Some(m);
        }
        let bytes = std::fs::read(self.media_dir.join(id)).ok()?;
        let mime = std::fs::read_to_string(self.media_dir.join(format!("{id}.mime")))
            .unwrap_or_else(|_| "application/octet-stream".into());
        let name = std::fs::read_to_string(self.media_dir.join(format!("{id}.name")))
            .map(|s| sanitize_filename(&s))
            .unwrap_or_else(|_| "attachment".into());
        Some((mime, name, bytes))
    }
    #[cfg(test)]
    fn cache_stats(&self) -> (usize, usize) {
        let mc = lock(&self.media);
        (mc.map.len(), mc.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            let p = std::env::temp_dir().join(format!("ccenter-chat-{label}-{}-{}", std::process::id(), rid()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn good_tok() -> String {
        "a".repeat(64)
    }

    #[test]
    fn register_verify_and_invalid_inputs() {
        crypto::init();
        let td = TempDir::new("reg");
        let c = Chat::with_dir(td.0.clone(), false);

        // Bad usernames
        for bad in ["", "   ", "has space", "a/b", "é", &"x".repeat(25)] {
            assert!(c.register(bad, &good_tok()).is_err(), "expected bad user: {bad:?}");
        }
        // Bad tokens
        for bad_t in ["", "short", &"z".repeat(64), &"a".repeat(31), &"a".repeat(129)] {
            assert!(c.register("alice", bad_t).is_err(), "expected bad token: {bad_t:?}");
        }
        // Valid registration (with surrounding whitespace trimmed)
        c.register("  alice_1-2  ", &good_tok()).unwrap();
        assert!(c.verify("alice_1-2", &good_tok()));
        assert!(!c.verify("alice_1-2", &"b".repeat(64)));
        assert!(!c.verify("alice_1-2", "short"));
        assert!(!c.verify("bob", &good_tok()));
        // Duplicate rejected
        assert!(c.register("alice_1-2", &"b".repeat(64)).is_err());

        // Atomic persistence & permissions
        let state = td.0.join("chat_state.zst");
        assert!(state.exists());
        assert!(!td.0.join("chat_state.zst.tmp").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&state).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Reload restores users
        let reloaded = Chat::with_dir(td.0.clone(), false);
        assert!(reloaded.verify("alice_1-2", &good_tok()));
    }

    #[test]
    fn enqueue_cooldown_queue_cap_and_text_limit() {
        crypto::init();
        let td = TempDir::new("q");
        let c = Chat::with_dir(td.0.clone(), false);
        c.register("alice", &good_tok()).unwrap();

        // Oversized text rejected
        assert!(c.enqueue("alice", &"x".repeat(MAX_TEXT_BYTES + 1), "", "text", "").is_err());

        // First message goes through immediately
        c.enqueue("alice", "msg0", "", "text", "").unwrap();
        assert_eq!(c.since(0).len(), 1);

        // Next MAX_QUEUE_PER_USER messages are queued during 1s cooldown
        for i in 1..=MAX_QUEUE_PER_USER {
            c.enqueue("alice", &format!("msg{i}"), "", "text", "").unwrap();
        }
        // Queue full
        assert!(c.enqueue("alice", "overflow", "", "text", "").is_err());
        // Still only 1 published message before cooldown expires
        c.flush();
        assert_eq!(c.since(0).len(), 1);

        // Force cooldown elapsed and flush one
        *lock(&c.next_allowed).get_mut("alice").unwrap() = 0;
        c.flush();
        assert_eq!(c.since(0).len(), 2);
        assert_eq!(c.since(1).len(), 1);

        // Reload restores messages and next_id
        let reloaded = Chat::with_dir(td.0.clone(), false);
        assert_eq!(reloaded.since(0).len(), 2);
    }

    #[test]
    fn media_mime_sanitization_traversal_and_cache_eviction() {
        crypto::init();
        let td = TempDir::new("media");
        let c = Chat::with_dir(td.0.clone(), false);

        // Filename sanitization (traversal, CRLF/quote header injection, leading dots, length)
        assert_eq!(sanitize_filename("../../evil.exe"), "evil.exe");
        assert_eq!(sanitize_filename("C:\\temp\\notes.txt"), "notes.txt");
        assert_eq!(sanitize_filename("bad\"\r\n;file.weirdext"), "badfile.weirdext");
        assert_eq!(sanitize_filename("...hidden"), "hidden");
        assert_eq!(sanitize_filename(""), "attachment");
        assert_eq!(sanitize_filename("///"), "attachment");
        let long = format!("{}.exe", "a".repeat(120));
        let trunc = sanitize_filename(&long);
        assert_eq!(trunc.len(), 100);
        assert!(trunc.ends_with(".exe"));

        // Arbitrary non-media files (.txt, .exe, unknown extension) store sanitized name & download MIME
        let id_exe = c.store_media_with_name("application/octet-stream", "../../tool.exe", b"MZtest".to_vec());
        let (mime, name, data) = c.get_media_info(&id_exe).unwrap();
        assert_eq!(mime, "application/octet-stream");
        assert_eq!(name, "tool.exe");
        assert_eq!(data, b"MZtest");

        let id_unk = c.store_media_with_name("application/x-custom-thing", "readme.xyz123", b"hello".to_vec());
        let (mime_u, name_u, _) = c.get_media_info(&id_unk).unwrap();
        assert_eq!(mime_u, "application/octet-stream");
        assert_eq!(name_u, "readme.xyz123");

        // Dangerous MIME downgraded to application/octet-stream
        let id_html = c.store_media("text/html", b"<script>alert(1)</script>".to_vec());
        let (mime, data) = c.get_media(&id_html).unwrap();
        assert_eq!(mime, "application/octet-stream");
        assert_eq!(data, b"<script>alert(1)</script>");

        // Allowlisted MIME preserved
        let id_png = c.store_media("image/png", b"fakepng".to_vec());
        assert_eq!(c.get_media(&id_png).unwrap().0, "image/png");

        // Traversal / invalid IDs rejected
        for bad in ["", "../chat_state.zst", "a/b", "not-hex!", &"a".repeat(65)] {
            assert!(c.get_media(bad).is_none(), "expected None for {bad:?}");
        }

        // Permissions locked down
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dmode = std::fs::metadata(td.0.join("media")).unwrap().permissions().mode() & 0o777;
            let fmode = std::fs::metadata(td.0.join("media").join(&id_html)).unwrap().permissions().mode() & 0o777;
            assert_eq!(dmode, 0o700);
            assert_eq!(fmode, 0o600);
        }

        // Cache item eviction keeps cache bounded while disk copy (including .name) stays readable
        for i in 0..(MAX_MEDIA_CACHE_ITEMS + 5) {
            c.store_media("image/png", vec![i as u8; 16]);
        }
        let (items, bytes) = c.cache_stats();
        assert!(items <= MAX_MEDIA_CACHE_ITEMS);
        assert!(bytes <= MAX_MEDIA_CACHE_BYTES);
        // Evicted items still load from disk with their original sanitized name
        assert_eq!(c.get_media(&id_html).unwrap().0, "application/octet-stream");
        assert_eq!(c.get_media_info(&id_exe).unwrap().1, "tool.exe");
    }

    #[test]
    fn message_ring_caps_at_max_messages() {
        crypto::init();
        let td = TempDir::new("ring");
        let c = Chat::with_dir(td.0.clone(), false);
        for i in 0..(MAX_MESSAGES + 10) {
            lock(&c.messages).push(json!({"id": i + 1, "user": "a", "text": "t", "media": "", "kind": "text", "ts": 0}));
        }
        *lock(&c.next_id) = (MAX_MESSAGES + 10) as u64;
        c.append("a", "last", "", "text", "");
        let all = c.since(0);
        assert_eq!(all.len(), MAX_MESSAGES);
        assert_eq!(all.last().unwrap()["text"], "last");
    }
}
