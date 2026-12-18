#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cat > frontend/static/style.css <<'EOF'
:root{--page:#000;--win:#f5f4f2;--fg:#0c0c0c;--muted:#5c5c5c;--line:#e4e3e0;--tint:#edece9;--border:#d9d8d4;--accent:#2563eb;--ok:#1f8f43;--bad:#cf3f4a;--btn-fg:#fff}
@media (prefers-color-scheme: light){:root{--page:#fff;--win:#101013;--fg:#f4f4f5;--muted:#a2a2a8;--line:#26262b;--tint:#1a1a1f;--border:#2c2c33;--accent:#89b4fa;--ok:#7fd962;--bad:#f26d78;--btn-fg:#000}}
*{box-sizing:border-box}
body{margin:0;min-height:100vh;background:var(--page);color:var(--fg);font:14px/1.5 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;display:grid;place-items:center;padding:1.5rem}
.bg{position:fixed;inset:0;overflow:hidden;pointer-events:none;z-index:0}
.geo{position:absolute;will-change:transform,opacity;translate:calc(var(--mx,0)*var(--d)*1px) calc(var(--my,0)*var(--d)*1px);transition:translate .35s cubic-bezier(.2,.8,.2,1);animation:drift var(--dur,16s) ease-in-out infinite alternate,flicker var(--fl,7s) ease-in-out infinite}
@keyframes drift{from{transform:translate(0,0) rotate(0deg)}to{transform:translate(20px,-24px) rotate(12deg)}}
@keyframes flicker{0%,100%{opacity:var(--o)}42%{opacity:calc(var(--o)*.5)}68%{opacity:calc(var(--o)*.85)}}
.ring{border-radius:50%;border:1.5px solid var(--accent)}
.r1{width:460px;height:460px;top:-140px;left:-120px;--o:.34;--d:26;--dur:18s;--fl:6s}
.r2{width:340px;height:340px;bottom:-110px;right:-90px;--o:.36;--d:-34;--dur:22s;--fl:8s;border-color:var(--muted)}
.r3{width:190px;height:190px;top:40%;right:9%;--o:.3;--d:18;--dur:14s;--fl:5s}
.r4{width:280px;height:280px;top:54%;left:-70px;--o:.26;--d:-16;--dur:24s;--fl:7.5s;border-color:var(--muted)}
.line{height:1.5px;background:var(--accent)}
.l1{width:260px;top:20%;left:7%;--o:.34;--d:-22;--dur:20s;--fl:7s}
.l2{width:180px;bottom:16%;left:28%;--o:.32;--d:30;--dur:16s;--fl:9s;background:var(--muted)}
.l3{width:130px;top:72%;right:13%;--o:.34;--d:24;--dur:17s;--fl:6.5s}
.pt{width:7px;height:7px;border-radius:50%;background:var(--accent)}
.d1{top:28%;left:45%;--o:.55;--d:40;--dur:12s;--fl:4s}
.d2{top:62%;right:22%;--o:.5;--d:-28;--dur:19s;--fl:6s;background:var(--muted)}
.d3{top:12%;right:33%;--o:.55;--d:22;--dur:15s;--fl:5s}
.d4{top:47%;left:16%;--o:.55;--d:-36;--dur:13s;--fl:4.5s}
.d5{top:82%;left:54%;--o:.5;--d:30;--dur:21s;--fl:5.5s;background:var(--muted)}
.wrap{position:relative;z-index:1;display:grid;width:100%;max-width:520px}
.view{grid-area:1/1;opacity:0;pointer-events:none;transition:opacity .45s ease}
.view.active{opacity:1;pointer-events:auto}
#loader{display:grid;place-items:center}
.card,#app{background:var(--win);border:1px solid var(--border);border-radius:20px;box-shadow:0 8px 32px rgba(0,0,0,.22)}
.card{padding:1.35rem 1.5rem;display:flex;flex-direction:column;align-items:center;gap:.5rem;text-align:center;width:100%}
.spinner{width:26px;height:26px;border-radius:50%;border:3px solid var(--line);border-top-color:var(--accent);animation:spin .8s linear infinite}
@keyframes spin{to{transform:rotate(360deg)}}
h2{font-size:.95rem;font-weight:600;margin:0}
.detail{color:var(--muted);font-size:.9rem;font-weight:500;margin:0;min-height:1.25em;max-width:400px;word-break:break-word;font-variant-numeric:tabular-nums}
.detail.err{color:var(--bad)}
.progress{width:100%;max-width:260px;height:4px;background:var(--line);border-radius:3px;overflow:hidden}
#bar{height:100%;width:0;background:var(--accent);transition:width .2s ease}
.pct{color:var(--muted);font-size:.78rem;font-weight:500;font-variant-numeric:tabular-nums}
.q{margin:.25rem 0 0;font-size:.84rem}
.fp{color:var(--accent);font-size:.78rem;letter-spacing:.04em}
.pub{color:var(--muted);font-size:.64rem;word-break:break-all;max-width:380px}
#app{padding:1.3rem}
header{display:flex;align-items:center;justify-content:space-between;gap:1rem;margin-bottom:1.1rem}
h1{font-size:1.05rem;font-weight:600;letter-spacing:.06em;margin:0}
.status{display:flex;align-items:center;gap:.5rem;min-width:0}
.status code{color:var(--muted);font-size:.72rem;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:250px}
.dot{width:8px;height:8px;border-radius:50%;background:var(--muted);flex:none}
.dot.up{background:var(--ok)}.dot.down{background:var(--bad)}
.controls{display:flex;flex-wrap:wrap;gap:.7rem;align-items:end;margin-bottom:1rem}
label{display:flex;flex-direction:column;gap:.25rem;font-size:.66rem;color:var(--muted);text-transform:uppercase;letter-spacing:.06em}
input{background:var(--tint);border:1px solid var(--line);color:var(--fg);border-radius:8px;padding:.4rem .5rem;width:5.2rem;font:inherit}
input:focus{outline:none;border-color:var(--accent)}
button{background:var(--tint);border:1px solid var(--line);color:var(--fg);border-radius:8px;padding:.45rem .9rem;font:inherit;cursor:pointer;transition:border-color .15s}
button:hover{border-color:var(--accent)}
button.primary{background:var(--accent);border-color:var(--accent);color:var(--btn-fg);font-weight:600}
button:disabled{opacity:.5;cursor:default}
.metrics{display:grid;grid-template-columns:repeat(6,1fr);gap:.5rem;margin-bottom:1rem}
.metrics div{background:var(--tint);border:1px solid var(--line);border-radius:11px;padding:.55rem .35rem;text-align:center}
.metrics span{display:block;font-size:1rem;font-weight:600}
.metrics small{color:var(--muted);font-size:.6rem;text-transform:uppercase;letter-spacing:.05em}
.tests{display:flex;align-items:center;gap:.7rem;margin-bottom:1rem}
#secresult{font-size:.75rem;color:var(--muted)}
#log{background:var(--tint);border:1px solid var(--line);border-radius:11px;padding:.7rem;font-size:.72rem;color:var(--muted);height:140px;overflow:auto;white-space:pre-wrap;margin:0}
@media(max-width:560px){.metrics{grid-template-columns:repeat(3,1fr)}}
@media (prefers-reduced-motion: reduce){.geo{animation:none;transition:none;translate:none}.spinner{animation:none}}
EOF

npm run build
git add -A && git commit -m "solid off-white/off-black window; compact center; medium-weight status+pct" && git push
echo "DONE — hard-refresh"
