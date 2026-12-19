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
}
