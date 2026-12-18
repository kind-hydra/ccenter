#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# add the button to the loader card
grep -q 'id="dnsfallback"' frontend/static/index.html || \
sed -i 's#<span id="pct" class="pct">0%</span>#<span id="pct" class="pct">0%</span>\n      <button id="dnsfallback" class="primary" hidden>Use standard DNS</button>#' frontend/static/index.html

python3 - <<'PY'
import re
p="frontend/src/app.mjs"; s=open(p).read()
s=s.replace("dohBlocked = false;", "dohBlocked = false, standardDns = false;", 1)

s=re.sub(r'async function dnsReady\(host\) \{.*?\n\}', '''async function dnsReady(host) {
  if (standardDns) return;
  stage("Connecting to tunnel", "Resolving DNS (DoH)");
  let n = 0;
  for (;;) {
    if (dns.host === host && dns.expires > Date.now()) { setError(false); return; }
    let res = null, err = null;
    try { res = await doh(host); } catch (e) { err = e; }
    if (res) { dns = { host, ip: res.ip, expires: Date.now() + res.ttl }; setError(false); return; }
    n++; progress(Math.min(45 + n * 4, 70));
    log(`dns: attempt ${n} failed (${err ? "resolvers unreachable" : "NXDOMAIN"})`);
    setError(true);
    if (err) {
      stage("Connecting to tunnel", "DoH resolvers are blocked on this network");
      $("dnsfallback").hidden = false; sizeWrap();
      await new Promise(r => { $("dnsfallback").onclick = () => { standardDns = true; $("dnsfallback").hidden = true; setError(false); sizeWrap(); r(); }; });
      return;
    }
    await countdown(DNS_DEFAULT, "DNS not propagated · re-query in");
  }
}''', s, count=1, flags=re.S)

s=re.sub(r'async function refreshDns\(\) \{.*?\n\}', '''async function refreshDns() {
  if (standardDns) return;
  const host = tunnel.replace("https://", "");
  if (dns.host === host && dns.expires > Date.now()) return;
  try { const r = await doh(host); if (r) dns = { host, ip: r.ip, expires: Date.now() + r.ttl }; } catch (_) {}
}''', s, count=1, flags=re.S)

open(p,"w").write(s); print("patched dnsReady/refreshDns + standardDns flag")
PY

npm run build
git add -A && git commit -m "offer 'Use standard DNS' button when DoH is blocked" && git push
echo "DONE — hard-refresh"
