use anyhow::{anyhow, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use sodiumoxide::crypto::box_;
use std::fs;
use zeroize::Zeroize;
pub fn init() { sodiumoxide::init().expect("libsodium init"); }
pub fn load_secret() -> Result<box_::SecretKey> {
    let mut s = fs::read_to_string("keys/laptop.key").context("read keys/laptop.key (run: ccenter keygen)")?;
    let decoded = B64.decode(s.trim()).context("base64 decode key");
    s.zeroize();
    let mut bytes = decoded?;
    let sk = box_::SecretKey::from_slice(&bytes).ok_or_else(|| anyhow!("secret key must be 32 bytes"));
    bytes.zeroize();
    sk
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
pub fn ct_eq(a: &str, b: &str) -> bool {
    sodiumoxide::utils::memcmp(a.as_bytes(), b.as_bytes())
}

pub fn rand_hex16() -> String {
    let b = sodiumoxide::randombytes::randombytes(16);
    b.iter().map(|x| format!("{:02x}", x)).collect()
}
pub fn pow_hash(challenge_hex: &str, nonce: u32) -> Vec<u8> {
    use sodiumoxide::crypto::hash;
    let mut buf = hex_decode(challenge_hex);
    buf.extend_from_slice(&nonce.to_le_bytes());
    hash::hash(&buf).as_ref().to_vec()
}
pub fn lz_bits(h: &[u8]) -> u32 {
    let mut n = 0; for &b in h { if b == 0 { n += 8; continue; } n += b.leading_zeros(); break; } n
}
fn hex_decode(s: &str) -> Vec<u8> {
    s.as_bytes()
        .chunks_exact(2)
        .filter_map(|pair| std::str::from_utf8(pair).ok().and_then(|t| u8::from_str_radix(t, 16).ok()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_and_seal_round_trip() {
        init();
        let (server_pk, server_sk) = box_::gen_keypair();
        let (client_pk, client_sk) = box_::gen_keypair();
        let nonce = box_::gen_nonce();
        let msg = b"{\"hello\":\"world\"}";
        let ct = box_::seal(msg, &nonce, &server_pk, &client_sk);

        let e = B64.encode(client_pk.as_ref());
        let n = B64.encode(nonce.as_ref());
        let c = B64.encode(&ct);

        let opened = open_wire(&server_sk, &e, &n, &c).expect("open_wire should succeed");
        assert_eq!(opened, msg);

        let (rn, rc) = seal_reply(&server_sk, &e, b"reply").expect("seal_reply should succeed");
        let rnonce = box_::Nonce::from_slice(&B64.decode(rn).unwrap()).unwrap();
        let rct = B64.decode(rc).unwrap();
        let rplain = box_::open(&rct, &rnonce, &server_pk, &client_sk).expect("client open reply");
        assert_eq!(rplain, b"reply");
    }

    #[test]
    fn open_wire_rejects_bad_mac_and_inputs() {
        init();
        let (server_pk, server_sk) = box_::gen_keypair();
        let (client_pk, client_sk) = box_::gen_keypair();
        let (_, other_sk) = box_::gen_keypair();
        let nonce = box_::gen_nonce();
        let mut ct = box_::seal(b"secret", &nonce, &server_pk, &client_sk);

        let e = B64.encode(client_pk.as_ref());
        let n = B64.encode(nonce.as_ref());
        let c = B64.encode(&ct);

        // Wrong server secret key
        assert!(open_wire(&other_sk, &e, &n, &c).is_err());

        // Tampered ciphertext
        ct[0] ^= 0xff;
        assert!(open_wire(&server_sk, &e, &n, &B64.encode(&ct)).is_err());

        // Bad base64 and bad lengths
        assert!(open_wire(&server_sk, "!!!", &n, &c).is_err());
        assert!(open_wire(&server_sk, &B64.encode([0u8; 10]), &n, &c).is_err());
        assert!(open_wire(&server_sk, &e, &B64.encode([0u8; 5]), &c).is_err());
        assert!(open_wire(&server_sk, &e, &n, "not-base64!").is_err());
        assert!(seal_reply(&server_sk, "short", b"x").is_err());
    }

    #[test]
    fn keygen_produces_valid_32_byte_keys() {
        init();
        let (pk, sk) = keygen();
        assert_eq!(B64.decode(pk).unwrap().len(), 32);
        assert_eq!(B64.decode(sk).unwrap().len(), 32);
    }

    #[test]
    fn ct_eq_behavior() {
        init();
        assert!(ct_eq("", ""));
        assert!(ct_eq("abcdef", "abcdef"));
        assert!(!ct_eq("abcdef", "abcdeg"));
        assert!(!ct_eq("abc", "abcd"));
    }

    #[test]
    fn rand_hex16_and_pow_helpers() {
        init();
        let a = rand_hex16();
        let b = rand_hex16();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));

        // Odd-length and invalid hex must never panic
        assert_eq!(hex_decode("a"), Vec::<u8>::new());
        assert_eq!(hex_decode("zz"), Vec::<u8>::new());
        assert_eq!(hex_decode("0aff"), vec![0x0a, 0xff]);
        assert_eq!(hex_decode("0af"), vec![0x0a]);

        assert_eq!(pow_hash(&a, 1), pow_hash(&a, 1));
        assert_ne!(pow_hash(&a, 1), pow_hash(&a, 2));

        assert_eq!(lz_bits(&[]), 0);
        assert_eq!(lz_bits(&[0x80]), 0);
        assert_eq!(lz_bits(&[0x01]), 7);
        assert_eq!(lz_bits(&[0x00, 0x0f]), 12);
        assert_eq!(lz_bits(&[0x00, 0x00]), 16);
    }
}
