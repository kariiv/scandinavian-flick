// Careless driving in the original with damage on; recorded for tests/crash_parity.rs.
// `--skin` adds the bodywork and records it too.
const fs=require('fs'),path=require('path'),R=require('./ref.cjs');
const sum=a=>{let s=0;for(const x of a)s+=Math.abs(x);return s};
function body({skin:s,parts:p}){
 let far=0,mounts=0,torn=0,loose=0,stress=0,bodies=[0,0,0,0,0,0,0];
 for(let i=0;i<s.x.length;i++)far+=Math.abs(s.x[i]-s.x0[i]);
 for(const q of s.parts){for(const m of q.mounts)mounts+=m.broken?1:0;torn+=q.torn;loose+=q.loose?1:0;stress+=q.stress}
 for(const b of p.bodies){bodies[0]++;for(let k=0;k<3;k++){bodies[1+k]+=b.X[k];bodies[4+k]+=b.V[k]}}
 return [far,sum(s.strain),sum(s.scrape),sum(s.lost),sum(s.soil),mounts,torn,loose,stress,...bodies,sum(p.glass),p.nCrack,sum(p.crack)];
}
const base={abs:1,tc:0,stability:0,steerAssist:1,autoGear:true};
// course, reverse, car, damage, station, start speed, steering amplitude and rate, seconds
const runs=[['forest',false,'halden',1,300,38,.5,1.3,40],['forest',false,'tarn',1,900,45,.05,.3,40],['snow',false,'vesper',1,700,35,.8,2.1,40],
 ['snow',true,'halden',.5,1500,42,.3,.7,40],['forest',true,'vesper',1,2200,30,-.6,.9,40],['snow',false,'tarn',1,2500,50,-.1,.4,40]];
// Each drive runs in its own process, and again with a tiny nudge: crashes are chaotic, and past
// the point where the original disagrees with itself there is nothing to compare.
const SKIN=process.argv.includes('--skin');
if(SKIN)for(const r of runs)r[8]=15;
const NUDGES=[0,1e-10,-1e-10],LIMIT=1e-5;
if(!process.argv[2]||process.argv[2]==='--skin'){
 const {execFile}=require('child_process');
 const job=(i,n)=>new Promise((ok,no)=>execFile(process.execPath,[__filename,i,n,...(SKIN?['--skin']:[])],{maxBuffer:1<<28},(e,o)=>e?no(e):ok(JSON.parse(o.slice(o.indexOf('\u0001')+1)))));
 (async()=>{
  const out=[];
  for(let k=0;k<runs.length;k+=2){
   const got=await Promise.all([k,k+1].filter(i=>runs[i]).map(i=>Promise.all(NUDGES.map(n=>job(i,n)))));
   for(const [r,...near] of got){
    r.agree=r.samples.length;
    for(const q of near)for(let j=0;j<r.agree;j++)if(!q.samples[j]||r.samples[j].some((x,i)=>!(Math.abs(x-q.samples[j][i])<LIMIT)))r.agree=j;
    r.eventsAgree=r.agree===r.samples.length;
    console.log(r.course,r.car,'agrees with itself for',(r.agree/12).toFixed(1),'s of',r.secs,JSON.stringify(r.events));out.push(r);
   }
  }
  fs.writeFileSync(path.join(__dirname,SKIN?'../tests/ref/skin.json':'../tests/ref/crash.json'),JSON.stringify(out));
 })();
}else{
 const nudge=+process.argv[3],[c,rev,car,damage,s,v0,amp,rate,all]=runs[+process.argv[2]];
 // With bodywork the nudged drives part within a few seconds; no need to go on.
 const secs=SKIN&&nudge?6:all;
 const st=R.ix(c,{reverse:rev}),spec=R.Rs.find(x=>x.id===car);
 const json=JSON.parse(require('zlib').brotliDecompressSync(fs.readFileSync(path.join(__dirname,`../assets/cars/${car}/damage.json.br`))));
 const v=new R.Rl(spec,st,{...base,damage},json);if(SKIN)v.dmg.fit(R.N2(require('zlib').brotliDecompressSync(fs.readFileSync(path.join(__dirname,`../assets/cars/${car}/skin.bin.br`)))),['lamp_pod']);v.setTyre(R.Ml.gravelMedium);v.reset(s,0);
 const f=v.dmg.frame,F=v.dmg.faults,q=v.q;
 const go=()=>{const a=v0+nudge;v.v[0]=2*(q[0]*q[2]+q[3]*q[1])*a;v.v[1]=2*(q[1]*q[2]-q[3]*q[0])*a;v.v[2]=(1-2*(q[0]*q[0]+q[1]*q[1]))*a;for(let i=0;i<4;i++)v.om[i]=a/spec.wheel.radius;v.gear=3};
 go();
 const samples=[],events={};let still=0,places=0;
 for(let t=0;t<120*secs;t++){
  const T=t/120;
  // Reverse out for a while when stuck, and start again elsewhere when that doesn't help.
  still=v.speed<1?still+1:0;
  const back=still>120&&still<360||(t%1200>900&&v.speed<3);
  v.step(1/120,{steer:amp*Math.sin(T*rate)+.15*Math.sin(T*7),throttle:back?0:1,brake:back?1:0,handbrake:t%700>660?1:0,analog:true});
  for(const e of v.events)events[e.type]=(events[e.type]||0)+1;v.events.length=0;
  if(t%10===0){let u=0;for(const x of f.u)u+=Math.abs(x);const d=v.damage,K=v.K;
   samples.push([t,...v.pos,...v.quat,...v.vel,...v.angvel,v.engine.rpm,v.gear,u,f.nDead,F.temp,K.torque,K.nLost,d.body,d.engine,d.gearbox,d.suspension,d.steering,d.lights,v.boxF,v.boxR,...v.toe,...(SKIN?body(v.dmg):[])])}
  if(still>600||t===1200*2){places++;if(places%2===0)v.repair();v.reset(s+places*150,0);go();still=0}
 }
 process.stdout.write('\u0001'+JSON.stringify({course:c,reverse:rev,car,damage,s,v0,amp,rate,secs,events,samples}));
}
