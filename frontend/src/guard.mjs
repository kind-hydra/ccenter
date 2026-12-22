import sodium from "../node_modules/libsodium-wrappers/dist/modules/libsodium-wrappers.js";
export async function solvePow(challengeHex, difficulty, onProgress) {
await sodium.ready;
const ch = sodium.from_hex(challengeHex), buf = new Uint8Array(ch.length + 4); buf.set(ch);
const dv = new DataView(buf.buffer);
const lz = h => { let n = 0; for (const b of h) { if (b === 0) { n += 8; continue; } n += Math.clz32(b) - 24; break; } return n; };
for (let nonce = 0; ; nonce++) {
dv.setUint32(ch.length, nonce, true);
if (lz(sodium.crypto_hash(buf)) >= difficulty) return { challenge: challengeHex, nonce };
if ((nonce & 0x3fff) === 0) { onProgress?.(nonce); await new Promise(r => setTimeout(r, 0)); }
if (nonce === 0xffffffff) throw new Error("pow exhausted");
}
}
