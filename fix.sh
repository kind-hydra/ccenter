#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# supervisor SSH: dedicated key + reserved subdomain, -n (no stdin steal), no -N (prints URL)
python3 - <<'PY'
import re
p="backend/src/tunnel.rs"; s=open(p).read()
new='c.args(["-i", &format!("{}/.ssh/serveo_ccenter", std::env::var("HOME").unwrap_or_default()), "-n", "-R", &format!("{}:80:localhost:{port}", std::env::var("SERVEO_NAME").unwrap_or_else(|_| "ccenter".into())), "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null", "-o", "ServerAliveInterval=15", "-o", "ExitOnForwardFailure=yes", "serveo.net"]);'
s2=re.sub(r'c\.args\(\[[^\]]*serveo\.net[^\]]*\]\);', new, s, count=1)
open(p,"w").write(s2); print("ssh args:", "ok" if s2!=s else "NO MATCH — paste tunnel.rs")
PY

# frontend: fixed stable URL, skip discovery
grep -q STABLE_URL frontend/src/config.mjs || echo 'export const STABLE_URL = "https://ccenter.serveousercontent.com";' >> frontend/src/config.mjs
python3 - <<'PY'
import re
p="frontend/src/app.mjs"; s=open(p).read()
s=s.replace('import { OWNER, REPO, RAW_URL } from "./config.mjs";','import { OWNER, REPO, RAW_URL, STABLE_URL } from "./config.mjs";',1)
s=re.sub(r'async function refreshTunnel\(\) \{.*?\n\}', 'async function refreshTunnel() { tunnel = STABLE_URL; }', s, count=1, flags=re.S)
open(p,"w").write(s); print("frontend locked to stable URL")
PY

cargo build --release --manifest-path backend/Cargo.toml
npm run build
git add -A && git commit -m "stable serveo subdomain (key+reserved name); frontend locked to fixed URL, no discovery" && git push
echo "DONE — npm start runs RPC + stable tunnel together"
