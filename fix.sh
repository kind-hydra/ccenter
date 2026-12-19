#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
FONT="$(find /usr/share/fonts -name '*.ttf' -print -quit 2>/dev/null)"
[ -n "$FONT" ] || { echo "install a ttf font: sudo dnf install dejavu-sans-fonts"; exit 1; }
cp "$FONT" backend/src/font.ttf
echo "font: $FONT"

cat > backend/src/captcha.rs <<'EOF'
use crate::crypto;
use ab_glyph::FontRef;
use image::{ImageFormat, Rgb, RgbImage};
use imageproc::drawing::{draw_line_segment_mut, draw_text_mut};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
const FONT: &[u8] = include_bytes!("font.ttf");
const ALPHA: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64 }
fn rnd() -> u32 { let b = sodiumoxide::randombytes::randombytes(4); u32::from_le_bytes([b[0], b[1], b[2], b[3]]) }
fn rf() -> f32 { rnd() as f32 / u32::MAX as f32 }
pub struct Captcha { ch: Mutex<HashMap<String, (String, i64)>> }
impl Captcha {
    pub fn new() -> Self { Self { ch: Mutex::new(HashMap::new()) } }
    pub fn issue(&self) -> (String, Vec<u8>) {
        let text: String = (0..5).map(|_| ALPHA[(rnd() as usize) % ALPHA.len()] as char).collect();
        let id = crypto::rand_hex16();
        let img = render(&text);
        let mut c = self.ch.lock().unwrap();
        c.retain(|_, (_, e)| *e > now_ms());
        c.insert(id.clone(), (text, now_ms() + 120_000));
        (id, img)
    }
    pub fn verify(&self, id: &str, answer: &str) -> bool {
        let mut c = self.ch.lock().unwrap();
        c.retain(|_, (_, e)| *e > now_ms());
        match c.remove(id) { Some((t, e)) if e > now_ms() => t.eq_ignore_ascii_case(answer.trim()), _ => false }
    }
}
fn render(text: &str) -> Vec<u8> {
    let (w, h) = (240u32, 90u32);
    let mut img = RgbImage::new(w, h);
    for y in 0..h { for x in 0..w {
        let n = rnd();
        let wave = ((x as f32 * 0.3).sin() * 22.0 + (y as f32 * 0.5).cos() * 22.0) as i32;
        let v = ((n & 0xFF) as i32 + wave).clamp(0, 255) as u8;
        img.put_pixel(x, y, Rgb([v.wrapping_add(((n >> 8) & 0x3F) as u8), v.wrapping_add(((n >> 14) & 0x3F) as u8), v.wrapping_add(((n >> 20) & 0x3F) as u8)]));
    }}
    let font = FontRef::try_from_slice(FONT).unwrap();
    let nc = text.chars().count().max(1);
    for (i, ch) in text.chars().enumerate() {
        let scale = 40.0 + rf() * 12.0;
        let x = 12 + i as i32 * (200 / nc as i32) + (rf() * 8.0) as i32 - 4;
        let y = 16 + (rf() * 16.0) as i32;
        let color = Rgb([(rf() * 110.0) as u8, (rf() * 110.0) as u8, (rf() * 110.0) as u8]);
        draw_text_mut(&mut img, color, x, y, scale, &font, &ch.to_string());
    }
    for _ in 0..7 {
        let c = Rgb([(rf() * 255.0) as u8, (rf() * 255.0) as u8, (rf() * 255.0) as u8]);
        draw_line_segment_mut(&mut img, (rf() * w as f32, rf() * h as f32), (rf() * w as f32, rf() * h as f32), c);
    }
    for _ in 0..(w * h / 6) {
        let x = (rf() * w as f32) as u32; let y = (rf() * h as f32) as u32;
        let v = if rf() > 0.5 { 255 } else { 0 };
        img.put_pixel(x.min(w - 1), y.min(h - 1), Rgb([v, v, v]));
    }
    let mut out = RgbImage::new(w, h);
    for y in 0..h { for x in 0..w {
        let sx = (x as i32 + ((y as f32 * 0.15).sin() * 4.0) as i32).clamp(0, w as i32 - 1) as u32;
        let sy = (y as i32 + ((x as f32 * 0.1).sin() * 3.0) as i32).clamp(0, h as i32 - 1) as u32;
        out.put_pixel(x, y, *img.get_pixel(sx, sy));
    }}
    let mut buf = Vec::new();
    out.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png).unwrap();
    buf
}
EOF

python3 - <<'PY'
p="backend/src/main.rs"; s=open(p).read()
if "mod captcha;" not in s:
    s=s.replace("mod config; mod crypto; mod log; mod chat; mod security;","mod config; mod crypto; mod log; mod chat; mod captcha; mod security;",1)
