# ccenter

Verification-only secure channel: a GitHub Pages frontend talking to a Rust backend over a
Serveo SSH tunnel. The server verifies (PoW → attestation → captcha → register/auth) and
serves the client bundle. No messaging, no media, no content logging.

- Site: https://kind-hydra.github.io/ccenter/
- API:  https://ccenter.serveousercontent.com

## Layout

    backend/   Rust server (rpc, users, captcha, tunnel, crypto, config)
    frontend/  src/*.mjs, static/ (index, style, favicon, 404), tests, build-main.mjs
    docs/      GitHub Pages artifacts (core.js, 404.js, index, style, favicon, 404.html)
    data/      runtime state, gitignored: users.db, main.js, main.sig, core.version, version.hash, vm.key
    logs/      server.log, tunnel.log (gitignored)
    keys/      laptop.key (server identity), serveo_known_hosts (gitignored)
    ccenter.toml  port / origin config

## Prerequisites

Rust (stable), Node.js >= 18, ssh. Fedora: `sudo dnf install cargo nodejs npm openssh-clients`

## Build

    cargo build --release --manifest-path backend/Cargo.toml
    (cd frontend && npm install && node node_modules/esbuild/install.js)

The npm install-scripts policy blocks esbuild's postinstall; the `install.js` line installs its binary.

## Build the frontend

Generate the bundle-signing key once before the first build:

    (cd frontend && npm run generate:bundle-key)

Back up `data/bundle-signing-private.pem` securely. It must not be committed or shared;
the public key is pinned in `frontend/src/bundlekey.mjs`.

    (cd frontend && npm run build && npm run build:main)

- `npm run build` emits `docs/core.js`, `docs/404.js`, `data/main.js`, copies `static/*` to `docs/`.
- `npm run build:main` obfuscates `data/main.js` and writes its ECDSA signature to `data/main.sig`.
  The frontend verifies this signature against the public key pinned in `core.js` before executing
  the remotely served bundle. **Always run it after `npm run build`**
  (the plain build overwrites the obfuscated bundle).
- This signature protects the dynamic bundle against backend/artifact tampering; it does not protect
  against a compromise of the GitHub Pages frontend that delivers the pinned key and verifier.

Run the binary directly; there is no supervisor script.

## Run

    nohup ./backend/target/release/ccenter run >> logs/server.log 2>&1 &

CLI:

    ccenter --help
    ccenter run
    ccenter keygen
    ccenter doctor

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

    cargo test --manifest-path backend/Cargo.toml --quiet
    node --test frontend/test/*.test.mjs

## Publish (GitHub Pages)

Pages serves `docs/` from `main`. After frontend changes:
`(cd frontend && npm run build && npm run build:main)` -> commit -> push.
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
