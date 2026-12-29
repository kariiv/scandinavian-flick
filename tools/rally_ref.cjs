// Plays whole rallies and single stages by the original's rules; mirrored in tests/rally_parity.rs.
// Needs tests/ref/wreck.json for the damage.
const fs=require('fs'),path=require('path'),R=require('./ref.cjs'),ref=path.join(__dirname,'../tests/ref/');
const wrecks=JSON.parse(fs.readFileSync(ref+'wreck.json')).map(w=>w.wreck).filter(Boolean);
let seed=99;const rnd=()=>(seed=(Math.imul(seed,1103515245)+12345)&0x7fffffff)/0x7fffffff;
const n=x=>x===undefined||x===Infinity||x===-Infinity?null:x,out=[];
const job=j=>[j.id,j.name,j.k,j.state,j.effect,j.minutes,j.weight,j.stops];
const table=l=>l.map(r=>[r.id,r.pos,r.gap||0,r.time,r.moved||0,r.times,r.stopped?[r.stopped.stage,r.stopped.reason]:null]);
for(let i=0;i<60;i++){
 const weekend=i%3>0,car=['halden','vesper','tarn'][Math.floor(rnd()*3)],level=['club','national','works','master'][i%4],sd=Math.floor(rnd()*1e9);
 const course=rnd()<.5?'forest':'snow',reverse=rnd()<.5,condition=(course==='snow'?['clear','night']:['evening','mist'])[+(rnd()<.5)];
 const y=R.ko({mode:weekend?'weekend':'single',car,level,seed:sd,course,reverse,condition,refTime:R.Kl,stageInfo:R.Zl,tyres:{}});
 const run={weekend,car,level,seed:sd,course,reverse,condition,stops:y.stages.map(s=>[s.label,s.title,s.conditionName,s.temp,s.length,s.clock]),steps:[]};out.push(run);
 for(;;){
  const f=y.field(),t=y.targets(),me=y.startOrder().find(r=>r.player),st={field:f.map(r=>[r.id,r.status==='out',r.splits,r.time]),target:[t.name,...t.splits,t.time,t.podium],start:[me.start,me.order]};run.steps.push(st);
  const pace=.93+rnd()*.3,quit=rnd()<.12,lines=quit?Math.floor(rnd()*4):3,tenth=x=>Math.floor(x*10+1e-4)/10;
  const w=rnd()<.8?Math.floor(rnd()*wrecks.length):null;
  const splits=t.splits.slice(0,lines).map(x=>tenth(x*pace*(.98+rnd()*.04))),time=quit?null:tenth(t.time*pace);
  st.you={splits,time,reason:quit?'Stopped by the driver':null,wreck:w};
  y.finishStage({status:quit?'retired':'done',time,splits,penalty:0,penalties:[],reason:st.you.reason,car:w===null?null:wrecks[w]});
  const res=()=>{const r=y.stageResult();return {rows:r.rows.map(r=>[r.id,r.pos,r.gap||0,r.time]),lines:r.splits.map(l=>[n(l.time),n(l.diff),n(l.pos),l.fastestSector]),can:r.canRejoin}};
  st.result=res();
  if(st.result.can){if(rnd()<.3){st.quit=true}else{y.rejoin();st.again=res()}}
  st.overall=table(y.overall());
  if(y.done()){const e=y.final();st.end=[e.rows.map(r=>[r.id,r.points,r.stageWins]),e.power.map(r=>[r.id,r.time,r.points])];break}
  const s=y.service();st.items=s.items.map(job);st.suggested=s.suggested;st.tyre=s.tyre;
  // Mostly the plan of the crew, sometimes anything.
  let pick=rnd()<.5?s.suggested:s.items.filter(()=>rnd()<.6).map(j=>j.id);
  const b=R.Zc(s.items,pick);st.pick=pick;st.bill=[b.used,b.left,b.late,b.penalty,b.allowed,b.stops];
  st.left=y.leaveService({repairs:pick,tyre:s.tyre});
  if(!st.left)y.leaveService({repairs:[],tyre:s.tyre});
 }
}
const all=out.flatMap(o=>o.steps);
console.log(out.length,'rallies',all.length,'stages',all.filter(s=>s.again).length,'gone on',all.filter(s=>s.items).reduce((a,s)=>a+s.items.length,0),'jobs',new Set(all.flatMap(s=>(s.items||[]).map(j=>j[3]))).size,'states',all.filter(s=>s.left===false).length,'too late');
fs.writeFileSync(ref+'rally.json',JSON.stringify(out));
