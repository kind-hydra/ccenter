export function initDevtools(){
if(window.__ccDev)return; window.__ccDev=true;
const D=document; const el=(t,c)=>{const n=D.createElement(t);if(c)n.className=c;return n;};
const st=D.createElement("style");
st.textContent="#ccdev{position:fixed;top:8px;right:8px;width:280px;max-height:90vh;overflow:auto;background:#0d1117;color:#e6edf3;border:1px solid #30363d;border-radius:10px;font:12px/1.5 ui-monospace,Menlo,Consolas,monospace;z-index:2147483647;padding:10px;box-shadow:0 8px 32px rgba(0,0,0,.5)}#ccdev h3{margin:0 0 6px;font-size:12px;color:#79c0ff}#ccdev .tabs{display:flex;gap:6px;margin-bottom:8px}#ccdev .tabs button{flex:1;background:#161b22;border:1px solid #30363d;color:#e6edf3;border-radius:6px;padding:4px;cursor:pointer}#ccdev .tabs button.on{background:#1f6feb;border-color:#1f6feb;color:#fff}#ccdev table{width:100%;border-collapse:collapse}#ccdev td{padding:2px 0;vertical-align:top}#ccdev td:last-child{text-align:right;color:#a5d6ff}#ccdev label{display:flex;justify-content:space-between;align-items:center;gap:6px;margin:6px 0}#ccdev input[type=range]{width:120px}#ccdev .x{position:absolute;top:6px;right:8px;cursor:pointer;color:#8b949e}#ccdev button.act{background:#161b22;border:1px solid #30363d;color:#e6edf3;border-radius:6px;padding:4px 8px;cursor:pointer;margin-top:6px}";
D.head.appendChild(st);
const p=el("div");p.id="ccdev";p.hidden=true;
const x=el("span","x");x.textContent="✕";x.onclick=()=>{p.hidden=true;};p.appendChild(x);
const h=el("h3");h.textContent="ccenter devtools";p.appendChild(h);
const tabs=el("div","tabs");const bS=el("button"),bT=el("button");bS.textContent="Stats";bT.textContent="Tweaks";tabs.append(bS,bT);p.appendChild(tabs);
const sTab=el("div"),tTab=el("div");tTab.hidden=true;p.append(sTab,tTab);
const tbl=D.createElement("table");sTab.appendChild(tbl);
const rows={};
function row(k){const tr=D.createElement("tr");const a=D.createElement("td");a.textContent=k;const b=D.createElement("td");b.textContent="–";tr.append(a,b);tbl.appendChild(tr);rows[k]=b;}
["RAM now","RAM peak","RAM lowest","RAM limit","device RAM","cores","DPR","GPU renderer","CPU busy","longtasks/s","GPU ms","submit ms","GPU load(est)","render FPS","frame ms","tier","scene","uptime"].forEach(row);
let renderer="n/a";
try{const c=D.createElement("canvas");const g=c.getContext("webgl");const e=g&&g.getExtension("WEBGL_debug_renderer_info");if(e)renderer=String(g.getParameter(e.UNMASKED_RENDERER_WEBGL));}catch(_){}
rows["GPU renderer"].textContent=renderer;
rows["cores"].textContent=navigator.hardwareConcurrency||"n/a";
rows["device RAM"].textContent=navigator.deviceMemory?navigator.deviceMemory+" GB":"n/a";
rows["DPR"].textContent=(devicePixelRatio||1).toFixed(2);
function slider(label,min,max,step,get,set){const l=el("label");const s=el("span");s.textContent=label;const r=D.createElement("input");r.type="range";r.min=min;r.max=max;r.step=step;r.value=get();r.oninput=()=>set(parseFloat(r.value));l.append(s,r);tTab.appendChild(l);return r;}
const S=()=>window.__ccScene;
slider("scale",.3,1,.05,()=>S()?S().quality:.7,v=>S()&&(S().quality=v));
slider("fps cap (0=off)",0,120,1,()=>S()?S().fpsCap:0,v=>S()&&(S().fpsCap=v));
slider("bloom",0,3,.1,()=>S()?S().bloom:1,v=>S()&&(S().bloom=v));
slider("flow",0,3,.1,()=>S()?S().flow:1,v=>S()&&(S().flow=v));
const pl=el("label");const ps=el("span");ps.textContent="pause";const pc=D.createElement("input");pc.type="checkbox";pc.onchange=()=>S()&&(S().pause=pc.checked);pl.append(ps,pc);tTab.appendChild(pl);
const strike=el("button","act");strike.textContent="trigger strike";strike.onclick=()=>S()&&S().strike();tTab.appendChild(strike);
const clr=el("button","act");clr.textContent="clear saved";clr.onclick=()=>S()&&S().clear();tTab.appendChild(clr);
bS.onclick=()=>{sTab.hidden=false;tTab.hidden=true;bS.classList.add("on");bT.classList.remove("on");};
bT.onclick=()=>{sTab.hidden=true;tTab.hidden=false;bT.classList.add("on");bS.classList.remove("on");};
bS.classList.add("on");
D.body.appendChild(p);
let peak=0,low=Infinity,lt=0,ltRate=0,lag=0,lastTick=performance.now();const T0=performance.now();
try{if(PerformanceObserver.supportedEntryTypes&&PerformanceObserver.supportedEntryTypes.includes("longtask")){
new PerformanceObserver(l=>{for(const e of l.getEntries())lt+=e.duration;}).observe({type:"longtask",buffered:true});}}catch(_){}
setInterval(()=>{const n=performance.now();lag=Math.max(0,n-lastTick-1000);lastTick=n;ltRate=lt;lt=0;},1000);
setInterval(()=>{
if(p.hidden)return;
const m=performance.memory;
if(m){const u=m.usedJSHeapSize/1048576;peak=Math.max(peak,u);low=Math.min(low,u);
rows["RAM now"].textContent=u.toFixed(1)+" MB";rows["RAM peak"].textContent=peak.toFixed(1)+" MB";
rows["RAM lowest"].textContent=(low===Infinity?u:low).toFixed(1)+" MB";rows["RAM limit"].textContent=(m.jsHeapSizeLimit/1048576).toFixed(0)+" MB";}
else{rows["RAM now"].textContent="n/a";rows["RAM peak"].textContent="n/a";rows["RAM lowest"].textContent="n/a";rows["RAM limit"].textContent="n/a";}
rows["CPU busy"].textContent=Math.min(100,(lag+ltRate)/10).toFixed(0)+"%";
rows["longtasks/s"].textContent=ltRate.toFixed(0)+" ms";
const sc=S();
if(sc){
rows["GPU ms"].textContent=sc.gpuMs!=null?sc.gpuMs.toFixed(2):"n/a";
rows["submit ms"].textContent=sc.drawMs.toFixed(2);
rows["GPU load(est)"].textContent=sc.gpuMs!=null?Math.min(100,sc.gpuMs/16.7*100).toFixed(0)+"%":"n/a";
rows["render FPS"].textContent=sc.fps.toFixed(0);rows["frame ms"].textContent=(1000/Math.max(1,sc.fps)).toFixed(1);rows["tier"].textContent=sc.tier;rows["scene"].textContent=sc.state;}
rows["uptime"].textContent=((performance.now()-T0)/1000).toFixed(0)+"s";
},500);
addEventListener("mousedown",e=>{if(e.button===1&&e.shiftKey)e.preventDefault();},{passive:false});
addEventListener("auxclick",e=>{if(e.button===1&&e.shiftKey){e.preventDefault();p.hidden=!p.hidden;}});
addEventListener("keydown",e=>{if(e.key==="Escape")p.hidden=true;});
}
