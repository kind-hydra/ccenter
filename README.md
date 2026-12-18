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
