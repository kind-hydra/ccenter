#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

echo "==> drop garbage"
rm -f jsdelivr.sh photorec.se2 restore-rust.sh revert-nodejs.sh

echo "==> backend/ (Rust)"
mv laptop backend

echo "==> frontend/ (web source)"
mkdir -p frontend/src frontend/static
mv src/app.mjs src/secure.mjs src/pinned.mjs frontend/src/
mv config.mjs frontend/src/config.mjs
mv docs/index.html docs/style.css frontend/static/
mv package-lock.json frontend/package-lock.json
rmdir src 2>/dev/null || true
sed -i 's#from "../config.mjs"#from "./config.mjs"#' frontend/src/app.mjs
# Rust keygen must write the new pinned path
sed -i 's#"src/pinned.mjs"#"frontend/src/pinned.mjs"#' backend/src/main.rs

cat > frontend/package.json <<'EOF'
{
  "name": "ccenter-frontend",
  "private": true,
  "type": "module",
  "scripts": {
    "build": "mkdir -p ../docs && esbuild src/app.mjs --bundle --format=iife --target=es2020 --outfile=../docs/app.js && cp static/index.html static/style.css ../docs/"
  },
  "dependencies": { "tweetnacl": "^1.0.3", "tweetnacl-util": "^0.15.1" },
  "devDependencies": { "esbuild": "^0.25.0" }
}
EOF

cat > package.json <<'EOF'
{
  "name": "ccenter",
  "private": true,
  "scripts": {
    "start": "systemd-inhibit --what=idle:sleep --why=ccenter cargo run --release --manifest-path backend/Cargo.toml -- run",
    "doctor": "cargo run --release --manifest-path backend/Cargo.toml -- doctor",
    "build": "cd frontend && npm install && npm run build",
    "build:rust": "cargo build --release --manifest-path backend/Cargo.toml"
  }
}
EOF

cat > .gitignore <<'EOF'
node_modules/
frontend/node_modules/
backend/target/
keys/
tunnel.txt
EOF

cat > README.md <<'EOF'
# ccenter
E2E-encrypted laptop tunnel + stress test. Cloudflare quick tunnel (IPv4 forced), GitHub Pages frontend.

## Layout
- backend/   Rust server (cargo)        → backend/target/
- frontend/  web source (esbuild)       → frontend/node_modules/
- docs/      built site (Pages: main /docs)
- keys/      laptop private key (ignored)
- ccenter.toml  backend config

## Commands
- npm start        run backend (RPC + cloudflared + publish)
- npm run build    build frontend into docs/
- npm run build:rust   compile backend
- npm run doctor   preflight checks
EOF

echo "==> build both to verify"
npm run build
npm run build:rust

git add -A
git commit -m "reorganize: isolate backend/ and frontend/ with separate build dirs" || true
echo "DONE — npm start"
