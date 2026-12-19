cd ~/ccenter
echo "=== tunnel.log tail (the real SSH error) ==="; tail -15 tunnel.log
echo "=== serveo_known_hosts ==="; cat serveo_known_hosts; ssh-keygen -lf serveo_known_hosts 2>/dev/null

# show ALL tunnel lines (so SSH errors reach the console)
python3 - <<'PY'
p="backend/src/tunnel.rs"; s=open(p).read()
s=s.replace('if ["trycloudflare", "serveo", "Forwarding", "ERR", "WRN", "Registered", "Connected"].iter().any(|k| l.contains(k)) { log::log("tunnel", l); }',
            'if !l.trim().is_empty() { log::log("tunnel", l); }',1)
open(p,"w").write(s); print("tunnel logging broadened")
PY

# make sure the pinned key file is actually populated
if [ ! -s serveo_known_hosts ]; then ssh-keyscan -t ed25519 serveo.net > serveo_known_hosts 2>/dev/null || true; fi
if [ ! -s serveo_known_hosts ]; then ssh-keygen -F serveo.net 2>/dev/null | grep -v '^#' > serveo_known_hosts || true; fi
ssh-keygen -lf serveo_known_hosts 2>/dev/null || echo "known_hosts STILL EMPTY"

cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "tunnel: log all lines; ensure serveo_known_hosts populated" && git push
