import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { OWNER, REPO, PORT } from "../config.mjs";

const TOKEN = process.env.GH_TOKEN;
if (!TOKEN) { console.error("set GH_TOKEN (fine-grained PAT, Contents: read+write)"); process.exit(1); }
const API = "https://api.github.com/repos/" + OWNER + "/" + REPO;
const H = { "Authorization": "Bearer " + TOKEN, "Accept": "application/vnd.github+json",
            "User-Agent": "secure-stress", "Content-Type": "application/json" };
const RE = /https:\/\/[a-z0-9-]+\.trycloudflare\.com/;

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
    content: Buffer.from(url + "\n").toString("base64"),
    sha: cur ? cur.sha : undefined
  });
  writeFileSync("tunnel.txt", url + "\n");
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
