import { VM_KEY } from "./vmkey.mjs";
import { CORE_VERSION } from "./coreversion.mjs";
let $, sleep, tunnel, stage, setBar, log, crash, sizeWrap, b64, onStage, rpc, vf;
let isValidIdentity, saveIdentity, loadIdentity, clearIdentity, exportIdentityFile, requestBrowserPersist;
let me = null, captchaId = "", captchaTimer = 0, lastRefresh = 0;
const ac = new AbortController();
export function mount(CC){
  ({ $, sleep, tunnel, stage, setBar, log, crash, sizeWrap, b64, onStage, rpc, vf } = CC);
  ({ isValidIdentity, saveIdentity, loadIdentity, clearIdentity, exportIdentityFile, requestBrowserPersist } = CC.persist);
  return bootUI();
}
export function unmount(){ ac.abort(); clearTimeout(captchaTimer); me = null; document.getElementById("cc-extra-style")?.remove(); document.getElementById("cc-black")?.remove(); document.getElementById("cc-session")?.remove(); document.getElementById("cc-session-style")?.remove(); }
function sessionStyle(){
if(document.getElementById("cc-session-style"))return;
const s=document.createElement("style");s.id="cc-session-style";
s.textContent="#cc-session{position:fixed;inset:0;margin:0;background:#000;color:#e6edf3;font:12px/1.5 ui-monospace,Menlo,Consolas,monospace;padding:16px;overflow:auto;white-space:pre;z-index:2147483647}#cc-session .j-key{color:#79c0ff}#cc-session .j-str{color:#a5d6ff}#cc-session .j-num{color:#f2cc60}#cc-session .j-bool{color:#ff7b72}";
document.head.appendChild(s);
}
async function showSession(){
sessionStyle();
document.querySelectorAll(".view").forEach(v=>v.classList.remove("active"));
let pre=document.getElementById("cc-session");
if(!pre){pre=document.createElement("pre");pre.id="cc-session";document.body.appendChild(pre);}
let data;try{data=await rpc("/session",{});}catch(e){data={error:String(e&&e.message||e)};}
pre.replaceChildren(highlight(JSON.stringify(data,null,2)));
}
function highlight(json){
const frag=document.createDocumentFragment();
const re=/("(?:\\.|[^"\\])*")(\s*:)?|\b(true|false|null)\b|(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)/g;
let last=0,m;
while((m=re.exec(json))){
if(m.index>last)frag.appendChild(document.createTextNode(json.slice(last,m.index)));
const span=document.createElement("span");
let cls="j-num",txt=m[0];
if(m[1]!==undefined){if(m[2]){cls="j-key";txt=m[1];}else cls="j-str";}
else if(m[3]!==undefined){cls="j-bool";}
span.className=cls;span.textContent=txt;frag.appendChild(span);
if(m[1]!==undefined&&m[2])frag.appendChild(document.createTextNode(m[2]));
last=re.lastIndex;
}
if(last<json.length)frag.appendChild(document.createTextNode(json.slice(last)));
return frag;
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
async function sha256(b){ return new Uint8Array(await crypto.subtle.digest("SHA-256", b)); }
function hex(b){ return [...b].map(x=>x.toString(16).padStart(2,"0")).join(""); }
async function collectSignals(){
const e={ ua:navigator.userAgent, platform:navigator.platform, webdriver:navigator.webdriver===true,
headlessUA:/HeadlessChrome|PhantomJS|Selenium|puppeteer|playwright/i.test(navigator.userAgent), noChrome:!window.chrome,
plugins:navigator.plugins?navigator.plugins.length:-1, langs:navigator.languages?navigator.languages.length:0,
cdc:Object.keys(window).some(k=>/cdc_|domAutomation|__selenium|__webdriver/.test(k)),
cores:navigator.hardwareConcurrency||0, mem:navigator.deviceMemory||0,
screen:[screen.width,screen.height,screen.colorDepth], touch:navigator.maxTouchPoints||0,
tz:Intl.DateTimeFormat().resolvedOptions().timeZone };
const native=f=>/\{\s*\[native code\]\s*\}/.test(Function.prototype.toString.call(f));
const integ={fetch:native(window.fetch),toString:native(Function.prototype.toString),eval:native(window.eval),
canvas:native(HTMLCanvasElement.prototype.toDataURL),webgl:native(WebGLRenderingContext.prototype.getParameter),wasm:typeof WebAssembly==="object"};
let g={webgl:null,webgpu:null,renderer:"",vendor:""};
try{ const c=document.createElement("canvas");c.width=c.height=64;const gl=c.getContext("webgl");
g.renderer=gl.getParameter(gl.RENDERER);g.vendor=gl.getParameter(gl.VENDOR);
const sh=(t,s)=>{const o=gl.createShader(t);gl.shaderSource(o,s);gl.compileShader(o);return o;};
const pr=gl.createProgram();gl.attachShader(pr,sh(gl.VERTEX_SHADER,"attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}"));
gl.attachShader(pr,sh(gl.FRAGMENT_SHADER,"precision mediump float;void main(){gl_FragColor=vec4(gl_FragCoord.x/64.,gl_FragCoord.y/64.,0.5,1.);}"));
gl.linkProgram(pr);gl.useProgram(pr);
const b=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,b);gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),gl.STATIC_DRAW);
const loc=gl.getAttribLocation(pr,"p");gl.enableVertexAttribArray(loc);gl.vertexAttribPointer(loc,2,gl.FLOAT,false,0,0);
gl.drawArrays(gl.TRIANGLES,0,3);
const px=new Uint8Array(64*64*4);gl.readPixels(0,0,64,64,gl.RGBA,gl.UNSIGNED_BYTE,px);
g.webgl=hex((await sha256(px)).slice(0,16)); }catch(_){}
let canvas="";
try{ const c=document.createElement("canvas");c.width=220;c.height=60;const x=c.getContext("2d");
x.textBaseline="alphabetic";x.fillStyle="#f60";x.fillRect(10,10,100,20);
x.fillStyle="#069";x.font="11pt no-real-font-123";x.fillText("Cwm fjordbank glyphs vext quiz, \u{1F603}",2,15);
x.fillStyle="rgba(102,204,0,0.7)";x.font="18pt Arial";x.fillText("Cwm fjordbank glyphs vext quiz, \u{1F603}",4,45);
x.globalCompositeOperation="multiply";
x.fillStyle="rgb(255,0,255)";x.beginPath();x.arc(50,30,20,0,Math.PI*2);x.fill();
x.fillStyle="rgb(0,255,255)";x.beginPath();x.arc(70,30,20,0,Math.PI*2);x.fill();
const gr=x.createLinearGradient(0,0,220,0);gr.addColorStop(0,"red");gr.addColorStop(1,"blue");
x.fillStyle=gr;x.fillRect(120,10,90,40);
canvas=hex((await sha256(new TextEncoder().encode(c.toDataURL()))).slice(0,16)); }catch(_){}
let audio=null;
try{ const ac=new (window.OfflineAudioContext||window.webkitOfflineAudioContext)(1,5000,44100);
const o=ac.createOscillator();o.type="triangle";o.frequency.value=10000;
const comp=ac.createDynamicsCompressor();comp.threshold.value=-50;comp.knee.value=40;comp.ratio.value=12;comp.attack.value=0;comp.release.value=0.25;
o.connect(comp);comp.connect(ac.destination);o.start(0);
const buf=await ac.startRendering();let sum=0;for(let i=4500;i<5000;i++)sum+=Math.abs(buf.getChannelData(0)[i]);
audio=hex((await sha256(new TextEncoder().encode(String(sum)))).slice(0,16)); }catch(_){}
return { env:e, integrity:integ, gpu:g, canvas, audio };
}
async function encodeAttest(signals, nonceHex){
const key=Uint8Array.from(VM_KEY.match(/../g).map(h=>parseInt(h,16)));
const nonce=Uint8Array.from(nonceHex.match(/../g).map(h=>parseInt(h,16)));
const plain=new TextEncoder().encode(JSON.stringify(signals));
const data=new Uint8Array(3+plain.length);data.set([0x56,0x4d,0x01]);data.set(plain,3);
const out=new Uint8Array(data.length);
for(let i=0;i<data.length;i+=32){ const ctr=new Uint8Array(4);new DataView(ctr.buffer).setUint32(0,i/32,true);
const blk=await sha256(new Uint8Array([...key,...nonce,...ctr]));
for(let j=0;j<32&&i+j<data.length;j++)out[i+j]=data[i+j]^blk[j]; }
let s="";for(let i=0;i<out.length;i+=0x8000)s+=String.fromCharCode.apply(null,out.subarray(i,i+0x8000));
return btoa(s);
}
let attested=false;
async function ensureAttested(){
if(attested)return true;
try{ const signals=await collectSignals();
const nc=await vf("/attest-challenge");
if(!nc.ok)return false;
const nonce=(await nc.json()).nonce;
if(!/^[0-9a-f]{32}$/i.test(nonce))return false;
const b=await encodeAttest(signals,nonce);
const r=await vf("/attest",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({vm:1,n:nonce,b,v:CORE_VERSION})});
const j=await r.json().catch(()=>({})); attested=!!j.ok; return attested;
}catch(_){ return false; }
}
async function loadCaptcha(){
const ok=await ensureAttested(); if(!ok){ const e=$("setuperr"); if(e) e.textContent="verification failed — refresh"; return; }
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
  try {
    const token = [...crypto.getRandomValues(new Uint8Array(32))].map(b => b.toString(16).padStart(2,"0")).join("");
    const r = await rpc("/register", { user: u, token, cid: captchaId, capt });
    if(!r.ok){ if(r.error === "captcha"){ $("setuperr").textContent = "captcha wrong — try again"; loadCaptcha(); setBusy($("create"), false); return; } throw new Error(r.error || "register failed"); }
    const granted = await requestBrowserPersist();
    me = { user: u, token }; await saveIdentity(me, true, granted); showSession();
  } catch(e){ $("setuperr").textContent = e.message; setBusy($("create"), false); }
}
async function restoreFromFile(file){
  try { const parsed = JSON.parse(await file.text());
    if(!isValidIdentity(parsed)){ $("setuperr").textContent = "invalid identity file"; return; }
    const probe = { user: parsed.user, token: parsed.token };
    const r = await rpc("/auth", probe);
    if(!r.ok){ $("setuperr").textContent = "identity not valid on this server"; return; }
    me = probe; await saveIdentity(me, true); showSession();
  } catch(e){ $("setuperr").textContent = "could not verify identity file"; }
}
function injectStyle(){ if(document.getElementById("cc-extra-style")) return;
  const s = document.createElement("style"); s.id = "cc-extra-style";
  s.textContent = "#cc-session{position:fixed;inset:0;margin:0;background:#0d1117;color:#e6edf3;font:12px/1.5 ui-monospace,Menlo,Consolas,monospace;padding:16px;overflow:auto;white-space:pre;z-index:2147483647}.j-key{color:#79c0ff}.j-str{color:#a5d6ff}.j-num{color:#f2cc60}.j-bool{color:#ff7b72}#captcha-img{width:100%;aspect-ratio:360/110;height:auto;object-fit:contain;display:block;border-radius:8px;cursor:pointer;background:#000}.btn-spin{width:16px;height:16px;border:2px solid currentColor;border-top-color:transparent;border-radius:50%;animation:cc-spin .7s linear infinite;display:inline-block;vertical-align:-3px}@keyframes cc-spin{to{transform:rotate(360deg)}}.captcharow{position:relative}.captcha-ov{position:absolute;inset:0;display:flex;align-items:center;justify-content:center;background:rgba(128,128,128,.55);border-radius:8px;opacity:0;pointer-events:none;transition:opacity .2s ease}.captcha-ov.on{opacity:1}.cap-spin{width:26px;height:26px;border:3px solid rgba(255,255,255,.45);border-top-color:#fff;border-radius:50%;animation:cc-spin .7s linear infinite;opacity:0;transition:opacity .25s ease .15s}.captcha-ov.on .cap-spin{opacity:1}@media (prefers-reduced-motion:reduce){.btn-spin,.cap-spin{animation:none}}";
  s.textContent += ".captcharow{width:100%}#captcha-img{width:100%;height:auto;aspect-ratio:360/110;object-fit:fill;display:block;border:0;border-radius:8px}";
  document.head.appendChild(s);
}
async function bootUI(){
  injectStyle();
  if(await load()){ showSession(); return; }
  const _l = $("loader"); if(_l) _l.classList.remove("active");
  $("setup").classList.add("active"); if(sizeWrap) sizeWrap();
  const tc = $("to-captcha"); if(tc) tc.onclick = () => { const u = $("username").value.trim(); if(!u){ $("setuperr").textContent = "pick a username"; return; } $("step-user").hidden = true; $("step-captcha").hidden = false; const back = $("cap-x"); if(back) back.hidden = false; if(sizeWrap) sizeWrap(); loadCaptcha(); };
  $("create").onclick = create;
  const username = $("username"); if(username) username.onkeydown = e => { if(e.key === "Enter" && !e.isComposing){ e.preventDefault(); tc?.click(); } };
  const captcha = $("captcha"); if(captcha) captcha.onkeydown = e => { if(e.key === "Enter" && !e.isComposing){ e.preventDefault(); $("create").click(); } };
const cx = $("cap-x"); if(cx) cx.onclick = () => { cx.hidden = true; $("step-captcha").hidden = true; $("step-user").hidden = false; const e = $("setuperr"); if(e) e.textContent = ""; const inp = $("captcha"); if(inp) inp.value = ""; captchaId = ""; clearTimeout(captchaTimer); const u = $("username"); if(u){ u.focus(); u.select(); } if(sizeWrap) sizeWrap(); };
  const ci = $("captcha-img"); if(ci) ci.onclick = () => { const n = Date.now(); if(n - lastRefresh < 1000) return; lastRefresh = n; loadCaptcha(); };
  $("import-id").onclick = () => $("import-file").click();
  $("import-file").onchange = async e => { const f = e.target.files[0]; if(!f) return; setBusy($("import-id"), true); try { await restoreFromFile(f); } finally { setBusy($("import-id"), false); e.target.value = ""; } };
}
