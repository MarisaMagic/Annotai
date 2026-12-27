// Deferred core calls exercise production actions, not a replica of host input/rendering.
const assert = require('node:assert/strict');
const actions = require('../../annotation/gui/actions');
const model = require('../../annotation/gui/project_state');
const gallery = require('../../annotation/gui/gallery');
let notifications; try { notifications=require('../../annotation/gui/notifications'); } catch { notifications={}; }
function deferred() { let resolve, reject; const promise = new Promise((a,b) => { resolve=a; reject=b; }); return {promise,resolve,reject}; }
async function flush() { for(let i=0;i<12;i++) await Promise.resolve(); }
function setup() {
    const s=model.initial();
    s.project={phase:'ready',key:'root|management|p',info:{workspace_root:'D:/root',management_directory:'D:/management',project_id:'p'}};
    s.image={phase:'ready',record:{image_id:'a',content_version:'v',raw_width:100,raw_height:100,status:'ready'},objects:[{object_id:'x',version:1,category_id:'c',bbox:[10,10,40,40]}]};
    s.category='c';s.categories=[{category_id:'c',name:'original'}];s.transform={mode:'free',scale:1,x:0,y:0};s.history=[{revision:1,ordinal:0}];
    const calls=[],released=[];let next=0;
    const env={state:s,changed:{Fire(){}},Images:{FromEncoded(){return 'h'+(++next);}},selected:gallery.cache(16*1024*1024,h=>released.push(h)),thumbnails:gallery.cache(1024*1024,h=>released.push(h)),Composer:{Focused(){return false;},Directory(){return 'D:/root';}},Layout:{Focus(){}},Dialog:{},bounds:{width:200,height:200},bridge:{async call(op,payload){calls.push({op,payload});return {objects:[],categories:[],images:[],revision:1,next_cursor:null};}}};
    env.actions=actions.create(env);
    function failed() { s.save={...model.pending({submission_id:'stable',image_id:'a',content_version:'v',operations:[{op:'create',category_id:'c',bbox:[1,2,3,4]}]},model.identity(s)),phase:'error',info:s.project.info,message:'timeout'};s.interaction={phase:'error',bbox:[1,2,3,4]}; }
    return {env,s,calls,released,failed};
}
const tests=[];
function test(name,fn){tests.push({name,fn});}
function notifyIndex(env,record,revision=2) {
    env.route={serverId:'private',sessionId:'caller',directory:'D:/root'};
    return notifications.deliver([env],{serverId:'private',targetId:'caller',root:'D:/root',management:'D:/management',projectId:'p'},null,{entries:[record],revision},'images.index');
}
function sourceCore(env,calls,record) {
    env.bridge.call=async(op,payload)=>{
        calls.push({op,payload});
        if(op==='images.list')return {images:[record],revision:2,next_cursor:null};
        if(op==='images.preview')return {width:record.raw_width,height:record.raw_height,encoded:[1]};
        if(op==='annotations.list'){
            if(payload.content_version!==record.content_version)throw new Error('source_version_conflict');
            return {objects:[{object_id:'new-source-box'}],revision:2,next_cursor:null};
        }
        return {categories:[],revision:2,next_cursor:null};
    };
}
test('production index notification replaces old token pixels dimensions geometry and refreshes gallery',async()=>{
    const {env,s,calls}=setup(),transform=s.transform;
    const record={...s.image.record,content_version:'v2',raw_width:200,raw_height:300};sourceCore(env,calls,record);
    await notifyIndex(env,record);
    assert.equal(s.image.phase,'ready');assert.equal(s.image.record.content_version,'v2');assert.equal(s.image.preview.height,300);
    assert.equal(s.image.objects[0].object_id,'new-source-box');assert.equal(s.gallery[0].content_version,'v2');assert.equal(s.transform,transform);
    assert(!calls.some(c=>c.op==='annotations.list'&&c.payload.content_version==='v'));
});
test('production index unavailable null token clears old editable pixels and still updates gallery',async()=>{
    const {env,s,calls}=setup();env.selected.put('a','old-handle',400);
    const record={...s.image.record,content_version:null,status:'unavailable',reason:'source_missing'};sourceCore(env,calls,record);
    await notifyIndex(env,record);
    assert.equal(s.image.phase,'error');assert.equal(s.image.record.content_version,null);assert.equal(s.image.objects,undefined);
    assert.equal(env.selected.get('a'),undefined);assert.equal(s.gallery[0].status,'unavailable');assert(!calls.some(c=>c.op==='annotations.list'));
});
for(const phase of ['draw','submitting','error','resolving'])test('index during '+phase+' retains Human ownership and exposes pending source then resolves',async()=>{
    const {env,s,calls,failed}=setup();
    if(phase==='draw'){s.interaction={phase:'draw',bbox:[1,2,3,4]};}
    else {failed();s.save.phase=phase;}
    const owner=s.save,draft=s.interaction,epoch=s.editEpoch,id=model.identity(s);
    const record={...s.image.record,content_version:'v2',raw_width:200,raw_height:300};sourceCore(env,calls,record);
    await notifyIndex(env,record);
    assert.equal(s.save,owner);assert.equal(s.interaction,draft);assert.equal(s.editEpoch,epoch);assert.deepEqual(model.identity(s),id);
    assert.equal(s.sourceUpdate.record.content_version,'v2');assert.equal(s.gallery[0].content_version,'v2');
    env.actions.submit([]);assert(!calls.some(c=>c.op==='annotations.apply'));
    if(phase==='submitting'||phase==='resolving'){s.save={...owner,phase:'error'};}
    const base=env.bridge.call;env.bridge.call=async(op,p)=>{if(op==='annotations.submission'){calls.push({op,payload:p});return {outcome:null};}return base(op,p);};
    await env.actions.cancel();
    assert.equal(s.save.phase,'idle');assert.equal(s.image.phase,'ready');assert.equal(s.image.record.content_version,'v2');assert.equal(s.sourceUpdate,null);
    if(phase!=='draw')assert(calls.some(c=>c.op==='annotations.submission'));
});
test('same token production index refreshes current objects without resetting selection or viewport',async()=>{
    const {env,s,calls}=setup(),transform=s.transform;s.interaction.selected='x';const record={...s.image.record};sourceCore(env,calls,record);
    await notifyIndex(env,record);
    assert.equal(s.image.phase,'ready');assert.equal(s.image.objects[0].object_id,'new-source-box');assert.equal(s.transform,transform);assert.equal(s.interaction.selected,'x');
});
test('source reload completing after newer index cannot repaint previous token',async()=>{
    const {env,s,calls}=setup(),first=deferred();const v2={...s.image.record,content_version:'v2'},v3={...s.image.record,content_version:'v3'};
    sourceCore(env,calls,v3);const base=env.bridge.call;env.bridge.call=async(op,p)=>op==='images.preview'&&p.content_version==='v2'?first.promise:base(op,p);
    const old=notifyIndex(env,v2);await flush();await notifyIndex(env,v3);
    first.resolve({width:100,height:100,encoded:[2]});await old;
    assert.equal(s.image.record.content_version,'v3');assert.equal(s.image.phase,'ready');
});
test('index during actual submitting save retains owner then completion reloads new source',async()=>{
    const {env,s,calls}=setup(),apply=deferred();const record={...s.image.record,content_version:'v2',raw_width:200};
    sourceCore(env,calls,record);const base=env.bridge.call;env.bridge.call=async(op,p)=>op==='annotations.apply'?apply.promise:base(op,p);
    env.actions.submit([]);const owner=s.save,epoch=s.editEpoch;
    await notifyIndex(env,record);assert.equal(s.save,owner);assert.equal(s.editEpoch,epoch);
    apply.resolve({status:'changed',revision:2,issues:[]});await flush();await flush();
    assert.equal(s.save.phase,'saved');assert.equal(s.image.phase,'ready');assert.equal(s.image.record.content_version,'v2');
});
test('index during actual resolving lookup preserves owner until durable lookup releases source',async()=>{
    const {env,s,calls,failed}=setup(),lookup=deferred();failed();const record={...s.image.record,content_version:'v2'};
    sourceCore(env,calls,record);const base=env.bridge.call;env.bridge.call=async(op,p)=>op==='annotations.submission'?lookup.promise:base(op,p);
    const cancel=env.actions.cancel(),owner=s.save,epoch=s.editEpoch;
    await notifyIndex(env,record);assert.equal(s.save,owner);assert.equal(s.editEpoch,epoch);assert.equal(s.image.record.content_version,'v');
    lookup.resolve({outcome:null});await cancel;
    assert.equal(s.save.phase,'idle');assert.equal(s.image.record.content_version,'v2');assert.equal(s.image.phase,'ready');
});
test('new source preview failure still refreshes gallery and cannot leave old geometry editable',async()=>{
    const {env,s,calls}=setup();const record={...s.image.record,content_version:'v2'};
    sourceCore(env,calls,record);const base=env.bridge.call;env.bridge.call=async(op,p)=>{if(op==='images.preview'&&p.max_side===undefined)throw new Error('source_changed');return base(op,p);};
    await notifyIndex(env,record);
    assert.equal(s.image.phase,'error');assert.equal(s.image.objects,undefined);assert.equal(s.gallery[0].content_version,'v2');
});
test('source load invalidated by editing epoch stays explicitly unavailable and can refresh again',async()=>{
    const {env,s,calls}=setup(),preview=deferred();const record={...s.image.record,content_version:'v2'};
    sourceCore(env,calls,record);const base=env.bridge.call;let first=true;
    env.bridge.call=async(op,p)=>{if(op==='images.preview'&&p.max_side===undefined&&first){first=false;return preview.promise;}return base(op,p);};
    const task=notifyIndex(env,record);await flush();model.touch(s);
    preview.resolve({width:100,height:100,encoded:[1]});await task;
    assert.equal(s.image.phase,'error');assert.equal(s.sourceUpdate.phase,'pending');
    await env.actions.refresh();assert.equal(s.image.phase,'ready');assert.equal(s.image.record.content_version,'v2');assert.equal(s.sourceUpdate,null);
});
test('notification refuses other project and targeted source completion cannot repaint switched image',async()=>{
    const {env,s,calls}=setup(),preview=deferred();const record={...s.image.record,content_version:'v2'};
    sourceCore(env,calls,record);env.route={serverId:'private',sessionId:'caller'};
    await notifications.deliver([env],{serverId:'other',targetId:'caller',root:'D:/root',management:'D:/management',projectId:'p'},null,{entries:[record]},'images.index');
    assert.equal(calls.length,0);
    const base=env.bridge.call;env.bridge.call=async(op,p)=>op==='images.preview'&&p.max_side===undefined?preview.promise:base(op,p);
    const task=notifyIndex(env,record);await flush();
    s.generation++;s.image={phase:'ready',record:{image_id:'b',content_version:'vb'},objects:[{object_id:'b-box'}]};
    preview.resolve({width:100,height:100,encoded:[1]});await task;
    assert.equal(s.image.record.image_id,'b');assert.equal(s.image.objects[0].object_id,'b-box');
});
test('Agent conflict notification preserves resolving Human owner and gesture while surfacing conflict-only outcome',async()=>{
    const {env,s,failed}=setup();failed();s.save.phase='resolving';const owner=s.save,draft=s.interaction,epoch=s.editEpoch;
    await env.actions.externalUpdate(model.identity(s),{status:'conflict',revision:1,issues:[{code:'protected_object'}],submission_id:'agent'});
    assert.equal(s.save,owner);assert.equal(s.interaction,draft);assert.equal(s.editEpoch,epoch);assert.equal(s.externalUpdate.submission_id,'agent');
    await env.actions.externalUpdate(model.identity(s),{conflicts:2,failed:1,images:[]});
    assert.equal(s.externalUpdate.issues,3);assert.equal(s.externalUpdate.status,'dataset');assert.equal(s.save,owner);
});
test('external update badge cannot leak into a later selected image',async()=>{
    const {env,s}=setup();s.externalUpdate={status:'conflict',issues:1};
    env.bridge.call=async op=>op==='images.preview'?{width:100,height:100,encoded:[1]}:{objects:[],revision:1,next_cursor:null};
    await env.actions.select({image_id:'b',content_version:'vb',status:'ready'});
    assert.equal(s.externalUpdate,null);
});
for(const error of ['source_changed','image_unavailable: missing','source_version_conflict']) test('known null lookup permits discard and reindex after '+error,async()=>{
    const {env,s,calls,failed}=setup();failed();
    env.bridge.call=async(op,payload)=>{calls.push({op,payload});if(op==='annotations.submission')return {outcome:null};if(op==='annotations.list')throw new Error(error);return {entries:[],images:[],revision:2,next_cursor:null};};
    await env.actions.cancel();
    assert.equal(s.save.phase,'idle');assert.equal(s.image.phase,'error');assert.match(s.image.message,new RegExp(error.split(':')[0]));
    assert.equal(s.interaction.phase,'idle');
    await env.actions.indexBatch(['D:/owned/new.jpg'],model.identity(s));assert(calls.some(c=>c.op==='images.index'));
});
test('committed apply followed by reload failure retains known outcome without save trap',async()=>{
    const {env,s}=setup();const outcome={status:'changed',revision:2,issues:[],submission_id:'saved'};
    env.bridge.call=async(op)=>{if(op==='annotations.apply')return outcome;throw new Error('source_changed');};
    env.actions.submit([{op:'create',category_id:'c',bbox:[1,2,3,4]}]);await flush();
    assert.equal(s.save.phase,'saved');assert.deepEqual(s.save.outcome,outcome);assert.equal(s.image.phase,'error');assert.equal(s.interaction.phase,'idle');
});
test('failed lookup keeps unknown draft and retry identity',async()=>{
    const {env,s,failed}=setup();failed();env.bridge.call=async()=>{throw new Error('storage_busy');};
    await env.actions.cancel();assert.equal(s.save.phase,'error');assert.equal(s.save.request.submission_id,'stable');assert.deepEqual(s.interaction.bbox,[1,2,3,4]);
});
for(const phase of ['lookup','reload']) test('resolving '+phase+' excludes retry repeated cancel navigation mutation and eviction',async()=>{
    const {env,s,calls,failed}=setup();failed();const lookup=deferred(),reload=deferred();
    env.bridge.call=async(op,payload)=>{calls.push({op,payload});if(op==='annotations.submission')return lookup.promise;if(op==='annotations.list')return reload.promise;return {};};
    const cancel=env.actions.cancel();
    if(phase==='reload'){lookup.resolve({outcome:null});await flush();}
    assert.equal(s.save.phase,'resolving');const owner=s.save;
    env.actions.retry();await env.actions.cancel();await env.actions.select({image_id:'b',content_version:'vb',status:'ready'});
    await env.actions.indexBatch(['new.jpg'],model.identity(s));env.actions.submit([]);await env.actions.refresh();await env.actions.export();
    assert.equal(s.save,owner);assert.equal(s.image.record.image_id,'a');
    assert.equal(model.canEvict(s),false);
    assert.equal(calls.filter(c=>c.op==='annotations.submission').length,1);assert(!calls.some(c=>['annotations.apply','images.index','images.preview','coco.export'].includes(c.op)));
    lookup.resolve({outcome:null});reload.resolve({objects:[],revision:1,next_cursor:null});await cancel;assert.equal(s.save.phase,'idle');
});
for(const phase of ['lookup','reload']) test('late cancel '+phase+' cannot alter a replaced owner/image',async()=>{
    const {env,s,calls,failed}=setup();failed();const lookup=deferred(),reload=deferred();
    env.bridge.call=async(op,payload)=>{calls.push({op,payload});return op==='annotations.submission'?lookup.promise:reload.promise;};
    const task=env.actions.cancel();if(phase==='reload'){lookup.resolve({outcome:null});await flush();}
    s.generation++;s.image={phase:'ready',record:{image_id:'b',content_version:'vb'},objects:[]};const newer={phase:'submitting',request:{submission_id:'new'}};s.save=newer;s.interaction={phase:'submitting',bbox:[7,7,7,7]};
    lookup.resolve({outcome:null});reload.resolve({objects:[{object_id:'old'}],revision:1,next_cursor:null});await task;
    assert.equal(s.save,newer);assert.equal(s.image.record.image_id,'b');assert.deepEqual(s.interaction.bbox,[7,7,7,7]);
    if(phase==='lookup')assert(!calls.some(c=>c.op==='annotations.list'));
});
for(const tool of ['draw','move','resize']) test('delayed manual refresh preserves new '+tool+' draft viewport and history',async()=>{
    const {env,s,calls}=setup();const categories=deferred();env.bridge.call=async(op,payload)=>{calls.push({op,payload});if(op==='categories.list')return categories.promise;return {objects:[],images:[],revision:1,next_cursor:null};};
    const task=env.actions.refresh();s.tool=tool==='draw'?'draw':'select';if(tool==='resize')s.interaction={phase:'idle',selected:'x'};
    env.actions.pointer('down',{x:tool==='resize'?50:20,y:tool==='resize'?50:20,button:'left'},{scale:1,x:0,y:0});env.actions.pointer('move',{x:60,y:65},{scale:1,x:0,y:0});
    const draft=JSON.parse(JSON.stringify(s.interaction));const transform=s.transform;const history=s.history;
    categories.resolve({categories:[{category_id:'other',name:'stale'}],revision:1,next_cursor:null});await task;
    assert.deepEqual(s.interaction,draft);assert.equal(s.interaction.phase,tool);assert.equal(s.transform,transform);assert.equal(s.history,history);assert.equal(s.category,'c');assert.equal(s.categories[0].name,'original');assert(!calls.some(c=>c.op==='annotations.apply'));
});
test('targeted refresh started before save cannot overwrite committed snapshot or draft',async()=>{
    const {env,s}=setup();const old=deferred(),apply=deferred();let lists=0;
    env.bridge.call=async(op)=>{if(op==='annotations.list')return ++lists===1?old.promise:{objects:[{object_id:'new',bbox:[3,3,3,3]}],revision:2,next_cursor:null};if(op==='annotations.apply')return apply.promise;return {history:[],revision:2,next_cursor:null};};
    const refresh=env.actions.refreshImage(model.identity(s));env.actions.submit([{op:'create',category_id:'c',bbox:[1,2,3,4]}]);const owner=s.save;
    old.resolve({objects:[{object_id:'stale'}],revision:1,next_cursor:null});await refresh;assert.equal(s.save,owner);assert.equal(s.image.objects[0].object_id,'x');
    apply.resolve({status:'changed',revision:2,issues:[]});await flush();assert.equal(s.image.objects[0].object_id,'new');
});
test('all eight square visible thumbnails fit cache and page replacement releases every handle',async()=>{
    const {env,s,released}=setup();const records=Array.from({length:8},(_,i)=>({image_id:'image'+i,content_version:'v',status:'ready'}));
    env.bridge.call=async(op,p)=>op==='images.list'?{images:records,revision:1,next_cursor:null}:{width:p.max_side,height:p.max_side,encoded:[1]};
    await env.actions.gallery();assert.equal(env.thumbnails.bytes(),8*160*160*4);for(const r of records)assert(env.thumbnails.get(r.image_id));assert.equal(released.length,0);
    env.bridge.call=async()=>({images:[],revision:1,next_cursor:null});
    await env.actions.gallery('next');assert.equal(released.length,8);assert.equal(env.thumbnails.bytes(),0);
});
test('manual refresh object read loses ownership when a later gesture starts',async()=>{
    const {env,s}=setup();const objects=deferred();
    env.bridge.call=async(op)=>op==='categories.list'?{categories:s.categories,revision:1,next_cursor:null}:objects.promise;
    const refresh=env.actions.refresh();await flush();s.tool='draw';env.actions.pointer('down',{x:20,y:20,button:'left'},{scale:1,x:0,y:0});env.actions.pointer('move',{x:60,y:65},{scale:1,x:0,y:0});
    const draft=s.interaction;const history=s.history;
    objects.resolve({objects:[],revision:1,next_cursor:null});await refresh;
    assert.equal(s.interaction,draft);assert.equal(s.image.objects[0].object_id,'x');assert.equal(s.history,history);
});
for(const phase of ['lookup','apply','reload'])test('late save '+phase+' retains newer attempt ownership and skips old effects',async()=>{
    const {env,s,calls,failed}=setup();failed();const lookup=deferred(),apply=deferred(),reload=deferred();
    env.bridge.call=async(op,payload)=>{calls.push({op,payload});if(op==='annotations.submission')return lookup.promise;if(op==='annotations.apply')return apply.promise;return reload.promise;};
    const retry=env.actions.retry();
    if(phase!=='lookup'){lookup.resolve({outcome:null});await flush();}
    if(phase==='reload'){apply.resolve({status:'changed',revision:2,issues:[]});await flush();}
    const replacement={phase:'resolving',request:{submission_id:'new'}};s.save=replacement;s.generation++;s.image={phase:'ready',record:{image_id:'b',content_version:'vb'},objects:[{object_id:'new'}]};
    lookup.resolve({outcome:null});apply.resolve({status:'changed',revision:2,issues:[]});reload.resolve({objects:[{object_id:'old'}],revision:2,next_cursor:null});await retry;
    assert.equal(s.save,replacement);assert.equal(s.image.objects[0].object_id,'new');
    if(phase==='lookup')assert(!calls.some(c=>c.op==='annotations.apply'));
    if(phase!=='reload')assert(!calls.some(c=>c.op==='annotations.list'));
});
test('known committed lookup plus failed reload resolves without losing outcome',async()=>{
    const {env,s,failed}=setup();failed();const outcome={status:'changed',revision:3,issues:[]};
    env.bridge.call=async(op)=>{if(op==='annotations.submission')return {outcome};throw new Error('source_version_conflict');};
    await env.actions.cancel();assert.equal(s.save.phase,'idle');assert.deepEqual(s.save.resolution.outcome,outcome);assert.deepEqual(s.image.resolution.outcome,outcome);
});
test('missing and failed or evicted thumbnails never pretend to be loading',async()=>{
    assert.equal(gallery.thumbnailState({phase:'ready'},null,null),'Evicted');
    assert.equal(gallery.thumbnailState({phase:'error'},null,null),'Error');
    assert.equal(gallery.thumbnailState(undefined,null,null),'Unavailable');
    assert.equal(gallery.thumbnailState({phase:'ready'},{handle:'x'},{status:'failed'}),'Error');
});
(async()=>{let failed=0;for(const t of tests)try{await t.fn();console.log('PASS: '+t.name);}catch(e){failed++;console.error('FAIL: '+t.name+'\n'+e.stack);}console.log('GUI recovery: '+(tests.length-failed)+'/'+tests.length+' checks passed');if(failed)process.exitCode=1;})();
