const fs=require('fs'),path=require('path'),R=require('./ref.cjs'),o=path.join(__dirname,'../data/');
const w=(n,v)=>fs.writeFileSync(o+n+'.json',JSON.stringify(v,null,1));
w('tyres',R.Ml);w('props',R.Q2);w('people',R.Cl);w('trees',R.hs);w('rocks',R.$2);
w('surfaces',{model:R.ls,base:R.nh});w('damage',R.be);w('drivers',R.bl);w('levels',R.os);
// Cars, roads, rallies and times (R.Rs, R.Jn, R.ko, R.Kl) are in the folders of `assets` now, and have grown since.
