import nacl from "tweetnacl";
import util from "tweetnacl-util";
import { LAPTOP_PUB_B64 } from "./pinned.mjs";
const { decodeBase64, encodeBase64, decodeUTF8, encodeUTF8 } = util;
const PUB = decodeBase64(LAPTOP_PUB_B64);

export function newSession() {
  const eph = nacl.box.keyPair();
  return { publicKey: eph.publicKey, shared: nacl.box.before(PUB, eph.secretKey) };
}
export function seal(sess, payload) {
  const nonce = nacl.randomBytes(nacl.box.nonceLength);
  const rid = encodeBase64(nonce);
  const plain = decodeUTF8(JSON.stringify({ ...payload, ts: Date.now(), rid }));
  const ct = nacl.box.after(plain, nonce, sess.shared);
  return { e: encodeBase64(sess.publicKey), n: rid, c: encodeBase64(ct) };
}
export function open(sess, wire, expectRid) {
  const plain = nacl.box.open.after(decodeBase64(wire.c), decodeBase64(wire.n), sess.shared);
  if (!plain) throw new Error("forged/corrupted");
  const msg = JSON.parse(encodeUTF8(plain));
  if (msg.rid !== expectRid) throw new Error("replayed/spliced");
  return msg;
}
