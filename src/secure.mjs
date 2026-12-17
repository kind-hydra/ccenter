import nacl from "tweetnacl";
import util from "tweetnacl-util";
import { LAPTOP_PUB_B64 } from "./pinned.mjs";
const { decodeBase64, encodeBase64, decodeUTF8, encodeUTF8 } = util;
const PUB = decodeBase64(LAPTOP_PUB_B64);

export const newSession = () => nacl.box.keyPair();

export function seal(eph, payload) {
  const nonce = nacl.randomBytes(nacl.box.nonceLength);
  const rid = encodeBase64(nonce);
  const plain = decodeUTF8(JSON.stringify(Object.assign({}, payload, { ts: Date.now(), rid: rid })));
  const ct = nacl.box(plain, nonce, PUB, eph.secretKey);
  return { e: encodeBase64(eph.publicKey), n: rid, c: encodeBase64(ct) };
}

export function open(eph, wire, expectRid) {
  const plain = nacl.box.open(decodeBase64(wire.c), decodeBase64(wire.n), PUB, eph.secretKey);
  if (!plain) throw new Error("forged or corrupted ciphertext");
  const msg = JSON.parse(encodeUTF8(plain));
  if (msg.rid !== expectRid) throw new Error("replayed/spliced response");
  return msg;
}
