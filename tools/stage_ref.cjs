const fs=require('fs'),path=require('path'),R=require('./ref.cjs');
const o=path.join(__dirname,'../tests/ref/');
for(const id of ['forest','snow'])for(const rev of [false,true]){
 const t=Date.now(),s=R.ix(id,{reverse:rev});const ms=Date.now()-t;
 const probes=[],g={h:0,nx:0,ny:0,nz:0,surf:0,s:0,d:0};
 let q=12345;const r=()=>(q=(Math.imul(q,1103515245)+12345)&2147483647)/2147483647;
 for(let k=0;k<6000;k++){let x,z;if(k%4){const i=Math.floor(r()*(s.n-2)),d=(r()-.5)*24;x=s.x[i]-s.tz[i]*d;z=s.z[i]+s.tx[i]*d}else{x=(r()-.5)*3500;z=(r()-.5)*3500}
  s.ground(x,z,g);const hits=[];s.solids(x,z,4,c=>hits.push([c.x,c.z,c.y,c.r,c.h,c.mass]));probes.push([x,z,g.h,g.nx,g.ny,g.nz,g.surf,g.s,g.d,hits])}
 const T=s.trees;let th=0;for(const v of T.data)th+=v;
 const out={n:s.n,startS:s.startS,finishS:s.finishS,splits:s.splits,feats:s.feats,
  road:['x','y','z','tx','tz','k','bank','hw'].map(k=>Array.from(s[k])),
  notes:s.notes.map(n=>[n.s,n.end,n.tokens]),items:s.items.map(i=>[i.name,i.x,i.y,i.z,i.yaw,i.scale,i.sz??null,i.tilt]),
  people:s.people.map(p=>[p.x,p.y,p.z,p.yaw,p.v,p.ph,p.sc]),rocks:s.rocks.map(p=>[p.name,p.x,p.y,p.z,p.yaw,p.scale]),
  trees:T.n,treeSum:th,treeHead:Array.from(T.data.slice(0,500)),treeTail:Array.from(T.data.slice(-500)),nsolids:s.allSolids.length,probes};
 fs.writeFileSync(o+`stage_${id}${rev?'_rev':''}.json`,JSON.stringify(out));
 console.log(id,rev,ms+'ms','n',s.n,'notes',s.notes.length,'items',s.items.length,'people',s.people.length,'rocks',s.rocks.length,'trees',T.n,'solids',s.allSolids.length);
}
