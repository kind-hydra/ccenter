#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# add serveousercontent.com only if missing (robust, idempotent)
grep -q 'serveousercontent' frontend/static/index.html || \
  sed -i 's#https://\*.trycloudflare.com#https://*.trycloudflare.com https://*.serveousercontent.com#' frontend/static/index.html

# WebGL: strip the deprecated debug extension, use plain RENDERER/VENDOR
python3 - <<'PY'
import re
p="frontend/src/guard.mjs"; s=open(p).read()
s=re.sub(r'const dbg = gl\.getExtension\("WEBGL_debug_renderer_info"\);\s*\n\s*s\.renderer = dbg \? gl\.getParameter\(dbg\.UNMASKED_RENDERER_WEBGL\) : "";',
         's.renderer = gl.getParameter(gl.RENDERER) || "";', s)
s=re.sub(r'const d = gl\.getExtension\("WEBGL_debug_renderer_info"\);\s*\n\s*parts\.push\(gl\.getParameter\(d\.UNMASKED_VENDOR_WEBGL\) \+ "\|" \+ gl\.getParameter\(d\.UNMASKED_RENDERER_WEBGL\)\);',
         'parts.push(gl.getParameter(gl.VENDOR) + "|" + gl.getParameter(gl.RENDERER));', s)
open(p,"w").write(s)
print("debug-ext remaining:", s.count("WEBGL_debug_renderer_info"))
PY

npm run build
git add -A && git commit -m "ensure CSP serveousercontent + WebGL RENDERER applied" && git push

echo "--- live CSP right now (Pages may lag ~1min) ---"
curl -s https://kind-hydra.github.io/ccenter/ | grep -o "connect-src[^;\"]*"
