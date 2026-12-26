# ccenter

Verification-only secure channel: a GitHub Pages frontend talking to a Rust backend over a
Serveo SSH tunnel. The server verifies (PoW → attestation → captcha → register/auth) and
serves the client bundle. No messaging, no media, no content logging.

- Site: https://kind-hydra.github.io/ccenter/
- API:  https://ccenter.serveousercontent.com

## Layout

    backend/   Rust server (rpc, users, captcha, tunnel, crypto, config) + bin/sync-version
    frontend/  src/*.mjs, static/ (index, style, favicon, 404), tests, build-main.mjs
    docs/      GitHub Pages artifacts (core.js, 404.js, index, style, favicon, 404.html)
    data/      runtime state, gitignored: users.db, main.js, main.sig, core.version, version.hash, vm.key, tunnel.txt
    logs/      server.log, tunnel.log (gitignored)
    keys/      laptop.key (server identity), serveo_known_hosts (gitignored)
    tests/     static_checks.sh, test_fixes.sh
    ccenter.toml  port / origin config

## Prerequisites

Rust (stable), Node.js >= 18, zstd, ssh. Fedora: `sudo dnf install cargo nodejs npm zstd openssh-clients`

## Build

    cargo build --release --manifest-path backend/Cargo.toml
    (cd frontend && npm install && node node_modules/esbuild/install.js)

The npm install-scripts policy blocks esbuild's postinstall; the `install.js` line installs its binary.

## Stamp versions + build the frontend

Generate the bundle-signing key once before the first build:

    (cd frontend && npm run generate:bundle-key)

Back up `data/bundle-signing-private.pem` securely. It must not be committed or shared;
the public key is pinned in `frontend/src/bundlekey.mjs`.

    ./backend/target/release/sync-version
    (cd frontend && npm run build && npm run build:main)

- `sync-version` writes `data/core.version`, `data/version.hash`, `frontend/src/{coreversion,version}.mjs`.
- `npm run build` emits `docs/core.js`, `docs/404.js`, `data/main.js`, copies `static/*` to `docs/`.
- `npm run build:main` obfuscates `data/main.js` and writes its ECDSA signature to `data/main.sig`.
  The frontend verifies this signature against the public key pinned in `core.js` before executing
  the remotely served bundle. **Always run it after `npm run build`**
  (the plain build overwrites the obfuscated bundle).
- This signature protects the dynamic bundle against backend/artifact tampering; it does not protect
  against a compromise of the GitHub Pages frontend that delivers the pinned key and verifier.

There is no root `npm start` / supervisor / `sync-version.sh` anymore — run the binary directly.

## Run

    nohup ./backend/target/release/ccenter run >> logs/server.log 2>&1 &

CLI:

    ccenter --help
    ccenter run
    ccenter keygen
    ccenter doctor
    ccenter -v run

Stop:            pkill -f 'release/ccenter'
Tunnel restart:  pkill -f 'serveo.net'   (the tunnel loop respawns ssh)

Health:

    curl -s http://127.0.0.1:8080/health
    curl -s https://ccenter.serveousercontent.com/health

## Serveo tunnel — one-time key registration

The `ccenter` subdomain is reserved by registering the tunnel SSH key; without it serveo
assigns a random URL on reconnect and the pinned STABLE_URL returns 502.

1. Key: `~/.ssh/serveo_ccenter` — fingerprint: `ssh-keygen -lf ~/.ssh/serveo_ccenter.pub`
2. Add it at https://console.serveo.net/ssh/keys (GitHub/Google login).
3. Reconnect: `pkill -f 'serveo.net'` — expect "Forwarding HTTP traffic from https://ccenter.serveousercontent.com".

Host key is pinned via `keys/serveo_known_hosts` (StrictHostKeyChecking=yes).
Free tier may show a browser interstitial; curl/API traffic is unaffected.

## Tests

    (cd backend && cargo test --quiet)
    node --test frontend/test/*.test.mjs
    bash tests/test_fixes.sh

## Publish (GitHub Pages)

Pages serves `docs/` from `main`. After frontend changes:
`sync-version` -> `npm run build` -> `node build-main.mjs` -> commit -> push.
If CORE_VERSION changed, hard-refresh the site (Ctrl+Shift+R).

## Devtools

Shift+middle-click toggles the panel (Stats / Tweaks); Esc closes.
Tweaks + adaptive render scale persist in the `cc_scene` cookie.

## Users store

SQLite at `data/users.db` (WAL, 0600). Tokens stored as SHA3-256 hashes (`sha3:<hex>`);
constant-time verification.

## Attest codec key rotation (manual)

    python3 -c "import secrets,pathlib;k=secrets.token_hex(32);pathlib.Path('data/vm.key').write_text(k+'\n');pathlib.Path('frontend/src/vmkey.mjs').write_text(f'export const VM_KEY = \"{k}\";\n')"
    (cd frontend && node build-main.mjs)

`data/vm.key` (server) and `frontend/src/vmkey.mjs` (bundled into main.js) must match; both are gitignored.

## Config

`ccenter.toml`: port (8080), origin. Env overrides: `CCENTER_STATE_DIR` (default `data/`),
`TUNNEL=cf` to use cloudflared instead of serveo.
