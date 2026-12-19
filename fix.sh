#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

python3 - <<'PY'
# ---------- chat.rs: media id + mime validation ----------
p="backend/src/chat.rs"; s=open(p).read()
s=s.replace('    pub fn get_media(&self, id: &str) -> Option<(String, Vec<u8>)> {\n        if let Some(m)',
            '    pub fn get_media(&self, id: &str) -> Option<(String, Vec<u8>)> {\n        if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_hexdigit()) { return None; }\n        if let Some(m)',1)
s=s.replace('    pub fn store_media(&self, mime: &str, bytes: Vec<u8>) -> String {\n        let id',
            '    pub fn store_media(&self, mime: &str, bytes: Vec<u8>) -> String {\n        const OK: &[&str] = &["image/png","image/jpeg","image/gif","image/webp","audio/webm","audio/ogg","audio/mpeg","video/mp4","video/webm"];\n        let mime = if OK.contains(&mime) { mime } else { "application/octet-stream" };\n        let id',1)
open(p,"w").write(s); print("chat media validation")

# ---------- rpc.rs: nosniff, replay cache, per-token rate ----------
p="backend/src/rpc.rs"; s=open(p).read()
# State + init: add tok_rate
s=s.replace('rate: Mutex<HashMap<String,(f64,i64)>>, chat: Arc<Chat> }',
            'rate: Mutex<HashMap<String,(f64,i64)>>, tok_rate: Mutex<HashMap<String,(f64,i64)>>, chat: Arc<Chat> }',1)
s=s.replace('rate:Mutex::new(HashMap::new()),chat})',
            'rate:Mutex::new(HashMap::new()),tok_rate:Mutex::new(HashMap::new()),chat})',1)
# respond_media: nosniff + disposition
s=s.replace('fn respond_media(req:tiny_http::Request,mime:&str,bytes:Vec<u8>,o:&str){let mut r=Response::from_data(bytes).with_status_code(200).with_header(hdr(b"Content-Type",mime.as_bytes())).with_header(hdr(b"Cache-Control",b"public, max-age=31536000"));',
            'fn respond_media(req:tiny_http::Request,mime:&str,bytes:Vec<u8>,o:&str){let disp=if mime=="application/octet-stream"{"attachment"}else{"inline"};let mut r=Response::from_data(bytes).with_status_code(200).with_header(hdr(b"Content-Type",mime.as_bytes())).with_header(hdr(b"X-Content-Type-Options",b"nosniff")).with_header(hdr(b"Content-Disposition",disp.as_bytes())).with_header(hdr(b"Cache-Control",b"public, max-age=31536000"));',1)
# per-token rate + replay nonce check before open_wire
s=s.replace('    let plain=match crypto::open_wire(&st.sk,e,n,c)',
'''    { let mut tr=st.tok_rate.lock().unwrap(); let now=now_ms(); let en=tr.entry(tok.to_string()).or_insert((20.0,now)); en.0=(en.0+(now-en.1) as f64*0.01).min(20.0); en.1=now; if en.0<1.0{respond(req,429,"{}".into(),&st.origin);return;} en.0-=1.0; }
    { let mut seen=st.seen.lock().unwrap(); let now=now_ms(); seen.retain(|_,exp| *exp>now); if seen.contains_key(n){log::log("rpc",&format!("replay ip={ip}"));respond(req,400,"{}".into(),&st.origin);return;} seen.insert(n.to_string(),now+120_000); }
    let plain=match crypto::open_wire(&st.sk,e,n,c)''',1)
open(p,"w").write(s); print("rpc hardening")

# ---------- tunnel.rs: pin Serveo host key ----------
p="backend/src/tunnel.rs"; s=open(p).read()
s=s.replace('"StrictHostKeyChecking=no"','"StrictHostKeyChecking=yes"',1)
s=s.replace('"UserKnownHostsFile=/dev/null"',
            '&format!("UserKnownHostsFile={}/serveo_known_hosts", std::env::current_dir().unwrap().display())',1)
open(p,"w").write(s); print("tunnel host-key pinning")

# ---------- main.rs + tunnel.rs: env-configurable ports (for nginx front) ----------
p="backend/src/main.rs"; s=open(p).read()
s=s.replace('Err(_) => std::net::TcpListener::bind(("127.0.0.1", cfg.port))? };',
            'Err(_) => std::net::TcpListener::bind(("127.0.0.1", std::env::var("CCENTER_RPC_PORT").ok().and_then(|x| x.parse().ok()).unwrap_or(cfg.port)))? };',1)
open(p,"w").write(s)
p="backend/src/tunnel.rs"; s=open(p).read()
s=s.replace('&format!("{}:80:localhost:{port}", std::env::var("SERVEO_NAME").unwrap_or_else(|_| "ccenter".into()))',
            '&format!("{}:80:localhost:{}", std::env::var("SERVEO_NAME").unwrap_or_else(|_| "ccenter".into()), std::env::var("CCENTER_TUNNEL_TARGET").ok().and_then(|x| x.parse::<u16>().ok()).unwrap_or(port))',1)
open(p,"w").write(s); print("env ports wired")
PY

# pin Serveo's host key (verify the fingerprint against Serveo's published one!)
ssh-keyscan -t ed25519 serveo.net > serveo_known_hosts 2>/dev/null
echo "Pinned Serveo host key fingerprint:"; ssh-keygen -lf serveo_known_hosts

# nginx front config (user-mode) to defeat request smuggling
cat > ccenter.nginx.conf <<'EOF'
pid nginx.pid;
error_log error.log warn;
events { worker_connections 256; }
http {
  access_log off;
  client_max_body_size 4m;
  client_body_timeout 10s;
  client_header_timeout 10s;
  keepalive_timeout 15s;
  server {
    listen 127.0.0.1:8080;
    location / {
      proxy_pass http://127.0.0.1:8081;
      proxy_http_version 1.1;
      proxy_set_header Connection "";
      proxy_set_header X-Forwarded-For $remote_addr;
      proxy_read_timeout 30s;
    }
  }
}
EOF

cat > proxy-up.sh <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
command -v nginx >/dev/null 2>&1 || { echo "install nginx: sudo dnf install nginx"; exit 1; }
mkdir -p nginx-prefix
nginx -p "$PWD/nginx-prefix/" -c "$PWD/ccenter.nginx.conf" -t
nginx -p "$PWD/nginx-prefix/" -c "$PWD/ccenter.nginx.conf"
echo "nginx fronting 127.0.0.1:8080 -> 8081 (smuggling-safe)"
echo "run server with:  CCENTER_RPC_PORT=8081 npm start   (or supervise)"
EOF
chmod +x proxy-up.sh
grep -q nginx-prefix .gitignore || printf 'nginx-prefix/\nserveo_known_hosts\n' >> .gitignore

cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "harden: media id/mime validation+nosniff, replay-nonce cache, per-token rate limit, SSH host-key pin, nginx anti-smuggling front" && git push
echo "DONE"
