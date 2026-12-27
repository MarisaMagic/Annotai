const assert=require('node:assert/strict');
const actions=require('../../annotation/gui/actions');
const model=require('../../annotation/gui/project_state');
function deferred(){let resolve;const promise=new Promise(r=>resolve=r);return {promise,resolve};}
function setup(){
    const s=model.initial();s.project={phase:'ready',key:'root|mgmt|p',info:{workspace_root:'D:/root',management_directory:'D:/mgmt',project_id:'p'}};
    const calls=[];const releases=[];
    const env={state:s,changed:{Fire(){}},Images:{FromEncoded(){return 'handle';},Release(h){releases.push(h);}},selected:require('../../annotation/gui/gallery').cache(100000,()=>{}),thumbnails:require('../../annotation/gui/gallery').cache(100000,()=>{}),bridge:{async call(op,payload,pid){calls.push({op,payload,pid});return {objects:[],revision:1,next_cursor:null};}},Dialog:{},Composer:{Focused(){return false;}},Layout:{Focus(){}},bounds:{width:200,height:200}};
    env.actions=actions.create(env);return {env,s,calls};
}
let checks=0;
async function check(name,fn){await fn();checks++;console.log('PASS: '+name);}
async function run(){
    await check('stale image preview after fast switch cannot replace newer image',async()=>{
        const {env,s}=setup();const a=deferred(),b=deferred();
        env.bridge.call=async(op,p)=>op==='images.preview'?(p.image_id==='a'?a.promise:b.promise):{objects:[],revision:1,next_cursor:null};
        const first=env.actions.select({image_id:'a',content_version:'va',status:'ready'});
        const second=env.actions.select({image_id:'b',content_version:'vb',status:'ready'});
        b.resolve({encoded:[1],width:10,height:10});await second;
        a.resolve({encoded:[1],width:10,height:10});await first;
        assert.equal(s.image.record.image_id,'b');assert.equal(s.image.phase,'ready');
    });
    await check('typing focus cannot delete selected box',async()=>{
        const {env,s,calls}=setup();env.Composer.Focused=()=>true;
        s.image={phase:'ready',record:{image_id:'a',content_version:'v'},objects:[{object_id:'x',version:1}]};s.interaction={phase:'idle',selected:'x'};
        env.actions.key({keyName:'Delete'});assert.equal(calls.length,0);
    });
    await check('unknown save retries query first then exact same submission once',async()=>{
        const {env,s,calls}=setup();s.image={phase:'ready',record:{image_id:'a',content_version:'v'},objects:[]};
        env.bridge.call=async(op,payload)=>{calls.push({op,payload});if(op==='annotations.apply')throw new Error('timeout');return {outcome:null};};
        env.actions.submit([{op:'create',category_id:'c',bbox:[1,2,3,4]}]);await Promise.resolve();await Promise.resolve();
        assert.equal(s.save.phase,'error');const request=JSON.stringify(s.save.request);
        env.actions.retry();await Promise.resolve();await Promise.resolve();await Promise.resolve();
        assert.equal(calls[1].op,'annotations.submission');assert.equal(calls[2].op,'annotations.apply');assert.equal(JSON.stringify(calls[2].payload),request);
    });
    await check('explicit path entry rejects over 200 without partial indexing',async()=>{
        const {env,calls}=setup();env.Dialog.PromptAsync=async()=>Array.from({length:201},(_,i)=>i+'.jpg').join('\n');
        assert.equal(typeof env.actions.indexPaths,'function');
        await env.actions.indexPaths();assert.equal(calls.length,0);
    });
    await check('native cancellation flag never submits changes',async()=>{
        const {env,s,calls}=setup();s.image={phase:'ready',record:{image_id:'a',content_version:'v',raw_width:100,raw_height:100},objects:[]};s.category='c';s.tool='draw';
        env.actions.pointer('down',{x:10,y:10,button:'left'},{scale:1,x:0,y:0});
        env.actions.pointer('move',{x:30,y:30},{scale:1,x:0,y:0});
        env.actions.pointer('up',{x:30,y:30,cancelled:true},{scale:1,x:0,y:0});
        assert.equal(calls.length,0);assert.equal(s.interaction.phase,'idle');
    });
    await check('object snapshot must load before image becomes editable',async()=>{
        const {env,s}=setup();const objects=deferred();
        env.bridge.call=async(op)=>op==='images.preview'?{encoded:[1],width:10,height:10}:objects.promise;
        const load=env.actions.select({image_id:'a',content_version:'v',status:'ready'});
        await Promise.resolve();await Promise.resolve();assert.equal(s.image.phase,'loading');
        objects.resolve({objects:[],revision:1,next_cursor:null});await load;assert.equal(s.image.phase,'ready');
    });
    await check('late older gallery page cannot replace latest selected page',async()=>{
        const {env,s}=setup();const first=deferred(),next=deferred();
        env.bridge.call=async(op,p)=>p.cursor?next.promise:first.promise;
        const old=env.actions.gallery();const newer=env.actions.gallery('next');
        next.resolve({images:[],revision:2,next_cursor:null});await newer;
        first.resolve({images:[{image_id:'wrong'}],revision:1,next_cursor:null});await old;
        assert.deepEqual(s.gallery,[]);assert.equal(s.galleryCursor,'next');
    });
    await check('recorded retry does not repaint its historical geometry',async()=>{
        const {env,s}=setup();s.image={phase:'ready',record:{image_id:'a',content_version:'v'},objects:[{object_id:'newer',bbox:[8,8,8,8]}]};
        const id=model.identity(s);s.save={...model.pending({submission_id:'old',image_id:'a',content_version:'v',operations:[]},id),phase:'error',info:s.project.info};
        env.bridge.call=async(op)=>op==='annotations.submission'?{outcome:{status:'changed',revision:1,current_revision:9,replayed:true,changed:[{object_id:'old'}],issues:[]}}:{objects:[{object_id:'newer',bbox:[9,9,9,9]}],revision:9,next_cursor:null};
        env.actions.retry();for(let i=0;i<8;i++)await Promise.resolve();
        assert.equal(s.image.objects[0].object_id,'newer');assert.deepEqual(s.image.objects[0].bbox,[9,9,9,9]);assert.equal(s.revision,9);
    });
    await check('background refresh preserves manual viewport and selected image',async()=>{
        const {env,s}=setup();s.image={phase:'ready',record:{image_id:'a',content_version:'v'},objects:[]};s.transform={mode:'free',scale:2,x:45,y:67};
        await env.actions.refreshImage(model.identity(s));
        assert.deepEqual(s.transform,{mode:'free',scale:2,x:45,y:67});assert.equal(s.image.record.image_id,'a');
    });
    console.log('GUI actions: '+checks+' checks passed');
}
run().catch(e=>{console.error(e);process.exitCode=1;});
