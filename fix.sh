#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# install visibly + obfuscate via direct bin (fallback: plain copy so app still builds)
( cd frontend
  npm i -D javascript-obfuscator
  if ./node_modules/.bin/javascript-obfuscator src/guard.mjs --output src/guard.obf.mjs \
      --compact true --rename-globals false --target browser \
      --control-flow-flattening true --control-flow-flattening-threshold 0.25 \
      --string-array true --string-array-encoding base64 --string-array-threshold 0.5 \
      --dead-code-injection true --dead-code-injection-threshold 0.1 \
      --identifier-names-generator hexadecimal; then
    echo "OBFUSCATED ok"
  else
    echo "obfuscation failed — using plain guard (still functional)"
    cp src/guard.mjs src/guard.obf.mjs
  fi )

# app: live PoW progress + assess stage (these didn't run last time)
python3 - <<'PY'
import re
p="frontend/src/app.mjs"; s=open(p).read()
if 'Solving challenge"); setBar(55)' not in s:
    s=s.replace('async function getTok() {','async function getTok() {\n  stage("Connecting", "Solving challenge"); setBar(55);',1)
s=re.sub(r'solvePow\(c\.challenge, c\.difficulty\)',
         'solvePow(c.challenge, c.difficulty, n => { setBar(55 + Math.min(20, n / (2 ** c.difficulty) * 20)); stage("Connecting", "Solving challenge… " + (n / 1000).toFixed(0) + "k hashes"); })', s, count=1)
if 'Checking environment' not in s:
    s=s.replace('try { const att = await assess();','stage("Connecting", "Checking environment"); setBar(90);\n    try { const att = await assess();',1)
open(p,"w").write(s); print("progress wired")
PY

# server: difficulty 16
sed -i 's/(now_ms(),18)/(now_ms(),16)/; s/"difficulty":18/"difficulty":16/' backend/src/rpc.rs

cargo build --release --manifest-path backend/Cargo.toml
npm run build
git add -A && git commit -m "install obfuscator properly + fallback; PoW progress; difficulty 16" && git push
echo "DONE — restart npm start, hard-refresh"
