//! Minimal stderr passthrough. The old ring/store/tailer/classify/TUI-alert
//! implementation has been removed; call sites keep compiling via these two fns.
pub fn log(tag: &str, msg: &str) { eprintln!("[{tag}] {msg}"); }
pub fn tail_file(_path: &str, _tag: &str) {}
