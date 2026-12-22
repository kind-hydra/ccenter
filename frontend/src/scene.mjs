// Ambient storm-fluid parallax. Autonomous lightning blooms; overscanned so edges never show.
export function initScene(){
try{
const bg=document.querySelector(".bg"); const cv=document.getElementById("fx");
if(!bg||!cv) return;
const reduce=matchMedia("(prefers-reduced-motion: reduce)").matches;
const gl=cv.getContext("webgl",{antialias:false,alpha:false,depth:false,stencil:false,powerPreference:"low-power"});
if(!gl){ cv.remove(); return; }
const VS="attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}";
const FS=`precision highp float;
uniform vec2 uRes;uniform float uT;uniform vec2 uP;uniform vec4 uBolt[4];
float hash(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
float a=hash(i),b=hash(i+vec2(1,0)),c=hash(i+vec2(0,1)),d=hash(i+vec2(1,1));
return mix(mix(a,b,f.x),mix(c,d,f.x),f.y);}
float fbm(vec2 p){float v=0.,a=.5;mat2 m=mat2(1.6,1.2,-1.2,1.6);
for(int i=0;i<4;i++){v+=a*noise(p);p=m*p;a*=.5;}return v;}
vec3 pal(float t){return vec3(.03,.05,.09)+vec3(.20,.34,.55)*cos(6.28318*(vec3(.9,.85,.8)*t+vec3(.52,.60,.74)));}
void main(){
vec2 frag=gl_FragCoord.xy;
vec2 sp=(frag-.5*uRes)/uRes.y;           // unwarped screen coord (vignette/CA)
vec2 p=sp*.82 + (uP-.5)*.02;             // zoomed + tiny parallax; overscan hides warp bleed
float t=uT*.05;
vec2 q=vec2(fbm(p+t*vec2(.3,.12)),fbm(p+vec2(5.2,1.3)-t*vec2(.2,.26)));
vec2 r=vec2(fbm(p+2.4*q+vec2(1.7,9.2)+t*vec2(.35,.15)),fbm(p+2.4*q+vec2(8.3,2.8)-t*vec2(.26,.3)));
float f=fbm(p+2.2*r);
float ca=.010*length(sp);
vec3 col=vec3(pal(f+ca).r,pal(f).g,pal(f-ca).b);
col*=.28+.72*smoothstep(.25,.85,f);
col+=vec3(.06,.11,.22)*pow(clamp(f,0.,1.),3.);
// deep sheet-lightning: light scattered *through* the cloud field, never a visible bolt
for(int i=0;i<4;i++){
vec4 b=uBolt[i]; if(b.z<=0.001) continue;
vec2 bp=(b.xy-.5)*vec2(uRes.x/uRes.y,1.);
vec2 d=p-bp; float fall=exp(-dot(d,d)*3.2);
float scatter=.25+.75*smoothstep(.2,.9,fbm(p*1.6+b.w));
float L=b.z*fall*scatter;
float core=exp(-dot(d,d)*22.);
col+=L*vec3(.42,.58,1.0)*1.0;
col+=b.z*fall*fall*vec3(.7,.8,1.)*.65;
col+=b.z*core*vec3(1.4,1.5,1.6)*1.9;
}
col*=.92+.08*sin(uT*.3);                 // storm breathing
col*=smoothstep(1.5,.35,length(sp));     // vignette on unwarped coord
col+=hash(frag+fract(uT)*100.)*.035-.0175;
col=col/(1.+col*.30);
gl_FragColor=vec4(max(col,0.),1.);}`;
const sh=(t,s)=>{const o=gl.createShader(t);gl.shaderSource(o,s);gl.compileShader(o);
if(!gl.getShaderParameter(o,gl.COMPILE_STATUS))throw new Error(gl.getShaderInfoLog(o));return o;};
const pr=gl.createProgram();gl.attachShader(pr,sh(gl.VERTEX_SHADER,VS));gl.attachShader(pr,sh(gl.FRAGMENT_SHADER,FS));
gl.linkProgram(pr);if(!gl.getProgramParameter(pr,gl.LINK_STATUS))throw new Error(gl.getProgramInfoLog(pr));
gl.useProgram(pr);
const b=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,b);
gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),gl.STATIC_DRAW);
const loc=gl.getAttribLocation(pr,"p");gl.enableVertexAttribArray(loc);gl.vertexAttribPointer(loc,2,gl.FLOAT,false,0,0);
const U=n=>gl.getUniformLocation(pr,n);
const uRes=U("uRes"),uT=U("uT"),uP=U("uP"),uB=U("uBolt");
const bolts=new Float32Array(16);
let events=[],nextAt=performance.now()+1800;
let tx=.5,ty=.42,px=.5,py=.42,vx=0,vy=0,lastMove=0,quality=.7,ema=16,frames=0,raf=0,last=performance.now();
function resize(){const w=bg.clientWidth,h=bg.clientHeight,dpr=Math.min(devicePixelRatio||1,1.5);
cv.width=Math.max(2,Math.floor(w*dpr*quality));cv.height=Math.max(2,Math.floor(h*dpr*quality));
gl.viewport(0,0,cv.width,cv.height);}
resize(); addEventListener("resize",resize,{passive:true});
addEventListener("pointermove",e=>{tx=e.clientX/innerWidth;ty=e.clientY/innerHeight;lastMove=performance.now();},{passive:true});
addEventListener("deviceorientation",e=>{if(e.gamma==null)return;
tx=Math.min(1,Math.max(0,.5+e.gamma/60));ty=Math.min(1,Math.max(0,.42+(e.beta-45)/90));lastMove=performance.now();},{passive:true});
function spawn(now){
const n=1+(Math.random()<.12?1:0);
for(let i=0;i<n;i++){
const fl=[]; let ft=20+Math.random()*50; const total=520+Math.random()*520;
while(ft<total){ const dur=18+Math.random()*90; const r=Math.random();
const g=r<.15?.3+Math.random()*.15:r<.45?.55+Math.random()*.2:r<.8?.95+Math.random()*.1:1.1+Math.random()*.25;
fl.push({s:ft,e:ft+dur,g}); ft+=dur; }
events.push({x:.12+Math.random()*.76,y:.15+Math.random()*.7,t:now+i*(240+Math.random()*420),
amp:.45+Math.random()*.7,decay:380+Math.random()*420,seed:Math.random()*10,fl,
re:Math.random()<.4?now+260+Math.random()*420:0});
}}
function frame(now){
raf=requestAnimationFrame(frame);
const dt=Math.min(50,now-last);last=now;ema=ema*.9+dt*.1;
if(++frames%60===0){ if(ema>26&&quality>.5){quality=.5;resize();} else if(ema<14&&quality<.7){quality=.7;resize();} }
if(now>=nextAt){if(events.length<2)spawn(now);nextAt=now+2600+Math.random()*6000;}
// idle drift so the scene lives without a cursor
if(now-lastMove>4000){tx=.5+.28*Math.sin(now*.00013);ty=.42+.2*Math.cos(now*.0001);}
px+=(tx-px)*.05; py+=(ty-py)*.05;
bg.style.setProperty("--mx",((px-.5)*2).toFixed(3));
bg.style.setProperty("--my",((py-.5)*2).toFixed(3));
bg.style.transform=`perspective(900px) rotateX(${((py-.5)*-1.6).toFixed(2)}deg) rotateY(${((px-.5)*1.6).toFixed(2)}deg)`;
// pack the 4 strongest live flashes
events=events.filter(e=>now-e.t<e.decay*6);
const live=events.map(e=>{
const age=now-e.t; let a=age<0?0:e.amp*Math.exp(-age/e.decay);
if(e.re&&now>e.re)a+=e.amp*.6*Math.exp(-(now-e.re)/(e.decay*.7));
if(age>=0&&e.fl){let g=1;for(const p of e.fl){if(age>=p.s&&age<p.e){g=p.g;break;}}a*=g;}
const life=e.decay*6,fw=400;if(age>life-fw){const k=Math.max(0,(life-age)/fw);a*=k*k;}
return {e,a};}).sort((u,v)=>v.a-u.a).slice(0,4);
bolts.fill(0);
live.forEach((s,i)=>{bolts[i*4]=s.e.x;bolts[i*4+1]=1-s.e.y;bolts[i*4+2]=s.a;bolts[i*4+3]=s.e.seed;});
gl.uniform2f(uRes,cv.width,cv.height);gl.uniform1f(uT,now*.001);
gl.uniform2f(uP,px,py);gl.uniform4fv(uB,bolts);
gl.drawArrays(gl.TRIANGLES,0,3);
}
if(reduce){ gl.uniform2f(uRes,cv.width,cv.height);gl.uniform1f(uT,0);gl.uniform2f(uP,.5,.42);
gl.uniform4fv(uB,bolts);gl.drawArrays(gl.TRIANGLES,0,3); return; }
document.addEventListener("visibilitychange",()=>{ if(document.hidden){cancelAnimationFrame(raf);raf=0;}
else if(!raf){last=performance.now();raf=requestAnimationFrame(frame);} });
raf=requestAnimationFrame(frame);
}catch(e){ const cv=document.getElementById("fx"); if(cv)cv.remove(); }
}
