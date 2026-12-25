import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";
const here = path.dirname(fileURLToPath(import.meta.url));
const src = f => readFileSync(path.join(here, "../src", f), "utf8");
const main = src("main.mjs");
const html = readFileSync(path.join(here, "../static/index.html"), "utf8");
test("client exports mount/unmount", () => { assert.match(main, /export function mount\(/); assert.match(main, /export function unmount\(/); });
test("stored identity server-verified via /auth", () => assert.match(main, /async function load\(\)\{[\s\S]*?rpc\("\/auth"/));
test("rejected identity cleared", () => assert.match(main, /if\(!r \|\| !r\.ok\)\{ await clearIdentity\(\)/));
test("registration server-side", () => assert.match(main, /rpc\("\/register"/));
test("persistent storage prompt follows successful registration", () => {
  const create = main.slice(main.indexOf("async function create()"), main.indexOf("async function restoreFromFile"));
  assert.ok(create.indexOf('if(!r.ok)') < create.indexOf("requestBrowserPersist()"));
});
test("file restore probes /auth", () => assert.match(main, /rpc\("\/auth", probe\)/));
test("verified -> black session screen", () => {
  assert.match(main, /async function showSession\(\)\{[\s\S]*?sessionStyle\(\)/);
  assert.match(main, /#cc-session\{[^}]*background:#000/);
  assert.match(main, /if\(await load\(\)\)\{ showSession\(\); return; \}/);
});
test("no messaging in client", () => assert.doesNotMatch(main, /\/send|\/messages|\/upload|\/edit|\/delete|buildMsg|function poll/));
test("chat section removed", () => { assert.doesNotMatch(html, /<section id="app"/); assert.doesNotMatch(html, /id="msgs"/); });
test("core has no attest/assess", () => { const c = src("core.mjs"); assert.doesNotMatch(c, /\/attest|assess\(/); assert.match(c, /solvePow/); });
test("Enter submits username and captcha inputs", () => {
  assert.match(main, /username\.onkeydown[\s\S]*?tc\?\.click\(\)/);
  assert.match(main, /captcha\.onkeydown[\s\S]*?\$\("create"\)\.click\(\)/);
});
test("captcha back arrow shares the setup header", () => {
  assert.match(html, /<div class="setup-header">[\s\S]*?<h1>#chaos<\/h1>[\s\S]*?<button id="cap-x"[\s\S]*?hidden/);
  assert.doesNotMatch(html, /<div class="cap-back-row">/);
  const css = readFileSync(path.join(here, "../static/style.css"), "utf8");
  assert.match(css, /\.setup-header\{[^}]*justify-content:space-between/);
  assert.match(css, /#setup \.setup-header #cap-x\.cap-x\{[^}]*width:28px/);
  assert.match(css, /#setup \.setup-header #cap-x\.cap-x\[hidden\]\{display:none !important\}/);
});
test("captcha image fills its frame without conflicting runtime overrides", () => {
  const css = readFileSync(path.join(here, "../static/style.css"), "utf8");
  assert.match(css, /\.captcharow\{[^}]*width:100%/);
  assert.match(css, /#captcha-img\{[^}]*width:100%[^}]*height:auto[^}]*aspect-ratio:360\/110[^}]*border:0[^}]*border-radius:8px/);
  assert.match(main, /s\.textContent \+= "\.captcharow\{width:100%\}#captcha-img\{width:100%;height:auto;aspect-ratio:360\/110;object-fit:fill;display:block;border:0;border-radius:8px\}"/);
});
