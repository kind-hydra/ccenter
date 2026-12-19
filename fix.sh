#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

python3 - <<'PY'
p="backend/src/rpc.rs"; s=open(p).read()
s=s.replace('h.field.as_str().eq_ignore_ascii_case(name)',
            'h.field.as_str().as_str().eq_ignore_ascii_case(name)',1)
s=s.replace('match p.get(ch) { Some((t, d)) if now_ms()-t < 120_000 => { let h = crate::crypto::pow_hash(ch, nonce); let bits = crate::crypto::lz_bits(&h); p.remove(ch); bits >= *d }, _ => false }',
            'match p.get(ch).map(|(t, d)| (*t, *d)) { Some((t, d)) if now_ms()-t < 120_000 => { p.remove(ch); let h = crate::crypto::pow_hash(ch, nonce); crate::crypto::lz_bits(&h) >= d }, _ => false }',1)
s=s.replace('let e = r.entry(ip).or_insert((20.0, now_ms()));',
            'let e = r.entry(ip.clone()).or_insert((20.0, now_ms()));',1)
s=s.replace('let tok_ok = { let mut t = st.tokens.lock().unwrap();',
            'let tok_ok = { let t = st.tokens.lock().unwrap();',1)
open(p,"w").write(s); print("patched")
PY

cargo build --release --manifest-path backend/Cargo.toml
npm run build
git add -A && git commit -m "fix: AsciiStr compare, pow borrow, ip clone" && git push
echo "DONE — restart npm start"
