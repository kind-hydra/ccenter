use anyhow::{anyhow, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use sodiumoxide::crypto::box_;
use std::fs;
pub fn init() { sodiumoxide::init().expect("libsodium init"); }
pub fn load_secret() -> Result<box_::SecretKey> {
    let s = fs::read_to_string("keys/laptop.key").context("read keys/laptop.key (run: ccenter keygen)")?;
    let bytes = B64.decode(s.trim()).context("base64 decode key")?;
    box_::SecretKey::from_slice(&bytes).ok_or_else(|| anyhow!("secret key must be 32 bytes"))
}
pub fn open_wire(sk: &box_::SecretKey, e: &str, n: &str, c: &str) -> Result<Vec<u8>> {
    let pk = box_::PublicKey::from_slice(&B64.decode(e)?).ok_or_else(|| anyhow!("bad e"))?;
    let nonce = box_::Nonce::from_slice(&B64.decode(n)?).ok_or_else(|| anyhow!("bad n"))?;
    let ct = B64.decode(c)?;
    box_::open(&ct, &nonce, &pk, sk).map_err(|_| anyhow!("MAC check failed"))
}
pub fn seal_reply(sk: &box_::SecretKey, e: &str, plain: &[u8]) -> Result<(String, String)> {
    let pk = box_::PublicKey::from_slice(&B64.decode(e)?).ok_or_else(|| anyhow!("bad e"))?;
    let nonce = box_::gen_nonce();
    let ct = box_::seal(plain, &nonce, &pk, sk);
    Ok((B64.encode(nonce.as_ref()), B64.encode(ct)))
}
pub fn keygen() -> (String, String) {
    let (pk, sk) = box_::gen_keypair();
    (B64.encode(pk.as_ref()), B64.encode(sk.as_ref()))
}

pub fn rand_hex16() -> String {
    let b = sodiumoxide::randombytes::randombytes(16);
    b.iter().map(|x| format!("{:02x}", x)).collect()
}
pub fn pow_hash(challenge_hex: &str, nonce: u64) -> Vec<u8> {
    use sodiumoxide::crypto::hash::sha256;
    let ch = hex_decode(challenge_hex);
    let mut buf = ch.clone(); buf.extend_from_slice(&(nonce as u32).to_le_bytes());
    sha256::hash(&buf).as_ref().to_vec()
}
pub fn lz_bits(h: &[u8]) -> u32 {
    let mut n = 0; for &b in h { if b == 0 { n += 8; continue; } n += b.leading_zeros(); break; } n
}
fn hex_decode(s: &str) -> Vec<u8> { (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i+2], 16).unwrap_or(0)).collect() }
