import { APP_HASH } from "./version.mjs";
import { STABLE_URL } from "./config.mjs";
export { APP_HASH };

const RELOAD_DELAY_MS = 15_000;   // version-desync loop
const SHUTDOWN_DELAY_MS = 2_000;  // server going down: refresh fast
const KEY = "cc_pending_reload";
const sleep = ms => new Promise(r => setTimeout(r, ms));
let looping = false;

export function readPending() { try { return JSON.parse(sessionStorage.getItem(KEY)); } catch (_) { return null; } }
export function clearPending() { try { sessionStorage.removeItem(KEY); } catch (_) {} }
function writePending(reason, expect) {
  try { sessionStorage.setItem(KEY, JSON.stringify({ reason, expect: expect || "", at: Date.now() })); } catch (_) {}
}

export async function fetchVersion() {
  try {
    const r = await fetch(STABLE_URL + "/version", { cache: "no-store" });
    if (!r.ok) return null;
    const v = await r.json();
    return v && typeof v.hash === "string" ? v : null;
  } catch (_) { return null; }
}

async function countdown(sec, reason, onStage) {
  for (let s = sec; s > 0; s--) { onStage?.(`${reason} · reload in ${s}s`); await sleep(1000); }
}

// Mid-session trigger (header watch / HTTP 409). Waits, reloads, and the boot
// gate re-checks after reload — looping every 15s until hashes match.
export async function reloadLoop(reason, expect, onStage, delay = RELOAD_DELAY_MS) {
  if (looping) return;
  looping = true;
  writePending(reason, expect);
  for (;;) {
    await countdown(Math.ceil(delay / 1000), reason, onStage);
    const v = await fetchVersion();
    if (v && !v.shutdown && v.hash === APP_HASH) clearPending();
    else writePending(reason, v?.hash || expect);
    location.reload();
    await sleep(RELOAD_DELAY_MS); // fallback if navigation is delayed
  }
}

// Called on every fetch response. Returns true if a reload loop was started.
export function watch(res, onStage) {
  if (res.headers.get("X-Server-Shutdown") === "1") { reloadLoop("server shutdown", "", onStage, SHUTDOWN_DELAY_MS); return true; }
  const h = res.headers.get("X-App-Hash");
  if (h && h !== APP_HASH) { reloadLoop("version mismatch", h, onStage); return true; }
  return false;
}

// Boot gate: block startup until our hash matches the server's.
// Server unreachable -> return and let connect() retry; it will 409 later.
export async function gate(onStage) {
  for (;;) {
    const v = await fetchVersion();
    if (!v) return;
    if (!v.shutdown && v.hash === APP_HASH) { clearPending(); return; }
    const reason = v.shutdown ? "server restarting" : "version mismatch";
    const delay = v.shutdown ? SHUTDOWN_DELAY_MS : RELOAD_DELAY_MS;
    writePending(reason, v.hash);
    await countdown(Math.ceil(delay / 1000), reason, onStage);
    location.reload();
    await sleep(RELOAD_DELAY_MS);
  }
}
