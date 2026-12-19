#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

python3 - <<'PY'
import re
p="frontend/static/index.html"; s=open(p).read()
# remove the orphaned debug sections left by the earlier regex
s=re.sub(r'\s*<section class="metrics">.*?<pre id="log"></pre>\s*</section>', '', s, flags=re.S)
# allow tunnel media under the strict CSP
s=s.replace("img-src 'self' data:;", "img-src 'self' https://*.serveousercontent.com data: blob:; media-src 'self' https://*.serveousercontent.com blob:;")
open(p,"w").write(s); print("html cleaned")
PY

# chat panel only visible when active
sed -i 's#\.chat{height:min(72vh,640px);display:flex;flex-direction:column}#.chat.active{height:min(72vh,640px);display:flex;flex-direction:column}#' frontend/static/style.css

# render via DOM nodes (Trusted-Types safe, no innerHTML)
python3 - <<'PY'
import re
p="frontend/src/app.mjs"; s=open(p).read()
new='''function render(m) {
  const d = document.createElement("div");
  d.className = "msg" + (m.user === me?.user ? " me" : "");
  const u = document.createElement("span"); u.className = "u"; u.textContent = m.user;
  const t = document.createElement("span"); t.className = "t"; t.textContent = new Date(m.ts).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  d.append(u, t);
  if (m.text) { const x = document.createElement("div"); x.textContent = m.text; d.appendChild(x); }
  if (m.media) {
    const url = tunnel + "/media/" + m.media; let el;
    if (m.kind === "image") { el = document.createElement("img"); el.src = url; el.alt = ""; }
    else if (m.kind === "voice") { el = document.createElement("audio"); el.controls = true; el.src = url; }
    else if (m.kind === "video") { el = document.createElement("video"); el.controls = true; el.src = url; }
    else { el = document.createElement("a"); el.href = url; el.target = "_blank"; el.textContent = "attachment"; }
    d.appendChild(el);
  }
  $("msgs").appendChild(d); $("msgs").scrollTop = $("msgs").scrollHeight;
}'''
s2=re.sub(r'function render\(m\) \{.*?\$\("msgs"\)\.scrollTop = \$\("msgs"\)\.scrollHeight; \}', new, s, count=1, flags=re.S)
open(p,"w").write(s2); print("render:", "ok" if s2!=s else "NO MATCH")
PY

npm run build
git add -A && git commit -m "fix: remove orphaned debug sections, gate .chat on active, Trusted-Types-safe render" && git push
echo "DONE — hard-refresh"
