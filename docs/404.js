function le(){try{let pe=function(){try{let e=document.cookie.match(/(?:^|; )cc_scene=([^;]*)/);return e?JSON.parse(decodeURIComponent(e[1])):null}catch{return null}},Q=function(){try{let e={q:f,fps:M,bloom:_,flow:w};document.cookie=H+"="+encodeURIComponent(JSON.stringify(e))+";max-age=31536000;path=/;SameSite=Lax"+(location.protocol==="https:"?";Secure":"")}catch{}},b=function(){let e=performance.now();e-Y>800&&(Y=e,Q())},A=function(){let e=d.clientWidth,i=d.clientHeight,o=Math.min(devicePixelRatio||1,ue);r.width=Math.max(2,Math.floor(e*o*f)),r.height=Math.max(2,Math.floor(i*o*f)),n.viewport(0,0,r.width,r.height)},K=function(){let e=(a,m)=>{let s=n.createShader(a);if(n.shaderSource(s,m),n.compileShader(s),!n.getShaderParameter(s,n.COMPILE_STATUS))throw new Error(n.getShaderInfoLog(s));return s};if(p=n.createProgram(),n.attachShader(p,e(n.VERTEX_SHADER,ve)),n.attachShader(p,e(n.FRAGMENT_SHADER,ge)),n.linkProgram(p),!n.getProgramParameter(p,n.LINK_STATUS))throw new Error(n.getProgramInfoLog(p));n.useProgram(p);let i=n.createBuffer();n.bindBuffer(n.ARRAY_BUFFER,i),n.bufferData(n.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),n.STATIC_DRAW);let o=n.getAttribLocation(p,"p");n.enableVertexAttribArray(o),n.vertexAttribPointer(o,2,n.FLOAT,!1,0,0);let t=a=>n.getUniformLocation(p,a);j=t("uRes"),V=t("uT"),$=t("uP"),J=t("uBolt"),c=n.getExtension("EXT_disjoint_timer_query"),A()},ae=function(e){for(let o=0;o<16;o++)Z[o]=x[o]*(o%4===2?_:1);n.uniform2f(j,r.width,r.height),n.uniform1f(V,(e-N)*.001*w),n.uniform2f($,L,R),n.uniform4fv(J,Z),c&&!u&&(u=c.createQueryEXT(),c.beginQueryEXT(c.TIME_ELAPSED_EXT,u));let i=performance.now();n.drawArrays(n.TRIANGLES,0,3),W=performance.now()-i,c&&u&&c.endQueryEXT(c.TIME_ELAPSED_EXT)},oe=function(e,i){O=Math.min(1,Math.max(0,.5+e/60)),B=Math.min(1,Math.max(0,.42+(i-45)/90)),k=performance.now()},re=function(e){let i=1+(Math.random()<.12?1:0);for(let o=0;o<i;o++){let t=[],a=20+Math.random()*50,m=520+Math.random()*520;for(;a<m;){let s=18+Math.random()*90,g=Math.random(),y=g<.15?.3+Math.random()*.15:g<.45?.55+Math.random()*.2:g<.8?.95+Math.random()*.1:1.1+Math.random()*.25;t.push({s:a,e:a+s,g:y}),a+=s}S.push({x:.12+Math.random()*.76,y:.15+Math.random()*.7,t:e+o*(240+Math.random()*420),amp:.45+Math.random()*.7,decay:380+Math.random()*420,seed:Math.random()*10,fl:t,re:Math.random()<.4?e+260+Math.random()*420:0})}},ce=function(e){if(l=requestAnimationFrame(ce),M>0){let t=1e3/M;if(e-X<t-1)return}let i=Math.min(100,e-X);if(X=e,I=I*.9+i*.1,z=1e3/I,e-te>1200&&(te=e,I>20&&f>P?(f=Math.max(P,f-.08),A(),b()):I<15&&f<C&&(f=Math.min(C,f+.05),A(),b())),e>=q&&(S.length<2&&re(e),q=e+2600+Math.random()*6e3),e-k>4e3&&(O=.5+.28*Math.sin(e*13e-5),B=.42+.2*Math.cos(e*1e-4)),L+=(O-L)*.05,R+=(B-R)*.05,!v||(ee&1)===0){d.style.setProperty("--mx",((L-.5)*2).toFixed(3)),d.style.setProperty("--my",((R-.5)*2).toFixed(3));let t=v?1:1.6;d.style.transform=`perspective(900px) rotateX(${((R-.5)*-t).toFixed(2)}deg) rotateY(${((L-.5)*t).toFixed(2)}deg)`}S=S.filter(t=>e-t.t<t.decay*6);let o=S.map(t=>{let a=e-t.t,m=a<0?0:t.amp*Math.exp(-a/t.decay);if(t.re&&e>t.re&&(m+=t.amp*.6*Math.exp(-(e-t.re)/(t.decay*.7))),a>=0&&t.fl){let y=1;for(let G of t.fl)if(a>=G.s&&a<G.e){y=G.g;break}m*=y}let s=t.decay*6,g=400;if(a>s-g){let y=Math.max(0,(s-a)/g);m*=y*y}return{e:t,a:m}}).sort((t,a)=>a.a-t.a).slice(0,4);if(x.fill(0),o.forEach((t,a)=>{x[a*4]=t.e.x,x[a*4+1]=1-t.e.y,x[a*4+2]=t.a,x[a*4+3]=t.e.seed}),ee++,F||ae(e),c&&u){let t=c.getQueryObjectEXT(u,c.QUERY_RESULT_AVAILABLE_EXT),a=n.getParameter(c.GPU_DISJOINT_EXT);t&&!a&&(D=c.getQueryObjectEXT(u,c.QUERY_RESULT_EXT)/1e6),(t||a)&&(c.deleteQueryEXT(u),u=null)}},ie=function(){if(document.getElementById("cc-session")||document.getElementById("cc-black")||document.getElementById("cc-harderr"))return!0;let e=document.getElementById("crash");return!!(e&&!e.hidden)},T=function(){let e=ie();if(r.style.visibility=e?"hidden":"",e){l&&(cancelAnimationFrame(l),l=0),Q(),n.isContextLost()||(E=E||n.getExtension("WEBGL_lose_context"),E&&E.loseContext());return}if(n.isContextLost()){E&&E.restoreContext();return}!document.hidden&&U?l||(X=performance.now(),q=Math.max(q,performance.now()+600),l=requestAnimationFrame(ce)):l&&(cancelAnimationFrame(l),l=0,Q())},d=document.querySelector(".bg"),r=document.getElementById("fx");if(!d||!r||r.dataset.live==="1")return;r.dataset.live="1";let me=matchMedia("(prefers-reduced-motion: reduce)").matches,v=matchMedia("(pointer: coarse)").matches||navigator.maxTouchPoints>0||(navigator.deviceMemory||8)<=4||(navigator.hardwareConcurrency||8)<=4||!!(navigator.connection&&navigator.connection.saveData),ue=v?1:1.5,P=.3,C=1,f=v?.5:.7,M=0,_=1,w=1,F=!1,W=0,z=0,D=null,u=null,c=null,he=v?3:4,H="cc_scene",Y=0,h=pe();h&&(typeof h.q=="number"&&(f=Math.min(C,Math.max(P,h.q))),typeof h.fps=="number"&&(M=h.fps),typeof h.bloom=="number"&&(_=h.bloom),typeof h.flow=="number"&&(w=h.flow));let n=r.getContext("webgl",{antialias:!1,alpha:!1,depth:!1,stencil:!1,powerPreference:"low-power"});if(!n){r.remove();return}let ve="attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}",ge=`
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
#define OCT ${he}
${v?"#define LOW 1":""}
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
gl_FragColor=vec4(max(col,0.),1.);}`,p,j,V,$,J;K();let N=performance.now(),x=new Float32Array(16),Z=new Float32Array(16),S=[],q=N+1800,O=.5,B=.42,L=.5,R=.42,k=0,I=16,ee=0,l=0,X=0,te=0,ne=0;if(me){ae(N);return}if(addEventListener("resize",()=>{clearTimeout(ne),ne=setTimeout(A,150)},{passive:!0}),addEventListener("pointermove",e=>{O=e.clientX/innerWidth,B=e.clientY/innerHeight,k=performance.now()},{passive:!0}),"RelativeOrientationSensor"in window)try{let e=new RelativeOrientationSensor({frequency:15});e.addEventListener("reading",()=>{let i=e.quaternion;if(!i)return;let[o,t,a,m]=i,s=Math.atan2(2*(m*o+t*a),1-2*(o*o+t*t))*57.2958,g=Math.asin(Math.max(-1,Math.min(1,2*(m*t-a*o))))*57.2958;oe(g,s)}),e.addEventListener("error",()=>{}),e.start()}catch{}else v&&"DeviceOrientationEvent"in window&&addEventListener("deviceorientation",e=>{e.gamma!=null&&oe(e.gamma,e.beta)},{passive:!0});r.addEventListener("webglcontextlost",e=>{e.preventDefault(),l&&(cancelAnimationFrame(l),l=0),u=null,D=null},{passive:!1}),r.addEventListener("webglcontextrestored",()=>{try{K(),T()}catch{r.remove()}});let U=document.hasFocus(),E=null;addEventListener("focus",()=>{U=!0,T()},{passive:!0}),addEventListener("blur",()=>{U=!1,T()},{passive:!0}),document.addEventListener("visibilitychange",T);let se=new MutationObserver(T);se.observe(document.body,{childList:!0});let fe=document.getElementById("crash");fe&&se.observe(fe,{attributes:!0,attributeFilter:["hidden"]}),window.__ccScene={get fps(){return z},get drawMs(){return W},get gpuMs(){return D},get quality(){return f},get tier(){return v?"low":"high"},get bloom(){return _},get flow(){return w},get fpsCap(){return M},get paused(){return F},get state(){return document.hidden?"hidden":U?ie()?"covered":F?"paused":"run":"blur"},set quality(e){f=Math.min(C,Math.max(P,e)),A(),b()},set bloom(e){_=e,b()},set flow(e){w=e,b()},set fpsCap(e){M=Math.min(120,Math.max(0,e)),b()},set pause(e){F=!!e},strike(){re(performance.now())},clear(){try{document.cookie=H+"=;max-age=0;path=/"}catch{}}},T()}catch{let r=document.getElementById("fx");r&&r.remove()}}var de=document.getElementById("req");if(de){let d=location.pathname;try{d=decodeURIComponent(d)}catch{}de.textContent='"'+d+'"'}le();
