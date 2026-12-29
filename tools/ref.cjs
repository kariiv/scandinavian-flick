// Runs the original game's simulation code headless, for data export and parity tests.
const fs=require('fs'),path=require('path'),vm=require('vm');
const root=path.join(__dirname,'..');
let src=fs.readFileSync(path.join(root,'reference/bundle.pretty.js'),'utf8');
const cut=src.lastIndexOf('  addEventListener("unhandledrejection"');
if(cut<0) throw new Error('entry point not found');
src=src.slice(0,cut)+'\n;globalThis.REF={ix,Rl,qu,ls,nh,Ml,Rs,Q2,Cl,hs,$2,Z0,Jn,be,yu,ks,d2,bl,os,U0,N2,ko,T2,I0,u2,Zc,l2,Kl,Zl,Yv,Ao};})();';
const noop=()=>{};
const el=()=>new Proxy(function(){}, {get:(t,k)=>k===Symbol.toPrimitive?()=>'':k==='style'?{}:el(),apply:()=>el(),set:()=>true});
globalThis.window=globalThis; globalThis.document=el(); globalThis.addEventListener=noop;
globalThis.location={hash:'',search:'',href:''};
vm.runInThisContext(src,{filename:'bundle.pretty.js'});
module.exports=globalThis.REF;
