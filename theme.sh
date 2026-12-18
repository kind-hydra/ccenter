#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cat > frontend/static/index.html <<'EOF'
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<meta http-equiv="Content-Security-Policy"
      content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self';
               connect-src 'self' https://cdn.jsdelivr.net https://*.trycloudflare.com;
               img-src 'self' data:; base-uri 'none'; form-action 'none';
               upgrade-insecure-requests; require-trusted-types-for 'script'">
<title>ccenter</title>
<link rel="stylesheet" href="style.css">
</head>
<body>
<div class="bg" aria-hidden="true">
  <div class="geo ring r1"></div><div class="geo ring r2"></div><div class="geo ring r3"></div><div class="geo ring r4"></div>
  <div class="geo line l1"></div><div class="geo line l2"></div><div class="geo line l3"></div>
  <div class="geo pt d1"></div><div class="geo pt d2"></div><div class="geo pt d3"></div><div class="geo pt d4"></div><div class="geo pt d5"></div>
</div>
<div class="wrap">
  <section id="loader" class="view active">
    <div class="card">
      <div class="spinner"></div>
      <h2 id="stage-title">Starting</h2>
      <p id="stage-detail" class="detail">Preparing secure channel…</p>
      <div class="progress"><div id="bar"></div></div>
      <span id="pct" class="pct">0%</span>
      <div id="trust" hidden>
        <p class="q">Do you trust this public key?</p>
        <code id="fp" class="fp"></code>
        <code id="pubkey" class="pub"></code>
        <button id="trustbtn" class="primary">Trust &amp; continue</button>
      </div>
    </div>
  </section>
  <section id="app" class="view">
    <header>
      <h1>ccenter</h1>
      <div class="status"><span id="dot" class="dot"></span><code id="tunnel"></code></div>
    </header>
    <section class="controls">
      <label>requests<input id="n" type="number" value="200" min="1"></label>
      <label>concurrency<input id="c" type="number" value="8" min="1"></label>
      <label>bytes<input id="size" type="number" value="1024" min="0"></label>
      <button id="start" class="primary">run</button>
    </section>
    <section class="metrics">
      <div><span id="ok">0</span><small>ok</small></div>
      <div><span id="fail">0</span><small>fail</small></div>
      <div><span id="rps">–</span><small>rps</small></div>
      <div><span id="p50">–</span><small>p50 ms</small></div>
      <div><span id="p95">–</span><small>p95 ms</small></div>
      <div><span id="max">–</span><small>max ms</small></div>
    </section>
    <section class="tests">
      <button id="tamper">tamper</button>
      <button id="replay">replay</button>
      <span id="secresult"></span>
    </section>
    <pre id="log"></pre>
  </section>
</div>
<script src="app.js"></script>
</body>
</html>
EOF

