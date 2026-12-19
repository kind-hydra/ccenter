#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
cp backend/src/log.rs backend/src/log.rs.bak

cat > backend/src/log.rs <<'EOF'
pub fn log(tag: &str, msg: &str) {
    let mut out = String::new();
    let mut it = msg.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            // skip ANSI escape sequence (CSI: ESC [ ... final-letter)
            if it.peek() == Some(&'[') {
                it.next();
                while let Some(&n) = it.peek() { it.next(); if n.is_ascii_alphabetic() { break; } }
            }
            continue;
        }
        if c == '\r' || c == '\n' || (c.is_control() && c != '\t') { continue; }
        out.push(c);
    }
    println!("[{}] {}", tag, out.trim());
}
EOF

cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "log: strip CR/ANSI/control chars + trim (fix garbled serveo output)" && git push
echo "DONE — restart npm start"
