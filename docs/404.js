function ue(){try{let ye=function(){try{let e=document.cookie.match(/(?:^|; )cc_scene=([^;]*)/);return e?JSON.parse(decodeURIComponent(e[1])):null}catch{return null}},k=function(){try{let e={q:f,fps:x,bloom:L,flow:w,auto:_?1:0};document.cookie=V+"="+encodeURIComponent(JSON.stringify(e))+";max-age=31536000;path=/;SameSite=Lax"+(location.protocol==="https:"?";Secure":"")}catch{}},M=function(){let e=performance.now();e-$>800&&($=e,k())},R=function(){let e=d.clientWidth,i=d.clientHeight,o=Math.min(devicePixelRatio||1,ve);r.width=Math.max(2,Math.floor(e*o*f)),r.height=Math.max(2,Math.floor(i*o*f)),a.viewport(0,0,r.width,r.height)},te=function(){let e=(n,u)=>{let s=a.createShader(n);if(a.shaderSource(s,u),a.compileShader(s),!a.getShaderParameter(s,a.COMPILE_STATUS))throw new Error(a.getShaderInfoLog(s));return s};if(p=a.createProgram(),a.attachShader(p,e(a.VERTEX_SHADER,Me)),a.attachShader(p,e(a.FRAGMENT_SHADER,be)),a.linkProgram(p),!a.getProgramParameter(p,a.LINK_STATUS))throw new Error(a.getProgramInfoLog(p));a.useProgram(p);let i=a.createBuffer();a.bindBuffer(a.ARRAY_BUFFER,i),a.bufferData(a.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),a.STATIC_DRAW);let o=a.getAttribLocation(p,"p");a.enableVertexAttribArray(o),a.vertexAttribPointer(o,2,a.FLOAT,!1,0,0);let t=n=>a.getUniformLocation(p,n);J=t("uRes"),K=t("uT"),Z=t("uP"),ee=t("uBolt"),c=a.getExtension("EXT_disjoint_timer_query"),R()},ie=function(e){for(let o=0;o<16;o++)ae[o]=E[o]*(o%4===2?L:1);a.uniform2f(J,r.width,r.height),a.uniform1f(K,(e-G)*.001*w),a.uniform2f(Z,P,C),a.uniform4fv(ee,ae),c&&!h&&(h=c.createQueryEXT(),c.beginQueryEXT(c.TIME_ELAPSED_EXT,h));let i=performance.now();a.drawArrays(a.TRIANGLES,0,3),Y=performance.now()-i,c&&h&&c.endQueryEXT(c.TIME_ELAPSED_EXT)},ce=function(e,i){X=Math.min(1,Math.max(0,.5+e/60)),U=Math.min(1,Math.max(0,.42+(i-45)/90)),W=performance.now()},se=function(e){let i=1+(Math.random()<.12?1:0);for(let o=0;o<i;o++){let t=[],n=20+Math.random()*50,u=520+Math.random()*520;for(;n<u;){let s=18+Math.random()*90,y=Math.random(),b=y<.15?.3+Math.random()*.15:y<.45?.55+Math.random()*.2:y<.8?.95+Math.random()*.1:1.1+Math.random()*.25;t.push({s:n,e:n+s,g:b}),n+=s}I.push({x:.12+Math.random()*.76,y:.15+Math.random()*.7,t:e+o*(240+Math.random()*420),amp:.45+Math.random()*.7,decay:380+Math.random()*420,seed:Math.random()*10,fl:t,re:Math.random()<.4?e+260+Math.random()*420:0})}},fe=function(e){if(l=requestAnimationFrame(fe),x>0){let t=1e3/x;if(e-D<t-1)return}let i=Math.min(100,e-D);if(D=e,T=T*.9+i*.1,j=1e3/T,i<v?v=i:v=Math.min(34,v+.003),v<4&&(v=4),_&&e-z>1200&&(T>v*1.35&&f>F?(f=Math.max(F,f-.08),R(),M(),z=e,ne=e+4e3):T<v*1.12&&f<q&&e>ne&&(f=Math.min(q,f+.05),R(),M(),z=e)),e>=B&&(I.length<2&&se(e),B=e+2600+Math.random()*6e3),e-W>4e3&&(X=.5+.28*Math.sin(e*13e-5),U=.42+.2*Math.cos(e*1e-4)),P+=(X-P)*.05,C+=(U-C)*.05,!g||(oe&1)===0){d.style.setProperty("--mx",((P-.5)*2).toFixed(3)),d.style.setProperty("--my",((C-.5)*2).toFixed(3));let t=g?1:1.6;d.style.transform=`perspective(900px) rotateX(${((C-.5)*-t).toFixed(2)}deg) rotateY(${((P-.5)*t).toFixed(2)}deg)`}I=I.filter(t=>e-t.t<t.decay*6);let o=I.map(t=>{let n=e-t.t,u=n<0?0:t.amp*Math.exp(-n/t.decay);if(t.re&&e>t.re&&(u+=t.amp*.6*Math.exp(-(e-t.re)/(t.decay*.7))),n>=0&&t.fl){let b=1;for(let H of t.fl)if(n>=H.s&&n<H.e){b=H.g;break}u*=b}let s=t.decay*6,y=400;if(n>s-y){let b=Math.max(0,(s-n)/y);u*=b*b}return{e:t,a:u}}).sort((t,n)=>n.a-t.a).slice(0,4);if(E.fill(0),o.forEach((t,n)=>{E[n*4]=t.e.x,E[n*4+1]=1-t.e.y,E[n*4+2]=t.a,E[n*4+3]=t.e.seed}),oe++,O||ie(e),c&&h){let t=c.getQueryObjectEXT(h,c.QUERY_RESULT_AVAILABLE_EXT),n=a.getParameter(c.GPU_DISJOINT_EXT);t&&!n&&(N=c.getQueryObjectEXT(h,c.QUERY_RESULT_EXT)/1e6),(t||n)&&(c.deleteQueryEXT(h),h=null)}},le=function(){if(document.getElementById("cc-session")||document.getElementById("cc-black")||document.getElementById("cc-harderr"))return!0;let e=document.getElementById("crash");return!!(e&&!e.hidden)},S=function(){let e=le();if(r.style.visibility=e?"hidden":"",e){l&&(cancelAnimationFrame(l),l=0),k(),a.isContextLost()||(A=A||a.getExtension("WEBGL_lose_context"),A&&A.loseContext());return}if(a.isContextLost()){A&&A.restoreContext();return}!document.hidden&&Q?l||(D=performance.now(),T=v,B=Math.max(B,performance.now()+600),l=requestAnimationFrame(fe)):l&&(cancelAnimationFrame(l),l=0,k())},d=document.querySelector(".bg"),r=document.getElementById("fx");if(!d||!r||r.dataset.live==="1")return;r.dataset.live="1";let pe=matchMedia("(prefers-reduced-motion: reduce)").matches,g=matchMedia("(pointer: coarse)").matches||navigator.maxTouchPoints>0||(navigator.deviceMemory||8)<=4||(navigator.hardwareConcurrency||8)<=4||!!(navigator.connection&&navigator.connection.saveData),ve=g?1:1.5,F=.3,q=1,f=g?.5:.7,x=0,L=1,w=1,O=!1,Y=0,j=0,N=null,h=null,c=null,ge=g?3:4,V="cc_scene",$=0,m=ye();m&&(typeof m.q=="number"&&(f=Math.min(q,Math.max(F,m.q))),typeof m.fps=="number"&&(x=m.fps),typeof m.bloom=="number"&&(L=m.bloom),typeof m.flow=="number"&&(w=m.flow),typeof m.auto=="number"&&(_=m.auto!==0));let a=r.getContext("webgl",{antialias:!1,alpha:!1,depth:!1,stencil:!1,powerPreference:"low-power"});if(!a){r.remove();return}let Me="attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}",be=`
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
#define OCT ${ge}
${g?"#define LOW 1":""}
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
gl_FragColor=vec4(max(col,0.),1.);}`,p,J,K,Z,ee;te();let G=performance.now(),E=new Float32Array(16),ae=new Float32Array(16),I=[],B=G+1800,X=.5,U=.42,P=.5,C=.42,W=0,T=16.7,v=16.7,ne=0,_=!0,oe=0,l=0,D=0,z=0,re=0;if(pe){ie(G);return}if(addEventListener("resize",()=>{clearTimeout(re),re=setTimeout(R,150)},{passive:!0}),addEventListener("pointermove",e=>{X=e.clientX/innerWidth,U=e.clientY/innerHeight,W=performance.now()},{passive:!0}),"RelativeOrientationSensor"in window)try{let e=new RelativeOrientationSensor({frequency:15});e.addEventListener("reading",()=>{let i=e.quaternion;if(!i)return;let[o,t,n,u]=i,s=Math.atan2(2*(u*o+t*n),1-2*(o*o+t*t))*57.2958,y=Math.asin(Math.max(-1,Math.min(1,2*(u*t-n*o))))*57.2958;ce(y,s)}),e.addEventListener("error",()=>{}),e.start()}catch{}else g&&"DeviceOrientationEvent"in window&&addEventListener("deviceorientation",e=>{e.gamma!=null&&ce(e.gamma,e.beta)},{passive:!0});r.addEventListener("webglcontextlost",e=>{e.preventDefault(),l&&(cancelAnimationFrame(l),l=0),h=null,N=null},{passive:!1}),r.addEventListener("webglcontextrestored",()=>{try{te(),S()}catch{r.remove()}});let Q=document.hasFocus(),A=null;addEventListener("focus",()=>{Q=!0,S()},{passive:!0}),addEventListener("blur",()=>{Q=!1,S()},{passive:!0}),document.addEventListener("visibilitychange",S);let de=new MutationObserver(S);de.observe(document.body,{childList:!0});let me=document.getElementById("crash");me&&de.observe(me,{attributes:!0,attributeFilter:["hidden"]}),window.__ccScene={get fps(){return j},get drawMs(){return Y},get gpuMs(){return N},get quality(){return f},get tier(){return g?"low":"high"},get bloom(){return L},get flow(){return w},get fpsCap(){return x},get paused(){return O},get state(){return document.hidden?"hidden":Q?le()?"covered":O?"paused":"run":"blur"},set quality(e){f=Math.min(q,Math.max(F,e)),_=!1,R(),M()},set bloom(e){L=e,M()},set flow(e){w=e,M()},set fpsCap(e){x=Math.min(120,Math.max(0,e)),M()},set pause(e){O=!!e},get auto(){return _},set auto(e){_=!!e,M()},strike(){se(performance.now())},clear(){try{document.cookie=V+"=;max-age=0;path=/"}catch{}}},S()}catch{let r=document.getElementById("fx");r&&r.remove()}}var he=document.getElementById("req");if(he){let d=location.pathname;try{d=decodeURIComponent(d)}catch{}he.textContent='"'+d+'"'}ue();
