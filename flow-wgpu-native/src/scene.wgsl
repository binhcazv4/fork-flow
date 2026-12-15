// Geometry is in workflow coordinates; pan and zoom update only this uniform.
struct Camera { view: vec4<f32>, motion: vec4<f32> };
@group(0) @binding(0) var<uniform> cam: Camera;
struct Instance { rect: vec4<f32>, color: vec4<f32>, params: vec4<f32> };
struct Out {
 @builtin(position) pos: vec4<f32>,
 @location(0) local: vec2<f32>,
 @location(1) @interpolate(flat) size: vec2<f32>,
 @location(2) @interpolate(flat) color: vec4<f32>,
 @location(3) @interpolate(flat) params: vec4<f32>,
};
fn corner(i:u32)->vec2<f32>{var q=array<vec2<f32>,6>(vec2(0.,0.),vec2(1.,0.),vec2(0.,1.),vec2(0.,1.),vec2(1.,0.),vec2(1.,1.));return q[i%6u];}
fn clip(p:vec2<f32>)->vec4<f32>{return vec4(p.x/cam.view.x*2.-1.,1.-p.y/cam.view.y*2.,0.,1.);}
fn screen(p:vec2<f32>)->vec2<f32>{return p*cam.motion.x+cam.view.zw;}
@vertex fn bg_vs(@builtin(vertex_index) i:u32)->Out{var o:Out;let p=corner(i)*cam.view.xy;o.pos=clip(p);o.local=p;o.size=cam.view.xy;o.color=vec4(0.);o.params=vec4(0.);return o;}
@fragment fn bg_fs(o:Out)->@location(0) vec4<f32>{let p=abs(fract(o.local/24.+.5)-.5)*24.;let d=length(p);let f=1.-smoothstep(.2,.7,d);return vec4(mix(vec3(select(.0392,0.,cam.motion.z>0.5)),vec3(.16),f),1.);}
@vertex fn card_vs(@builtin(vertex_index) i:u32,@location(0) rect:vec4<f32>,@location(1) color:vec4<f32>,@location(2) params:vec4<f32>)->Out{
 var o:Out;if params.z<0. {o.pos=vec4(-2.,-2.,0.,1.);return o;}let margin=select(3./cam.motion.x,24./cam.motion.x,params.z>0.5);let p=corner(i)*(rect.zw+vec2(2.*margin))-vec2(margin);o.pos=clip(screen(rect.xy+p));o.local=p;o.size=rect.zw;o.color=color;o.params=params;return o;
}
fn sdround(p:vec2<f32>,half:vec2<f32>,r:f32)->f32{let q=abs(p)-half+vec2(r);return length(max(q,vec2(0.)))+min(max(q.x,q.y),0.)-r;}
fn gradient(t:f32,a:vec3<f32>)->vec3<f32>{let x=fract(t);if x<.22{return mix(a,vec3(.55,.80,.93),x/.22);}if x<.34{return mix(vec3(.55,.80,.93),vec3(1.),(x-.22)/.12);}if x<.52{return mix(vec3(1.),vec3(.73,.63,.94),(x-.34)/.18);}if x<.74{return mix(vec3(.73,.63,.94),a,(x-.52)/.22);}if x<.85{return mix(a,vec3(1.),(x-.74)/.11);}return mix(vec3(1.),a,(x-.85)/.15);}
@fragment fn card_fs(o:Out)->@location(0) vec4<f32>{
 let p=o.local-o.size*.5;let d=sdround(p,o.size*.5,o.params.x);let aa=max(.65/cam.motion.x,.01);let coverage=1.-smoothstep(-aa,aa,d);let mode=o.params.z;if coverage<.002 && mode<0.5{discard;}
 // mode: 1 selected (rotating gradient, strongest glow), 2 running (warm gradient), 3 picked (soft green).
 let sel=mode>0.5&&mode<1.5;let run=mode>1.5&&mode<2.5;let pick=mode>2.5;let pulse=.55+.45*sin(cam.motion.y*4.);
 let bw=select(o.params.y,max(o.params.y,1.5/cam.motion.x),o.params.w>0.5 || mode>0.5);let border=1.-smoothstep(bw-aa,bw+aa,-d);var col=mix(vec3(.145),o.color.rgb,select(.4,.95,mode>0.5));
 if sel {let angle=atan2(p.y,p.x)/6.2831853+0.5-cam.motion.y/3.;col=mix(o.color.rgb,gradient(angle,o.color.rgb),.72);}
 if run {let phase=atan2(p.y,p.x)-cam.motion.y*2.; col=mix(mix(vec3(1.,.59,.36),vec3(.96,.42,.68),.5+.5*cos(phase)),vec3(.66,.47,1.),.5+.5*sin(phase));}
 if pick {col=vec3(.30,.76,.46);}
 if o.params.w>0.5{return vec4(col,coverage*border*.9*clamp(.2+1.6*cam.motion.x,.25,1.));}
 if d>aa && mode>0.5 {var g=.22;var r=5.;if run {g=.36+.14*pulse;r=6.;}if pick {g=.1;r=3.;}let glow=exp(-max(d,0.)*cam.motion.x/r)*g;return vec4(col,glow);}
 return vec4(mix(vec3(.0706),col,border),coverage);
}
fn bez(a:vec2<f32>,b:vec2<f32>,t:f32)->vec2<f32>{let dx=b.x-a.x;let dy=b.y-a.y;let h=max(max(.5*abs(dx),min(.25*abs(dy),220.)),50.);let c=a+vec2(h,0.);let d=b-vec2(h,0.);let s=1.-t;return s*s*s*a+3.*s*s*t*c+3.*s*t*t*d+t*t*t*b;}
fn hash(p:vec2<f32>)->f32{return fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453);}
fn arc_t(a:vec2<f32>,b:vec2<f32>,f:f32)->f32{var total=0.;var prev=a;var lens:array<f32,24>;for(var j=0u;j<24u;j++){let p=bez(a,b,f32(j+1u)/24.);let l=length(p-prev);lens[j]=l;total+=l;prev=p;}let goal=total*f;var sofar=0.;for(var j=0u;j<24u;j++){let l=lens[j];if sofar+l>=goal{return (f32(j)+clamp((goal-sofar)/max(l,.0001),0.,1.))/24.;}sofar+=l;}return 1.;}
@vertex fn edge_vs(@builtin(vertex_index) i:u32,@location(0) rect:vec4<f32>,@location(1) color:vec4<f32>,@location(2) params:vec4<f32>)->Out{
 var o:Out;let a=rect.xy;let b=rect.zw;let q=corner(i);o.color=color;o.params=vec4(0.);o.size=vec2(0.);if params.y<0. {o.pos=vec4(-2.,-2.,0.,1.);o.local=vec2(0.);return o;}if i>=768u {let k=f32((i-768u)/6u);let seed=params.z;let period=max(params.x,1.)*(.75+.5*seed);let f=fract(cam.motion.y/period+seed);let p=screen(bez(a,b,arc_t(a,b,f)));let r=max(1.1,3.6*cam.motion.x);o.local=q*2.-1.;o.params.x=1.;o.color=vec4(mix(color.rgb,vec3(1.),.7),1.);o.pos=clip(p+o.local*r*3.2);return o;}
 let j=f32(i/6u);let p0=screen(bez(a,b,j/128.));let p1=screen(bez(a,b,(j+1.)/128.));let delta=p1-p0;let n=vec2(-delta.y,delta.x)/max(length(delta),.001);
 // params.y: 0 normal, 1 hovered, 2 selected (flowing gradient + glow); params.w: wire touches a selected node.
 let emph=params.y>0.5;let sel=params.y>1.5;let near=params.w>0.5;
 let w=max(select(.06,.85,sel),select(select(.425,.6,near),select(.8,1.1,sel),emph)*cam.motion.x)*.5;let pad=select(.45,max(7.,16.*cam.motion.x),sel);
 o.pos=clip(mix(p0,p1,q.x)+n*(q.y*2.-1.)*(w+pad));o.local=vec2(q.y*2.-1.,(j+q.x)/128.);o.size=vec2(w+pad,w);o.params.y=params.y;o.params.w=params.w;o.params.z=select(clamp(2.4*w+.08,.1,1.),1.,emph);return o;
}
@fragment fn edge_fs(o:Out)->@location(0) vec4<f32>{if o.params.x>0.5 {let d=length(o.local)*3.2;let core=1.-smoothstep(.7,1.,d);let glow=exp(-d*d*.32)*.55;let a=max(core,glow)*clamp((cam.motion.x-.06)*5.,0.,1.);if a<.004{discard;}return vec4(mix(o.color.rgb,vec3(.78,.88,1.),.35*(1.-core)),a);}let px=abs(o.local.x)*o.size.x;
 if o.params.y>1.5 {let w=o.size.y;let core=1.-smoothstep(max(w-.6,0.),w+.6,px);let col=gradient(o.local.y*2.-cam.motion.y/2.,vec3(.62,.64,.68));let glow=exp(-max(px-w,0.)/max(2.5,5.*cam.motion.x))*.5;let a=max(core*.95,glow);if a<.004{discard;}return vec4(mix(col,vec3(1.),.15*core),a);}
 return vec4(o.color.rgb,o.params.z*select(select(.58,.8,o.params.w>0.5),.9,o.params.y>0.5)*(1.-smoothstep(.45,1.,abs(o.local.x))));}
