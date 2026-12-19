#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

python3 - <<'PY'
import re
# easier render: clear glyphs, blur + adversarial noise (no static)
p="backend/src/captcha.rs"; s=open(p).read()
new='''fn render(text: &str) -> Vec<u8> {
    let (w, h) = (240u32, 90u32);
    let mut img = RgbImage::new(w, h);
    for y in 0..h { for x in 0..w {
        let hf = (((x * 7 + y * 13) % 17) as i32 - 8) * 2;
        let sine = ((x as f32 * 0.7).sin() * (y as f32 * 0.7).cos() * 8.0) as i32;
        let v = (205i32 + hf + sine).clamp(160, 250) as u8;
        img.put_pixel(x, y, Rgb([v, v, v]));
    }}
    let font = FontRef::try_from_slice(FONT).unwrap();
    let nc = text.chars().count().max(1);
    for (i, ch) in text.chars().enumerate() {
        let scale = 46.0 + rf() * 6.0;
        let x = 14 + i as i32 * (210 / nc as i32) + (rf() * 4.0) as i32 - 2;
        let y = 20 + (rf() * 6.0) as i32;
        let d = (rf() * 40.0) as u8;
        draw_text_mut(&mut img, Rgb([d, d, d + 10]), x, y, scale, &font, &ch.to_string());
    }
    for _ in 0..3 {
        let g = (120.0 + rf() * 80.0) as u8;
        draw_line_segment_mut(&mut img, (rf() * w as f32, rf() * h as f32), (rf() * w as f32, rf() * h as f32), Rgb([g, g, g]));
    }
    let mut out = imageproc::filter::gaussian_blur_f32(&img, 1.3);
    for y in 0..h { for x in 0..w {
        let p = *out.get_pixel(x, y);
        let adv = (((x ^ y) % 5) as i32 - 2) * 7 + ((x as f32 * 1.3).sin() * 9.0) as i32;
        out.put_pixel(x, y, Rgb([
            (p[0] as i32 + adv).clamp(0, 255) as u8,
            (p[1] as i32 - adv).clamp(0, 255) as u8,
            (p[2] as i32 + adv / 2).clamp(0, 255) as u8,
        ]));
    }}
    let mut buf = Vec::new();
    out.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png).unwrap();
    buf
}'''
s2=re.sub(r'fn render\(text: &str\) -> Vec<u8> \{.*?\n\}', new, s, count=1, flags=re.S)
open(p,"w").write(s2); print("render:", "ok" if s2!=s else "NO MATCH")

# two-step setup: username -> captcha
p="frontend/static/index.html"; s=open(p).read()
block='''<div id="step-user">
    <input id="username" maxlength="24" placeholder="username" autocomplete="off">
    <button id="to-captcha" class="primary">continue</button>
  </div>
  <div id="step-captcha" hidden>
    <div class="captcharow"><img id="captcha-img" alt="captcha"><button id="captcha-refresh" title="new captcha" type="button">&#8635;</button></div>
    <input id="captcha" maxlength="8" placeholder="type the text above" autocomplete="off">
    <button id="create" class="primary">create identity</button>
  </div>'''
s2=re.sub(r'<input id="username".*?<button id="create" class="primary">create identity</button>', block, s, count=1, flags=re.S)
open(p,"w").write(s2); print("setup:", "ok" if s2!=s else "NO MATCH")

# flow: continue reveals captcha
p="frontend/src/app.mjs"; s=open(p).read()
old='$("setup").classList.add("active"); loadCaptcha(); $("captcha-refresh").onclick = loadCaptcha; $("create").onclick = create; $("username").addEventListener("keydown", e => { if (e.key === "Enter") create(); });'
new='$("setup").classList.add("active"); $("to-captcha").onclick = () => { const u = $("username").value.trim(); if (!u) { $("setuperr").textContent = "pick a username"; return; } $("step-user").hidden = true; $("step-captcha").hidden = false; loadCaptcha(); }; $("captcha-refresh").onclick = loadCaptcha; $("create").onclick = create; $("username").addEventListener("keydown", e => { if (e.key === "Enter") $("to-captcha").click(); });'
s2=s.replace(old,new,1)
open(p,"w").write(s2); print("flow:", "ok" if s2!=s else "NO MATCH")
PY

cargo build --release --manifest-path backend/Cargo.toml
npm run build
git add -A && git commit -m "captcha: two-step signup, easier glyphs + blur + adversarial attention-noise (no static)" && git push
echo DONE
