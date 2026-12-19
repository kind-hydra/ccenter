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
