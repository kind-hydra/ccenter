use crate::crypto;
use ab_glyph::FontRef;
use image::{ImageFormat, Rgb, RgbImage};
use imageproc::drawing::{draw_line_segment_mut, draw_text_mut};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const FONT: &[u8] = include_bytes!("font.ttf");
const ALPHA: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const MAX_ACTIVE: usize = 5000;
const TTL_MS: i64 = 120_000;
const W: u32 = 240;
const H: u32 = 90;

fn font() -> &'static FontRef<'static> {
    static F: OnceLock<FontRef<'static>> = OnceLock::new();
    F.get_or_init(|| FontRef::try_from_slice(FONT).expect("valid embedded font"))
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}
fn rnd() -> u32 {
    let b = sodiumoxide::randombytes::randombytes(4);
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

pub struct Captcha {
    ch: Mutex<HashMap<String, (String, i64)>>,
}

impl Captcha {
    pub fn new() -> Self {
        Self { ch: Mutex::new(HashMap::new()) }
    }
    pub fn issue(&self) -> Option<(String, Vec<u8>)> {
        let now = now_ms();
        {
            let mut c = lock(&self.ch);
            c.retain(|_, (_, e)| *e > now);
            if c.len() >= MAX_ACTIVE {
                return None;
            }
        }
        let text: String = (0..5).map(|_| ALPHA[(rnd() as usize) % ALPHA.len()] as char).collect();
        let id = crypto::rand_hex16();
        let img = render(&text);
        let mut c = lock(&self.ch);
        c.retain(|_, (_, e)| *e > now);
        if c.len() >= MAX_ACTIVE {
            return None;
        }
        c.insert(id.clone(), (text, now + TTL_MS));
        Some((id, img))
    }
    pub fn verify(&self, id: &str, answer: &str) -> bool {
        let now = now_ms();
        let mut c = lock(&self.ch);
        c.retain(|_, (_, e)| *e > now);
        match c.remove(id) {
            Some((t, e)) if e > now => t.eq_ignore_ascii_case(answer.trim()),
            _ => false,
        }
    }
    #[cfg(test)]
    pub(crate) fn answer_for(&self, id: &str) -> Option<String> {
        lock(&self.ch).get(id).map(|(t, _)| t.clone())
    }
    #[cfg(test)]
    fn expire(&self, id: &str) {
        if let Some((_, e)) = lock(&self.ch).get_mut(id) {
            *e = now_ms() - 1;
        }
    }
    #[cfg(test)]
    fn fill_to_cap(&self) {
        let exp = now_ms() + TTL_MS;
        let mut c = lock(&self.ch);
        for i in 0..MAX_ACTIVE {
            c.insert(format!("fill-{i}"), ("ABCDE".into(), exp));
        }
    }
}

/// Fast per-render PRNG seeded from libsodium CSPRNG (keeps per-pixel noise cheap against CPU DoS).
struct Rng(u64);
impl Rng {
    fn from_csprng() -> Self {
        let b = sodiumoxide::randombytes::randombytes(8);
        let mut s = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
        if s == 0 {
            s = 0x9e37_79b9_7f4a_7c15;
        }
        Self(s)
    }
    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32) as u32
    }
    fn f32(&mut self) -> f32 {
        self.next_u32() as f32 / u32::MAX as f32
    }
}

/// Blend pixel at (x, y) toward `col` with opacity `alpha` in [0, 1].
fn blend_px(img: &mut RgbImage, x: i32, y: i32, col: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 {
        return;
    }
    let p = *img.get_pixel(x as u32, y as u32);
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    img.put_pixel(
        x as u32,
        y as u32,
        Rgb([
            (p[0] as f32 * inv + col[0] as f32 * a).clamp(0.0, 255.0) as u8,
            (p[1] as f32 * inv + col[1] as f32 * a).clamp(0.0, 255.0) as u8,
            (p[2] as f32 * inv + col[2] as f32 * a).clamp(0.0, 255.0) as u8,
        ]),
    );
}

