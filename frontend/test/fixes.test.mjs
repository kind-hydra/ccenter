import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";
const here = path.dirname(fileURLToPath(import.meta.url));
const src = f => readFileSync(path.join(here, "../src", f), "utf8");
const core = src("core.mjs"), main = src("main.mjs");
async function loadSodium() {
  const specs = [
    new URL("../node_modules/libsodium-wrappers/dist/modules/libsodium-wrappers.js", import.meta.url).href,
    "libsodium-wrappers", "libsodium-wrappers-sumo",
  ];
  for (const s of specs) { try { const m = await import(s); const na = m.default ?? m; await na.ready; return na; } catch (_) {} }
  return null;
}

test("core: mount commits only after success", () => {
  const i = core.indexOf("await mod.mount(CC)");
  const j = core.indexOf("currentMainVer = b.main");
  assert.ok(i > -1 && j > -1 && i < j, "mount must precede version commit");
});
test("core: empty main hash is a retry, not a 404 brick", () =>
  assert.match(core, /if \(!b\.main\) return;/));
test("core: poll interval registered before first applyBootstrap", () => {
  const iv = core.indexOf("setInterval(");
  const first = core.indexOf("await applyBootstrap(b)");
  assert.ok(iv > -1 && first > -1 && iv < first);
});
test("core: poll errors are surfaced, not swallowed", () =>
  assert.match(core, /bootstrap poll failed/));
