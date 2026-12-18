#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

python3 - <<'PY'
import re
p="frontend/src/app.mjs"; s=open(p).read()

# add a throttled re-discovery helper after the log() definition
s=s.replace(
'const log = s => { const el = $("log"); el.textContent += s + "\\n"; el.scrollTop = el.scrollHeight; };',
'''const log = s => { const el = $("log"); el.textContent += s + "\\n"; el.scrollTop = el.scrollHeight; };
let lastRediscover = 0;
async function rediscover() {
  const now = Date.now();
  if (now - lastRediscover < 5000) return;
  lastRediscover = now;
  try {
    const r = await fetch(RAW_URL + "?v=" + now);
    if (r.ok) { const t = (await r.text()).trim();
      if (t.startsWith("https://") && t !== tunnel) { tunnel = t; log("tunnel: re-discovered " + t.replace("https://", "")); } }
  } catch (_) {}
}''', 1)

# retry: re-discover on any non-jsDelivr failure before waiting
s=s.replace(
'catch (e) { n++; setError(true); log(`${what}: ${e.message}`); const delay = Math.min(1000 * 2 ** (n - 1), 30000); await countdown(delay, `${what}: ${e.message} · retry ${n} in`); }',
'catch (e) { n++; setError(true); log(`${what}: ${e.message}`); if (what !== "jsDelivr") await rediscover(); const delay = Math.min(1000 * 2 ** (n - 1), 30000); await countdown(delay, `${what}: ${e.message} · retry ${n} in`); }', 1)

# run(): re-discover on request failure too
s=s.replace(
'catch (e) { fail++; setError(true); log("fail: " + e.message); $("dot").className = "dot down"; }',
'catch (e) { fail++; setError(true); log("fail: " + e.message); $("dot").className = "dot down"; await rediscover(); }', 1)

open(p,"w").write(s); print("patched rediscover")
PY

npm run build
git add -A && git commit -m "re-discover tunnel URL on connection failure (fixes stale-hostname NXDOMAIN)" && git push
echo "DONE — hard-refresh"
