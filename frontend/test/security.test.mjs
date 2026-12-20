import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = rel => fs.readFileSync(path.join(root, rel), "utf8");

test("guard.obf.mjs duplicate is gone and app.mjs imports guard.mjs", () => {
  assert.equal(fs.existsSync(path.join(root, "frontend/src/guard.obf.mjs")), false);
  const app = read("frontend/src/app.mjs");
  assert.match(app, /from\s+"\.\/guard\.mjs"/);
  assert.doesNotMatch(app, /guard\.obf\.mjs/);
});

test("app.mjs enforces JSON Content-Type, no DOM XSS sinks, and safe links", () => {
  const app = read("frontend/src/app.mjs");
  assert.doesNotMatch(app, /Content-Type["']?\s*:\s*["']text\/plain["']/);
  assert.match(app, /Content-Type["']?\s*:\s*["']application\/json["']/);
  assert.doesNotMatch(app, /\binnerHTML\b|\bouterHTML\b|document\.write\s*\(|\beval\s*\(/);
  assert.match(app, /rel\s*=\s*"noopener noreferrer"/);
  assert.match(app, /MEDIA_ID_RE\.test\(m\.media\)/);
  assert.doesNotMatch(app, /const esc\s*=/);
});

test("app.mjs MEDIA_ID_RE accepts valid hex IDs and rejects traversal/XSS", () => {
  const app = read("frontend/src/app.mjs");
  const m = app.match(/const MEDIA_ID_RE\s*=\s*(\/[^/]+\/[a-z]*);/);
  assert.ok(m, "MEDIA_ID_RE not found");
  const re = new RegExp(m[1].slice(1, m[1].lastIndexOf("/")), m[1].slice(m[1].lastIndexOf("/") + 1));

  assert.equal(re.test("0123456789abcdef"), true);
  assert.equal(re.test("DEADBEEF"), true);
  assert.equal(re.test("a".repeat(64)), true);

  for (const bad of ["", "a".repeat(65), "../secret", "abc/def", "javascript:alert(1)", "123g", "ab cd"]) {
    assert.equal(re.test(bad), false, `expected reject for ${JSON.stringify(bad)}`);
  }
});

test("guard.mjs checks all integrity signals and does not penalize non-Chrome", () => {
  const guard = read("frontend/src/guard.mjs");
  const hardLine = guard.match(/const hard\s*=\s*[^;]+;/);
  assert.ok(hardLine, "hard expression not found");
  for (const sig of ["integ.fetch", "integ.toString", "integ.eval", "integ.canvas", "integ.webgl", "integ.wasm"]) {
    assert.ok(hardLine[0].includes(sig), `missing ${sig} in hard check`);
  }
  assert.doesNotMatch(guard, /if\s*\(e\.noChrome\)\s*soft\+\+/);
});

test("pinned.mjs exports a valid 32-byte base64 public key", () => {
  const pinned = read("frontend/src/pinned.mjs");
  const m = pinned.match(/LAPTOP_PUB_B64\s*=\s*"([^"]+)"/);
  assert.ok(m, "LAPTOP_PUB_B64 not found");
  const buf = Buffer.from(m[1], "base64");
  assert.equal(buf.length, 32);
});

test("index.html CSP and copy checks", () => {
  for (const rel of ["frontend/static/index.html", "docs/index.html"]) {
    const html = read(rel);
    assert.match(html, /require-trusted-types-for 'script'/, `${rel}: missing trusted types CSP`);
    assert.match(html, /base-uri 'none'/, `${rel}: missing base-uri 'none'`);
    assert.match(html, /form-action 'none'/, `${rel}: missing form-action 'none'`);
    assert.doesNotMatch(html, /\boccured\b/, `${rel}: typo 'occured'`);
  }
});

test("ops scripts avoid secret leaks, writable app bind, and git add -A", () => {
  const sup = read("supervise.sh");
  assert.doesNotMatch(sup, /CCENTER_OPERATOR_SECRET/);
  assert.doesNotMatch(sup, /--bind\s+"\$APP"\s+"\$APP"/);
  assert.match(sup, /--bind\s+"\$STATE_DIR"\s+"\$STATE_DIR"/);
  assert.match(sup, /--setenv\s+CCENTER_STATE_DIR\s+"\$STATE_DIR"/);
  assert.doesNotMatch(sup, /pkill\s+-f\s+"ssh\.\*serveo"/);

  const fixPath = path.join(root, "fix.sh");
  if (fs.existsSync(fixPath)) {
    const fix = fs.readFileSync(fixPath, "utf8");
    assert.doesNotMatch(fix, /git\s+add\s+-A/);
  }
});

test("arbitrary file attachments are enabled without accept filter", () => {
  for (const rel of ["frontend/static/index.html", "docs/index.html"]) {
    const html = read(rel);
    const input = html.match(/<input[^>]*id="file"[^>]*>/);
    assert.ok(input, `${rel}: missing #file input`);
    assert.doesNotMatch(input[0], /\baccept\s*=/, `${rel}: #file should allow any extension`);
  }
  const app = read("frontend/src/app.mjs");
  assert.match(app, /name:\s*file\.name\s*\|\|\s*""/);
  assert.match(app, /\.download\s*=\s*[A-Za-z_$][\w$]*/);
  assert.match(app, /\.textContent\s*=\s*[A-Za-z_$][\w$]*/);
});

test("loading bar stages are strictly monotonic and guarded", () => {
  const app = read("frontend/src/app.mjs");
  // setBar must enforce a monotonic high-water mark (maxBar)
  assert.match(app, /if\s*\(v\s*<\s*maxBar\)\s*return;/);

  // Extract ordered static milestones across boot() -> connect() -> getTok()
  const pct = fn => {
    const m = app.match(fn);
    assert.ok(m, `missing pattern ${fn}`);
    return Number(m[1]);
  };
  const steps = [
    pct(/Loading cryptography"\);\s*setBar\((\d+)\)/),
    pct(/Requesting challenge"\);\s*setBar\((\d+)\)/),
    pct(/Solving challenge"\);\s*setBar\((\d+)\)/),
    pct(/Submitting challenge"\);\s*setBar\((\d+)\)/),
    pct(/Verifying channel"\);\s*setBar\((\d+)\)/),
    pct(/Checking environment"\);\s*setBar\((\d+)\)/),
    pct(/Opening workspace"\);\s*setBar\((\d+)\)/),
  ];
  for (let i = 1; i < steps.length; i++) {
    assert.ok(steps[i] > steps[i - 1], `non-monotonic loading steps: ${JSON.stringify(steps)}`);
  }
  assert.equal(steps[steps.length - 1], 100);
  // PoW callback ceiling must not exceed the next step ("Submitting challenge")
  const powRange = app.match(/setBar\((\d+)\s*\+\s*Math\.min\((\d+),/);
  assert.ok(powRange, "PoW progress range not found");
  assert.ok(Number(powRange[1]) + Number(powRange[2]) <= steps[3], "PoW progress exceeds next step");
});

test("persist.mjs validates identities and formats/parses cookies safely", async () => {
  const { isValidIdentity, formatCookie, parseCookie } = await import("../src/persist.mjs");
  const good = { user: "alice_1", token: "a".repeat(64) };
  assert.equal(isValidIdentity(good), true);
  assert.equal(isValidIdentity({ user: "bad user", token: "a".repeat(64) }), false);
  assert.equal(isValidIdentity({ user: "alice", token: "short" }), false);
  assert.equal(isValidIdentity({ user: "alice", token: "z".repeat(64) }), false);
  assert.equal(isValidIdentity(null), false);

  const sessCookie = formatCookie(good, false, true);
  assert.match(sessCookie, /SameSite=Strict/);
  assert.match(sessCookie, /Secure/);
  assert.doesNotMatch(sessCookie, /Max-Age=/);

  const permCookie = formatCookie(good, true, true);
  assert.match(permCookie, /Max-Age=31536000/);
  assert.match(permCookie, /SameSite=Strict/);
  assert.match(permCookie, /Secure/);

  assert.deepEqual(parseCookie(`other=1; ${permCookie.split(";")[0]}; foo=bar`), good);
  assert.equal(parseCookie("chaos_acct=%7Bbad"), null);
  assert.equal(parseCookie("chaos_acct=" + encodeURIComponent(JSON.stringify({ user: "a", token: "x" }))), null);
  assert.equal(parseCookie(""), null);
});

test("persistence backup/restore UI and storage wiring are present", () => {
  for (const rel of ["frontend/static/index.html", "docs/index.html"]) {
    const html = read(rel);
    assert.match(html, /id="import-id"/, `${rel}: missing #import-id`);
    assert.match(html, /id="import-file"/, `${rel}: missing #import-file`);
    assert.match(html, /id="backup"/, `${rel}: missing #backup`);
  }
  const persist = read("frontend/src/persist.mjs");
  assert.match(persist, /navigator\.storage\.persist/);
  assert.match(persist, /indexedDB\.open/);
  assert.match(persist, /showSaveFilePicker/);
  const app = read("frontend/src/app.mjs");
  assert.match(app, /saveIdentity\(me,\s*persist(?:,\s*granted)?\)/);
  assert.match(app, /await load\(\)/);
  assert.match(app, /await clearIdentity\(\)/);
});