test("core: mount failure unmounts partial module and rethrows", () =>
  assert.match(core, /catch \(e\) \{ try \{ mod\.unmount/));
test("core: getTok checks HTTP status", () => {
  assert.match(core, /challenge HTTP/);
  assert.doesNotMatch(core, /await \(await vf\("\/challenge"\)\)\.json\(\)/);
});
test("main: text limit measured in bytes (regression: already correct)", () =>
  assert.match(main, /new TextEncoder\(\)\.encode\(text\)\.length\s*>\s*MAX_TEXT_BYTES/));
test("main: every global listener carries ac.signal", () => {
  const re = /(?:(?<=window\.)|(?<![.\w$]))addEventListener\(/g;
  let m, bad = 0, total = 0;
  while ((m = re.exec(main))) {
    total++;
    let d = 0, j = m.index + m[0].length - 1;
    for (; j < main.length; j++) {
      const c = main[j];
      if (c === "(") d++;
      else if (c === ")") { d--; if (!d) break; }
    }
    if (!main.slice(m.index, j).includes("ac.signal")) bad++;
  }
  assert.ok(total > 0, "no global listeners found — inspect main.mjs");
  assert.equal(bad, 0, `${bad} global listeners lack ac.signal`);
});
test("main: filenames/text rendered via textContent (regression)", () =>
  assert.match(main, /textContent\s*=\s*m\.user/));
test("bundler: skips binaries and itself, refuses /", () => {
  const b = src("bundle-files.sh");
  assert.match(b, /grep -Iq/);
  assert.match(b, /bundle\.txt" \]\] && continue/);
  assert.match(b, /refusing to bundle \//);
});
test("secure protocol: secretbox+beforenm interoperates with crypto_box_open_easy", async t => {
  const sodium = await loadSodium(); if (!sodium) return t.skip("libsodium not installed — run: cd frontend && npm ci");
  const server = sodium.crypto_box_keypair();
  const client = sodium.crypto_box_keypair();
  const sharedC = sodium.crypto_box_beforenm(server.publicKey, client.privateKey);
  const sharedS = sodium.crypto_box_beforenm(client.publicKey, server.privateKey);
  assert.deepEqual(sharedC, sharedS);
  const nonce = sodium.randombytes_buf(sodium.crypto_box_NONCEBYTES);
  const msg = sodium.from_string(JSON.stringify({ path: "/rpc", rid: sodium.to_base64(nonce) }));
  const ct = sodium.crypto_secretbox_easy(msg, nonce, sharedC);
  const opened = sodium.crypto_box_open_easy(ct, nonce, client.publicKey, server.privateKey);
  assert.deepEqual(opened, msg);
  const tampered = Uint8Array.from(ct); tampered[0] ^= 1;
  assert.throws(() => sodium.crypto_secretbox_open_easy(tampered, nonce, sharedS));
});
test("pow: client hash/leading-zero logic is deterministic and monotone", async t => {
  const sodium = await loadSodium(); if (!sodium) return t.skip("libsodium not installed — run: cd frontend && npm ci");
  const ch = sodium.from_hex("ab".repeat(16));
  const buf = new Uint8Array(ch.length + 4); buf.set(ch);
  const dv = new DataView(buf.buffer);
  const lz = h => { let n = 0; for (const b of h) { if (b === 0) { n += 8; continue; } n += Math.clz32(b) - 24; break; } return n; };
  dv.setUint32(ch.length, 1, true);
  const h1 = sodium.crypto_hash(buf), h1b = sodium.crypto_hash(buf);
  assert.deepEqual(h1, h1b);
  dv.setUint32(ch.length, 2, true);
  assert.notDeepEqual(sodium.crypto_hash(buf), h1);
  assert.equal(lz(new Uint8Array([0, 0x0f])), 12);
  assert.equal(lz(new Uint8Array([0x80])), 0);
});


// cc-ui-polish tests
test("ui: chip shows extension once (base name + single badge)", () => {
  assert.match(main, /lb\.textContent=name\.slice\(0,dot\)/);
  assert.doesNotMatch(main, /ext!==name\.toLowerCase\(\)/);
  assert.match(main, /el\.title=name\|\|"download"/);
});
test("ui: media renders below the timestamp line", () => {
  assert.match(main, /\.msg \.filechip\{display:flex/);
  assert.match(main, /\.msg \.media\{display:block/);
});
test("ui: pending is muted blue via .msg-pending (no #app .pending collision)", () => {
  assert.match(main, /\.msg\.msg-pending\{filter:saturate\(\.2\)\}/);
  assert.doesNotMatch(main, /classList\.add\("pending"\)/);
});
test("ui: file chip downloads via blob (cross-origin safe)", () => {
  assert.match(main, /closest\("a\.filechip"\)/);
  assert.match(main, /URL\.createObjectURL\(blob\)/);
});
test("ui: entry animation exists and honors reduced motion", () => {
  assert.match(main, /@keyframes cc-msg-in/);
  assert.match(main, /\.msg\{animation:cc-msg-in/);
  assert.match(main, /@media \(prefers-reduced-motion:reduce\)\{\.msg\{animation:none\}\}/);
});
test("ui: send renders optimistic node before the RPC", () => {
  const a = main.indexOf('node.classList.add("msg-pending")');
  const b = main.indexOf('await rpc("/send"');
  assert.ok(a > -1 && b > -1 && a < b);
  assert.match(main, /pendingSends\.push\(entry\)/);
});
test("ui: send failure marks node failed instead of silently dropping", () => {
  assert.match(main, /node\.classList\.add\("failed"\)/);
  assert.match(main, /\.msg\.msg-pending\.failed/);
});
test("ui: poll reconciles server echo with optimistic node", () => {
  assert.match(main, /pendingSends\.findIndex/);
  assert.match(main, /p\.node\.replaceWith\(real\)/);
});
test("ui: optimistic nodes excluded from byId and Edit/Delete menu", () => {
  assert.match(main, /if\(!m\.pending\)byId\.set/);
  assert.match(main, /m\.user===me\?\.user&&!m\.pending/);
});
test("ui: unmount clears pending sends", () => {
  assert.match(main, /pendingSends\.length=0/);
});
test("core: hardError uses DOM nodes, not the SVG-only helper", () => {
  const core = src("core.mjs");
  assert.doesNotMatch(core, /__setStaticSVG\(k, "Press/);
  assert.match(core, /document\.createElement\("b"\)/);
});


// cc-send-robust tests
test("send: optimistic build is guarded so media always sends", () => {
  assert.match(main, /try\{ node=buildMsg\(tmp\); \}catch\(e\)/);
});
test("send: un-dims on server ack (r.ok), not only on echo", () => {
  const start = main.indexOf("async function send(");
  const end = main.indexOf("async function upload(", start);
  const body = main.slice(start, end > start ? end : undefined);
  const ack = body.indexOf('node.classList.remove("msg-pending")');
  const rpc = body.indexOf('await rpc("/send"');
  assert.ok(start > -1 && rpc > -1 && ack > rpc, "un-dim must follow the /send ack within send()");
});
test("poll: advances lastId before render and isolates per-message errors", () => {
  assert.match(main, /for\(const m of \(data\.msgs\|\|\[\]\)\)\{ lastId=Math\.max\(lastId,m\.id\); try\{/);
  assert.match(main, /catch\(e\)\{console\.error\("render msg",m\.id,e\);\}/);
});
test("media handlers catch send failures", () => {
  assert.match(main, /send\("",up\.media,kind,up\.name\)\.catch/);
  assert.match(main, /send\("",up\.media,"voice",up\.name\)\.catch/);
});
test("file chip has a fileIcon fallback", () => {
  assert.match(main, /typeof fileIcon==="function"\?fileIcon/);
});

// cc-helper-tests
test("helper: __setStaticSVG is DEFINED in every file that calls it", () => {
  for (const f of ["main.mjs", "app.mjs", "core.mjs"]) {
    const s = src(f);
    if (s.includes("__setStaticSVG(")) {
      assert.match(s, /function __setStaticSVG/, `${f} calls __setStaticSVG without defining it`);
    }
  }
});
test("ui: file chip downloads via blob (cross-origin safe)", () => {
  assert.match(main, /closest\("a\.filechip"\)/);
  assert.match(main, /URL\.createObjectURL\(blob\)/);
});

// cc-anim-update-tests
test("reconcile: replacement node does not replay entry animation", () => {
  assert.match(main, /real\.style\.animation="none";p\.node\.replaceWith\(real\)/);
});
test("poll: unchanged updates are not re-applied (no per-second media rebuild)", () => {
  assert.match(main, /prev\.edit_ts===m\.edit_ts&&prev\.text===m\.text\)continue;applyUpdate/);
});

// cc-svg-img-tests
test("helper: static SVG renders as <img> data URL, never dumps markup as text", () => {
  for (const f of ["main.mjs", "app.mjs", "core.mjs"]) {
    const s = src(f);
    if (s.includes("function __setStaticSVG")) {
      assert.match(s, /data:image\/svg\+xml/, f);
      assert.doesNotMatch(s, /el\.textContent = s/, f);
      assert.doesNotMatch(s, /new DOMParser/, f);
    }
  }
});
test("ui: file-chip <img> icon is sized 22px", () => {
  assert.match(main, /\.ficon img\{width:22px/);
});

// cc-collision-tests
test("status strip rule is ID-scoped (cannot hit messages)", () => {
  const css = readFileSync(new URL("../static/style.css", import.meta.url), "utf8");
  assert.doesNotMatch(css, /#app \.pending/);
  assert.match(css, /#app #pending/);
});

// cc-auth-gate tests
test("auth: stored identity is server-verified via /auth before use", () => {
  const s = main.indexOf("async function load(");
  const e = main.indexOf("function enterChat(", s);
  const body = main.slice(s, e);
  assert.ok(s > -1 && e > s);
  assert.match(body, /rpc\("\/auth"/);
  assert.ok(body.indexOf('rpc("/auth"') < body.indexOf("me=acct"), "probe must precede accepting identity");
});
test("auth: rejected identity is cleared; network error preserves it", () => {
  const s = main.indexOf("async function load(");
  const body = main.slice(s, main.indexOf("function enterChat(", s));
  assert.match(body, /if\(!r\.ok\)\{ await clearIdentity\(\)/);
  assert.match(body, /catch\(e\)\{ \$\("setuperr"\)\.textContent="could not verify identity/);
});
test("auth: enterChat requires a verified identity; file-restore still probes", () => {
  assert.match(main, /function enterChat\(\)\{ if\(!me\)return;/);
  assert.match(main, /rpc\("\/auth",probe\)/);
});
