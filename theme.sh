#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cat > frontend/static/style.css <<'EOF'
:root{
  --bg:#000;--fg:#fff;--muted:#9a9a9a;--accent:#89b4fa;--line:#222;--card:#000;
  --ok:#7fd962;--bad:#f26d78;--btn-fg:#000;
}
@media (prefers-color-scheme: light){
  :root{--bg:#fff;--fg:#000;--muted:#666;--accent:#5b9bf6;--line:#e6e6e6;--card:#fff;--ok:#2e9e4f;--bad:#d64550;--btn-fg:#000;}
}
*{box-sizing:border-box}
html,body{height:100%}
body{margin:0;background:var(--bg);color:var(--fg);font:14px/1.55 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;display:grid;place-items:center;padding:1.5rem}
.wrap{display:grid;width:100%;max-width:600px}
.view{grid-area:1/1;opacity:0;pointer-events:none;transition:opacity .45s ease}
.view.active{opacity:1;pointer-events:auto}
#loader{display:grid;place-items:center}
.card{background:var(--card);border:1px solid var(--line);border-radius:14px;padding:2rem;display:flex;flex-direction:column;align-items:center;gap:.9rem;text-align:center;width:100%}
.spinner{width:30px;height:30px;border-radius:50%;border:3px solid var(--line);border-top-color:var(--accent);animation:spin .8s linear infinite}
@keyframes spin{to{transform:rotate(360deg)}}
h2{font-size:1rem;font-weight:600;margin:0}
.detail{color:var(--muted);font-size:.8rem;margin:0;min-height:1.2em;max-width:400px;word-break:break-word}
.detail.err{color:var(--bad)}
.progress{width:100%;max-width:300px;height:4px;background:var(--line);border-radius:3px;overflow:hidden}
#bar{height:100%;width:0;background:var(--accent);transition:width .2s ease}
.pct{color:var(--muted);font-size:.75rem}
.q{margin:.4rem 0 0;font-size:.85rem}
.fp{color:var(--accent);font-size:.8rem;letter-spacing:.04em}
.pub{color:var(--muted);font-size:.68rem;word-break:break-all;max-width:380px}
header{display:flex;align-items:center;justify-content:space-between;gap:1rem;margin-bottom:1.25rem}
h1{font-size:1.05rem;font-weight:600;letter-spacing:.06em;margin:0}
.status{display:flex;align-items:center;gap:.5rem;min-width:0}
.status code{color:var(--muted);font-size:.72rem;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:280px}
.dot{width:8px;height:8px;border-radius:50%;background:var(--muted);flex:none}
.dot.up{background:var(--ok)}.dot.down{background:var(--bad)}
.controls{display:flex;flex-wrap:wrap;gap:.7rem;align-items:end;margin-bottom:1.1rem}
label{display:flex;flex-direction:column;gap:.25rem;font-size:.66rem;color:var(--muted);text-transform:uppercase;letter-spacing:.06em}
input{background:var(--card);border:1px solid var(--line);color:var(--fg);border-radius:7px;padding:.4rem .5rem;width:5.2rem;font:inherit}
input:focus{outline:none;border-color:var(--accent)}
button{background:var(--card);border:1px solid var(--line);color:var(--fg);border-radius:7px;padding:.45rem .9rem;font:inherit;cursor:pointer;transition:border-color .15s}
button:hover{border-color:var(--accent)}
button.primary{background:var(--accent);border-color:var(--accent);color:var(--btn-fg);font-weight:600}
button:disabled{opacity:.5;cursor:default}
.metrics{display:grid;grid-template-columns:repeat(6,1fr);gap:.5rem;margin-bottom:1.1rem}
.metrics div{background:var(--card);border:1px solid var(--line);border-radius:9px;padding:.55rem .35rem;text-align:center}
.metrics span{display:block;font-size:1rem;font-weight:600}
.metrics small{color:var(--muted);font-size:.6rem;text-transform:uppercase;letter-spacing:.05em}
.tests{display:flex;align-items:center;gap:.7rem;margin-bottom:1.1rem}
#secresult{font-size:.75rem;color:var(--muted)}
#log{background:var(--card);border:1px solid var(--line);border-radius:9px;padding:.7rem;font-size:.72rem;color:var(--muted);height:140px;overflow:auto;white-space:pre-wrap;margin:0}
@media(max-width:560px){.metrics{grid-template-columns:repeat(3,1fr)}}
EOF

npm run build
git add -A && git commit -m "centered, pure B/W + light blue, auto dark/light, content-hugging layout" && git push
echo "DONE — hard-refresh"