open(p,"w").write(s)
p="backend/src/rpc.rs"; s=open(p).read()
s=s.replace("use crate::{crypto, log, chat::Chat};","use crate::{crypto, log, chat::Chat, captcha::Captcha};",1)
s=s.replace('reg_rate: Mutex<HashMap<String,(u32,i64)>>, chat: Arc<Chat> }',
            'reg_rate: Mutex<HashMap<String,(u32,i64)>>, captcha: Arc<Captcha>, chat: Arc<Chat> }',1)
s=s.replace('reg_rate:Mutex::new(HashMap::new()),chat})',
            'reg_rate:Mutex::new(HashMap::new()),captcha:Arc::new(Captcha::new()),chat})',1)
s=s.replace('        Method::Get if path=="/challenge"=>',
            '        Method::Get if path=="/captcha"=>{let (id,img)=st.captcha.issue();respond(req,200,json!({"id":id,"img":B64.encode(img)}).to_string(),&st.origin);return;}\n        Method::Get if path=="/challenge"=>',1)
old='"/register"=>match st.chat.register(m["user"].as_str().unwrap_or(""),m["token"].as_str().unwrap_or("")){Ok(())=>{let mut rr=st.reg_rate.lock().unwrap();let now=now_ms();let en=rr.entry(ip.clone()).or_insert((0,now));if now-en.1>=600_000{*en=(0,now);}en.0+=1;json!({"ok":true})},Err(e)=>json!({"ok":false,"error":e})},'
new='"/register"=>{if !st.captcha.verify(m["cid"].as_str().unwrap_or(""),m["capt"].as_str().unwrap_or("")){json!({"ok":false,"error":"captcha"})}else{match st.chat.register(m["user"].as_str().unwrap_or(""),m["token"].as_str().unwrap_or("")){Ok(())=>{let mut rr=st.reg_rate.lock().unwrap();let now=now_ms();let en=rr.entry(ip.clone()).or_insert((0,now));if now-en.1>=600_000{*en=(0,now);}en.0+=1;json!({"ok":true})},Err(e)=>json!({"ok":false,"error":e})}}},'
s=s.replace(old,new,1)
open(p,"w").write(s); print("captcha wired into rpc")
PY

python3 - <<'PY'
p="frontend/static/index.html"; s=open(p).read()
if 'id="captcha-img"' not in s:
    s=s.replace('<button id="create" class="primary">create identity</button>',
        '<div class="captcharow"><img id="captcha-img" alt="captcha"><button id="captcha-refresh" title="new captcha" type="button">&#8635;</button></div>\n  <input id="captcha" maxlength="8" placeholder="type the text above" autocomplete="off">\n  <button id="create" class="primary">create identity</button>',1)
open(p,"w").write(s)
p="frontend/src/app.mjs"; s=open(p).read()
if "loadCaptcha" not in s:
    s=s.replace('async function create() {',
        'let captchaId = "";\nasync function loadCaptcha() { try { const c = await (await fetch(tunnel + "/captcha")).json(); captchaId = c.id; $("captcha-img").src = "data:image/png;base64," + c.img; $("captcha").value = ""; } catch (_) {} }\nasync function create() {',1)
    s=s.replace('const u = $("username").value.trim(); if (!u) return;',
        'const u = $("username").value.trim(); if (!u) return; const capt = $("captcha").value.trim(); if (!capt) { $("setuperr").textContent = "solve the captcha"; return; }',1)
    s=s.replace('const r = await rpc("/register", { user: u, token });',
        'const r = await rpc("/register", { user: u, token, cid: captchaId, capt });',1)
    s=s.replace('if (!r.ok) throw new Error(r.error || "register failed");',
        'if (!r.ok) { if (r.error === "captcha") { $("setuperr").textContent = "captcha wrong — try again"; loadCaptcha(); $("create").disabled = false; return; } throw new Error(r.error || "register failed"); }',1)
    s=s.replace('$("setup").classList.add("active"); $("create").onclick = create;',
        '$("setup").classList.add("active"); loadCaptcha(); $("captcha-refresh").onclick = loadCaptcha; $("create").onclick = create;',1)
open(p,"w").write(s); print("frontend captcha wired")
PY
cat >> frontend/static/style.css <<'EOF'
.captcharow{display:flex;gap:8px;align-items:center;margin:8px 0}
#captcha-img{width:240px;height:90px;border:1px solid #30363d;border-radius:8px;background:#000;image-rendering:pixelated}
#captcha-refresh{background:#21262d;border:1px solid #30363d;color:#e6edf3;border-radius:8px;padding:8px 12px;cursor:pointer;font-size:18px}
#captcha{width:100%;box-sizing:border-box;background:#161b22;color:#e6edf3;border:1px solid #30363d;border-radius:8px;padding:11px 12px;font-size:15px;letter-spacing:2px;text-transform:uppercase}
EOF

cargo build --release --manifest-path backend/Cargo.toml
npm run build
git add -A && git commit -m "signup CAPTCHA: noisy/warped server-rendered image, verified on register" && git push
echo DONE
