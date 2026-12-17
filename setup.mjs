// setup.mjs — usage: node setup.mjs <github-owner> <repo-name>
import { mkdirSync, writeFileSync, chmodSync } from "node:fs";
import { dirname } from "node:path";
import { execSync } from "node:child_process";

const [owner, repo] = process.argv.slice(2);
if (!owner || !repo) { console.error("usage: node setup.mjs <github-owner> <repo-name>"); process.exit(1); }

const files = {
"package.json": `{
  "name": "secure-stress", "private": true, "type": "module",
  "scripts": {
    "build": "esbuild src/app.mjs --bundle --format=iife --target=es2020 --outfile=docs/app.js",
    "rpc": "node server/rpc.mjs",
    "tunnel": "node server/tunnel.mjs"
  },
  "dependencies": { "tweetnacl": "^1.0.3", "tweetnacl-util": "^0.15.1" },
  "devDependencies": { "esbuild": "^0.25.0" }
}
`,
".gitignore": `node_modules/
keys/
tunnel.txt
`,
"config.mjs": `export const OWNER = "${owner}";
export const REPO = "${repo}";
export const PORT = 8080;
export const SITE_ORIGIN = "https://" + OWNER + ".github.io";
export const RAW_URL = "https://raw.githubusercontent.com/" + OWNER + "/" + REPO + "/state/tunnel.txt";
`,
"src/secure.mjs": `import nacl from "tweetnacl";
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
`,
"src/app.mjs": `import { newSession, seal, open } from "./secure.mjs";
import { RAW_URL } from "../config.mjs";

const eph = newSession();
let tunnel = "";
const $ = (id) => document.getElementById(id);
const log = (s) => { $("log").textContent += s + "\\n"; $("log").scrollTop = 1e9; };

async function refreshTunnel() {
  const r = await fetch(RAW_URL + "?v=" + Date.now(), { cache: "no-store" });
  if (!r.ok) throw new Error("tunnel file not published yet (HTTP " + r.status + ")");
  tunnel = (await r.text()).trim();
  $("tunnel").textContent = tunnel;
  log("tunnel: " + tunnel);
}

async function rpc(payload) {
  const wire = seal(eph, payload);
  const t0 = performance.now();
  const res = await fetch(tunnel + "/rpc", {
    method: "POST",
    headers: { "Content-Type": "text/plain" },
    body: JSON.stringify(wire)
  });
  if (!res.ok) throw new Error("HTTP " + res.status);
  const msg = open(eph, await res.json(), wire.n);
  return { ms: performance.now() - t0, msg: msg, wire: wire };
}

function pct(sorted, p) { return sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))]; }

async function run() {
  const N = +$("n").value, C = +$("c").value, size = +$("size").value;
  $("start").disabled = true;
  await refreshTunnel();
  const lat = []; let ok = 0, fail = 0, next = 0;
  const t0 = performance.now();
  async function worker() {
    for (;;) {
      const i = next++;
      if (i >= N) return;
      try {
        const r = await rpc({ path: "/echo", i: i, pad: "x".repeat(size) });
        if (r.msg.data.i !== i) throw new Error("wrong echo index");
        lat.push(r.ms); ok++;
      } catch (e) {
        fail++; log("req fail: " + e.message);
        if (/fetch|network|HTTP 5/i.test(e.message)) { try { await refreshTunnel(); } catch (_) {} }
      }
      $("stats").textContent = "progress " + (ok + fail) + "/" + N;
    }
  }
  await Promise.all(Array.from({ length: C }, worker));
  const secs = (performance.now() - t0) / 1000;
  lat.sort((a, b) => a - b);
  $("stats").textContent =
    "ok " + ok + "  fail " + fail + "  time " + secs.toFixed(2) + "s  rps " + (ok / secs).toFixed(1) +
    "\\nlatency ms  min " + (lat[0] || 0).toFixed(1) +
    "  p50 " + (pct(lat, .5) || 0).toFixed(1) +
    "  p95 " + (pct(lat, .95) || 0).toFixed(1) +
    "  max " + (lat[lat.length - 1] || 0).toFixed(1);
  log("done: " + ok + " ok / " + fail + " fail");
  $("start").disabled = false;
}

async function tamper() {
  await refreshTunnel();
  const wire = seal(eph, { path: "/echo", i: -1, pad: "x" });
  const bad = wire.c.slice(0, -2) + (wire.c.slice(-2, -1) === "A" ? "B" : "A") + wire.c.slice(-1);
  const res = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" },
    body: JSON.stringify({ e: wire.e, n: wire.n, c: bad }) });
  log(res.status === 400 ? "tamper test: forgery REJECTED (400) ✓" : "tamper test: UNEXPECTED " + res.status);
}

async function replay() {
  await refreshTunnel();
  const wire = seal(eph, { path: "/echo", i: -2, pad: "x" });
  const body = JSON.stringify(wire);
  const a = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: body });
  const b = await fetch(tunnel + "/rpc", { method: "POST", headers: { "Content-Type": "text/plain" }, body: body });
  log(a.ok && b.status === 400 ? "replay test: first OK, replay REJECTED (400) ✓"
                                 : "replay test: UNEXPECTED " + a.status + "/" + b.status);
}

$("start").onclick = () => run().catch(e => { log("error: " + e.message); $("start").disabled = false; });
$("tamper").onclick = () => tamper().catch(e => log("error: " + e.message));
$("replay").onclick = () => replay().catch(e => log("error: " + e.message));
refreshTunnel().catch(e => log("waiting for tunnel: " + e.message));
`,
"server/rpc.mjs": `import http from "node:http";
import { readFileSync } from "node:fs";
import nacl from "tweetnacl";
import util from "tweetnacl-util";
import { PORT, SITE_ORIGIN } from "../config.mjs";
const { decodeBase64, encodeBase64, decodeUTF8, encodeUTF8 } = util;

const PRIV = decodeBase64(readFileSync("keys/laptop.key", "utf8").trim());
const seen = new Map();

function send(res, code, obj) {
  res.writeHead(code, {
    "Content-Type": "application/json",
    "Access-Control-Allow-Origin": SITE_ORIGIN,
    "Cache-Control": "no-store"
  });
  res.end(obj === undefined ? "" : JSON.stringify(obj));
}

const server = http.createServer((req, res) => {
  if (req.method === "OPTIONS") {
    res.writeHead(204, {
      "Access-Control-Allow-Origin": SITE_ORIGIN,
      "Access-Control-Allow-Methods": "POST, OPTIONS",
      "Access-Control-Allow-Headers": "Content-Type"
    });
    return res.end();
  }
  if (req.method === "GET" && req.url === "/health") return send(res, 200, { ok: true });
  if (req.method !== "POST" || req.url !== "/rpc") return send(res, 404);

  let body = "", tooBig = false;
  req.on("data", (ch) => { body += ch; if (body.length > 2e6) { tooBig = true; req.destroy(); } });
  req.on("end", () => {
    if (tooBig) return;
    let wire, plain;
    try {
      wire = JSON.parse(body);
      plain = nacl.box.open(decodeBase64(wire.c), decodeBase64(wire.n), decodeBase64(wire.e), PRIV);
    } catch (_) { return send(res, 400); }
    if (!plain) return send(res, 400);

    let m;
    try { m = JSON.parse(encodeUTF8(plain)); } catch (_) { return send(res, 400); }
    if (Math.abs(Date.now() - m.ts) > 60000) return send(res, 400);
    if (seen.has(wire.n)) return send(res, 400);
    seen.set(wire.n, Date.now());
    if (seen.size > 5000) for (const [k, t] of seen) if (Date.now() - t > 120000) seen.delete(k);

    const data = { i: m.i, bytes: (m.pad || "").length, serverTs: Date.now() };
    const n2 = nacl.randomBytes(24);
    const reply = decodeUTF8(JSON.stringify({ rid: wire.n, data: data }));
    const c2 = nacl.box(reply, n2, decodeBase64(wire.e), PRIV);
    send(res, 200, { n: encodeBase64(n2), c: encodeBase64(c2) });
  });
});

server.listen(PORT, "127.0.0.1", () => console.log("rpc on http://127.0.0.1:" + PORT));
`,
"server/tunnel.mjs": `import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { OWNER, REPO, PORT } from "../config.mjs";

const TOKEN = process.env.GH_TOKEN;
if (!TOKEN) { console.error("set GH_TOKEN (fine-grained PAT, Contents: read+write)"); process.exit(1); }
const API = "https://api.github.com/repos/" + OWNER + "/" + REPO;
const H = { "Authorization": "Bearer " + TOKEN, "Accept": "application/vnd.github+json",
            "User-Agent": "secure-stress", "Content-Type": "application/json" };
const RE = /https:\\/\\/[a-z0-9-]+\\.trycloudflare\\.com/;

async function gh(path, method, body) {
  const r = await fetch(API + path, { method: method || "GET", headers: H,
    body: body ? JSON.stringify(body) : undefined });
  if (r.status === 404) return null;
  if (!r.ok) throw new Error("github " + r.status + ": " + (await r.text()).slice(0, 200));
  return r.json();
}

async function ensureBranch() {
  if (await gh("/git/ref/heads/state")) return;
  const main = await gh("/git/ref/heads/main");
  if (!main) throw new Error("push main branch first");
  await gh("/git/refs", "POST", { ref: "refs/heads/state", sha: main.object.sha });
}

async function publish(url) {
  await ensureBranch();
  const cur = await gh("/contents/tunnel.txt?ref=state");
  await gh("/contents/tunnel.txt", "PUT", {
    message: "tunnel url", branch: "state",
    content: Buffer.from(url + "\\n").toString("base64"),
    sha: cur ? cur.sha : undefined
  });
  writeFileSync("tunnel.txt", url + "\\n");
  console.log("published: " + url);
}

function start() {
  const child = spawn("cloudflared", ["tunnel", "--url", "http://localhost:" + PORT, "--no-autoupdate"],
    { stdio: ["ignore", "pipe", "pipe"] });
  let published = false;
  const onData = (buf) => {
    const m = String(buf).match(RE);
    if (m && !published) { published = true; publish(m[0]).catch(e => console.error("publish failed:", e.message)); }
  };
  child.stdout.on("data", onData);
  child.stderr.on("data", onData);
  child.on("exit", (code) => {
    console.log("cloudflared exited (" + code + "), restarting in 3s…");
    setTimeout(start, 3000);
  });
}
start();
`,
"docs/index.html": `<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy"
      content="default-src 'self'; script-src 'self'; style-src 'self';
               connect-src 'self' https://raw.githubusercontent.com https://*.trycloudflare.com;
               base-uri 'none'; form-action 'none'">
<title>E2E stress test</title>
<link rel="stylesheet" href="style.css">
</head>
<body>
<h1>Encrypted tunnel stress test</h1>
<p>tunnel: <code id="tunnel">…</code></p>
<label>requests <input id="n" type="number" value="200"></label>
<label>concurrency <input id="c" type="number" value="8"></label>
<label>payload bytes <input id="size" type="number" value="1024"></label>
<div>
  <button id="start">Start</button>
  <button id="tamper">Tamper test</button>
  <button id="replay">Replay test</button>
</div>
<pre id="stats"></pre>
<pre id="log"></pre>
<script src="app.js"></script>
</body>
</html>
`,
"docs/style.css": `body { font-family: system-ui, sans-serif; max-width: 720px; margin: 2rem auto; padding: 0 1rem;
       background: #0e1116; color: #dfe3e8; }
label { display: inline-block; margin: .4rem 1rem .4rem 0; }
input { width: 6rem; background: #1a1f27; color: inherit; border: 1px solid #333; padding: .3rem; }
button { margin: .6rem .6rem 0 0; padding: .5rem 1rem; background: #2563eb; color: #fff;
         border: 0; border-radius: 6px; cursor: pointer; }
button:disabled { opacity: .5; }
pre { background: #1a1f27; padding: .8rem; border-radius: 6px; overflow: auto; white-space: pre-wrap; }
code { color: #7dd3fc; }
`
};

