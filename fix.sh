#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cat > supervise.sh <<'EOF'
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
EOF
chmod +x supervise.sh

# log.rs: tail an external file into the log store under a tag
cat >> backend/src/log.rs <<'EOF'

pub fn tail_file(path: &'static str, tag: &'static str) {
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader, Seek, SeekFrom};
        let mut pos = 0u64;
        loop {
            if let Ok(f) = std::fs::File::open(path) {
                let mut r = BufReader::new(f);
                let _ = r.seek(SeekFrom::Start(pos));
                let mut line = String::new();
                loop {
                    line.clear();
                    match r.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(n) => { pos += n as u64; let t = line.trim(); if !t.is_empty() { log(tag, t); } }
                        Err(_) => break,
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
    });
}
EOF

# main.rs: start the supervisor tail
python3 - <<'PY'
p="backend/src/main.rs"; s=open(p).read()
if 'tail_file("supervisor.log"' not in s:
    s=s.replace('    crypto::init();\n    let sk = crypto::load_secret()?;',
                '    crypto::init();\n    log::tail_file("supervisor.log", "supervisor");\n    let sk = crypto::load_secret()?;',1)
open(p,"w").write(s); print("supervisor tail wired")
PY

grep -q supervisor.log .gitignore || echo 'supervisor.log' >> .gitignore
cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "supervisor log section: tail supervisor.log into TUI under 'supervisor' tag" && git push
echo "DONE — npm run supervise"
