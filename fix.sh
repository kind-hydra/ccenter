cd ~/ccenter
python3 - <<'PY'
p="frontend/static/index.html"; s=open(p).read()
clip='<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48"/></svg>'
mic='<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" y1="19" x2="12" y2="23"/><line x1="8" y1="23" x2="16" y2="23"/></svg>'
s=s.replace('<button id="attach" title="attach">📎</button>', '<button id="attach" title="attach" aria-label="attach">'+clip+'</button>')
s=s.replace('<button id="mic" title="voice">🎤</button>', '<button id="mic" title="voice" aria-label="voice">'+mic+'</button>')
open(p,"w").write(s); print("icons swapped")
PY

cat >> frontend/static/style.css <<'EOF'
/* compact bubbles + larger name/time + icon buttons */
#msgs { gap: 6px; }
.msg { padding: 5px 10px; line-height: 1.35; }
.msg .u { font-size: 13px; }
.msg .t { font-size: 12px; }
.msg div { margin-top: 1px; }
#attach, #mic { display: inline-flex; align-items: center; justify-content: center; padding: 9px 11px; }
#attach svg, #mic svg { display: block; }
EOF
npm run build
git add -A && git commit -m "chat: SVG icons (no emoji), compact bubbles, larger name/time" && git push
echo "DONE — hard-refresh"
