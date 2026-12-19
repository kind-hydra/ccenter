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
