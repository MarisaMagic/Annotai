const assert=require('node:assert/strict');
const actions=require('../../annotation/gui/actions');
const model=require('../../annotation/gui/project_state');
const gallery=require('../../annotation/gui/gallery');
const tests=[];const test=(name,run)=>tests.push({name,run});
function deferred(){let resolve;const promise=new Promise(r=>{resolve=r;});return {promise,resolve};}
async function flush(){for(let i=0;i<20;i++)await Promise.resolve();}
function setup(){
 const s=model.initial(),calls=[],released=[];let next=0;
 const records=['a','b'].map(image_id=>({image_id,content_version:'v',status:'ready',source_path:'D:/project/'+image_id+'.jpg',raw_width:1920,raw_height:1080}));
 s.project={phase:'ready',key:'project',info:{project_id:'p',workspace_root:'D:/project',management_directory:'D:/project/.annotai'}};
 const env={state:s,route:{serverId:'private',sessionId:'s',directory:'D:/project'},bounds:{width:788,height:573,inset:8},changed:{Fire(){}},Composer:{Focused:()=>false},Layout:{Focus(){}},Images:{FromEncoded:()=> 'h'+(++next)},selected:gallery.cache(16*1024*1024,h=>released.push(h)),thumbnails:gallery.cache(1024*1024,h=>released.push(h)),bridge:{async call(op,p){calls.push({op,p});if(op==='project.resolve')return {workspace_root:'D:/project',management_directory:'D:/project/.annotai'};if(op==='project.open')return {project_id:'p',workspace_root:'D:/project',management_directory:'D:/project/.annotai',revision:1,schema_version:4};if(op==='images.list')return {images:records,revision:1,next_cursor:null};if(op==='images.preview')return {encoded:[1],width:1024,height:576};if(op==='categories.list')return {categories:[],revision:1,next_cursor:null};return {objects:[],revision:1,next_cursor:null};}}};env.actions=actions.create(env);return {env,s,records,calls,released};
}
test('first image becomes editable without waiting for the whole thumbnail batch',async()=>{
 const {env,s}=setup();const thumb=deferred(),base=env.bridge.call;
 env.bridge.call=(op,p,...rest)=>op==='images.preview'&&p.max_side===160?thumb.promise:base(op,p,...rest);
 const opening=env.actions.open(false);await flush();assert.equal(s.image.phase,'ready');
 thumb.resolve({encoded:[1],width:160,height:90});await opening;await flush();
});
for(const change of ['annotation','source'])test('preview completion revalidates '+change+' changes before enabling editing',async()=>{
 const {env,s,records}=setup();const pixels=deferred(),base=env.bridge.call;let changed=false;
 env.bridge.call=(op,p,...rest)=>{
  if(op==='images.preview')return pixels.promise;
  if(op==='annotations.list'){
   if(changed&&change==='source')return Promise.reject(Error('source_changed'));
   return Promise.resolve({objects:[{object_id:changed?'latest':'stale'}],revision:changed?2:1,next_cursor:null});
  }
  return base(op,p,...rest);
 };
 const selecting=env.actions.select(records[0]);await flush();changed=true;
 pixels.resolve({encoded:[1],width:1024,height:576});await selecting;
 if(change==='source'){assert.equal(s.image.phase,'error');assert(s.image.message.includes('source_changed'));}
 else{assert.equal(s.image.phase,'ready');assert.equal(s.image.objects[0].object_id,'latest');}
});
test('returning image reuses bounded pixels but rechecks current source and never caches old objects',async()=>{
 const {env,s,records,calls}=setup();await env.actions.select(records[0]);const original=s.image.handle;
 await env.actions.select(records[1]);await env.actions.select(records[0]);
 assert.equal(s.image.handle,original);assert.equal(calls.filter(c=>c.op==='images.preview').length,2);
 assert.equal(calls.filter(c=>c.op==='annotations.list').length,3);assert(env.selected.bytes()<=16*1024*1024);
});
test('failed source validation removes cached pixels and never leaves old image editable',async()=>{
 const {env,s,records,released}=setup();await env.actions.select(records[0]);const old=s.image.handle;
 await env.actions.select(records[1]);const base=env.bridge.call;
 env.bridge.call=(op,p,...rest)=>op==='annotations.list'&&p.image_id==='a'?Promise.reject(Error('source_changed')):base(op,p,...rest);
 await env.actions.select(records[0]);assert.equal(s.image.phase,'error');assert(released.includes(old));
});
test('source-token changes never reuse pixels from the old content version',async()=>{
 const {env,s,records,calls}=setup();await env.actions.select(records[0]);const old=s.image.handle;
 await env.actions.select({...records[0],content_version:'new'});assert.notEqual(s.image.handle,old);
 assert.equal(calls.filter(c=>c.op==='images.preview').length,2);assert.equal(calls[calls.length-1].p.content_version,'new');
});
test('rapid gallery windows abandon obsolete decodes without parallel thumbnail work',async()=>{
 const {env,s,records,calls}=setup();const first=deferred(),base=env.bridge.call;
 env.bridge.call=(op,p,...rest)=>op==='images.preview'&&p.max_side===160?(calls.push({op,p}),first.promise):base(op,p,...rest);
 s.browser={records:Array.from({length:24},(_,i)=>({...records[0],image_id:'image-'+i})),base:0,revision:1};
 await env.actions.galleryWindow(0);await env.actions.galleryWindow(8);await env.actions.galleryWindow(16);await flush();
 assert.equal(calls.filter(c=>c.op==='images.preview').length,1);
 first.resolve({encoded:[1],width:160,height:90});await env.thumbnailWork;
 assert.equal(calls.filter(c=>c.op==='images.preview').length,9);assert.equal(s.gallery[0].image_id,'image-16');assert.equal(s.thumbnails['image-0'],undefined);
});
test('cached return reads fresh objects rather than restoring the prior annotation snapshot',async()=>{
 const {env,s,records}=setup();await env.actions.select(records[0]);await env.actions.select(records[1]);const base=env.bridge.call;
 env.bridge.call=(op,p,...rest)=>op==='annotations.list'?Promise.resolve({objects:[{object_id:'current'}],revision:2,next_cursor:null}):base(op,p,...rest);
 await env.actions.select(records[0]);assert.equal(s.image.objects[0].object_id,'current');assert.equal(s.revision,2);
});
test('failed native image decode is retried rather than kept as a permanent cached loading screen',async()=>{
 const {env,s,records,calls,released}=setup();await env.actions.select(records[0]);const failed=s.image.handle;
 await env.actions.select(records[1]);env.Images.State=handle=>({status:handle===failed?'failed':'loaded'});
 await env.actions.select(records[0]);assert.notEqual(s.image.handle,failed);assert(released.includes(failed));assert.equal(calls.filter(c=>c.op==='images.preview').length,3);
});
test('small decoded previews have a count bound as well as a byte bound',()=>{
 const released=[],cache=gallery.cache(16*1024*1024,h=>released.push(h));
 for(let i=0;i<20;i++)cache.put(String(i),i,4);
 assert.equal(cache.get('0'),undefined);assert.equal(released.length,12);assert.equal(cache.bytes(),32);
});
// The real plugin tree and callbacks; only unavailable native UI constructors are substituted.
function render(env){
 const fs=require('node:fs'),path=require('node:path'),filename=require.resolve('../../annotation/gui/panel'),exported={};
 const ui=new Proxy({}, {get:(_,kind)=>(props,children)=>({kind,props,children})});
 new Function('require','exports',fs.readFileSync(filename,'utf8'))(name=>name==='@opencode/ui'?ui:require(path.resolve(path.dirname(filename),name)),exported);
 env.Images.State=()=>({status:'loaded',width:1024,height:576});env.I18n={T:k=>k};return exported.render(env,null,{width:816,height:798});
}
function element(tree,key){if(tree&&tree.props&&tree.props.key===key)return tree;for(const child of Array.isArray(tree.children)?tree.children:[]){const found=element(child,key);if(found)return found;}}
test('same rendered wheel callback accumulates small deltas and opposite deltas return to anchor',()=>{
 const {env,s,records}=setup();s.image={phase:'ready',record:records[0],handle:'loaded',objects:[]};s.transform={mode:'free',scale:1,x:0,y:0};
 const wheel=element(render(env),'annotai-box-canvas').props.onScroll;
 wheel({dy:-20,x:100,y:100,precise:true});const first=s.transform.scale;
 wheel({dy:-20,x:100,y:100,precise:true});assert(s.transform.scale>first);
 wheel({dy:40,x:100,y:100,precise:true});assert(Math.abs(s.transform.scale-1)<1e-10);assert(Math.abs(s.transform.x)<1e-10);assert(Math.abs(s.transform.y)<1e-10);
});
test('wheel zoom consumes magnitude against latest state and is reversible without I/O',()=>{
 const {env,s,calls,records}=setup();s.image={phase:'ready',record:records[0],objects:[]};s.transform={mode:'free',scale:1,x:0,y:0};
 assert.equal(typeof env.actions.wheelZoom,'function');
 env.actions.wheelZoom({dy:-30,x:100,y:100});const first=s.transform.scale;
 env.actions.wheelZoom({dy:-30,x:100,y:100});assert(s.transform.scale>first);
 env.actions.wheelZoom({dy:60,x:100,y:100});assert(Math.abs(s.transform.scale-1)<1e-10);assert.equal(calls.length,0);
 const before=s.transform;env.actions.wheelZoom({dy:0,x:100,y:100});assert.equal(s.transform,before);
});
(async()=>{let failed=0;for(const {name,run} of tests)try{await run();console.log('PASS: '+name);}catch(error){failed++;console.error('FAIL: '+name+'\n'+error.stack);}console.log('Performance behavior: '+(tests.length-failed)+'/'+tests.length+' checks passed');if(failed)process.exitCode=1;})();
