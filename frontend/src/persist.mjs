const KEY = "chaos_acct";
const DB_NAME = "chaos_id_db";
const STORE = "acct";
const REC_KEY = "me";
const ONE_YEAR = 31536000;
const USER_RE = /^[a-zA-Z0-9_-]{1,24}$/;
const TOKEN_RE = /^[0-9a-f]{32,128}$/i;
export function isValidIdentity(obj) {
return Boolean(
obj &&
typeof obj === "object" &&
typeof obj.user === "string" &&
USER_RE.test(obj.user) &&
typeof obj.token === "string" &&
TOKEN_RE.test(obj.token)
);
}
export function formatCookie(acct, persistent, isHttps = false) {
const val = encodeURIComponent(JSON.stringify({ user: acct.user, token: acct.token }));
const parts = [`${KEY}=${val}`, "path=/", "SameSite=Strict"];
if (isHttps) parts.push("Secure");
if (persistent) parts.push(`Max-Age=${ONE_YEAR}`);
return parts.join("; ");
}
export function parseCookie(cookieStr, name = KEY) {
if (typeof cookieStr !== "string" || !cookieStr) return null;
for (const part of cookieStr.split(";")) {
const idx = part.indexOf("=");
if (idx === -1) continue;
const k = part.slice(0, idx).trim();
if (k !== name) continue;
const raw = part.slice(idx + 1).trim();
if (!raw) return null;
try {
const parsed = JSON.parse(decodeURIComponent(raw));
return isValidIdentity(parsed) ? { user: parsed.user, token: parsed.token } : null;
} catch (_) {
return null;
}
}
return null;
}
function isHttps() {
return typeof location !== "undefined" && location.protocol === "https:";
}
function saveCookie(acct, persistent) {
try {
document.cookie = formatCookie(acct, persistent, isHttps());
} catch (_) {}
}
function clearCookie() {
try {
const parts = [`${KEY}=`, "path=/", "SameSite=Strict", "Max-Age=0"];
if (isHttps()) parts.push("Secure");
document.cookie = parts.join("; ");
} catch (_) {}
}
function openDb() {
return new Promise((resolve, reject) => {
if (typeof indexedDB === "undefined") {
reject(new Error("no indexedDB"));
return;
}
const req = indexedDB.open(DB_NAME, 1);
req.onupgradeneeded = () => {
if (!req.result.objectStoreNames.contains(STORE)) {
req.result.createObjectStore(STORE);
}
};
req.onsuccess = () => resolve(req.result);
req.onerror = () => reject(req.error || new Error("idb open failed"));
});
}
async function idbPut(acct) {
let db;
try {
db = await openDb();
await new Promise((resolve, reject) => {
const tx = db.transaction(STORE, "readwrite");
tx.objectStore(STORE).put({ user: acct.user, token: acct.token }, REC_KEY);
tx.oncomplete = () => resolve();
tx.onerror = () => reject(tx.error);
});
return true;
} catch (_) {
return false;
} finally {
db?.close();
}
}
async function idbGet() {
let db;
try {
db = await openDb();
const val = await new Promise((resolve, reject) => {
const tx = db.transaction(STORE, "readonly");
const req = tx.objectStore(STORE).get(REC_KEY);
req.onsuccess = () => resolve(req.result ?? null);
req.onerror = () => reject(req.error);
});
return isValidIdentity(val) ? { user: val.user, token: val.token } : null;
} catch (_) {
return null;
} finally {
db?.close();
}
}
async function idbClear() {
let db;
try {
db = await openDb();
await new Promise((resolve, reject) => {
const tx = db.transaction(STORE, "readwrite");
tx.objectStore(STORE).delete(REC_KEY);
tx.oncomplete = () => resolve();
tx.onerror = () => reject(tx.error);
});
} catch (_) {
} finally {
db?.close();
}
}
// Firefox shows a permission prompt for persist() and wants it inside a user
// gesture; call this straight from the click handler, before any network await.
// persisted() lets us short-circuit without re-prompting on later saves.
export async function requestBrowserPersist() {
try {
if (typeof navigator !== "undefined" && navigator.storage) {
if (typeof navigator.storage.persisted === "function" && await navigator.storage.persisted()) return true;
if (typeof navigator.storage.persist === "function") return await navigator.storage.persist();
}
} catch (_) {}
return false;
}
export async function exportIdentityFile(acct) {
if (!isValidIdentity(acct)) throw new Error("invalid identity");
const json = JSON.stringify({ user: acct.user, token: acct.token }, null, 2);
const suggestedName = `ccenter-identity-${acct.user}.json`;
// Chromium-only; Firefox falls through to the anchor download below.
if (typeof window !== "undefined" && typeof window.showSaveFilePicker === "function") {
try {
const handle = await window.showSaveFilePicker({
suggestedName,
types: [{ description: "ccenter identity JSON", accept: { "application/json": [".json"] } }],
});
const writable = await handle.createWritable();
await writable.write(json);
await writable.close();
return "picker";
} catch (e) {
if (e && e.name === "AbortError") return "cancelled";
}
}
const blob = new Blob([json], { type: "application/json" });
const url = URL.createObjectURL(blob);
const a = document.createElement("a");
a.href = url;
a.download = suggestedName;
a.rel = "noopener noreferrer";
document.body.appendChild(a);
a.click();
a.remove();
setTimeout(() => URL.revokeObjectURL(url), 1000);
return "download";
}
function readWebStorage(store) {
try {
const raw = store.getItem(KEY);
if (!raw) return null;
const parsed = JSON.parse(raw);
return isValidIdentity(parsed) ? { user: parsed.user, token: parsed.token } : null;
} catch (_) {
return null;
}
}
// granted: pass the result of requestBrowserPersist() obtained inside the click
// handler so Firefox doesn't get a second, activation-less prompt here.
export async function saveIdentity(acct, persistent, granted = null) {
if (!isValidIdentity(acct)) throw new Error("invalid identity");
const clean = { user: acct.user, token: acct.token };
// Always save to cookies (session cookie when not persisting, 1-year cookie when persisting).
saveCookie(clean, Boolean(persistent));
if (persistent) {
try { localStorage.setItem(KEY, JSON.stringify(clean)); } catch (_) {}
try { sessionStorage.removeItem(KEY); } catch (_) {}
const idbOk = await idbPut(clean);
const storageGranted = granted === null ? await requestBrowserPersist() : Boolean(granted);
return { persisted: true, idbOk, storageGranted };
}
try { sessionStorage.setItem(KEY, JSON.stringify(clean)); } catch (_) {}
try { localStorage.removeItem(KEY); } catch (_) {}
await idbClear();
return { persisted: false, idbOk: false, storageGranted: false };
}
export async function loadIdentity() {
const fromSess = readWebStorage(sessionStorage);
if (fromSess) {
if (!parseCookie(document.cookie)) saveCookie(fromSess, false);
return fromSess;
}
const fromLocal = readWebStorage(localStorage);
if (fromLocal) {
if (!parseCookie(document.cookie)) saveCookie(fromLocal, true);
return fromLocal;
}
const fromCookie = parseCookie(document.cookie);
if (fromCookie) {
return fromCookie;
}
const fromIdb = await idbGet();
if (fromIdb) {
saveCookie(fromIdb, true);
try { localStorage.setItem(KEY, JSON.stringify(fromIdb)); } catch (_) {}
return fromIdb;
}
return null;
}
export async function clearIdentity() {
try { sessionStorage.removeItem(KEY); } catch (_) {}
try { localStorage.removeItem(KEY); } catch (_) {}
clearCookie();
await idbClear();
}
