#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# child stdin -> null (stops SSH/cloudflared reading the terminal)
sed -i 's#cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()#cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()#' backend/src/tunnel.rs
# SSH: -N = no remote command, just port forwarding
sed -i 's#c.args(\["-R",#c.args(["-N", "-R",#' backend/src/tunnel.rs

cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "fix: child stdin=null + ssh -N so SSH stops stealing TUI keystrokes" && git push
echo "DONE — npm start"