/// Draw a rotated glyph onto `img` by rasterizing it on a white patch and bilinear-rotating.
/// When `outline_only` is true, renders only the stroke contour (strong AI/edge-map bait).
fn draw_rotated_glyph(
    img: &mut RgbImage,
    ch: char,
    font: &FontRef<'static>,
    scale: f32,
    cx: f32,
    cy: f32,
    angle: f32,
    col: [u8; 3],
    alpha: f32,
    outline_only: bool,
) {
    const PW: u32 = 64;
    const PH: u32 = 64;
    let mut patch = RgbImage::from_pixel(PW, PH, Rgb([255, 255, 255]));
    draw_text_mut(&mut patch, Rgb([0, 0, 0]), 12, 8, scale, font, &ch.to_string());
    // Compute glyph ink centroid so rotation stays visually centered.
    let (mut sx, mut sy, mut sw) = (0.0f32, 0.0f32, 0.0f32);
    for py in 0..PH {
        for px in 0..PW {
            let ink = 1.0 - patch.get_pixel(px, py)[0] as f32 / 255.0;
            if ink > 0.05 {
                sx += px as f32 * ink;
                sy += py as f32 * ink;
                sw += ink;
            }
        }
    }
    if sw <= 0.0 {
        return;
    }
    let pcx = sx / sw;
    let pcy = sy / sw;
    let (sin_a, cos_a) = angle.sin_cos();
    let r = 34i32;
    for dy in -r..=r {
        for dx in -r..=r {
            let ux = pcx + dx as f32 * cos_a + dy as f32 * sin_a;
            let uy = pcy - dx as f32 * sin_a + dy as f32 * cos_a;
            if ux < 1.0 || uy < 1.0 || ux >= (PW - 2) as f32 || uy >= (PH - 2) as f32 {
                continue;
            }
            let ix = ux.floor() as u32;
            let iy = uy.floor() as u32;
            let fx = ux - ix as f32;
            let fy = uy - iy as f32;
            let v00 = patch.get_pixel(ix, iy)[0] as f32;
            let v10 = patch.get_pixel(ix + 1, iy)[0] as f32;
            let v01 = patch.get_pixel(ix, iy + 1)[0] as f32;
            let v11 = patch.get_pixel(ix + 1, iy + 1)[0] as f32;
            let top = v00 * (1.0 - fx) + v10 * fx;
            let bot = v01 * (1.0 - fx) + v11 * fx;
            let ink = (1.0 - (top * (1.0 - fy) + bot * fy) / 255.0).clamp(0.0, 1.0);
            if outline_only {
                // Keep only contour pixels so fake characters trigger edge/VLM detectors strongly.
                let gx = (patch.get_pixel(ix + 1, iy)[0] as f32 - patch.get_pixel(ix - 1, iy)[0] as f32).abs();
                let gy = (patch.get_pixel(ix, iy + 1)[0] as f32 - patch.get_pixel(ix, iy - 1)[0] as f32).abs();
                let edge = ((gx + gy) / 255.0).clamp(0.0, 1.0);
                if edge > 0.22 {
                    blend_px(img, cx.round() as i32 + dx, cy.round() as i32 + dy, col, edge * alpha);
                }
            } else if ink > 0.04 {
                blend_px(img, cx.round() as i32 + dx, cy.round() as i32 + dy, col, ink * alpha);
            }
        }
    }
}

