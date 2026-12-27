const assert=require('node:assert/strict');
const viewport=require('../../annotation/gui/viewport');
const canvas=require('../../annotation/gui/canvas');
let checks=0;
function check(name,fn){fn();checks++;console.log('PASS: '+name);}
const s={image:{phase:'ready',record:{raw_width:6000,raw_height:4000},objects:[]},transform:{mode:'fit'},pointer:{x:300,y:200,width:600,height:400}};
const loaded={status:'loaded',width:2048,height:1365};
const bounds={width:600,height:400};
check('production readout uses raw dimensions, not scaled decoded dimensions',()=>{const r=viewport.readout(s,loaded,bounds);assert.equal(r.width,6000);assert.deepEqual(r.pointer,{x:3000,y:2000,inside:true});});
check('portrait fit centers source',()=>assert.deepEqual(viewport.fit(400,300,2000,4000),{scale:.075,x:125,y:0}));
check('inverse raw transform',()=>assert.deepEqual(viewport.point({scale:.25,x:20,y:40},270,540),{x:1000,y:2000}));
check('zoom keeps off-center cursor anchor',()=>{const t={scale:.2,x:20,y:30};const z=viewport.zoom(t,2,120,80);assert.deepEqual(viewport.point(z,120,80),{x:500,y:250});});
check('zoom lower bound',()=>assert.equal(viewport.zoom({scale:.01,x:0,y:0},.001,0,0).scale,.005));
check('zoom upper bound',()=>assert.equal(viewport.zoom({scale:10,x:0,y:0},100,0,0).scale,16));
check('pan uses logical units without DPI multiplier',()=>assert.deepEqual(viewport.pan({scale:.1,x:20,y:30},15,-20),{scale:.1,x:35,y:10}));
check('readout recomputes after pan without pointer movement',()=>{s.transform={mode:'free',scale:.1,x:50,y:20};assert.deepEqual(viewport.readout(s,loaded,bounds).pointer,{x:2500,y:1800,inside:true});});
check('readout recomputes after zoom',()=>{s.transform={mode:'free',...viewport.zoom(s.transform,2,300,200)};assert.equal(viewport.readout(s,loaded,bounds).pointer.x,2500);});
check('actual size readout',()=>{s.transform={mode:'free',scale:1,x:-2700,y:-1800};assert.equal(viewport.readout(s,loaded,bounds).pointer.y,2000);});
check('fit readout returns current raw point',()=>{s.transform={mode:'fit'};assert.equal(viewport.readout(s,loaded,bounds).pointer.x,3000);});
check('resize invalidates local sample',()=>assert.equal(viewport.readout(s,loaded,{width:700,height:400}).pointer,null));
for(const status of ['empty','loading','failed']){
    check(status+' host image has no synthetic geometry',()=>{const r=viewport.readout(s,{status,width:1,height:1},bounds);assert.equal(r.transform,null);assert.equal(r.width,null);assert.equal(r.pointer,null);});
}
check('switch to loading source invalidates old host pixels',()=>{const r=viewport.readout({...s,image:{phase:'loading'}},loaded,bounds);assert.equal(r.width,null);assert.equal(r.pointer,null);});
check('outside pointer remains explicitly outside',()=>{s.pointer={x:-1,y:200,width:600,height:400};assert.equal(viewport.readout(s,loaded,bounds).pointer.inside,false);});
check('canvas refuses oversized object count without truncation',()=>assert.throws(()=>canvas.geometry(Array.from({length:1001},()=>({bbox:[1,2,3,4]})),{phase:'idle'},{scale:1,x:0,y:0})));
check('image and outline use exact same source transform',()=>{const t=canvas.transform(s,bounds);assert.deepEqual(canvas.geometry([{object_id:'x',bbox:[1000,2000,300,400]}],{phase:'idle'},t)[0].rect,[100,200,30,40]);});
check('preview aspect rounding never redefines raw coordinate axes',()=>assert.equal(viewport.readout(s,{status:'loaded',width:512,height:341},bounds).transform.scale,.1));
console.log('GUI viewport: '+checks+' checks passed');
