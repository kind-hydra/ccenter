cd ~/ccenter
cat >> frontend/static/style.css <<'EOF'
/* ===== chat normalization: type, contrast, alignment ===== */
#setup.view.active, #app.view.active {
  width: 100%; max-width: 480px; margin: 0 auto; box-sizing: border-box;
  background: #0d1117; color: #e6edf3; border: 1px solid #30363d; border-radius: 14px;
  font: 14px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif;
}
#setup.view.active { display: flex !important; flex-direction: column; gap: 12px; padding: 24px; }
#app.view.active { display: flex !important; flex-direction: column; height: min(72vh, 620px); padding: 0; overflow: hidden; }
#setup h1 { color: #e6edf3; font-size: 22px; font-weight: 700; line-height: 1.2; margin: 0; }
#setup .sub { color: #9da7b3; font-size: 13px; line-height: 1.5; margin: 0; }
#setup input { width: 100%; box-sizing: border-box; background: #161b22; color: #e6edf3; border: 1px solid #30363d; border-radius: 8px; padding: 11px 12px; font-size: 14px; line-height: 1.4; }
#setup input::placeholder, #app .chatfoot input::placeholder { color: #6e7681; }
#setup .primary, #app .primary { background: #1f6feb; color: #fff; border: 0; border-radius: 8px; padding: 11px 16px; font-size: 14px; font-weight: 600; cursor: pointer; }
#setup .err { color: #f85149; font-size: 13px; min-height: 18px; margin: 0; }
#app .chathead { display: flex; align-items: center; gap: 10px; padding: 12px 16px; border-bottom: 1px solid #30363d; background: #161b22; }
#app .chan { color: #58a6ff; font-weight: 700; font-size: 15px; }
#app .who { color: #9da7b3; font-size: 13px; flex: 1; }
#app .link { background: none; border: 0; color: #9da7b3; font-size: 13px; cursor: pointer; padding: 4px 6px; }
#msgs { flex: 1 1 auto; min-height: 0; overflow-y: auto; padding: 16px; display: flex; flex-direction: column; gap: 8px; background: #0d1117; }
.msg { max-width: 78%; padding: 8px 12px; border-radius: 12px; background: #161b22; border: 1px solid #30363d; color: #e6edf3; align-self: flex-start; font-size: 14px; line-height: 1.45; word-break: break-word; overflow-wrap: anywhere; }
.msg.me { align-self: flex-end; background: #1f6feb; border-color: #1f6feb; color: #fff; }
.msg .u { font-size: 11px; font-weight: 600; color: #58a6ff; }
.msg.me .u { color: #dbeafe; }
.msg .t { font-size: 10px; color: #8b949e; margin-left: 6px; }
.msg.me .t { color: #dbeafe; }
.msg div { margin-top: 3px; }
.msg img, .msg video { max-width: 220px; border-radius: 8px; margin-top: 6px; display: block; }
.msg audio { max-width: 220px; margin-top: 6px; display: block; }
.msg a { color: #58a6ff; } .msg.me a { color: #dbeafe; }
#app .pending { padding: 4px 16px; color: #8b949e; font-size: 12px; min-height: 20px; background: #0d1117; }
#app .chatfoot { display: flex; align-items: center; gap: 8px; padding: 12px 16px; border-top: 1px solid #30363d; background: #161b22; }
#app .chatfoot input { flex: 1; min-width: 0; box-sizing: border-box; background: #0d1117; color: #e6edf3; border: 1px solid #30363d; border-radius: 8px; padding: 10px 12px; font-size: 14px; line-height: 1.4; }
#app .chatfoot button { padding: 10px 14px; font-size: 14px; }
#attach, #mic { background: #21262d; border: 1px solid #30363d; border-radius: 8px; color: #e6edf3; cursor: pointer; }
#mic.rec { background: #f85149; border-color: #f85149; }
EOF
npm run build
git add -A && git commit -m "chat: normalize type scale, explicit light-on-dark contrast, snap/align cards" && git push
echo "DONE — hard-refresh"
