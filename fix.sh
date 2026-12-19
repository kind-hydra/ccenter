#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

python3 - <<'PY'
p="backend/src/tunnel.rs"; s=open(p).read()
s=s.replace('let mut pos = 0u64;',
            'let mut pos = std::fs::metadata("tunnel.log").map(|m| m.len()).unwrap_or(0);',1)
s=s.replace('unsafe { libc::waitpid(pid as i32, std::ptr::null_mut(), 0); }',
            'let mut wstatus: i32 = 0; unsafe { libc::waitpid(pid as i32, &mut wstatus, 0); } let xcode = if libc::WIFEXITED(wstatus) { libc::WEXITSTATUS(wstatus) } else { -1 };',1)
s=s.replace('log::log("tunnel", "exited — restarting in 3s");',
            'log::log("tunnel", &format!("exited code={xcode} — restarting in 3s"));',1)
open(p,"w").write(s); print("tail-at-end + exit-code logging")

p="supervise.sh"; s=open(p).read()
if 'pkill -f "ssh.*serveo"' not in s:
    s=s.replace('while true; do','pkill -f "ssh.*serveo" 2>/dev/null || true\nwhile true; do',1)
open(p,"w").write(s); print("stale-ssh cleanup added")
PY

echo "--- host-key pinning check ---"
grep -n "StrictHostKeyChecking\|UserKnownHostsFile" backend/src/tunnel.rs
cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "tunnel: tail at end (no re-read dupes), log ssh exit code, supervisor clears stale ssh" && git push
echo DONE
