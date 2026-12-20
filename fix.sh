#!/usr/bin/env bash
# fix.sh — clean leak from main + state, gitignore secrets, rebuild docs,
# sync hash, push main, repair state branch, wait for Pages.
set -euo pipefail
cd "$(dirname "$0")"
test -f ccenter.toml || { echo "run from ~/ccenter"; exit 1; }

OWNER=$(sed -n 's/^owner *= *"\([^"]*\)".*/\1/p' ccenter.toml)
REPO=$(sed -n 's/^repo *= *"\([^"]*\)".*/\1/p' ccenter.toml)
SITE="https://${OWNER}.github.io/${REPO}"

# 0) Pages builds from main/docs — make sure we're on main, never state
BR=$(git rev-parse --abbrev-ref HEAD)
[ "$BR" = main ] || git checkout main

# 1) push auth via gh + https remote (ssh remote would ignore gh credentials)
gh auth setup-git
URL=$(git remote get-url origin)
case "$URL" in
  git@github.com:*) git remote set-url origin "https://github.com/${URL#git@github.com:}" ;;
  ssh://git@github.com/*) git remote set-url origin "https://github.com/${URL#ssh://git@github.com/}" ;;
esac

# 2) report what sensitive paths actually exist in history (before purging)
echo "== sensitive paths found in history =="
LEAKED_KEY=0
for p in serveo_known_hosts keys/laptop.key chat_state.zst chat_state.json media supervisor.log tunnel.log; do
  if git log --all --format=%h -- "$p" | grep -q .; then
    echo "  $p"
    [ "$p" = keys/laptop.key ] && LEAKED_KEY=1
  fi
done

# 3) gitignore + untrack (files STAY on disk — ssh needs serveo_known_hosts)
touch .gitignore
for line in keys/ serveo_known_hosts chat_state.zst chat_state.json chat_state.zst.tmp \
            media/ tunnel.log supervisor.log tunnel.txt node_modules/ fix.sh bundle.txt '*.key' .env; do
  grep -qxF "$line" .gitignore || echo "$line" >> .gitignore
done
git rm -r --cached --ignore-unmatch -q -- \
  serveo_known_hosts keys chat_state.zst chat_state.json media \
  supervisor.log tunnel.log tunnel.txt node_modules frontend/src/bundle.txt backend/src/bundle.txt || true

# 4) regenerate shared hash + rebuild the Pages bundle
cat > sync-version.sh <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
mapfile -t files < <(find frontend/src -maxdepth 1 -name '*.mjs' ! -name 'version.mjs' | sort)
h=$(cat "${files[@]}" | sha256sum | cut -c1-16)
printf 'export const APP_HASH = "%s";\n' "$h" > frontend/src/version.mjs
printf '%s\n' "$h" > version.hash
echo "app hash: $h"
EOF
chmod +x sync-version.sh
./sync-version.sh
H=$(cat version.hash)

npm --prefix frontend install
if node -e "process.exit((require('./package.json').scripts||{}).build?0:1)"; then npm run build; fi
if node -e "process.exit((require('./frontend/package.json').scripts||{}).build?0:1)"; then npm --prefix frontend run build; fi
if ! grep -q "$H" docs/app.js 2>/dev/null; then
  echo "no build script updated docs/app.js — bundling with esbuild"
  npm exec --yes --package=esbuild -- esbuild frontend/src/app.mjs \
    --bundle --format=iife --target=es2020 --outfile=docs/app.js
  cp -f frontend/static/index.html frontend/static/style.css frontend/static/favicon.ico docs/
fi
grep -q "$H" docs/app.js || { echo "docs/app.js lacks $H — send me frontend/package.json"; exit 1; }

# 5) commit the clean tip (gitignore now protects the sensitive files)
git add -A
git commit -m "clean repo: untrack secrets/logs, sync build hash ${H}" || echo "nothing new to commit"

# 6) purge the sensitive paths from ALL of main's history
FILTER_BRANCH_SQUELCH_WARNING=1 git filter-branch -f --index-filter \
  'git rm -r --cached --ignore-unmatch serveo_known_hosts keys chat_state.zst chat_state.json media supervisor.log tunnel.log' \
  -- HEAD

# 7) push rewritten main
git fetch origin main
git push --force-with-lease -u origin main

# 8) rebuild remote state as a clean orphan holding ONLY tunnel.txt
#    (state was branched off main, so its history carries the leak too;
#     preserve the currently published URL so clients see zero downtime)
tmp=$(mktemp); trap 'rm -f "$tmp"' EXIT
if git fetch origin state 2>/dev/null && git show FETCH_HEAD:tunnel.txt > "$tmp" 2>/dev/null; then :; else
  cp tunnel.txt "$tmp"
fi
blob=$(git hash-object -w "$tmp")
tree=$(printf '100644 blob %s\ttunnel.txt\n' "$blob" | git mktree)
commit=$(git commit-tree "$tree" -m "state: tunnel url (clean orphan)")
git push -f origin "$commit:refs/heads/state"
echo "state branch rebuilt: single orphan commit, tunnel.txt only"

# 9) wait for Pages to serve the matching bundle
echo "waiting for GitHub Pages to deploy ${H} ..."
for i in $(seq 1 24); do
  if curl -fsSL "${SITE}/app.js?cb=$(date +%s)" | grep -q "$H"; then
    echo "LIVE: ${SITE}/app.js carries ${H} — open tabs converge on their next 15s cycle"
    [ "$LEAKED_KEY" = 1 ] && echo "WARNING: keys/laptop.key WAS in history — run 'ccenter keygen', then re-run this script and restart the server"
    exit 0
  fi
  sleep 5
done
echo "not live after 2 min — check Settings > Pages: branch 'main', folder '/docs'"
