import sodium from "../node_modules/libsodium-wrappers/dist/modules/libsodium-wrappers.js";
import { LAPTOP_PUB_B64 } from "./pinned.mjs";
const B64 = () => sodium.base64_variants.ORIGINAL;
let PUB;
export async function init() { await sodium.ready; PUB = sodium.from_base64(LAPTOP_PUB_B64, B64()); }
export function newSession() {
  const kp = sodium.crypto_box_keypair();
  return { publicKey: kp.publicKey, shared: sodium.crypto_box_beforenm(PUB, kp.privateKey) };
}
export function seal(sess, payload) {
  const nonce = sodium.randombytes_buf(sodium.crypto_box_NONCEBYTES);
  const rid = sodium.to_base64(nonce, B64());
  const plain = sodium.from_string(JSON.stringify({ ...payload, ts: Date.now(), rid }));
  const ct = sodium.crypto_secretbox_easy(plain, nonce, sess.shared);
  return { e: sodium.to_base64(sess.publicKey, B64()), n: rid, c: sodium.to_base64(ct, B64()) };
}
export function open(sess, wire, expectRid) {
  const plain = sodium.crypto_secretbox_open_easy(sodium.from_base64(wire.c, B64()), sodium.from_base64(wire.n, B64()), sess.shared);
  const msg = JSON.parse(sodium.to_string(plain));
  if (msg.rid !== expectRid) throw new Error("replayed/spliced");
  return msg;
}
export function certInfo() {
  const bytes = sodium.from_base64(LAPTOP_PUB_B64, B64());
  return { pub: sodium.to_hex(bytes), fp: sodium.to_hex(sodium.crypto_hash(PUB).slice(0, 16)).match(/.{4}/g).join(" ") };
}
