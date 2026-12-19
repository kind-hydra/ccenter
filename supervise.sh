#!/usr/bin/env bash
# Supervisor: runs ccenter confined in bubblewrap, restarts on crash.
set -euo pipefail
cd "$(dirname "$0")"
command -v bwrap >/dev/null 2>&1 || { echo "bubblewrap required: sudo dnf install bubblewrap"; exit 1; }
[ -x backend/target/release/ccenter ] || cargo build --release --manifest-path backend/Cargo.toml
APP="$PWD"

# resource limits (no core dumps, bounded memory/file-size/fds)
ulimit -c 0
ulimit -v 4194304     # 4 GiB virtual memory
ulimit -f 204800      # 100 MiB max file size
ulimit -n 4096        # open files

BWRAP=(bwrap
  --ro-bind / /                 # whole system read-only
  --bind "$APP" "$APP"          # only the app dir writable (state/media/log/key)
  --dev /dev                    # minimal device nodes
  --dev-bind /dev/tty /dev/tty  # terminal for the TUI
  --proc /proc
  --tmpfs /tmp
  --unshare-pid --unshare-uts --unshare-ipc --unshare-cgroup-try
  --cap-drop ALL                # no capabilities
  --die-with-parent             # sandbox dies if supervisor dies
  --setenv HOME "$HOME"
  --chdir "$APP"
)

trap 'echo "[supervisor] stopping"; exit 0' INT TERM
while true; do
  echo "[supervisor] starting confined ccenter"
  set +e
  "${BWRAP[@]}" -- ./backend/target/release/ccenter run
  code=$?
  set -e
  [ "$code" -eq 0 ] && { echo "[supervisor] clean exit"; break; }
  echo "[supervisor] exited $code — restarting in 2s"
  sleep 2
done