/// Draw heatmap-distracting geometry: hollow ellipses, quadratic curves, brackets, and dot clusters.
fn draw_distractor_geometry(img: &mut RgbImage, rng: &mut Rng) {
    // Hollow ellipses/rings placed across the image (easy for humans to ignore, strong CNN contour bait).
    let rings = 3 + (rng.next_u32() % 3);
    for _ in 0..rings {
        let cx = rng.f32() * W as f32;
        let cy = rng.f32() * H as f32;
        let rx = 10.0 + rng.f32() * 24.0;
        let ry = 8.0 + rng.f32() * 18.0;
        let g = (145.0 + rng.f32() * 55.0) as u8;
        let col = [g, g.saturating_add(4), g.saturating_sub(4)];
        let a = 0.28 + rng.f32() * 0.22;
        let start = rng.f32() * std::f32::consts::TAU;
        let span = 2.5 + rng.f32() * 3.8;
        let steps = 90;
        for i in 0..=steps {
            let t = start + span * (i as f32 / steps as f32);
            let x = (cx + t.cos() * rx).round() as i32;
            let y = (cy + t.sin() * ry).round() as i32;
            blend_px(img, x, y, col, a);
        }
    }
    // Smooth quadratic Bezier curves weaving through the text band.
    let curves = 3 + (rng.next_u32() % 2);
    for _ in 0..curves {
        let (x0, y0) = (rng.f32() * 40.0, rng.f32() * H as f32);
        let (x1, y1) = (60.0 + rng.f32() * 120.0, rng.f32() * H as f32);
        let (x2, y2) = (W as f32 - rng.f32() * 40.0, rng.f32() * H as f32);
        let g = (100.0 + rng.f32() * 75.0) as u8;
        let col = [g.saturating_add(6), g, g.saturating_add(12)];
        let a = 0.25 + rng.f32() * 0.22;
        let mut prev = (x0, y0);
        for i in 1..=32 {
            let t = i as f32 / 32.0;
            let it = 1.0 - t;
            let nx = it * it * x0 + 2.0 * it * t * x1 + t * t * x2;
            let ny = it * it * y0 + 2.0 * it * t * y1 + t * t * y2;
            let seg_g = Rgb([col[0], col[1], col[2]]);
            if rng.f32() < a * 2.0 {
                draw_line_segment_mut(img, prev, (nx, ny), seg_g);
            } else {
                blend_px(img, nx.round() as i32, ny.round() as i32, col, a);
            }
            prev = (nx, ny);
        }
    }
    // Thin corner brackets / crosshairs to draw attention heatmaps away from glyph centers.
    let brackets = 4 + (rng.next_u32() % 4);
    for _ in 0..brackets {
        let bx = 8 + (rng.next_u32() % (W - 24)) as i32;
        let by = 8 + (rng.next_u32() % (H - 24)) as i32;
        let len = 6 + (rng.next_u32() % 8) as i32;
        let sx = if rng.next_u32() & 1 == 0 { 1 } else { -1 };
        let sy = if rng.next_u32() & 1 == 0 { 1 } else { -1 };
        let g = (135.0 + rng.f32() * 55.0) as u8;
        let col = [g, g, g.saturating_add(8)];
        for d in 0..len {
            blend_px(img, bx + d * sx, by, col, 0.38);
            blend_px(img, bx, by + d * sy, col, 0.38);
        }
    }
    // Scattered small dot clusters mimicking stroke terminals.
    let dots = 12 + (rng.next_u32() % 10);
    for _ in 0..dots {
        let dx = (rng.f32() * W as f32) as i32;
        let dy = (rng.f32() * H as f32) as i32;
        let g = (130.0 + rng.f32() * 65.0) as u8;
        let col = [g, g, g];
        for oy in -1..=1 {
            for ox in -1..=1 {
                if ox * ox + oy * oy <= 1 {
                    blend_px(img, dx + ox, dy + oy, col, 0.28 + rng.f32() * 0.18);
                }
            }
        }
    }
}

