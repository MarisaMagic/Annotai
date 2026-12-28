const assert=require('node:assert/strict');
const model=require('../../annotation/gui/project_state');
const actions=require('../../annotation/gui/actions');
const notify=require('../../annotation/gui/notifications');
const gallery=require('../../annotation/gui/gallery');
const tests=[];const test=(name,fn)=>tests.push({name,fn});
function setup(){
    const s=model.initial();s.project={phase:'ready',key:'p',info:{workspace_root:'D:/p',management_directory:'D:/p/.annotai',project_id:'p'}};
    const records=['a','b','c'].map(id=>({image_id:id,content_version:'v',status:'ready',source_path:'D:/p/'+id+'.jpg',raw_width:100,raw_height:100}));
    s.browser={phase:'complete',records,revision:1,cursor:null};s.gallery=records;
    s.image={phase:'ready',record:records[0],objects:[]};s.follow={phase:'following'};
    const calls=[];const env={state:s,bounds:{width:200,height:200},route:{serverId:'private',sessionId:'caller'},Composer:{Focused:()=>false},Layout:{Focus(){throw Error('follow stole focus');}},changed:{Fire(){}},Images:{FromEncoded:()=>({})},selected:gallery.cache(16*1024*1024,()=>{}),thumbnails:gallery.cache(1024*1024,()=>{}),bridge:{async call(op,p){calls.push({op,p});if(op==='images.preview')return {encoded:[1],width:100,height:100};return {objects:[],revision:2,next_cursor:null};}}};env.actions=actions.create(env);
    const fixed={serverId:'private',targetId:'caller',root:'D:/p',management:'D:/p/.annotai',projectId:'p'};
    return {env,s,calls,records,fixed};
}
test('actual routed noncurrent Agent update follows a loaded image without focus moves',async()=>{
    const {env,s,fixed}=setup();
    await notify.deliver([env],fixed,{image_id:'b',content_version:'v'},{revision:2,status:'changed'},'annotations.apply');
    assert.equal(s.image.record.image_id,'b');assert.equal(s.follow.phase,'following');
});
test('manual view change exits follow; later events retained until explicit resume',async()=>{
    const {env,s,fixed}=setup();env.actions.editView(()=>{s.transform={mode:'free',scale:2,x:10,y:20};});
    assert.equal(s.follow.phase,'manual');
    await notify.deliver([env],fixed,{image_id:'b',content_version:'v'},{revision:2,status:'changed'},'annotations.apply');
    assert.equal(s.image.record.image_id,'a');assert.equal(s.transform.scale,2);
    await env.actions.toggleFollow();assert.equal(s.image.record.image_id,'b');
});
test('active draft or unresolved save cannot be switched by background completion',async()=>{
    for(const phase of ['submitting','resolving','error']){
        const {env,s,fixed}=setup();s.save={phase,request:{submission_id:'keep'}};
        await notify.deliver([env],fixed,{image_id:'b',content_version:'v'},{revision:2,status:'changed'},'annotations.apply');
        assert.equal(s.image.record.image_id,'a');assert.equal(s.save.request.submission_id,'keep');
    }
    const {env,s,fixed}=setup();s.interaction={phase:'draw',bbox:[1,1,5,5]};
    await notify.deliver([env],fixed,{image_id:'b',content_version:'v'},{revision:2,status:'changed'},'annotations.apply');assert.equal(s.image.record.image_id,'a');
});
test('manual navigation during automatic preview invalidates the late follow load',async()=>{
    const {env,s,fixed,records}=setup();let resolve;
    env.bridge.call=async(op,p)=>op==='images.preview'&&p.image_id==='b'?new Promise(r=>{resolve=r;}):op==='images.preview'?{encoded:[1],width:100,height:100}:{objects:[],revision:2,next_cursor:null};
    const pending=notify.deliver([env],fixed,{image_id:'b',content_version:'v'},{revision:2,status:'changed'},'annotations.apply');
    await env.actions.select(records[2]);resolve({encoded:[1],width:100,height:100});await pending;
    assert.equal(s.image.record.image_id,'c');assert.equal(s.follow.phase,'manual');
});
test('foreign route and stale content token cannot drive follow',async()=>{
    const {env,s,fixed}=setup();
    await notify.deliver([env],{...fixed,projectId:'other'},{image_id:'b',content_version:'v'},{revision:2},'annotations.apply');
    await notify.deliver([env],fixed,{image_id:'b',content_version:'old'},{revision:2},'annotations.apply');
    assert.equal(s.image.record.image_id,'a');
});
test('noncurrent conflict remains visible without being treated as successful follow progress',async()=>{
    const {env,s,fixed}=setup();
    await notify.deliver([env],fixed,{image_id:'b',content_version:'v'},{revision:2,status:'conflict',issues:[{code:'protected_object'}]},'annotations.apply');
    assert.equal(s.image.record.image_id,'a');assert(s.agentIssue);assert.equal(s.agentIssue.image_id,'b');assert.equal(s.agentIssue.status,'conflict');
    await env.actions.toggleFollow();assert.equal(s.image.record.image_id,'a');
});
(async()=>{for(const {name,fn} of tests){await fn();console.log('PASS: '+name);}console.log('Follow: '+tests.length+' checks passed');})().catch(e=>{console.error(e);process.exitCode=1;});
