#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# frontend: add the bypass header to every tunnel request
python3 - <<'PY'
p="frontend/src/app.mjs"; s=open(p).read()
s=s.replace('"Content-Type": "text/plain"',
            '"Content-Type": "text/plain", "serveo-skip-browser-warning": "true"')
s=s.replace('fetch(tunnel + "/challenge")',
            'fetch(tunnel + "/challenge", { headers: { "serveo-skip-browser-warning": "true" } })')
open(p,"w").write(s); print("frontend headers added")
PY

# backend: allow the header in the CORS preflight
sed -i 's#b"Access-Control-Allow-Headers",b"Content-Type"#b"Access-Control-Allow-Headers",b"Content-Type, serveo-skip-browser-warning"#' backend/src/rpc.rs

cargo build --release --manifest-path backend/Cargo.toml
npm run build
git add -A && git commit -m "serveo: skip-browser-warning header + CORS preflight allow" && git push
echo "DONE — restart npm start, hard-refresh"
