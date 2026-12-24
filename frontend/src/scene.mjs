export function initScene(){
try{
const bg=document.querySelector(".bg"); const cv=document.getElementById("fx");
if(!bg||!cv||cv.dataset.live==="1")return; cv.dataset.live="1";
const reduce=matchMedia("(prefers-reduced-motion: reduce)").matches;
const LOW=matchMedia("(pointer: coarse)").matches||navigator.maxTouchPoints>0
||(navigator.deviceMemory||8)<=4||(navigator.hardwareConcurrency||8)<=4
||!!(navigator.connection&&navigator.connection.saveData);
const DPRCAP=LOW?1:1.5, QMIN=.3, QMAX=1;
let quality=LOW?.5:.7, fpsCap=0, bloomGain=1, flowSpeed=1, paused=false, drawMs=0, renderFps=0, auto=true;
let gpuMs=null,pendQ=null,timerExt=null;
let glFallback=false,badSince=0,lastRetry=0,startFallback=false,ready=false,savedBoot=false;
let focused=document.hasFocus(),loseExt=null;
const OCT=LOW?3:4;
const CK="cc_scene";
function loadCfg(){try{const m=document.cookie.match(/(?:^|; )cc_scene=([^;]*)/);return m?JSON.parse(decodeURIComponent(m[1])):null;}catch(_){return null;}}
let saveT=0;
function saveCfg(){try{const v={q:quality,fps:fpsCap,bloom:bloomGain,flow:flowSpeed,auto:auto?1:0,gl:glFallback?0:1,t:1,hz:nativeHz};
document.cookie=CK+"="+encodeURIComponent(JSON.stringify(v))+";max-age=31536000;path=/;SameSite=Lax"+(location.protocol==="https:"?";Secure":"");}catch(_){}}
function queueSave(){const n=performance.now();if(n-saveT>800){saveT=n;saveCfg();}}
const cfg=loadCfg();
if(cfg){if(typeof cfg.q==="number")quality=Math.min(QMAX,Math.max(QMIN,cfg.q));
if(typeof cfg.fps==="number")fpsCap=cfg.fps;if(typeof cfg.bloom==="number")bloomGain=cfg.bloom;
if(typeof cfg.flow==="number")flowSpeed=cfg.flow;if(typeof cfg.auto==="number")auto=cfg.auto!==0;
if(typeof cfg.gl==="number"&&cfg.gl===0)startFallback=true;
if(cfg.t)savedBoot=true;}
const gl=cv.getContext("webgl",{antialias:false,alpha:false,depth:false,stencil:false,powerPreference:"low-power"});
if(!gl){cv.remove();return;}
cv.style.animation="none";cv.style.transition="opacity .6s ease";cv.style.opacity="0";
const VS="attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}";
const FS=`
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
#define OCT ${OCT}
${LOW?"#define LOW 1":""}
uniform vec2 uRes;uniform float uT;uniform vec2 uP;uniform vec4 uBolt[4];
float hash(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
float a=hash(i),b=hash(i+vec2(1,0)),c=hash(i+vec2(0,1)),d=hash(i+vec2(1,1));
return mix(mix(a,b,f.x),mix(c,d,f.x),f.y);}
float fbm(vec2 p){float v=0.,a=.5;mat2 m=mat2(1.6,1.2,-1.2,1.6);
for(int i=0;i<OCT;i++){v+=a*noise(p);p=m*p;a*=.5;}return v;}
vec3 pal(float t){return vec3(.03,.05,.09)+vec3(.20,.34,.55)*cos(6.28318*(vec3(.9,.85,.8)*t+vec3(.52,.60,.74)));}
void main(){
vec2 frag=gl_FragCoord.xy;vec2 sp=(frag-.5*uRes)/uRes.y;vec2 p=sp*.82+(uP-.5)*.02;
float t=uT*.05;
vec2 q=vec2(fbm(p+t*vec2(.3,.12)),fbm(p+vec2(5.2,1.3)-t*vec2(.2,.26)));
#ifdef LOW
vec2 r=q.yx*1.3+vec2(1.7,9.2);
#else
vec2 r=vec2(fbm(p+2.4*q+vec2(1.7,9.2)+t*vec2(.35,.15)),fbm(p+2.4*q+vec2(8.3,2.8)-t*vec2(.26,.3)));
#endif
float f=fbm(p+2.2*r);float fc=clamp(f,0.,1.);float ca=.010*length(sp);
#ifdef LOW
vec3 col=pal(f);col.r*=1.+ca*8.;col.b*=1.-ca*8.;
#else
vec3 col=vec3(pal(f+ca).r,pal(f).g,pal(f-ca).b);
#endif
col*=.28+.72*smoothstep(.25,.85,f);
col+=vec3(.06,.11,.22)*fc*fc*fc;
for(int i=0;i<4;i++){
vec4 b=uBolt[i];if(b.z<=0.001)continue;
vec2 bp=(b.xy-.5)*vec2(uRes.x/uRes.y,1.);vec2 d=p-bp;float dd=dot(d,d);if(dd>2.5)continue;
float fall=exp(-dd*3.2);
float sc=.25+.75*smoothstep(.2,.9,f*.9+.1*sin(b.w));
col+=b.z*fall*sc*vec3(.42,.58,1.0);
col+=b.z*fall*fall*vec3(.7,.8,1.)*.65;
col+=b.z*exp(-dd*22.)*vec3(1.4,1.5,1.6)*1.9;
}
col*=.92+.08*sin(uT*.3);
col*=smoothstep(1.5,.35,length(sp));
col+=hash(frag+fract(uT)*100.)*.035-.0175;
col=col/(1.+col*.30);
gl_FragColor=vec4(max(col,0.),1.);}`;
let pr,uRes,uT,uP,uB;
function resize(updateCanvas=true){const w=bg.clientWidth,h=bg.clientHeight,dpr=Math.min(devicePixelRatio||1,DPRCAP);
if(updateCanvas){cv.width=Math.max(2,Math.floor(w*dpr*quality));cv.height=Math.max(2,Math.floor(h*dpr*quality));
gl.viewport(0,0,cv.width,cv.height);}
const gs=Math.max(.45,Math.min(1,Math.min(innerWidth,innerHeight)/760));bg.style.setProperty("--gs",gs.toFixed(3));}
function build(){
const sh=(t,s)=>{const o=gl.createShader(t);gl.shaderSource(o,s);gl.compileShader(o);
if(!gl.getShaderParameter(o,gl.COMPILE_STATUS))throw new Error(gl.getShaderInfoLog(o));return o;};
pr=gl.createProgram();gl.attachShader(pr,sh(gl.VERTEX_SHADER,VS));gl.attachShader(pr,sh(gl.FRAGMENT_SHADER,FS));
gl.linkProgram(pr);if(!gl.getProgramParameter(pr,gl.LINK_STATUS))throw new Error(gl.getProgramInfoLog(pr));
gl.useProgram(pr);
const b=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,b);
gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),gl.STATIC_DRAW);
const loc=gl.getAttribLocation(pr,"p");gl.enableVertexAttribArray(loc);gl.vertexAttribPointer(loc,2,gl.FLOAT,false,0,0);
const U=n=>gl.getUniformLocation(pr,n);uRes=U("uRes");uT=U("uT");uP=U("uP");uB=U("uBolt");
timerExt=gl.getExtension("EXT_disjoint_timer_query");resize();}
build();
const T0=performance.now();
const RATES=[24,30,48,50,60,72,75,90,100,120,144,165,180,240,280,360];
let nativeHz=60,nativeMs=1000/60,probing=false,probeSamples=[],lastProbeTick=0,lastProbeAt=0;
function snapHz(hz){let best=Math.round(hz),bd=1e9;for(const r of RATES){const d=Math.abs(r-hz);if(d<bd){bd=d;best=r;}}
return bd<=Math.max(3,best*.07)?best:Math.round(hz);}
function startProbe(){if(probing||reduce||glFallback)return;probing=true;probeSamples=[];lastProbeTick=0;lastProbeAt=performance.now();}
const bolts=new Float32Array(16), scaled=new Float32Array(16);
let resizePending=false;
let events=[],nextAt=T0+1800;
let tx=.5,ty=.42,px=.5,py=.42,lastMove=0,ema=16.7,upAfter=0,frames=0,raf=0,lastRender=0,lastAdj=0,rT=0;
function geoStep(now){
if(now-lastMove>4000){tx=.5+.28*Math.sin(now*.00013);ty=.42+.2*Math.cos(now*.0001);}
px+=(tx-px)*.05;py+=(ty-py)*.05;
bg.style.setProperty("--mx",((px-.5)*2).toFixed(3));
bg.style.setProperty("--my",((py-.5)*2).toFixed(3));
const tilt=LOW?1.0:1.6;
bg.style.transform=`perspective(900px) rotateX(${((py-.5)*-tilt).toFixed(2)}deg) rotateY(${((px-.5)*tilt).toFixed(2)}deg)`;}
function applyCanvasVis(){
const cov=covered();
cv.style.visibility=cov?"hidden":"";
cv.style.opacity=(ready&&!glFallback&&!cov&&!document.hidden&&focused)?"0.95":"0";}
function enterFallback(){
glFallback=true;ready=false;badSince=0;probing=false;saveCfg();applyCanvasVis();
if(!gl.isContextLost()){loseExt=loseExt||gl.getExtension("WEBGL_lose_context");if(loseExt)loseExt.loseContext();}}
function tryRestore(){
lastRetry=performance.now();glFallback=false;ready=false;badSince=0;
quality=QMIN;ema=nativeMs;lastRender=performance.now();applyCanvasVis();
if(gl.isContextLost()){if(loseExt)loseExt.restoreContext();}
else{resize();startProbe();}}
function draw(now){
for(let i=0;i<16;i++)scaled[i]=bolts[i]*(i%4===2?bloomGain:1);
gl.uniform2f(uRes,cv.width,cv.height);gl.uniform1f(uT,(now-T0)*.001*flowSpeed);
gl.uniform2f(uP,px,py);gl.uniform4fv(uB,scaled);
if(timerExt&&!pendQ){pendQ=timerExt.createQueryEXT();timerExt.beginQueryEXT(timerExt.TIME_ELAPSED_EXT,pendQ);}
const t0=performance.now();gl.drawArrays(gl.TRIANGLES,0,3);drawMs=performance.now()-t0;
if(timerExt&&pendQ)timerExt.endQueryEXT(timerExt.TIME_ELAPSED_EXT);}
if(reduce){ready=true;draw(T0);applyCanvasVis();return;}
addEventListener("resize",()=>{clearTimeout(rT);rT=setTimeout(()=>{resize(false);resizePending=true;startProbe();},150);},{passive:true});
addEventListener("pointermove",e=>{tx=e.clientX/innerWidth;ty=e.clientY/innerHeight;lastMove=performance.now();},{passive:true});
function setTilt(g,b){tx=Math.min(1,Math.max(0,.5+g/60));ty=Math.min(1,Math.max(0,.42+(b-45)/90));lastMove=performance.now();}
if("RelativeOrientationSensor" in window){try{
const s=new RelativeOrientationSensor({frequency:15});
s.addEventListener("reading",()=>{const q=s.quaternion;if(!q)return;const[x,y,z,w]=q;
const beta=Math.atan2(2*(w*x+y*z),1-2*(x*x+y*y))*57.2958;
const gamma=Math.asin(Math.max(-1,Math.min(1,2*(w*y-z*x))))*57.2958;setTilt(gamma,beta);});
s.addEventListener("error",()=>{});s.start();
}catch(_){}}
else if(LOW&&"DeviceOrientationEvent" in window){addEventListener("deviceorientation",e=>{if(e.gamma==null)return;setTilt(e.gamma,e.beta);},{passive:true});}
cv.addEventListener("webglcontextlost",e=>{e.preventDefault();if(!glFallback&&raf){cancelAnimationFrame(raf);raf=0;}pendQ=null;gpuMs=null;},{passive:false});
cv.addEventListener("webglcontextrestored",()=>{try{build();quality=QMIN;ema=nativeMs;lastRender=performance.now();badSince=0;startProbe();update();}catch(_){cv.remove();}});
function spawn(now){
const n=1+(Math.random()<.12?1:0);
for(let i=0;i<n;i++){
const fl=[];let ft=20+Math.random()*50;const total=520+Math.random()*520;
while(ft<total){const dur=18+Math.random()*90;const r=Math.random();
const g=r<.15?.3+Math.random()*.15:r<.45?.55+Math.random()*.2:r<.8?.95+Math.random()*.1:1.1+Math.random()*.25;
fl.push({s:ft,e:ft+dur,g});ft+=dur;}
events.push({x:.12+Math.random()*.76,y:.15+Math.random()*.7,t:now+i*(240+Math.random()*420),
amp:.45+Math.random()*.7,decay:380+Math.random()*420,seed:Math.random()*10,fl,
re:Math.random()<.4?now+260+Math.random()*420:0});}}
function frame(now){
raf=requestAnimationFrame(frame);
// geo-only fallback: black bg + living CSS geometry, zero GPU, NO auto-retry
if(glFallback){
const dt=Math.min(100,now-lastRender);lastRender=now;ema=ema*.9+dt*.1;renderFps=1000/ema;
geoStep(now);
return;}
// 1s time-boxed boot probe (first visit only): canvas hidden until done
if(probing){
if(lastProbeTick){const d=now-lastProbeTick;if(d>0&&d<250)probeSamples.push(d);}
lastProbeTick=now;
if(now-lastProbeAt>=1000&&probeSamples.length>=8){probing=false;
const s=probeSamples.slice().sort((a,b)=>a-b);const med=s[s.length>>1]||16.7;
nativeHz=snapHz(1000/med);nativeMs=1000/nativeHz;ema=nativeMs;lastRender=now;
if(resizePending){resize();resizePending=false;draw(now);}
ready=!glFallback;saveCfg();applyCanvasVis();}
return;}
if(fpsCap>0){const iv=1000/fpsCap;if(now-lastRender<iv-1)return;}
const dt=Math.min(100,now-lastRender);lastRender=now;
ema=ema*.9+dt*.1;renderFps=1000/ema;
if(now-lastProbeAt>45000)startProbe();
if(auto&&now-lastAdj>1200){
if(ema>nativeMs*1.35&&quality>QMIN){quality=Math.max(QMIN,quality-.08);resize();queueSave();lastAdj=now;upAfter=now+4000;}
else if(ema<nativeMs*1.12&&quality<QMAX&&now>upAfter){quality=Math.min(QMAX,quality+.05);resize();queueSave();lastAdj=now;}}
// catastrophic + at min quality + ineffective -> geo-only within 1s, permanent
if(quality<=QMIN+0.001&&(ema>nativeMs*2.5||renderFps<20)){
if(!badSince)badSince=now;else if(now-badSince>1000){enterFallback();return;}}
else badSince=0;
if(now>=nextAt){if(events.length<2)spawn(now);nextAt=now+2600+Math.random()*6000;}
geoStep(now);
events=events.filter(e=>now-e.t<e.decay*6);
const live=events.map(e=>{
const age=now-e.t;let a=age<0?0:e.amp*Math.exp(-age/e.decay);
if(e.re&&now>e.re)a+=e.amp*.6*Math.exp(-(now-e.re)/(e.decay*.7));
if(age>=0&&e.fl){let g=1;for(const p of e.fl){if(age>=p.s&&age<p.e){g=p.g;break;}}a*=g;}
const life=e.decay*6,fw=400;if(age>life-fw){const k=Math.max(0,(life-age)/fw);a*=k*k;}
return{e,a};}).sort((u,v)=>v.a-u.a).slice(0,4);
bolts.fill(0);
live.forEach((s,i)=>{bolts[i*4]=s.e.x;bolts[i*4+1]=1-s.e.y;bolts[i*4+2]=s.a;bolts[i*4+3]=s.e.seed;});
frames++;
if(!paused&&!glFallback)draw(now);
if(timerExt&&pendQ){const av=timerExt.getQueryObjectEXT(pendQ,timerExt.QUERY_RESULT_AVAILABLE_EXT);const dis=gl.getParameter(timerExt.GPU_DISJOINT_EXT);
if(av&&!dis)gpuMs=timerExt.getQueryObjectEXT(pendQ,timerExt.QUERY_RESULT_EXT)/1e6;
if(av||dis){timerExt.deleteQueryEXT(pendQ);pendQ=null;}}
}
function covered(){
if(document.getElementById("cc-session")||document.getElementById("cc-black")||document.getElementById("cc-harderr"))return true;
const c=document.getElementById("crash");return !!(c&&!c.hidden);}
function update(){
applyCanvasVis();
if(covered()){if(raf){cancelAnimationFrame(raf);raf=0;}saveCfg();
if(!gl.isContextLost()){loseExt=loseExt||gl.getExtension("WEBGL_lose_context");if(loseExt)loseExt.loseContext();}
return;}
if(gl.isContextLost()&&!glFallback){if(loseExt)loseExt.restoreContext();return;}
if(!document.hidden&&focused){if(!raf){lastRender=performance.now();ema=nativeMs;nextAt=Math.max(nextAt,performance.now()+600);if(!savedBoot)startProbe();raf=requestAnimationFrame(frame);}}
else if(raf){cancelAnimationFrame(raf);raf=0;saveCfg();}}
addEventListener("focus",()=>{focused=true;update();},{passive:true});
addEventListener("blur",()=>{focused=false;update();},{passive:true});
document.addEventListener("visibilitychange",update);
const mo=new MutationObserver(update);
mo.observe(document.body,{childList:true});
const cr=document.getElementById("crash");if(cr)mo.observe(cr,{attributes:true,attributeFilter:["hidden"]});
window.__ccScene={
get fps(){return renderFps},get drawMs(){return drawMs},get gpuMs(){return gpuMs},get quality(){return quality},
get tier(){return LOW?"low":"high"},get bloom(){return bloomGain},get flow(){return flowSpeed},
get fpsCap(){return fpsCap},get paused(){return paused},get hz(){return nativeHz},get probing(){return probing},
get render(){return !glFallback},set render(v){if(v)tryRestore();else enterFallback();},
get state(){return document.hidden?"hidden":!focused?"blur":covered()?"covered":glFallback?"geo":!ready?"test":paused?"paused":probing?"probe":"run"},
set quality(v){quality=Math.min(QMAX,Math.max(QMIN,v));auto=false;resize();queueSave();},
set bloom(v){bloomGain=v;queueSave();},set flow(v){flowSpeed=v;queueSave();},
set fpsCap(v){fpsCap=Math.min(240,Math.max(0,v));queueSave();},
set pause(v){paused=!!v;},get auto(){return auto},set auto(v){auto=!!v;queueSave();},
probe(){startProbe();},strike(){spawn(performance.now());},
clear(){try{document.cookie=CK+"=;max-age=0;path=/";}catch(_){}}};
if(savedBoot){nativeHz=(cfg&&cfg.hz)||60;nativeMs=1000/nativeHz;ready=!startFallback;lastProbeAt=performance.now();}
if(startFallback)enterFallback();
update();
}catch(e){const cv=document.getElementById("fx");if(cv)cv.remove();}
}
