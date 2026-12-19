#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
slog() { printf '%s %s\n' "$(date '+%H:%M:%S')" "$*" >> supervisor.log; }
command -v bwrap >/dev/null 2>&1 || { echo "bubblewrap required: sudo dnf install bubblewrap"; exit 1; }
slog "supervisor online pid=$$"
[ -x backend/target/release/ccenter ] || { slog "building release binary"; cargo build --release --manifest-path backend/Cargo.toml; }
APP="$PWD"
ulimit -c 0; ulimit -v 4194304; ulimit -f 204800; ulimit -n 4096
slog "limits: mem=4GiB file=100MiB fds=4096 coredump=off"
BWRAP=(bwrap --ro-bind / / --bind "$APP" "$APP" --dev /dev --dev-bind /dev/tty /dev/tty --proc /proc --tmpfs /tmp --unshare-pid --unshare-uts --unshare-ipc --unshare-cgroup-try --cap-drop ALL --die-with-parent --setenv HOME "$HOME" --chdir "$APP")
slog "sandbox: ro-root caps=ALL-dropped ns=pid,uts,ipc,cgroup die-with-parent"
trap 'slog "supervisor stopping"; exit 0' INT TERM
while true; do
  slog "starting confined ccenter"
  set +e
  "${BWRAP[@]}" -- ./backend/target/release/ccenter run
  code=$?
  set -e
  if [ "$code" -eq 0 ]; then slog "clean exit (0)"; break; fi
  slog "exited code=$code — restarting in 2s"
  sleep 2
done
