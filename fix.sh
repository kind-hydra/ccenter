#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# match the real content domain; ignore the console
sed -i 's#".serveo.net"#".serveousercontent.com"#' backend/src/tunnel.rs
sed -i 's#sub.starts_with("api.")#sub.starts_with("api.") || sub.starts_with("console.")#' backend/src/tunnel.rs
# CSP: allow the content domain
sed -i 's#https://\*.serveo.net#https://*.serveousercontent.com#' frontend/static/index.html

# WebGL: plain RENDERER/VENDOR (debug extension deprecated)
python3 - <<'PY'
p="frontend/src/guard.mjs"; s=open(p).read()
s=s.replace('''    const dbg = gl.getExtension("WEBGL_debug_renderer_info");
    s.renderer = dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : "";''',
            '    s.renderer = gl.getParameter(gl.RENDERER) || "";',1)
s=s.replace('''    const d = gl.getExtension("WEBGL_debug_renderer_info");
    parts.push(gl.getParameter(d.UNMASKED_VENDOR_WEBGL) + "|" + gl.getParameter(d.UNMASKED_RENDERER_WEBGL));''',
            '    parts.push(gl.getParameter(gl.VENDOR) + "|" + gl.getParameter(gl.RENDERER));',1)
open(p,"w").write(s); print("guard patched")
PY

cargo build --release --manifest-path backend/Cargo.toml
npm run build
git add -A && git commit -m "serveo: match serveousercontent.com (not console); WebGL plain RENDERER" && git push
echo "DONE — restart npm start"
