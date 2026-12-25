import { BUNDLE_PUBLIC_KEY_B64 } from "./bundlekey.mjs";

function decodeBase64(value) {
  return Uint8Array.from(atob(value), c => c.charCodeAt(0));
}

export async function verifyBundle(data, signature, publicKey = BUNDLE_PUBLIC_KEY_B64) {
  if (!signature) return false;
  try {
    const key = await crypto.subtle.importKey(
      "spki",
      decodeBase64(publicKey),
      { name: "ECDSA", namedCurve: "P-256" },
      false,
      ["verify"],
    );
    return await crypto.subtle.verify(
      { name: "ECDSA", hash: "SHA-256" },
      key,
      decodeBase64(signature),
      data,
    );
  } catch (_) {
    return false;
  }
}
