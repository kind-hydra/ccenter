cd ~/ccenter
python3 - <<'PY'
import re
p="backend/src/tunnel.rs"; s=open(p).read()
new='''fn line(l: &str, gh: &Github, site: &str, published: &AtomicBool, opened: &AtomicBool) {
    if ["trycloudflare", "serveo", "Forwarding", "ERR", "WRN", "Registered", "Connected"].iter().any(|k| l.contains(k)) { log::log("tunnel", l); }
    if let Some(url) = extract_url(l) {
        if !published.swap(true, SeqCst) {
            match gh.publish(&url) {
                Ok(_) => { if !opened.swap(true, SeqCst) { log::log("sys", &format!("site → {site}")); } }
                Err(e) => { log::log("github", &format!("publish failed: {e}")); published.store(false, SeqCst); }
            }
        }
    }
}'''
s2=re.sub(r'fn line\(l: &str, gh: &Github, site: &str, published: &AtomicBool, opened: &AtomicBool\) \{.*?\n\}', new, s, count=1, flags=re.S)
open(p,"w").write(s2); print("line:", "ok" if s2!=s else "NO MATCH")
PY
cargo build --release --manifest-path backend/Cargo.toml
git add -A && git commit -m "rewrite line() balanced, no browser auto-open" && git push
echo DONE
