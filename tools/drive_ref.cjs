// AI drives the original vehicle; the state is recorded for tests/drive_parity.rs.
const fs=require('fs'),path=require('path'),R=require('./ref.cjs');
const set={abs:1,tc:.5,stability:.5,steerAssist:1,autoGear:true,damage:0};
const runs=[['forest',false,'halden','gravelMedium',.85,set],['snow',false,'vesper','snowStud',.8,{...set,tc:0,stability:0}],
 ['forest',true,'tarn','gravelSoft',.9,{...set,autoGear:false}],['snow',true,'halden','snowSoft',1,{...set,abs:0}]];
const out=[];
for(const [c,rev,car,tyre,skill,settings] of runs){
 const st=R.ix(c,{reverse:rev}),spec=R.Rs.find(x=>x.id===car);
 const v=new R.Rl(spec,st,{...settings});v.setTyre(R.Ml[tyre]);v.reset(st.startS-3,0);
 const ai=new R.qu(st,spec,{skill,tyre:R.Ml[tyre]});
 const samples=[],events={};let t=0,ticks=0,p={s:0,d:0},resets=0,done=null;
 for(;ticks<120*600;ticks++){
  v.step(1/120,ai.control(v,1/120));
  for(const e of v.events)events[e.type]=(events[e.type]||0)+1;v.events.length=0;
  if(ticks%60===0||ticks<240)samples.push([ticks,...v.pos,...v.quat,...v.vel,...v.angvel,v.engine.rpm,v.gear,v.steerAngle,...v.comp,...v.om,v.turbo]);
  if(ai.wantsReset){resets++;v.reset(ai.s,0);ai.reset()}
  st.project(v.pos[0],v.pos[2],null,p);if(p.s>=st.finishS){done=ticks;break}
 }
 console.log(c,rev,car,'finish',done&&(done/120).toFixed(2)+'s','resets',resets,JSON.stringify(events));
 out.push({course:c,reverse:rev,car,tyre,skill,settings,done,resets,events,samples,estimate:ai.estimate()});
}
fs.writeFileSync(path.join(__dirname,'../tests/ref/drive.json'),JSON.stringify(out));
