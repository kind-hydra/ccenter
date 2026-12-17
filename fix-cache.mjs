// fix-cache.mjs — kill the 5-min discovery cache: node fix-cache.mjs
import { readFileSync, writeFileSync } from "node:fs";
import { execSync } from "node:child_process";

function patch(file, from, to) {
  const s = readFileSync(file, "utf8");
  if (s.includes(to)) { console.log("= already patched: " + file); return; }
  if (!s.includes(from)) throw new Error("pattern not found in " + file + " — edit manually");
  writeFileSync(file, s.replace(from, to));
  console.log("✓ " + file);
}

// 1) discovery: raw CDN  →  API (reads git directly, no 5-min cache)
patch("config.mjs",
  'export const RAW_URL = "https://raw.githubusercontent.com/" + OWNER + "/" + REPO + "/state/tunnel.txt";',
  'export const RAW_URL = "https://api.github.com/repos/" + OWNER + "/" + REPO + "/contents/tunnel.txt?ref=state";');

// 2) fetch with the raw Accept header + a throttle (protects the 60 req/hr API limit)
patch("src/app.mjs",
`async function refreshTunnel() {
  const r = await fetch(RAW_URL + "?v=" + Date.now(), { cache: "no-store" });`,
`let lastRefresh = 0;
async function refreshTunnel(throttle) {
  const now = Date.now();
  if (throttle && now - lastRefresh < 15000) return;
  lastRefresh = now;
  const r = await fetch(RAW_URL + "&v=" + now, {
    cache: "no-store",
    headers: { "Accept": "application/vnd.github.raw+json" }
  });`);

// 3) only the failure-retry loop is throttled; manual loads stay instant
patch("src/app.mjs",
  "try { await refreshTunnel(); } catch (_) {}",
  "try { await refreshTunnel(true); } catch (_) {}");

// 4) let the CSP allow the API host (this is the bit that would otherwise block it)
patch("docs/index.html",
  "connect-src 'self' https://raw.githubusercontent.com https://*.trycloudflare.com;",
  "connect-src 'self' https://raw.githubusercontent.com https://api.github.com https://*.trycloudflare.com;");

execSync("npm run build", { stdio: "inherit" });
try { execSync('git add -A && git commit -m "fresh tunnel discovery via API" && git push', { stdio: "inherit" }); }
catch { console.log("(nothing to commit / push manually if needed)"); }
console.log("done — wait ~1 min for Pages, then Ctrl+Shift+R the page");
