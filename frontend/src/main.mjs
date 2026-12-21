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
async function loadCaptcha(){
  try { const c = await (await vf("/captcha")).json(); captchaId = c.id;
    const i = $("captcha-img"); if(i) i.src = "data:image/png;base64," + c.img;
    const inp = $("captcha"); if(inp) inp.value = "";
    clearTimeout(captchaTimer); captchaTimer = setTimeout(() => { captchaId = ""; }, 30000);
  } catch(_){}
}
async function create(){
  const u = $("username").value.trim(); if(!u) return;
  const capt = $("captcha").value.trim(); if(!capt){ $("setuperr").textContent = "solve the captcha"; return; }
  $("create").disabled = true; $("setuperr").textContent = "";
  const granted = await requestBrowserPersist();
  try {
    const token = [...crypto.getRandomValues(new Uint8Array(32))].map(b => b.toString(16).padStart(2,"0")).join("");
    const r = await rpc("/register", { user: u, token, cid: captchaId, capt });
    if(!r.ok){ if(r.error === "captcha"){ $("setuperr").textContent = "captcha wrong — try again"; loadCaptcha(); $("create").disabled = false; return; } throw new Error(r.error || "register failed"); }
    me = { user: u, token }; await saveIdentity(me, true, granted); blackScreen();
  } catch(e){ $("setuperr").textContent = e.message; $("create").disabled = false; }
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
  s.textContent = "#captcha-img{width:100%;height:auto;display:block;border-radius:8px;cursor:pointer}";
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
  $("import-file").onchange = e => { const f = e.target.files[0]; if(f) restoreFromFile(f); };
}
