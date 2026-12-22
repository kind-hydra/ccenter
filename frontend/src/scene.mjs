// Ambient domain-warped fluid + pointer ink + post FX. Pure decoration.
export function initScene(){
try{
const bg=document.querySelector(".bg"); const cv=document.getElementById("fx");
if(!bg||!cv) return;
const reduce=matchMedia("(prefers-reduced-motion: reduce)").matches;
const gl=cv.getContext("webgl",{antialias:false,alpha:false,depth:false,stencil:false,powerPreference:"low-power"});
if(!gl){ cv.remove(); return; }
const VS="attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}";
const FS=`precision highp float;
uniform vec2 uRes;uniform float uT;uniform vec2 uP;uniform vec2 uV;uniform vec3 uTrail[12];
float hash(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
float a=hash(i),b=hash(i+vec2(1,0)),c=hash(i+vec2(0,1)),d=hash(i+vec2(1,1));
return mix(mix(a,b,f.x),mix(c,d,f.x),f.y);}
float fbm(vec2 p){float v=0.,a=.5;mat2 m=mat2(1.6,1.2,-1.2,1.6);
for(int i=0;i<4;i++){v+=a*noise(p);p=m*p;a*=.5;}return v;}
vec3 pal(float t){return vec3(.04,.06,.11)+vec3(.22,.38,.58)*cos(6.28318*(vec3(.9,.85,.8)*t+vec3(.52,.60,.74)));}
void main(){
vec2 frag=gl_FragCoord.xy;vec2 p=(frag-.5*uRes)/uRes.y;
vec2 mp=(uP-.5)*vec2(uRes.x/uRes.y,1.);
vec2 d=p-mp;float fall=exp(-dot(d,d)*5.);
p+=vec2(-d.y,d.x)*fall*(.35+2.5*length(uV))*.35;
float t=uT*.05;
vec2 q=vec2(fbm(p+t*vec2(.3,.12)),fbm(p+vec2(5.2,1.3)-t*vec2(.2,.26)));
vec2 r=vec2(fbm(p+2.*q+vec2(1.7,9.2)+t*vec2(.35,.15)),fbm(p+2.*q+vec2(8.3,2.8)-t*vec2(.26,.3)));
float f=fbm(p+2.2*r);
float ink=0.;
for(int i=0;i<12;i++){vec3 tp=uTrail[i];vec2 td=p-(tp.xy-.5)*vec2(uRes.x/uRes.y,1.);ink+=tp.z*exp(-dot(td,td)*16.);}
f+=ink*.30;
float ca=.010*length(p)+ink*.004;
vec3 col=vec3(pal(f+ca).r,pal(f).g,pal(f-ca).b);
col*=.30+.70*smoothstep(.25,.85,f);
col+=ink*vec3(.25,.45,.85);
col+=vec3(.08,.14,.26)*pow(clamp(f,0.,1.),3.);
col*=smoothstep(1.35,.30,length(p));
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
const uRes=U("uRes"),uT=U("uT"),uP=U("uP"),uV=U("uV"),uTr=U("uTrail");
const trail=new Float32Array(36); let ti=0;
let tx=.5,ty=.42,px=.5,py=.42,vx=0,vy=0,quality=.7,ema=16,frames=0,raf=0,last=performance.now();
function resize(){const w=bg.clientWidth,h=bg.clientHeight,dpr=Math.min(devicePixelRatio||1,1.5);
cv.width=Math.max(2,Math.floor(w*dpr*quality));cv.height=Math.max(2,Math.floor(h*dpr*quality));
gl.viewport(0,0,cv.width,cv.height);}
resize(); addEventListener("resize",resize,{passive:true});
function pushTrail(x,y){trail[ti*3]=x;trail[ti*3+1]=y;trail[ti*3+2]=1;ti=(ti+1)%12;}
addEventListener("pointermove",e=>{const w=innerWidth,h=innerHeight;
const nx=e.clientX/w,ny=e.clientY/h;
if(Math.hypot(nx-tx,ny-ty)>.01)pushTrail(nx,ny);
tx=nx;ty=ny;},{passive:true});
addEventListener("deviceorientation",e=>{if(e.gamma==null)return;
tx=Math.min(1,Math.max(0,.5+e.gamma/60));ty=Math.min(1,Math.max(0,.42+ (e.beta-45)/90));},{passive:true});
function frame(now){
raf=requestAnimationFrame(frame);
const dt=Math.min(50,now-last);last=now;ema=ema*.9+dt*.1;
if(++frames%60===0){ if(ema>26&&quality>.5){quality=.5;resize();} else if(ema<14&&quality<.7){quality=.7;resize();} }
vx+=(tx-px)*.08;vx*=.86;px+=vx; vy+=(ty-py)*.08;vy*=.86;py+=vy;
for(let i=0;i<12;i++)trail[i*3+2]*=.94;
bg.style.setProperty("--mx",((px-.5)*2).toFixed(3));
bg.style.setProperty("--my",((py-.5)*2).toFixed(3));
bg.style.transform=`perspective(900px) rotateX(${((py-.5)*-2).toFixed(2)}deg) rotateY(${((px-.5)*2).toFixed(2)}deg)`;
gl.uniform2f(uRes,cv.width,cv.height);gl.uniform1f(uT,now*.001);
gl.uniform2f(uP,px,py);gl.uniform2f(uV,vx,vy);gl.uniform3fv(uTr,trail);
gl.drawArrays(gl.TRIANGLES,0,3);
}
if(reduce){ gl.uniform2f(uRes,cv.width,cv.height);gl.uniform1f(uT,0);gl.uniform2f(uP,.5,.42);
gl.uniform2f(uV,0,0);gl.uniform3fv(uTr,trail);gl.drawArrays(gl.TRIANGLES,0,3); return; }
document.addEventListener("visibilitychange",()=>{ if(document.hidden){cancelAnimationFrame(raf);raf=0;}
else if(!raf){last=performance.now();raf=requestAnimationFrame(frame);} });
raf=requestAnimationFrame(frame);
}catch(e){ const cv=document.getElementById("fx"); if(cv)cv.remove(); }
}
