cd ~/ccenter/backend && cargo add zstd && cd ..

python3 - <<'PY'
import re
p="backend/src/chat.rs"; s=open(p).read()
new_new='''    pub fn new() -> Self {
        let c = Self {
            users: Mutex::new(HashMap::new()), messages: Mutex::new(Vec::new()),
            media: Mutex::new(HashMap::new()), queues: Mutex::new(HashMap::new()),
            next_allowed: Mutex::new(HashMap::new()), next_id: Mutex::new(0),
        };
        let raw = std::fs::read("chat_state.zst").ok().and_then(|comp| zstd::decode_all(&comp[..]).ok()).or_else(|| std::fs::read("chat_state.json").ok());
        if let Some(d) = raw {
            if let Ok(v) = serde_json::from_slice::<Value>(&d) {
                if let Some(u) = v["users"].as_object() { for (k, val) in u { if let Some(h) = val.as_str() { c.users.lock().unwrap().insert(k.clone(), h.to_string()); } } }
                if let Some(m) = v["messages"].as_array() { *c.messages.lock().unwrap() = m.clone(); }
                if let Some(id) = v["next_id"].as_u64() { *c.next_id.lock().unwrap() = id; }
            }
        }
        c
    }'''
new_save='''    fn save(&self) {
        let u = self.users.lock().unwrap(); let m = self.messages.lock().unwrap(); let id = self.next_id.lock().unwrap();
        let v = json!({"users": *u, "messages": *m, "next_id": *id});
        if let Ok(comp) = zstd::encode_all(v.to_string().as_bytes(), 3) { std::fs::write("chat_state.zst", comp).ok(); }
    }'''
s=re.sub(r'    pub fn new\(\) -> Self \{.*?\n    \}', new_new, s, count=1, flags=re.S)
s=re.sub(r'    fn save\(&self\) \{.*?\n    \}', new_save, s, count=1, flags=re.S)
open(p,"w").write(s); print("zstd persistence wired")
PY

# keep runtime data out of git
printf 'chat_state.zst\nchat_state.json\nmedia/\ntunnel.log\n' >> .gitignore

cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "chat history persisted to zstd-compressed chat_state.zst (level 3)" && git push
echo "DONE — restart npm start"
