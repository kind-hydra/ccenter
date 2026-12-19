#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

python3 - <<'PY'
p="backend/src/rpc.rs"; s=open(p).read()
s=s.replace('let reply:Value=match path.as_str(){','let mut reply:Value=match path.as_str(){',1)
s=s.replace('    match crypto::seal_reply(&st.sk,e,&serde_json::to_vec(&reply).unwrap())',
            '    reply["rid"]=json!(n);\n    match crypto::seal_reply(&st.sk,e,&serde_json::to_vec(&reply).unwrap())',1)
open(p,"w").write(s); print("rid added to all replies")
PY

cat >> frontend/static/style.css <<'EOF'
#setup h1 { color: var(--txt, #e6edf3); }
.chan { color: var(--acc, #58a6ff); }
#setup .sub { color: var(--mut, #9da7b3); }
#setup input { color: var(--txt, #e6edf3); }
EOF

cargo build --release --manifest-path backend/Cargo.toml
npm run build
git add -A && git commit -m "fix: rid on register/send/upload replies; brighten #chaos heading" && git push
echo "DONE — restart npm start, hard-refresh"
