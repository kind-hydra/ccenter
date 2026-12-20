#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
umask 077                                   # everything created is private
slog() { printf '%s %s\n' "$(date '+%H:%M:%S')" "$*" >> supervisor.log; }
command -v bwrap >/dev/null 2>&1 || { echo "bubblewrap required: sudo dnf install bubblewrap"; exit 1; }
[ -x backend/target/release/ccenter ] || cargo build --release --manifest-path backend/Cargo.toml
slog "supervisor online pid=$$ — provisioning"
APP="$PWD"
STATE_DIR="$APP/state"
# keys & permissions
[ -f keys/laptop.key ] || { ./backend/target/release/ccenter keygen; slog "generated server key"; }
mkdir -p "$STATE_DIR/media"
chmod 600 keys/laptop.key serveo_known_hosts 2>/dev/null || true
chmod 600 operator.key 2>/dev/null || true
chmod 600 "$HOME/.ssh/serveo_ccenter" 2>/dev/null || true
chmod 700 "$STATE_DIR" "$STATE_DIR/media" media 2>/dev/null || true
slog "permissions locked (0600 keys, 0700 state/media)"
ulimit -c 0; ulimit -v 4194304; ulimit -f 204800; ulimit -n 4096
ulimit -l unlimited 2>/dev/null || true    # allow mlockall
BWRAP=(bwrap --ro-bind / / --bind "$STATE_DIR" "$STATE_DIR" --dev /dev --dev-bind /dev/tty /dev/tty --proc /proc --tmpfs /tmp --unshare-pid --unshare-uts --unshare-ipc --unshare-cgroup-try --cap-drop ALL --die-with-parent --setenv HOME "$HOME" --setenv CCENTER_STATE_DIR "$STATE_DIR" --chdir "$APP")
slog "sandbox: ro-root ro-app rw-state caps-dropped ns=pid,uts,ipc,cgroup seccomp-W^X die-with-parent"
trap 'slog "supervisor stopping"; exit 0' INT TERM
pkill -f "ssh -F /dev/null .*serveo\.net" 2>/dev/null || true
while true; do
  slog "starting confined ccenter"
  set +e; "${BWRAP[@]}" -- ./backend/target/release/ccenter run; code=$?; set -e
  if [ "$code" -eq 0 ]; then slog "clean exit (0)"; break; fi
  slog "exited code=$code — restarting in 2s"; sleep 2
done