/// Apply multi-frequency spatial warp (coupled sinusoidal ripples + gentle shear).
fn spatial_warp(src: &RgbImage, rng: &mut Rng) -> RgbImage {
    let mut dst = RgbImage::new(W, H);
    let ax1 = 2.4 + rng.f32() * 2.6;
    let ay1 = 2.4 + rng.f32() * 2.8;
    let ax2 = 0.6 + rng.f32() * 1.1;
    let ay2 = 0.6 + rng.f32() * 1.1;
    let fx1 = 0.06 + rng.f32() * 0.05;
    let fy1 = 0.07 + rng.f32() * 0.05;
    let fx2 = 0.19 + rng.f32() * 0.12;
    let fy2 = 0.17 + rng.f32() * 0.12;
    let p1 = rng.f32() * std::f32::consts::TAU;
    let p2 = rng.f32() * std::f32::consts::TAU;
    let p3 = rng.f32() * std::f32::consts::TAU;
    let p4 = rng.f32() * std::f32::consts::TAU;
    let shear = (rng.f32() - 0.5) * 0.10;
    let cy = H as f32 * 0.5;
    let cx = W as f32 * 0.5;
    for y in 0..H {
        for x in 0..W {
            let yf = y as f32;
            let xf = x as f32;
            let sx = xf
                + (yf - cy) * shear
                + (yf * fy1 + p1).sin() * ax1
                + ((xf * fx2 + yf * 0.05) + p3).sin() * ax2;
            let sy = yf
                + (xf - cx) * shear * 0.35
                + (xf * fx1 + p2).sin() * ay1
                + ((yf * fy2 - xf * 0.04) + p4).cos() * ay2;
            let ux = sx.clamp(0.0, (W - 1) as f32);
            let uy = sy.clamp(0.0, (H - 1) as f32);
            let ix = ux.floor() as u32;
            let iy = uy.floor() as u32;
            let ix1 = (ix + 1).min(W - 1);
            let iy1 = (iy + 1).min(H - 1);
            let tx = ux - ix as f32;
            let ty = uy - iy as f32;
            let c00 = src.get_pixel(ix, iy);
            let c10 = src.get_pixel(ix1, iy);
            let c01 = src.get_pixel(ix, iy1);
            let c11 = src.get_pixel(ix1, iy1);
            let mut out = [0u8; 3];
            for k in 0..3 {
                let top = c00[k] as f32 * (1.0 - tx) + c10[k] as f32 * tx;
                let bot = c01[k] as f32 * (1.0 - tx) + c11[k] as f32 * tx;
                out[k] = (top * (1.0 - ty) + bot * ty).clamp(0.0, 255.0) as u8;
            }
            dst.put_pixel(x, y, Rgb(out));
        }
    }
    dst
}

/// Apply edge-targeted FGSM-style gradient perturbation + subtle frequency interference.
fn apply_adversarial_gradient_noise(img: &mut RgbImage, rng: &mut Rng) {
    let lum = |p: Rgb<u8>| p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114;
    let src = img.clone();
    let f_ang = rng.f32() * std::f32::consts::TAU;
    let f_cos = f_ang.cos();
    let f_sin = f_ang.sin();
    let f_freq = 0.55 + rng.f32() * 0.55;
    let f_phase = rng.f32() * std::f32::consts::TAU;
    let sign_flip = if rng.next_u32() & 1 == 0 { 1.0f32 } else { -1.0f32 };

    for y in 0..H {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(H - 1);
        for x in 0..W {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(W - 1);
            let gx = lum(*src.get_pixel(xp, y)) - lum(*src.get_pixel(xm, y));
            let gy = lum(*src.get_pixel(x, yp)) - lum(*src.get_pixel(x, ym));
            let gmag = (gx * gx + gy * gy).sqrt();

            // Sign-based gradient perturbation concentrated near glyph/geometry edges.
            let gsx = if gx >= 0.0 { 1.0 } else { -1.0 };
            let gsy = if gy >= 0.0 { 1.0 } else { -1.0 };
            let edge_weight = (gmag / 48.0).clamp(0.15, 1.0);
            let adv_r = (sign_flip * gsx * 11.0 * edge_weight) as i32;
            let adv_g = (-sign_flip * gsy * 10.0 * edge_weight) as i32;
            let adv_b = (sign_flip * (gsx - gsy) * 6.5 * edge_weight) as i32;

            // High-frequency directional interference wave (disrupts FFT/CNN kernels).
            let proj = x as f32 * f_cos + y as f32 * f_sin;
            let hf = ((proj * f_freq + f_phase).sin() * 5.0) as i32;

            // Uncorrelated micro-grain.
            let nr = (rng.next_u32() % 17) as i32 - 8;
            let ng = (rng.next_u32() % 17) as i32 - 8;
            let nb = (rng.next_u32() % 17) as i32 - 8;

            let p = *src.get_pixel(x, y);
            img.put_pixel(
                x,
                y,
                Rgb([
                    (p[0] as i32 + adv_r + hf + nr).clamp(0, 255) as u8,
                    (p[1] as i32 + adv_g - hf + ng).clamp(0, 255) as u8,
                    (p[2] as i32 + adv_b + hf / 2 + nb).clamp(0, 255) as u8,
                ]),
            );
        }
    }
}

