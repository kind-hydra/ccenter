cd ~/ccenter
python3 - <<'PY'
p="frontend/src/app.mjs"; s=open(p).read()
s=s.replace(
'      stage("Connecting", "Fetching tunnel"); setBar(30);\n      await refreshTunnel();\n      stage("Connecting", "Verifying"); setBar(70);',
'      if (n === 0) { stage("Connecting", "Fetching tunnel"); setBar(30); }\n      await refreshTunnel();\n      if (n === 0) { stage("Connecting", "Verifying"); setBar(70); }',1)
open(p,"w").write(s); print("patched")
PY
npm run build
git add -A && git commit -m "fix: no Verifying flash on retry" && git push
