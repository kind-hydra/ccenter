// server/start.mjs — one command to rule them all: npm start
import { spawn, execSync } from "node:child_process";
import { writeFileSync, existsSync } from "node:fs";
import { OWNER, REPO, PORT } from "../config.mjs";

const SITE = "https://" + OWNER + ".github.io/" + REPO + "/";
const API  = "https://api.github.com/repos/" + OWNER + "/" + REPO;
const RE   = /https:\/\/[a-z0-9-]+\.trycloudflare\.com/;

let TOKEN = process.env.GH_TOKEN;
if (!TOKEN) {
  try { TOKEN = execSync("gh auth token", { encoding: "utf8" }).trim(); }
  catch { console.error("No GH_TOKEN and `gh auth token` failed — run `gh auth login`."); process.exit(1); }
}
if (!existsSync("keys/laptop.key")) { console.error("keys/laptop.key missing — run setup.mjs first."); process.exit(1); }

const H = { Authorization: "Bearer " + TOKEN, Accept: "application/vnd.github+json",
            "User-Agent": "ccenter", "Content-Type": "application/json" };
const kids = [];
const log = (tag, msg) => process.stdout.write("[" + tag + "] " + msg + "\n");

function shutdown() {
  log("sys", "shutting down…");
  for (const k of kids) { try { k.kill("SIGTERM"); } catch {} }
  setTimeout(() => process.exit(0), 500);
}
process.on("SIGINT", shutdown);
process.on("SIGTERM", shutdown);

// --- RPC (child) ---
const rpc = spawn(process.execPath, ["server/rpc.mjs"]);
kids.push(rpc);
rpc.stdout.on("data", b => String(b).trim().split("\n").forEach(l => log("rpc", l)));
rpc.stderr.on("data", b => String(b).trim().split("\n").forEach(l => log("rpc", l)));
rpc.on("exit", c => { log("rpc", "exited " + c); shutdown(); });

// --- GitHub publish ---
async function gh(path, method, body) {
  const r = await fetch(API + path, { method: method || "GET", headers: H,
    body: body ? JSON.stringify(body) : undefined });
  if (r.status === 404) return null;
  if (!r.ok) throw new Error("github " + r.status + ": " + (await r.text()).slice(0, 200));
  return r.json();
}
async function publish(url) {
  if (!(await gh("/git/ref/heads/state"))) {
    const main = await gh("/git/ref/heads/main");
    if (!main) throw new Error("push main first");
    await gh("/git/refs", "POST", { ref: "refs/heads/state", sha: main.object.sha });
  }
  const cur = await gh("/contents/tunnel.txt?ref=state");
  await gh("/contents/tunnel.txt", "PUT", { message: "tunnel url", branch: "state",
    content: Buffer.from(url + "\n").toString("base64"), sha: cur ? cur.sha : undefined });
  writeFileSync("tunnel.txt", url + "\n");
  log("github", "published " + url);
}

// --- cloudflared (child, auto-restart, IPv4 + http2 baked in) ---
let opened = false;
function startTunnel() {
  const cf = spawn("cloudflared",
    ["tunnel", "--url", "http://127.0.0.1:" + PORT, "--no-autoupdate", "--protocol", "http2"]);
  kids.push(cf);
  let published = false;
  const onData = b => {
    const s = String(b);
    s.split("\n").filter(Boolean).forEach(l => {
      if (/trycloudflare|ERR|WRN|Registered|Connected|Starting/i.test(l)) log("tunnel", l);
    });
    const m = s.match(RE);
    if (m && !published) {
      published = true;
      publish(m[0]).then(() => {
        if (!opened) {
          opened = true;
          log("sys", "site → " + SITE);
          try { spawn("xdg-open", [SITE], { detached: true, stdio: "ignore" }).unref(); } catch {}
        }
      }).catch(e => log("github", "publish failed: " + e.message));
    }
  };
  cf.stdout.on("data", onData);
  cf.stderr.on("data", onData);
  cf.on("exit", c => {
    log("tunnel", "cloudflared exited " + c + " — restarting in 3s");
    const i = kids.indexOf(cf); if (i >= 0) kids.splice(i, 1);
    setTimeout(startTunnel, 3000);
  });
}
startTunnel();
log("sys", "up — Ctrl+C stops everything");
