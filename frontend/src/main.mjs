let $, sleep, tunnel, stage, setBar, log, crash, sizeWrap, b64, onStage, rpc, vf;
let isValidIdentity, saveIdentity, loadIdentity, clearIdentity, exportIdentityFile, requestBrowserPersist;
let me = null, captchaId = "", captchaTimer = 0, lastRefresh = 0;
const ac = new AbortController();
export function mount(CC){
  ({ $, sleep, tunnel, stage, setBar, log, crash, sizeWrap, b64, onStage, rpc, vf } = CC);
  ({ isValidIdentity, saveIdentity, loadIdentity, clearIdentity, exportIdentityFile, requestBrowserPersist } = CC.persist);
  return bootUI();
}
export function unmount(){ ac.abort(); clearTimeout(captchaTimer); me = null; document.getElementById("cc-extra-style")?.remove(); document.getElementById("cc-black")?.remove(); }
function blackScreen(){
  document.querySelectorAll(".view").forEach(v => v.classList.remove("active"));
  if(!document.getElementById("cc-black")){
    const b = document.createElement("div"); b.id = "cc-black";
    b.style.cssText = "position:fixed;inset:0;background:#000;z-index:2147483647";
    document.body.appendChild(b);
  }
}
async function load(){
  const acct = await loadIdentity(); if(!acct) return false;
  let r; try { r = await rpc("/auth", { user: acct.user, token: acct.token }); } catch(e){ return false; }
  if(!r || !r.ok){ await clearIdentity(); return false; }
  me = acct; return true;
}
function setBusy(btn, on){
  if(!btn) return;
  if(on){
    if(btn._busy) return;
    btn._busy = true; btn._origKids = [...btn.childNodes]; btn._origDisabled = btn.disabled;
    btn.disabled = true;
    const sp = document.createElement("span"); sp.className = "btn-spin";
    btn.replaceChildren(sp);
  } else {
    if(!btn._busy) return;
    btn._busy = false; btn.disabled = btn._origDisabled || false;
    btn.replaceChildren(...(btn._origKids || []));
  }
}
function captchaOverlay(on){
  const row = document.querySelector(".captcharow"); if(!row) return;
  let ov = row.querySelector(".captcha-ov");
  if(!ov){ ov = document.createElement("div"); ov.className = "captcha-ov";
    const sp = document.createElement("div"); sp.className = "cap-spin"; ov.appendChild(sp); row.appendChild(ov); }
  ov.classList.toggle("on", on);
}
function envBlocked(){
  try {
    const native = f => /\{\s*\[native code\]\s*\}/.test(Function.prototype.toString.call(f));
    if(navigator.webdriver === true) return true;
    if(/HeadlessChrome|PhantomJS|Selenium|puppeteer|playwright/i.test(navigator.userAgent)) return true;
    if(Object.keys(window).some(k => /cdc_|domAutomation|__selenium|__webdriver/.test(k))) return true;
    if(!native(window.fetch) || !native(Function.prototype.toString) || !native(window.eval)) return true;
    if(typeof WebAssembly !== "object") return true;
    return false;
  } catch(_){ return true; }
}
async function captchaGate(){
  try { await rpc("/rpc", { i: 0 }); } catch(e){ return "secure channel not ready — refresh the page"; }
  if(envBlocked()) return "environment check failed — automated client blocked";
  try { await vf("/attest", { method:"POST", headers:{"Content-Type":"application/json"}, body:"{}" }); }
  catch(_){ return "verification failed — refresh the page"; }
  return null;
}
async function loadCaptcha(){
  const t0 = Date.now();
  if(typeof captchaOverlay === "function") captchaOverlay(true);
  const deny = await captchaGate();
  if(deny){ if(typeof captchaOverlay === "function") captchaOverlay(false); const e=$("setuperr"); if(e) e.textContent = deny; return; }
  try { const c = await (await vf("/captcha")).json(); captchaId = c.id;
    const i = $("captcha-img"); if(i) i.src = "data:image/png;base64," + c.img;
    const inp = $("captcha"); if(inp) inp.value = "";
    clearTimeout(captchaTimer); captchaTimer = setTimeout(() => { captchaId = ""; }, 30000);
  } catch(_){}
  if(typeof captchaOverlay === "function") setTimeout(() => captchaOverlay(false), Math.max(0, 450 - (Date.now() - t0)));
}
async function create(){
  const u = $("username").value.trim(); if(!u) return;
  const capt = $("captcha").value.trim(); if(!capt){ $("setuperr").textContent = "solve the captcha"; return; }
  setBusy($("create"), true); $("setuperr").textContent = "";
  const granted = await requestBrowserPersist();
  try {
    const token = [...crypto.getRandomValues(new Uint8Array(32))].map(b => b.toString(16).padStart(2,"0")).join("");
    const r = await rpc("/register", { user: u, token, cid: captchaId, capt });
    if(!r.ok){ if(r.error === "captcha"){ $("setuperr").textContent = "captcha wrong — try again"; loadCaptcha(); setBusy($("create"), false); return; } throw new Error(r.error || "register failed"); }
    me = { user: u, token }; await saveIdentity(me, true, granted); blackScreen();
  } catch(e){ $("setuperr").textContent = e.message; setBusy($("create"), false); }
}
async function restoreFromFile(file){
  try { const parsed = JSON.parse(await file.text());
    if(!isValidIdentity(parsed)){ $("setuperr").textContent = "invalid identity file"; return; }
    const probe = { user: parsed.user, token: parsed.token };
    const r = await rpc("/auth", probe);
    if(!r.ok){ $("setuperr").textContent = "identity not valid on this server"; return; }
    me = probe; await saveIdentity(me, true); blackScreen();
  } catch(e){ $("setuperr").textContent = "could not verify identity file"; }
}
function injectStyle(){ if(document.getElementById("cc-extra-style")) return;
  const s = document.createElement("style"); s.id = "cc-extra-style";
  s.textContent = "#captcha-img{width:100%;aspect-ratio:360/110;height:auto;object-fit:contain;display:block;border-radius:8px;cursor:pointer;background:#000}.btn-spin{width:16px;height:16px;border:2px solid currentColor;border-top-color:transparent;border-radius:50%;animation:cc-spin .7s linear infinite;display:inline-block;vertical-align:-3px}@keyframes cc-spin{to{transform:rotate(360deg)}}.captcharow{position:relative}.captcha-ov{position:absolute;inset:0;display:flex;align-items:center;justify-content:center;background:rgba(128,128,128,.55);border-radius:8px;opacity:0;pointer-events:none;transition:opacity .2s ease}.captcha-ov.on{opacity:1}.cap-spin{width:26px;height:26px;border:3px solid rgba(255,255,255,.45);border-top-color:#fff;border-radius:50%;animation:cc-spin .7s linear infinite;opacity:0;transition:opacity .25s ease .15s}.captcha-ov.on .cap-spin{opacity:1}@media (prefers-reduced-motion:reduce){.btn-spin,.cap-spin{animation:none}}";
  document.head.appendChild(s);
}
async function bootUI(){
  injectStyle();
  if(await load()){ blackScreen(); return; }
  const _l = $("loader"); if(_l) _l.classList.remove("active");
  $("setup").classList.add("active"); if(sizeWrap) sizeWrap();
  const tc = $("to-captcha"); if(tc) tc.onclick = () => { const u = $("username").value.trim(); if(!u){ $("setuperr").textContent = "pick a username"; return; } $("step-user").hidden = true; $("step-captcha").hidden = false; loadCaptcha(); };
  $("create").onclick = create;
  const ci = $("captcha-img"); if(ci) ci.onclick = () => { const n = Date.now(); if(n - lastRefresh < 1000) return; lastRefresh = n; loadCaptcha(); };
  $("import-id").onclick = () => $("import-file").click();
  $("import-file").onchange = async e => { const f = e.target.files[0]; if(!f) return; setBusy($("import-id"), true); try { await restoreFromFile(f); } finally { setBusy($("import-id"), false); e.target.value = ""; } };
}