/// Same-color attachments (arcs, slashes, dots, brackets) drawn around a glyph
/// BEFORE the spatial warp, so every character carries geometry mangled exactly
/// like the glyph itself and sharing its color/opacity.
fn draw_glyph_geometry(
    img: &mut RgbImage,
    rng: &mut Rng,
    cx: f32,
    cy: f32,
    scale: f32,
    col: [u8; 3],
    alpha: f32,
) {
    let r = scale * 0.55;
    let n = 2 + (rng.next_u32() % 2);
    for _ in 0..n {
        match rng.next_u32() % 4 {
            0 => {
                let start = rng.f32() * std::f32::consts::TAU;
                let span = 1.2 + rng.f32() * 2.6;
                let rr = r * (0.75 + rng.f32() * 0.5);
                for i in 0..=26 {
                    let t = start + span * (i as f32 / 26.0);
                    let x = (cx + t.cos() * rr).round() as i32;
                    let y = (cy + t.sin() * rr * 0.85).round() as i32;
                    blend_px(img, x, y, col, alpha);
                }
            }
            1 => {
                let a = rng.f32() * std::f32::consts::TAU;
                let len = r * (0.9 + rng.f32() * 0.8);
                let ox = (rng.f32() - 0.5) * r * 0.8;
                let oy = (rng.f32() - 0.5) * r * 0.8;
                let (sn, cs) = a.sin_cos();
                let steps = (len * 2.0).max(8.0) as i32;
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let x = (cx + ox + cs * len * 2.0 * (t - 0.5)).round() as i32;
                    let y = (cy + oy + sn * len * 2.0 * (t - 0.5)).round() as i32;
                    blend_px(img, x, y, col, alpha);
                }
            }
            2 => {
                let a = rng.f32() * std::f32::consts::TAU;
                let dx = (cx + a.cos() * r * 0.9).round() as i32;
                let dy = (cy + a.sin() * r * 0.9).round() as i32;
                for oy in -1..=1 {
                    for ox in -1..=1 {
                        if ox * ox + oy * oy <= 1 {
                            blend_px(img, dx + ox, dy + oy, col, alpha);
                        }
                    }
                }
            }
            _ => {
                let bx = (cx + (rng.f32() - 0.5) * r * 1.6).round() as i32;
                let by = (cy + (rng.f32() - 0.5) * r * 1.6).round() as i32;
                let len = 4 + (rng.next_u32() % 5) as i32;
                let sx = if rng.next_u32() & 1 == 0 { 1 } else { -1 };
                let sy = if rng.next_u32() & 1 == 0 { 1 } else { -1 };
                for d in 0..len {
                    blend_px(img, bx + d * sx, by, col, alpha);
                    blend_px(img, bx, by + d * sy, col, alpha);
                }
            }
        }
    }
}

