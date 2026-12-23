function oe(){try{let se=function(){try{let e=document.cookie.match(/(?:^|; )cc_scene=([^;]*)/);return e?JSON.parse(decodeURIComponent(e[1])):null}catch{return null}},G=function(){try{let e={q:s,fps:y,bloom:E,flow:T};document.cookie=k+"="+encodeURIComponent(JSON.stringify(e))+";max-age=31536000;path=/;SameSite=Lax"+(location.protocol==="https:"?";Secure":"")}catch{}},x=function(){let e=performance.now();e-z>800&&(z=e,G())},A=function(){let e=m.clientWidth,c=m.clientHeight,o=Math.min(devicePixelRatio||1,ce);r.width=Math.max(2,Math.floor(e*o*s)),r.height=Math.max(2,Math.floor(c*o*s)),a.viewport(0,0,r.width,r.height)},V=function(){let e=(n,d)=>{let f=a.createShader(n);if(a.shaderSource(f,d),a.compileShader(f),!a.getShaderParameter(f,a.COMPILE_STATUS))throw new Error(a.getShaderInfoLog(f));return f};if(h=a.createProgram(),a.attachShader(h,e(a.VERTEX_SHADER,le)),a.attachShader(h,e(a.FRAGMENT_SHADER,me)),a.linkProgram(h),!a.getProgramParameter(h,a.LINK_STATUS))throw new Error(a.getProgramInfoLog(h));a.useProgram(h);let c=a.createBuffer();a.bindBuffer(a.ARRAY_BUFFER,c),a.bufferData(a.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),a.STATIC_DRAW);let o=a.getAttribLocation(h,"p");a.enableVertexAttribArray(o),a.vertexAttribPointer(o,2,a.FLOAT,!1,0,0);let t=n=>a.getUniformLocation(h,n);W=t("uRes"),H=t("uT"),Y=t("uP"),j=t("uBolt"),i=a.getExtension("EXT_disjoint_timer_query"),A()},te=function(e){for(let o=0;o<16;o++)$[o]=b[o]*(o%4===2?E:1);a.uniform2f(W,r.width,r.height),a.uniform1f(H,(e-X)*.001*T),a.uniform2f(Y,S,w),a.uniform4fv(j,$),i&&!u&&(u=i.createQueryEXT(),i.beginQueryEXT(i.TIME_ELAPSED_EXT,u));let c=performance.now();a.drawArrays(a.TRIANGLES,0,3),D=performance.now()-c,i&&u&&i.endQueryEXT(i.TIME_ELAPSED_EXT)},ae=function(e,c){q=Math.min(1,Math.max(0,.5+e/60)),C=Math.min(1,Math.max(0,.42+(c-45)/90)),U=performance.now()},ne=function(e){let c=1+(Math.random()<.12?1:0);for(let o=0;o<c;o++){let t=[],n=20+Math.random()*50,d=520+Math.random()*520;for(;n<d;){let f=18+Math.random()*90,g=Math.random(),M=g<.15?.3+Math.random()*.15:g<.45?.55+Math.random()*.2:g<.8?.95+Math.random()*.1:1.1+Math.random()*.25;t.push({s:n,e:n+f,g:M}),n+=f}_.push({x:.12+Math.random()*.76,y:.15+Math.random()*.7,t:e+o*(240+Math.random()*420),amp:.45+Math.random()*.7,decay:380+Math.random()*420,seed:Math.random()*10,fl:t,re:Math.random()<.4?e+260+Math.random()*420:0})}},I=function(e){if(l=requestAnimationFrame(I),y>0){let t=1e3/y;if(e-L<t-1)return}let c=Math.min(100,e-L);if(L=e,R=R*.9+c*.1,Q=1e3/R,e-Z>1200&&(Z=e,R>20&&s>P?(s=Math.max(P,s-.08),A(),x()):R<15&&s<F&&(s=Math.min(F,s+.05),A(),x())),e>=J&&(_.length<2&&ne(e),J=e+2600+Math.random()*6e3),e-U>4e3&&(q=.5+.28*Math.sin(e*13e-5),C=.42+.2*Math.cos(e*1e-4)),S+=(q-S)*.05,w+=(C-w)*.05,!v||(K&1)===0){m.style.setProperty("--mx",((S-.5)*2).toFixed(3)),m.style.setProperty("--my",((w-.5)*2).toFixed(3));let t=v?1:1.6;m.style.transform=`perspective(900px) rotateX(${((w-.5)*-t).toFixed(2)}deg) rotateY(${((S-.5)*t).toFixed(2)}deg)`}_=_.filter(t=>e-t.t<t.decay*6);let o=_.map(t=>{let n=e-t.t,d=n<0?0:t.amp*Math.exp(-n/t.decay);if(t.re&&e>t.re&&(d+=t.amp*.6*Math.exp(-(e-t.re)/(t.decay*.7))),n>=0&&t.fl){let M=1;for(let B of t.fl)if(n>=B.s&&n<B.e){M=B.g;break}d*=M}let f=t.decay*6,g=400;if(n>f-g){let M=Math.max(0,(f-n)/g);d*=M*M}return{e:t,a:d}}).sort((t,n)=>n.a-t.a).slice(0,4);if(b.fill(0),o.forEach((t,n)=>{b[n*4]=t.e.x,b[n*4+1]=1-t.e.y,b[n*4+2]=t.a,b[n*4+3]=t.e.seed}),K++,O||te(e),i&&u){let t=i.getQueryObjectEXT(u,i.QUERY_RESULT_AVAILABLE_EXT),n=a.getParameter(i.GPU_DISJOINT_EXT);t&&!n&&(N=i.getQueryObjectEXT(u,i.QUERY_RESULT_EXT)/1e6),(t||n)&&(i.deleteQueryEXT(u),u=null)}},m=document.querySelector(".bg"),r=document.getElementById("fx");if(!m||!r||r.dataset.live==="1")return;r.dataset.live="1";let ie=matchMedia("(prefers-reduced-motion: reduce)").matches,v=matchMedia("(pointer: coarse)").matches||navigator.maxTouchPoints>0||(navigator.deviceMemory||8)<=4||(navigator.hardwareConcurrency||8)<=4||!!(navigator.connection&&navigator.connection.saveData),ce=v?1:1.5,P=.3,F=1,s=v?.5:.7,y=0,E=1,T=1,O=!1,D=0,Q=0,N=null,u=null,i=null,fe=v?3:4,k="cc_scene",z=0,p=se();p&&(typeof p.q=="number"&&(s=Math.min(F,Math.max(P,p.q))),typeof p.fps=="number"&&(y=p.fps),typeof p.bloom=="number"&&(E=p.bloom),typeof p.flow=="number"&&(T=p.flow));let a=r.getContext("webgl",{antialias:!1,alpha:!1,depth:!1,stencil:!1,powerPreference:"low-power"});if(!a){r.remove();return}let le="attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}",me=`
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
#define OCT ${fe}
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
gl_FragColor=vec4(max(col,0.),1.);}`,h,W,H,Y,j;V();let X=performance.now(),b=new Float32Array(16),$=new Float32Array(16),_=[],J=X+1800,q=.5,C=.42,S=.5,w=.42,U=0,R=16,K=0,l=0,L=0,Z=0,ee=0;if(ie){te(X);return}if(addEventListener("resize",()=>{clearTimeout(ee),ee=setTimeout(A,150)},{passive:!0}),addEventListener("pointermove",e=>{q=e.clientX/innerWidth,C=e.clientY/innerHeight,U=performance.now()},{passive:!0}),"RelativeOrientationSensor"in window)try{let e=new RelativeOrientationSensor({frequency:15});e.addEventListener("reading",()=>{let c=e.quaternion;if(!c)return;let[o,t,n,d]=c,f=Math.atan2(2*(d*o+t*n),1-2*(o*o+t*t))*57.2958,g=Math.asin(Math.max(-1,Math.min(1,2*(d*t-n*o))))*57.2958;ae(g,f)}),e.addEventListener("error",()=>{}),e.start()}catch{}else v&&"DeviceOrientationEvent"in window&&addEventListener("deviceorientation",e=>{e.gamma!=null&&ae(e.gamma,e.beta)},{passive:!0});r.addEventListener("webglcontextlost",e=>{e.preventDefault(),l&&(cancelAnimationFrame(l),l=0)},{passive:!1}),r.addEventListener("webglcontextrestored",()=>{try{V(),l||(L=performance.now(),l=requestAnimationFrame(I))}catch{r.remove()}}),document.addEventListener("visibilitychange",()=>{document.hidden?(G(),l&&(cancelAnimationFrame(l),l=0)):l||(L=performance.now(),l=requestAnimationFrame(I))}),window.__ccScene={get fps(){return Q},get drawMs(){return D},get gpuMs(){return N},get quality(){return s},get tier(){return v?"low":"high"},get bloom(){return E},get flow(){return T},get fpsCap(){return y},get paused(){return O},set quality(e){s=Math.min(F,Math.max(P,e)),A(),x()},set bloom(e){E=e,x()},set flow(e){T=e,x()},set fpsCap(e){y=Math.min(120,Math.max(0,e)),x()},set pause(e){O=!!e},strike(){ne(performance.now())},clear(){try{document.cookie=k+"=;max-age=0;path=/"}catch{}}},l=requestAnimationFrame(I)}catch{let r=document.getElementById("fx");r&&r.remove()}}var re=document.getElementById("req");if(re){let m=location.pathname;try{m=decodeURIComponent(m)}catch{}re.textContent='"'+m+'"'}oe();
