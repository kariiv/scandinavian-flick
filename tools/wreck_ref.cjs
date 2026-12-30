// Crash damage as the original keeps it between stages, and the car after loading it with some
// jobs done; recorded for tests/wreck_parity.rs.
const fs=require('fs'),path=require('path'),R=require('./ref.cjs');
const sum=a=>{let s=0;for(const x of a)s+=Math.abs(x);return s};
const base={abs:1,tc:0,stability:0,steerAssist:1,autoGear:true};
const runs=[['forest',false,'halden',1,300,38,.5,1.3,14],['forest',false,'tarn',1,900,45,.05,.3,14],['snow',false,'vesper',1,700,35,.8,2.1,14],
 ['snow',true,'halden',1,1500,42,.3,.7,14],['forest',true,'vesper',1,2200,30,-.6,.9,14],['snow',false,'tarn',1,2500,50,-.1,.4,14],
 ['forest',false,'halden',1,2400,55,.9,.5,30],['forest',true,'tarn',1,4000,55,-.9,.5,30]];
const JOBS=[[],['front','glass','radiator','lights'],['corner_FL','corner_FR','corner_RL','corner_RR','engine','gearbox'],
 ['rear','side_L','side_R','roof','exhaust','driveline','steering'],
 ['front','rear','side_L','side_R','roof','glass','lights','radiator','intercooler','engine','gearbox','driveline','fuel_cell','battery','airbox','exhaust','steering','corner_FL','corner_FR','corner_RL','corner_RR']];
function state(v){
 const f=v.dmg.frame,F=v.dmg.faults,K=v.K,{skin:s,parts:p}=v.dmg,o={};
 let far=0,mounts=0,torn=0,loose=0,stress=0,crush=0;const b=[0,0,0,0,0,0,0];
 for(let i=0;i<s.x.length;i++)far+=Math.abs(s.x[i]-s.x0[i]);
 for(const q of s.parts){for(const m of q.mounts)mounts+=m.broken?1:0;torn+=q.torn;loose+=q.loose?1:0;stress+=q.stress;crush+=q.crush}
 for(const q of p.bodies){b[0]++;for(let k=0;k<3;k++){b[1+k]+=q.X[k];b[4+k]+=q.V[k]}}
 return {frame:[sum(f.u),sum(f.L),sum(f.home),f.nDead,sum(f.gone),f.damaged?1:0,sum(f.zoneCrush)],
  faults:[...F.ids.map(i=>F.h[i]),...F.ids.map(i=>F.level[i]),F.temp,F.coolant,F.oil,F.fuel,F.fluid,F.gasket,F.bearing,F.view,F.gearLost],
  effects:[K.torque,K.misfire,+!!K.run,K.lock,K.nLost,K.cdA,K.clF,K.clR,...K.gear,...K.rub,...K.ks,...K.cs,...K.brake,...K.shaft,...K.lost,v.boxF,v.boxR,...v.toe,...v.camb,...v.wx,...v.wz,...v.punct],
  skin:[far,sum(s.nrm),sum(s.strain),sum(s.scrape),sum(s.lost),sum(s.soil),sum(s.fold),sum(s.c0),sum(s.Lr),sum(s.ldead),sum(s.Lt.map(x=>x>99?1:0)),mounts,torn,loose,stress,crush],
  parts:[...b,sum(p.glass),p.nCrack,sum(p.crack),sum(p.off),sum(p.exOff),sum(p.state),sum(p.T)]};
}
if(process.argv[2]===undefined){
 const {execFile}=require('child_process');
 Promise.all(runs.map((_,i)=>new Promise((ok,no)=>execFile(process.execPath,[__filename,i],{maxBuffer:1<<28},(e,o)=>e?no(e):ok(JSON.parse(o.slice(o.indexOf('\u0001')+1)))))))
  .then(o=>{for(const r of o)console.log(r.course,r.car,r.wreck?Object.keys(r.wreck.parts).length+' parts '+Object.keys(r.wreck.faults.h).length+' faults, jobs '+r.items.map(i=>i.id+':'+i.minutes+(i.stops?'!':'')).join(' '):'no damage');fs.writeFileSync(path.join(__dirname,'../tests/ref/wreck.json'),JSON.stringify(o))});
}else{
 const [c,rev,car,damage,s,v0,amp,rate,secs]=runs[+process.argv[2]];
 const st=R.ix(c,{reverse:rev}),spec=R.Rs.find(x=>x.id===car);
 const json=JSON.parse(require('zlib').brotliDecompressSync(fs.readFileSync(path.join(__dirname,`../assets/cars/${car}/damage.json.br`))));
 const fresh=()=>{const v=new R.Rl(spec,st,{...base,damage},json);v.dmg.fit(R.N2(require('zlib').brotliDecompressSync(fs.readFileSync(path.join(__dirname,`../assets/cars/${car}/skin.bin.br`)))),['lamp_pod']);v.setTyre(R.Ml.gravelMedium);return v};
 const v=fresh();v.reset(s,0);
 const q=v.q;v.v[0]=2*(q[0]*q[2]+q[3]*q[1])*v0;v.v[1]=2*(q[1]*q[2]-q[3]*q[0])*v0;v.v[2]=(1-2*(q[0]*q[0]+q[1]*q[1]))*v0;for(let i=0;i<4;i++)v.om[i]=v0/spec.wheel.radius;v.gear=3;
 for(let t=0;t<120*secs;t++){const T=t/120;v.step(1/120,{steer:amp*Math.sin(T*rate)+.15*Math.sin(T*7),throttle:1,brake:0,handbrake:0,analog:true});v.events.length=0}
 const wreck=JSON.parse(JSON.stringify(v.getDamage()));
 const rwd=spec.diff.split===0,items=wreck?R.I0({car:wreck,fixed:[]},{rwd}):[],night=wreck?R.I0({car:wreck,fixed:['front']},{rwd,night:true}):[];
 // A broken rod bouncing on the road is chaotic: what a nudge of 1e-10 m changes is not compared.
 const run=(jobs,nudge)=>{const w=fresh();w.reset(s,0);w.setDamage(wreck,jobs);const now=state(w),saved=JSON.parse(JSON.stringify(w.getDamage()));
  for(const b of w.dmg.parts.bodies)b.X[0]+=nudge;
  // Back at the start of a stage, and half a second of standing there.
  w.reset(s+40,0);w.hold=!0;for(let i=0;i<60;i++)w.step(1/120,{steer:0,throttle:0,brake:1,handbrake:1});return {jobs,now,saved,later:state(w)}};
 const after=wreck?JOBS.map(jobs=>{const r=run(jobs,0);
  const odd=()=>Object.values(r.later).some(l=>l.includes(null));
  for(const n of [1e-10,-1e-10,1e-12,3e-10,-3e-10,1e-9]){if(Math.abs(n)!==1e-10&&!odd())break;const q=run(jobs,n).later;for(const k in q)r.later[k]=r.later[k].map((x,i)=>x!==null&&Math.abs(x-q[k][i])<1e-6*(1+Math.abs(x))?x:null)}
  return r}):[];
 process.stdout.write('\u0001'+JSON.stringify({course:c,reverse:rev,car,s,wreck,items,night,best:R.u2(items),after}));
}