cat > frontend/static/style.css <<'EOF'
:root{--page:#000;--win:rgba(255,255,255,.72);--fg:#000;--muted:#555;--line:rgba(0,0,0,.1);--tint:rgba(0,0,0,.045);--glass-line:rgba(0,0,0,.08);--accent:#2563eb;--ok:#1f8f43;--bad:#cf3f4a;--btn-fg:#fff}
@media (prefers-color-scheme: light){:root{--page:#fff;--win:rgba(0,0,0,.72);--fg:#fff;--muted:#aaa;--line:rgba(255,255,255,.14);--tint:rgba(255,255,255,.06);--glass-line:rgba(255,255,255,.14);--accent:#89b4fa;--ok:#7fd962;--bad:#f26d78;--btn-fg:#000}}
*{box-sizing:border-box}
body{margin:0;min-height:100vh;background:var(--page);color:var(--fg);font:14px/1.55 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;display:grid;place-items:center;padding:1.5rem}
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
.wrap{position:relative;z-index:1;display:grid;width:100%;max-width:540px}
.view{grid-area:1/1;opacity:0;pointer-events:none;transition:opacity .45s ease}
.view.active{opacity:1;pointer-events:auto}
#loader{display:grid;place-items:center}
.card,#app{background:var(--win);backdrop-filter:blur(16px) saturate(1.25);-webkit-backdrop-filter:blur(16px) saturate(1.25);border:1px solid var(--glass-line);border-radius:22px;box-shadow:0 10px 44px rgba(0,0,0,.28)}
.card{padding:1.9rem;display:flex;flex-direction:column;align-items:center;gap:.9rem;text-align:center;width:100%}
.spinner{width:30px;height:30px;border-radius:50%;border:3px solid var(--line);border-top-color:var(--accent);animation:spin .8s linear infinite}
@keyframes spin{to{transform:rotate(360deg)}}
h2{font-size:1rem;font-weight:600;margin:0}
.detail{color:var(--muted);font-size:.92rem;margin:0;min-height:1.3em;max-width:420px;word-break:break-word;font-variant-numeric:tabular-nums}
.detail.err{color:var(--bad)}
.progress{width:100%;max-width:300px;height:4px;background:var(--line);border-radius:3px;overflow:hidden}
#bar{height:100%;width:0;background:var(--accent);transition:width .2s ease}
.pct{color:var(--muted);font-size:.75rem}
.q{margin:.4rem 0 0;font-size:.85rem}
.fp{color:var(--accent);font-size:.8rem;letter-spacing:.04em}
.pub{color:var(--muted);font-size:.66rem;word-break:break-all;max-width:400px}
#app{padding:1.4rem}
header{display:flex;align-items:center;justify-content:space-between;gap:1rem;margin-bottom:1.2rem}
h1{font-size:1.05rem;font-weight:600;letter-spacing:.06em;margin:0}
.status{display:flex;align-items:center;gap:.5rem;min-width:0}
.status code{color:var(--muted);font-size:.72rem;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:260px}
.dot{width:8px;height:8px;border-radius:50%;background:var(--muted);flex:none}
.dot.up{background:var(--ok)}.dot.down{background:var(--bad)}
.controls{display:flex;flex-wrap:wrap;gap:.7rem;align-items:end;margin-bottom:1.1rem}
label{display:flex;flex-direction:column;gap:.25rem;font-size:.66rem;color:var(--muted);text-transform:uppercase;letter-spacing:.06em}
input{background:var(--tint);border:1px solid var(--line);color:var(--fg);border-radius:8px;padding:.4rem .5rem;width:5.2rem;font:inherit}
input:focus{outline:none;border-color:var(--accent)}
button{background:var(--tint);border:1px solid var(--line);color:var(--fg);border-radius:8px;padding:.45rem .9rem;font:inherit;cursor:pointer;transition:border-color .15s}
button:hover{border-color:var(--accent)}
button.primary{background:var(--accent);border-color:var(--accent);color:var(--btn-fg);font-weight:600}
button:disabled{opacity:.5;cursor:default}
.metrics{display:grid;grid-template-columns:repeat(6,1fr);gap:.5rem;margin-bottom:1.1rem}
.metrics div{background:var(--tint);border:1px solid var(--line);border-radius:11px;padding:.55rem .35rem;text-align:center}
.metrics span{display:block;font-size:1rem;font-weight:600}
.metrics small{color:var(--muted);font-size:.6rem;text-transform:uppercase;letter-spacing:.05em}
.tests{display:flex;align-items:center;gap:.7rem;margin-bottom:1.1rem}
#secresult{font-size:.75rem;color:var(--muted)}
#log{background:var(--tint);border:1px solid var(--line);border-radius:11px;padding:.7rem;font-size:.72rem;color:var(--muted);height:140px;overflow:auto;white-space:pre-wrap;margin:0}
@media(max-width:560px){.metrics{grid-template-columns:repeat(3,1fr)}}
@media (prefers-reduced-motion: reduce){.geo{animation:none;transition:none;translate:none}.spinner{animation:none}}
EOF

# app.mjs: only the retry loop changes (smooth x.xxx countdown)
python3 - <<'PY'
import re,io
p="frontend/src/app.mjs"
s=open(p).read()
new='''async function retry(fn, what) {
  let n = 0;
  for (;;) {
    try { return await fn(); }
    catch (e) {
      n++;
      const delay = Math.min(1000 * 2 ** (n - 1), 30000);
      const title = $("stage-title").textContent;
      const prefix = `${what}: ${e.message} · retry ${n} in `;
      const end = performance.now() + delay;
      await new Promise(res => {
        const frame = () => {
          const left = Math.max(0, end - performance.now());
          stage(title, prefix + (left / 1000).toFixed(3) + "s");
          if (left <= 0) res(); else requestAnimationFrame(frame);
        };
        frame();
      });
    }
  }
}'''
s=re.sub(r'async function retry\(fn, what\) \{.*?\n\}', new, s, count=1, flags=re.S)
open(p,"w").write(s)
print("patched retry")
PY

npm run build
git add -A && git commit -m "bigger status, ms countdown, intense drifting/flickering geometry, glassier window" && git push
echo "DONE — hard-refresh"
