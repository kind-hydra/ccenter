cd ~/ccenter/backend && cargo add libc && cd ..

python3 - <<'PY'
# main.rs: inherit listener, pass fd, pid shutdown
p="backend/src/main.rs"; s=open(p).read()
s=s.replace('rpc::serve(port, origin, sk)','rpc::serve(listener, origin, sk)')
s=s.replace('let origin = cfg.origin(); let port = cfg.port;','let origin = cfg.origin();')
s=s.replace('    let shutdown = Arc::new(AtomicBool::new(false));',
'''    let shutdown = Arc::new(AtomicBool::new(false));
    let listener = match std::env::var("CCENTER_LISTEN_FD") { Ok(fd) => unsafe { <std::net::TcpListener as std::os::unix::io::FromRawFd>::from_raw_fd(fd.parse().unwrap_or(0)) }, Err(_) => std::net::TcpListener::bind(("127.0.0.1", cfg.port))? };
    let listen_fd = std::os::unix::io::AsRawFd::as_raw_fd(&listener);''',1)
s=s.replace('tui::run(shutdown.clone(), shared.clone(), cfg.port)?;','tui::run(shutdown.clone(), shared.clone(), cfg.port, listen_fd)?;')
s=s.replace('if let Some(c) = shared.lock().unwrap().as_mut() { let _ = c.kill(); }','if let Some(pid) = *shared.lock().unwrap() { unsafe { libc::kill(pid as i32, libc::SIGTERM); } }')
open(p,"w").write(s); print("main patched")

# chat.rs: fix borrow conflicts in enqueue/flush
import re
p="backend/src/chat.rs"; s=open(p).read()
ne='''    pub fn enqueue(&self, user: &str, text: &str, media: &str, kind: &str) {
        let now = now_ms(); let immediate;
        { let mut q = self.queues.lock().unwrap(); let mut na = self.next_allowed.lock().unwrap();
          let e = q.entry(user.to_string()).or_default(); let a = *na.get(user).unwrap_or(&0);
          if e.is_empty() && now >= a { immediate = true; na.insert(user.to_string(), now + 1000); }
          else { e.push_back(json!({"text":text,"media":media,"kind":kind})); immediate = false; } }
        if immediate { self.append(user, text, media, kind); }
    }'''
nf='''    pub fn flush(&self) {
        let now = now_ms(); let mut batch = Vec::new();
        { let mut q = self.queues.lock().unwrap(); let mut na = self.next_allowed.lock().unwrap();
          for (u, queue) in q.iter_mut() { if now >= *na.get(u).unwrap_or(&0) { if let Some(m) = queue.pop_front() {
              batch.push((u.clone(), m["text"].as_str().unwrap_or("").to_string(), m["media"].as_str().unwrap_or("").to_string(), m["kind"].as_str().unwrap_or("text").to_string()));
              na.insert(u.clone(), now + 1000); } } } }
        for (u, t, md, k) in batch { self.append(&u, &t, &md, &k); }
    }'''
s=re.sub(r'    pub fn enqueue\(&self[^\n]*\n', ne+"\n", s, count=1)
s=re.sub(r'    pub fn flush\(&self\)[^\n]*\n', nf+"\n", s, count=1)
open(p,"w").write(s); print("chat patched")

# tui.rs: reload arm must early-return (match arms are ())
p="backend/src/tui.rs"; s=open(p).read()
s=s.replace('log::log("fail", &format!("exec failed: {e}"));\n            false','log::log("fail", &format!("exec failed: {e}"));\n            return false;',1)
open(p,"w").write(s); print("tui patched")

# tunnel.rs: drop unused Child import
p="backend/src/tunnel.rs"; s=open(p).read()
s=s.replace("use std::process::{Child, Command, Stdio};","use std::process::{Command, Stdio};")
open(p,"w").write(s); print("tunnel patched")
PY

cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "fix hot-reload build: libc dep, main listener wiring, chat lock borrows, tui return" && git push
echo "DONE — npm start, then 'reload'"
