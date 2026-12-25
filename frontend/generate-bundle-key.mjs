import { generateKeyPairSync } from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const privateKeyPath = path.resolve("../data/bundle-signing-private.pem");
const publicKeyPath = path.resolve("src/bundlekey.mjs");
if (fs.existsSync(privateKeyPath)) {
  throw new Error(`Signing key already exists at ${privateKeyPath}; remove it deliberately before rotating.`);
}

const { privateKey, publicKey } = generateKeyPairSync("ec", {
  namedCurve: "prime256v1",
  privateKeyEncoding: { type: "pkcs8", format: "pem" },
  publicKeyEncoding: { type: "spki", format: "der" },
});
fs.mkdirSync(path.dirname(privateKeyPath), { recursive: true });
fs.writeFileSync(privateKeyPath, privateKey, { mode: 0o600, flag: "wx" });
fs.writeFileSync(
  publicKeyPath,
  `export const BUNDLE_PUBLIC_KEY_B64 = "${publicKey.toString("base64")}";\n`,
);
console.log(`Pinned public key written to ${publicKeyPath}; keep ${privateKeyPath} private.`);
