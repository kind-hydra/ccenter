import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";
import { generateKeyPairSync, sign } from "node:crypto";
import { verifyBundle } from "../src/bundle-integrity.mjs";
const here = path.dirname(fileURLToPath(import.meta.url));
const src = f => readFileSync(path.join(here, "../src", f), "utf8");
const html = readFileSync(path.join(here, "../static/index.html"), "utf8");
test("CSP hardening present", () => { for (const d of [/require-trusted-types-for 'script'/, /base-uri 'none'/, /form-action 'none'/, /object-src 'none'/]) assert.match(html, d); });
test("no DOM XSS sinks in main/core", () => { for (const f of ["main.mjs","core.mjs"]) assert.doesNotMatch(src(f), /\binnerHTML\b|\bouterHTML\b|document\.write\s*\(|\beval\s*\(/, f); });
test("pinned key valid 32-byte base64", () => { const m = src("pinned.mjs").match(/LAPTOP_PUB_B64\s*=\s*"([^"]+)"/); assert.ok(m); assert.equal(Buffer.from(m[1], "base64").length, 32); });
test("sealed reply binds rid", () => assert.match(src("secure.mjs"), /rid !== expectRid/));
test("PoW guard present", () => assert.match(src("guard.mjs"), /solvePow/));
test("attestation rejects HTTP errors", () => {
  const main = src("main.mjs");
  assert.match(main, /const r=await vf\("\/attest"[\s\S]*?if\(!r\.ok\)return false/);
});
test("attestation signals are not blocked by client-only hook heuristics", () => {
  const main = src("main.mjs");
  assert.doesNotMatch(main, /envBlocked/);
  assert.doesNotMatch(main, /body:"\{\}"\}\);/);
});
test("bundle signature verifies and rejects modified content", async () => {
  const { privateKey, publicKey } = generateKeyPairSync("ec", {
    namedCurve: "prime256v1",
    privateKeyEncoding: { type: "pkcs8", format: "pem" },
    publicKeyEncoding: { type: "spki", format: "der" },
  });
  const bundle = Buffer.from("signed bundle");
  const signature = sign("sha256", bundle, { key: privateKey, dsaEncoding: "ieee-p1363" }).toString("base64");
  assert.equal(await verifyBundle(bundle, signature, publicKey.toString("base64")), true);
  assert.equal(await verifyBundle(Buffer.from("modified bundle"), signature, publicKey.toString("base64")), false);
  assert.equal(await verifyBundle(bundle, "", publicKey.toString("base64")), false);
});
test("core verifies the signed bundle before importing it", () => {
  const core = src("core.mjs");
  assert.match(core, /verifyBundle\(buf, signature\)/);
  assert.ok(core.indexOf("verifyBundle(buf, signature)") < core.indexOf("import(url)"));
});