fn render(text: &str) -> Vec<u8> {
    let mut rng = Rng::from_csprng();
    let mut img = RgbImage::new(W, H);
    // Multi-band frequency background (two randomly oriented gratings + soft grain).
    let a1 = rng.f32() * std::f32::consts::TAU;
    let a2 = rng.f32() * std::f32::consts::TAU;
    let (c1, s1) = a1.sin_cos();
    let (c2, s2) = a2.sin_cos();
    let freq1 = 0.08 + rng.f32() * 0.09;
    let freq2 = 0.24 + rng.f32() * 0.22;
    let ph1 = rng.f32() * std::f32::consts::TAU;
    let ph2 = rng.f32() * std::f32::consts::TAU;
    for y in 0..H {
        for x in 0..W {
            let xf = x as f32;
            let yf = y as f32;
            let w1 = ((xf * c1 + yf * s1) * freq1 + ph1).sin() * 11.0;
            let w2 = ((xf * c2 + yf * s2) * freq2 + ph2).cos() * 7.0;
            let n = (rng.next_u32() % 19) as f32 - 9.0;
            let base = 222.0 + w1 + w2 + n;
            img.put_pixel(
                x,
                y,
                Rgb([
                    base.clamp(175.0, 250.0) as u8,
                    (base - 2.0 + (rng.next_u32() % 5) as f32).clamp(175.0, 250.0) as u8,
                    (base + 3.0).clamp(175.0, 250.0) as u8,
                ]),
            );
        }
    }

    let font = font();

    // Almost-invisible ghost decoy characters scattered everywhere (beneath real glyphs).
    let decoys = 24 + (rng.next_u32() % 12);
    for _ in 0..decoys {
        let ch = ALPHA[(rng.next_u32() as usize) % ALPHA.len()] as char;
        let cx = 8.0 + rng.f32() * (W as f32 - 16.0);
        let cy = 8.0 + rng.f32() * (H as f32 - 16.0);
        let scale = 18.0 + rng.f32() * 26.0;
        let angle = (rng.f32() - 0.5) * 1.3; // up to ~±37 deg
        let shade = (140.0 + rng.f32() * 48.0) as u8;
        let col = [shade, shade.saturating_add(4), shade.saturating_sub(2)];
        let alpha = 0.20 + rng.f32() * 0.13; // less invisible, still lighter than real
        draw_rotated_glyph(&mut img, ch, font, scale, cx, cy, angle, col, alpha, false);
        draw_glyph_geometry(&mut img, &mut rng, cx, cy, scale, col, alpha);
    }

    // Mid-contrast hollow-outline & chromatic-echo decoy characters to bait VLMs/OCR into extra letters.
    let ai_bait = 6 + (rng.next_u32() % 4);
    for _ in 0..ai_bait {
        let ch = ALPHA[(rng.next_u32() as usize) % ALPHA.len()] as char;
        let cx = 12.0 + rng.f32() * (W as f32 - 24.0);
        // Push more of these toward the upper/lower bands so humans separate the real middle band cleanly.
        let band_y = if rng.next_u32() & 1 == 0 {
            8.0 + rng.f32() * 20.0
        } else {
            H as f32 - 8.0 - rng.f32() * 20.0
        };
        let scale = 30.0 + rng.f32() * 14.0;
        let angle = (rng.f32() - 0.5) * 1.0; // same mangling as the real text
        let shade = (95.0 + rng.f32() * 50.0) as u8;
        let col = [shade.saturating_add(16), shade, shade.saturating_add(28)];
        let alpha = 0.45 + rng.f32() * 0.15; // solid, plausible letters — not outline bait
        draw_rotated_glyph(&mut img, ch, font, scale, cx, band_y, angle, col, alpha, false);
        draw_glyph_geometry(&mut img, &mut rng, cx, band_y, scale, col, alpha);
    }

    // Tiny corner decoy fragments (3-char micro-strings) that fool vision-LLM full-image transcription.
    for _ in 0..2 {
        let base_x = if rng.next_u32() & 1 == 0 { 12.0 + rng.f32() * 40.0 } else { W as f32 - 68.0 - rng.f32() * 20.0 };
        let base_y = if rng.next_u32() & 1 == 0 { 10.0 + rng.f32() * 8.0 } else { H as f32 - 12.0 - rng.f32() * 8.0 };
        for k in 0..3 {
            let ch = ALPHA[(rng.next_u32() as usize) % ALPHA.len()] as char;
            let shade = (120.0 + rng.f32() * 40.0) as u8;
            draw_rotated_glyph(
                &mut img,
                ch,
                font,
                16.0 + rng.f32() * 4.0,
                base_x + k as f32 * 12.0,
                base_y + (rng.f32() - 0.5) * 4.0,
                (rng.f32() - 0.5) * 0.5,
                [shade, shade.saturating_sub(6), shade.saturating_add(10)],
                0.32 + rng.f32() * 0.12,
                false,
            );
        }
    }

    // Heatmap-distracting geometric overlays behind the real text.
    draw_distractor_geometry(&mut img, &mut rng);

    // Localized soft radial illumination patches so global thresholding fails while human eyes adapt.
    for _ in 0..2 {
        let lx = rng.f32() * W as f32;
        let ly = rng.f32() * H as f32;
        let sign = if rng.next_u32() & 1 == 0 { 14.0f32 } else { -16.0f32 };
        let inv_r2 = 1.0 / ((45.0 + rng.f32() * 35.0).powi(2));
        for y in 0..H {
            for x in 0..W {
                let d2 = (x as f32 - lx).powi(2) + (y as f32 - ly).powi(2);
                let delta = (sign * (-d2 * inv_r2).exp()) as i32;
                let p = *img.get_pixel(x, y);
                img.put_pixel(
                    x,
                    y,
                    Rgb([
                        (p[0] as i32 + delta).clamp(0, 255) as u8,
                        (p[1] as i32 + delta).clamp(0, 255) as u8,
                        (p[2] as i32 + delta).clamp(0, 255) as u8,
                    ]),
                );
            }
        }
    }

    // Real foreground positions first, so fakes can ring them with identical mangling.
    let nc = text.chars().count().max(1);
    let step = (W as f32 - 44.0) / nc as f32;
    let mut spots: Vec<(char, f32, f32, f32, f32, [u8; 3])> = Vec::new();
    for (i, ch) in text.chars().enumerate() {
        let cx = 28.0 + i as f32 * step + (rng.f32() - 0.5) * 12.0;
        let cy = H as f32 * 0.5 + (rng.f32() - 0.5) * 20.0;
        let scale = 40.0 + rng.f32() * 14.0;
        let angle = (rng.f32() - 0.5) * 1.0; // ~±28 deg: more mangled, still readable
        let r = (rng.f32() * 40.0) as u8;
        let g = (rng.f32() * 36.0) as u8;
        let b = (rng.f32() * 48.0) as u8;
        spots.push((ch, cx, cy, scale, angle, [r, g, b]));
    }
    // Fake letters ringing each real one get the SAME scale/rotation/warp treatment
    // as the real text so models can't dismiss them as noise; only the ink is
    // lighter, which is the human cue to ignore them. Each carries its own geometry.
    for &(_, cx, cy, scale, _, _) in &spots {
        let n = 1 + (rng.next_u32() % 2);
        for _ in 0..n {
            let ch = ALPHA[(rng.next_u32() as usize) % ALPHA.len()] as char;
            let ang = rng.f32() * std::f32::consts::TAU;
            let dist = 22.0 + rng.f32() * 14.0;
            let fx = (cx + ang.cos() * dist).clamp(12.0, W as f32 - 12.0);
            let fy = (cy + ang.sin() * dist * 0.8).clamp(12.0, H as f32 - 12.0);
            let fscale = scale * (0.72 + rng.f32() * 0.20);
            let fangle = (rng.f32() - 0.5) * 1.0; // identical mangling to the real text
            let shade = (95.0 + rng.f32() * 40.0) as u8;
            let col = [shade, shade.saturating_add(6), shade.saturating_add(12)];
            let alpha = 0.55 + rng.f32() * 0.13; // clearly visible, lighter than real
            draw_rotated_glyph(&mut img, ch, font, fscale, fx, fy, fangle, col, alpha, false);
            draw_glyph_geometry(&mut img, &mut rng, fx, fy, fscale, col, alpha);
        }
    }
    // Real characters drawn last, each with same-color mangled geometry attachments.
    for (ch, cx, cy, scale, angle, col) in spots {
        draw_rotated_glyph(&mut img, ch, font, scale, cx, cy, angle, col, 0.97, false);
        draw_glyph_geometry(&mut img, &mut rng, cx, cy, scale, col, 0.9);
    }

    // Light crossing segments on top to break clean stroke continuity for OCR.
    for _ in 0..3 {
        let g = (85.0 + rng.f32() * 75.0) as u8;
        let (x0, y0) = (rng.f32() * W as f32, rng.f32() * H as f32);
        let (x1, y1) = (rng.f32() * W as f32, rng.f32() * H as f32);
        draw_line_segment_mut(&mut img, (x0, y0), (x1, y1), Rgb([g, g, g.saturating_add(8)]));
    }

    // Coupled spatial + frequency distortion.
    let mut warped = spatial_warp(&img, &mut rng);
    warped = imageproc::filter::gaussian_blur_f32(&warped, 0.6);

    // Edge-targeted FGSM-style adversarial gradient perturbation + HF grating + grain.
    apply_adversarial_gradient_noise(&mut warped, &mut rng);

    let mut buf = Vec::new();
    warped.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png).unwrap_or_default();
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_returns_valid_png_and_single_use_verify() {
        crypto::init();
        let cap = Captcha::new();
        let (id, png) = cap.issue().expect("issue");
        assert_eq!(id.len(), 32);
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

        let ans = cap.answer_for(&id).unwrap();
        assert_eq!(ans.len(), 5);
        assert!(cap.verify(&id, &format!("  {}  ", ans.to_lowercase())));
        assert!(!cap.verify(&id, &ans));
    }

    #[test]
    fn wrong_answer_consumes_challenge() {
        crypto::init();
        let cap = Captcha::new();
        let (id, _) = cap.issue().expect("issue");
        let ans = cap.answer_for(&id).unwrap();
        assert!(!cap.verify(&id, "WRONG"));
        assert!(!cap.verify(&id, &ans));
    }

    #[test]
    fn expired_unknown_and_empty_ids_fail() {
        crypto::init();
        let cap = Captcha::new();
        assert!(!cap.verify("", "ABCDE"));
        assert!(!cap.verify("missing", "ABCDE"));
        let (id, _) = cap.issue().expect("issue");
        let ans = cap.answer_for(&id).unwrap();
        cap.expire(&id);
        assert!(!cap.verify(&id, &ans));
    }

    #[test]
    fn capacity_cap_blocks_unbounded_growth() {
        crypto::init();
        let cap = Captcha::new();
        cap.fill_to_cap();
        assert!(cap.issue().is_none());
    }

    #[test]
    fn render_is_nondeterministic_and_has_contrast_and_chroma_perturbation() {
        crypto::init();
        let a = render("ABCDE");
        let b = render("ABCDE");
        assert_ne!(a, b, "same text must not produce identical captcha PNGs");
        assert!(a.len() < 120_000, "png unexpectedly huge: {} bytes", a.len());

        let img = image::load_from_memory(&a).expect("decode png").to_rgb8();
        assert_eq!(img.dimensions(), (W, H));

        let (mut min_l, mut max_l) = (255u8, 0u8);
        let mut chroma_diff_px = 0usize;
        for p in img.pixels() {
            let l = ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8;
            min_l = min_l.min(l);
            max_l = max_l.max(l);
            if p[0] != p[1] || p[1] != p[2] {
                chroma_diff_px += 1;
            }
        }
        assert!(max_l.saturating_sub(min_l) >= 140, "insufficient foreground contrast: {min_l}..{max_l}");
        assert!(chroma_diff_px > (W * H / 2) as usize, "expected chroma perturbation across canvas");
    }
}
