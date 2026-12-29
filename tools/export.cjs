const fs=require('fs'),path=require('path'),R=require('./ref.cjs'),o=path.join(__dirname,'../data/');
const w=(n,v)=>fs.writeFileSync(o+n+'.json',JSON.stringify(v,null,1));
w('cars',R.Rs);w('tyres',R.Ml);w('props',R.Q2);w('people',R.Cl);w('trees',R.hs);w('rocks',R.$2);
w('surfaces',{model:R.ls,base:R.nh});w('courses',R.Jn);w('damage',R.be);w('drivers',R.bl);w('levels',R.os);
// The rally weekend: its stages in order, and the times the computer driver of the original sets with each car and tyre.
const cal=R.ko({mode:'weekend',refTime:R.Kl,stageInfo:R.Zl}).stages;
w('rally',cal.map(s=>({course:s.course,reverse:s.reverse,light:s.condition,day:s.day,clock:s.clock,power:s.power})));
const times={};for(const course of ['forest','snow'])for(const reverse of [false,true]){const t=times[course+(reverse?'-rev':'-fwd')]={};
 for(const car of ['halden','vesper','tarn']){t[car]={};for(const k in R.Ml)if(R.Ml[k].course===course){const r=R.Kl({car,course,reverse,tyre:k});t[car][k]=[r.time,...r.splits]}}}
w('times',times);