for (const [p, content] of Object.entries(files)) {
  mkdirSync(dirname(p), { recursive: true });
  writeFileSync(p, content);
}
console.log("files written");
execSync("npm install", { stdio: "inherit" });

const nacl = (await import("tweetnacl")).default;
const util = (await import("tweetnacl-util")).default;
const kp = nacl.box.keyPair();
writeFileSync("src/pinned.mjs", 'export const LAPTOP_PUB_B64 = "' + util.encodeBase64(kp.publicKey) + '";\n');
mkdirSync("keys", { recursive: true });
writeFileSync("keys/laptop.key", util.encodeBase64(kp.secretKey) + "\n");
try { chmodSync("keys/laptop.key", 0o600); } catch (_) {}
console.log("keypair generated (private key is gitignored)");

execSync("npm run build", { stdio: "inherit" });
try { execSync('git init -b main && git add -A && git commit -m "secure stress test"', { stdio: "inherit" }); }
catch (_) { console.log("git init/commit skipped — do it manually"); }

console.log("\\nNEXT:");
console.log("1. git remote add origin https://github.com/" + owner + "/" + repo + ".git && git push -u origin main");
console.log("2. GitHub repo → Settings → Pages → Deploy from branch → main /docs");
console.log("3. export GH_TOKEN=<fine-grained PAT>   (PowerShell: $env:GH_TOKEN='...')");
console.log("4. npm run rpc        (terminal 1)");
console.log("5. npm run tunnel     (terminal 2)");
console.log("6. open https://" + owner + ".github.io/" + repo + "/");
