const assert=require('node:assert/strict');
const model=require('../../annotation/gui/project_state');
const actions=require('../../annotation/gui/actions');
const gallery=require('../../annotation/gui/gallery');
let workspace;try{workspace=require('../../annotation/gui/workspace');}catch{workspace={};}
let preferences;try{preferences=require('../../annotation/gui/project_preferences');}catch{preferences={};}
let owners;try{owners=require('../../annotation/gui/project_owners');}catch{owners={};}
const tests=[];const test=(name,run)=>tests.push({name,run});
function fixture(root='D:/project-a'){
    const s=model.initial(),calls=[],prompts=[];
    const env={state:s,route:{serverId:'private',sessionId:'session-a',directory:root},changed:{Fire(){}},Composer:{Directory:()=> 'D:/wrong-composer',Focused:()=>false},Layout:{Focus(){}},Dialog:{PromptAsync:async p=>{prompts.push(p);return 'D:/wrong-dialog';}},Images:{FromEncoded:()=>({})},selected:gallery.cache(16*1024*1024,()=>{}),thumbnails:gallery.cache(1024*1024,()=>{}),bridge:{async call(op,p,id){calls.push({op,p,id});if(op==='project.resolve')return {workspace_root:p.workspace_root,management_directory:p.management_directory||p.workspace_root+'/.annotai'};if(op==='project.open'||op==='project.create')return {project_id:'project-a',workspace_root:p.workspace_root,management_directory:p.management_directory||p.workspace_root+'/.annotai',schema_version:4,revision:0};return {categories:[],images:[],revision:0,next_cursor:null};}}};
    env.actions=actions.create(env);return {s,env,calls,prompts};
}
test('existing native workspace opens without any root or management prompts',async()=>{
    const {s,env,calls,prompts}=fixture();await env.actions.open(false);
    assert.equal(prompts.length,0);assert.equal(s.project.phase,'ready');assert.equal(s.project.info.workspace_root,'D:/project-a');
    assert(calls.every(c=>c.p.workspace_root==='D:/project-a'));assert(!calls.some(c=>c.op==='project.create'));
});
test('missing annotations are not created by opening a project and enable is explicit',async()=>{
    const {s,env,calls}=fixture();const base=env.bridge.call;
    env.bridge.call=async(op,p,id)=>{if(op==='project.open'){calls.push({op,p,id});throw Error('project_not_found: absent');}return base(op,p,id);};
    await env.actions.open(false);assert.equal(s.project.phase,'missing');assert(!calls.some(c=>c.op==='project.create'));
    await env.actions.open(true);assert.equal(s.project.phase,'ready');assert.equal(calls.filter(c=>c.op==='project.create').length,1);
});
test('legacy explicit different workspace cannot retarget current project',async()=>{
    const {s,env,calls}=fixture();await env.actions.open(false,{workspace_root:'D:/project-b',management_directory:null});
    assert(!calls.some(c=>c.p.workspace_root==='D:/project-b'));assert.notEqual(s.project.phase,'ready');
});
test('unresolved save and active gesture retain exact ownership during attempted project open',async()=>{
    for(const phase of ['submitting','resolving','error']){
        const {s,env,calls}=fixture();s.save={phase,request:{submission_id:'keep'}};const owner=s.save;await env.actions.open(false);assert.equal(s.save,owner);assert.equal(calls.length,0);
    }
    const {s,env,calls}=fixture();s.interaction={phase:'draw',bbox:[1,2,3,4]};const gesture=s.interaction;await env.actions.open(false);assert.equal(s.interaction,gesture);assert.equal(calls.length,0);assert.equal(model.canEvict(s),false);
});
test('late project open reply after route change cannot load or initialize another workspace',async()=>{
    const {s,env}=fixture();let resolve;const base=env.bridge.call;
    env.bridge.call=async(op,p,id)=>op==='project.open'?new Promise(r=>{resolve=r;}):base(op,p,id);
    const pending=env.actions.open(false);for(let i=0;i<6&&!resolve;i++)await Promise.resolve();
    env.route={serverId:'private',sessionId:'session-b',directory:'D:/project-b'};
    resolve({project_id:'a',workspace_root:'D:/project-a',management_directory:'D:/project-a/.annotai',schema_version:4,revision:0});await pending;
    assert.notEqual(s.project.phase,'ready');assert.equal(s.image.phase,'empty');
});
test('project reply with a different canonical root is refused before image reads',async()=>{
    const {s,env,calls}=fixture();const base=env.bridge.call;env.bridge.call=async(op,p,id)=>op==='project.open'?{project_id:'b',workspace_root:'D:/project-b',management_directory:'D:/project-b/.annotai',schema_version:4,revision:0}:base(op,p,id);
    await env.actions.open(false);assert.equal(s.project.phase,'error');assert(!calls.some(c=>c.op==='images.list'));
});
test('native draft entry creates only an empty same-workspace session and never sends prompt/model data',async()=>{
    assert.equal(typeof workspace.entry,'function');
    const calls=[],opened=[],panels=[];
    const tabs=[{id:'draft-a',kind:'draft',active:true,server:'private',directory:'D:/project-a'}];
    const services={Tabs:{List:()=>tabs,Open:spec=>{opened.push(spec);return 'tab-a';}},Sessions:{Routed:()=>null,List:()=>[]},Servers:{Current:()=> 'private',Endpoint:()=>({url:'http://127.0.0.1:28994',sameMachine:true})},Composer:{IsEmpty:()=>true},Layout:{OpenPanel:(...p)=>panels.push(p),OpenProject:(...p)=>calls.push(p)},Server:{IsLive:()=>true,CanWrite:()=>true,RequestAsync:async(...args)=>{calls.push(args);return {ok:true,json:{data:{id:args[2].id,location:{directory:'D:/project-a'}}}};}}};
    const entry=workspace.entry(services,{Fire(){}},'http://127.0.0.1:28994');await entry.start({server:'private',directory:'D:/project-a'});
    assert.equal(calls.length,1);assert.equal(calls[0][0],'POST');assert.equal(calls[0][1],'/api/session');
    assert.deepEqual(Object.keys(calls[0][2]).sort(),['id','location']);assert.equal(calls[0][2].location.directory,'D:/project-a');
    assert.equal(opened[0].server,'private');assert.equal(opened[0].sessionId,calls[0][2].id);assert.equal(panels[0][1].sessionId,calls[0][2].id);
});
test('draft entry preserves nonempty composer and never retargets after tab switch',async()=>{
    assert.equal(typeof workspace.entry,'function');
    let requests=0,resolve;const opened=[];const tabs=[{id:'draft-a',kind:'draft',active:true,server:'private',directory:'D:/a'}];let empty=false;
    const services={Tabs:{List:()=>tabs,Open:p=>{opened.push(p);return 'x';}},Sessions:{Routed:()=>null,List:()=>[]},Servers:{Current:()=> 'private',Endpoint:()=>({url:'http://127.0.0.1:28994',sameMachine:true})},Composer:{IsEmpty:()=>empty},Layout:{OpenPanel(){}},Server:{IsLive:()=>true,CanWrite:()=>true,RequestAsync:async()=>{requests++;return new Promise(r=>{resolve=r;});}}};
    const entry=workspace.entry(services,{Fire(){}},'http://127.0.0.1:28994');
    await entry.start({server:'private',directory:'D:/a'});assert.equal(requests,0);assert.equal(opened.length,0);
    empty=true;const pending=entry.start({server:'private',directory:'D:/a'});tabs[0]={id:'draft-b',kind:'draft',active:true,server:'private',directory:'D:/b'};
    resolve({ok:true,json:{data:{id:'new-session',location:{directory:'D:/a'}}}});await pending;assert.equal(opened.length,0);
});
test('example action navigates native project draft instead of opening its data in current editor',async()=>{
    const {env,s,calls}=fixture();env.exampleRoot='D:/examples/highway';const native=[];env.Layout.OpenDraft=p=>native.push(p);env.Tabs={List:()=>[]};
    await env.actions.openExample();assert.equal(calls.length,0);assert.equal(s.project.phase,'uninitialized');assert.equal(native[0].directory,'D:/examples/highway');assert.equal(native[0].serverKey,'private');
});
test('workspace preferences are server/root scoped persisted and bounded without dropping older mappings',()=>{
    assert.equal(typeof preferences.create,'function');let value={entries:[]};const store={Get:()=>value,Set:v=>{value=v;}};
    const prefs=preferences.create(store,()=>false);
    prefs.set('private','D:/a','D:/management-a');prefs.set('other','D:/a','D:/management-other');
    assert.equal(prefs.get('private','D:/a'),'D:/management-a');assert.equal(prefs.get('private','D:/b'),null);
    assert.equal(preferences.create(store,()=>false).get('other','D:/a'),'D:/management-other');
    for(let i=0;i<126;i++)prefs.set('private','D:/'+i,'D:/management/'+i);
    assert.throws(()=>prefs.set('private','D:/overflow','D:/management/overflow'),/limit/i);assert.equal(prefs.get('private','D:/a'),'D:/management-a');
});
test('management change refuses while any retained Human save or gesture owns that workspace',()=>{
    assert.equal(typeof preferences.create,'function');let value={entries:[]};let locked=false;
    const prefs=preferences.create({Get:()=>value,Set:v=>{value=v;}},()=>locked);
    prefs.set('private','D:/a','D:/m1');locked=true;
    assert.throws(()=>prefs.set('private','D:/a','D:/m2'),/pending|draft|busy/i);assert.equal(prefs.get('private','D:/a'),'D:/m1');
    prefs.set('private','D:/a','D:/m1');
});
test('GUI opens current root using shared saved management without prompting',async()=>{
    const {env,s,prompts}=fixture();env.preferences={get:()=> 'D:/management-a'};
    await env.actions.open(false);assert.equal(s.project.info.workspace_root,'D:/project-a');assert.equal(s.project.info.management_directory,'D:/management-a');assert.equal(prompts.length,0);
});
test('advanced settings keeps root fixed and commits management only after canonical validation',async()=>{
    const {env,s,prompts}=fixture();let management=null;
    env.preferences={get:()=>management,check(){},set(_s,_r,value){management=value;}};
    await env.actions.open(false);env.Dialog.PromptAsync=async p=>{prompts.push(p);return 'D:/advanced';};
    assert.equal(typeof env.actions.managementSettings,'function');await env.actions.managementSettings();
    assert.equal(prompts.length,1);assert.equal(s.project.info.workspace_root,'D:/project-a');assert.equal(s.project.info.management_directory,'D:/advanced');assert.equal(management,'D:/advanced');
});
test('stale shared management selection blocks old GUI data operations until reloaded',async()=>{
    const {env,s,calls}=fixture();let management=null;env.preferences={get:()=>management};
    await env.actions.open(false);management='D:/new-management';const before=calls.length;
    await env.actions.browse();assert.equal(calls.length,before);assert(s.message.includes('selection')||s.message.includes('management'));
});
test('native draft raw sidecar slot matches local server scope from Tabs service',async()=>{
    let requests=0;const opened=[];
    const services={Tabs:{List:()=>[{id:'d',kind:'draft',active:true,server:'local',directory:'D:/a'}],Open:p=>{opened.push(p);return 'tab';}},Sessions:{List:()=>[]},Servers:{Endpoint:()=>({url:'http://127.0.0.1:28994',sameMachine:true})},Composer:{IsEmpty:()=>true},Layout:{OpenPanel(){}},Server:{IsLive:()=>true,CanWrite:()=>true,RequestAsync:async(_m,_p,body)=>{requests++;return {ok:true,json:{data:{id:body.id,location:{directory:'D:/a'}}}};}}};
    const entry=workspace.entry(services,{Fire(){}},'http://127.0.0.1:28994');await entry.start({server:'sidecar',directory:'D:/a'});assert.equal(requests,1);assert.equal(opened[0].server,'local');
});
test('native project opener routes to host picker without editing current workspace state',()=>{
    const {env,s,calls}=fixture();const native=[];env.Layout.OpenProject=(...args)=>native.push(args);
    env.actions.addProject();assert.deepEqual(native[0],['private','workspace.add']);assert.equal(s.project.phase,'uninitialized');assert.equal(calls.length,0);
});
test('read-only host refuses GUI route and a retained callback cannot dispatch Human writes',async()=>{
    const services={Servers:{Current:()=> 'private',Endpoint:()=>({url:'http://127.0.0.1:28994',sameMachine:true})},Sessions:{Get:()=>({id:'s',serverId:'private',directory:'D:/a'})},Server:{IsLive:()=>true,CanWrite:()=>false}};
    assert.equal(workspace.route(services,{sessionId:'s',directory:'D:/a'},'http://127.0.0.1:28994'),null);
    const {s,env,calls}=fixture();let writable=true;env.canWrite=()=>writable;await env.actions.open(false);const before=calls.length;
    writable=false;await env.actions.open(true);assert.equal(calls.length,before);
});
test('GUI management selection change during resolve prevents old location initialization',async()=>{
    const {env,calls}=fixture();let management=null,resolve;env.preferences={get:()=>management};
    const base=env.bridge.call;let first=true;env.bridge.call=async(op,p,id)=>{if(first){first=false;calls.push({op,p});return new Promise(r=>{resolve=r;});}return base(op,p,id);};
    const pending=env.actions.open(true);management='D:/alternate';resolve({workspace_root:'D:/project-a',management_directory:'D:/project-a/.annotai'});await pending;
    assert(!calls.some(c=>c.op==='project.create'));
});
test('management change checks busy Human owners in another window and unlocks only after resolution',()=>{
    assert.equal(typeof owners.create,'function');let memory={owners:[]},persisted={entries:[]};
    const shared={Get:()=>memory,Set:v=>{memory=v;}};
    const first=owners.create(shared,'window-a'),second=owners.create(shared,'window-b');
    const settings=preferences.create({Get:()=>persisted,Set:v=>{persisted=v;}},(server,root)=>second.locked(server,root));
    first.publish([{serverId:'private',directory:'D:/a'}]);
    assert.throws(()=>settings.set('private','D:/a','D:/new'),/pending|draft/i);
    assert.equal(settings.get('private','D:/a'),null);first.publish([]);settings.set('private','D:/a','D:/new');assert.equal(settings.get('private','D:/a'),'D:/new');
});
test('missing project follows shared alternate selection and deferred reload runs after Human cancel',async()=>{
    const {env,s}=fixture();let management=null;env.preferences={get:()=>management};
    const base=env.bridge.call;env.bridge.call=async(op,p,id)=>op==='project.open'&&!p.management_directory.includes('alternate')?Promise.reject(Error('project_not_found: absent')):base(op,p,id);
    await env.actions.open(false);assert.equal(s.project.phase,'missing');management='D:/alternate';
    assert.equal(typeof env.actions.projectChanged,'function');await env.actions.projectChanged();assert.equal(s.project.info.management_directory,'D:/alternate');
    s.interaction={phase:'draw',bbox:[1,1,3,3]};management='D:/alternate-new';await env.actions.projectChanged();assert.equal(s.interaction.phase,'draw');
    await env.actions.cancel();assert.equal(s.project.info.management_directory,'D:/alternate-new');assert.equal(s.image.phase,'empty');
});
test('unknown empty-session retry identity survives offline error and another draft attempt',async()=>{
    let online=true,tab={id:'a',active:true,kind:'draft',server:'private',directory:'D:/a'};const posts=[];
    const services={Tabs:{List:()=>[tab],Open:()=> 'tab'},Composer:{IsEmpty:()=>true},Layout:{OpenPanel(){}},Servers:{Endpoint:()=>({url:'http://127.0.0.1:28994',sameMachine:true})},Server:{IsLive:()=>online,CanWrite:()=>true,RequestAsync:async(_m,_p,body)=>{posts.push(body);throw Error('timeout');}}};
    const entry=workspace.entry(services,{Fire(){}},'http://127.0.0.1:28994');
    await entry.start({server:'private',directory:'D:/a'});online=false;await entry.start({server:'private',directory:'D:/a'});
    online=true;tab={...tab,id:'b',directory:'D:/b'};await entry.start({server:'private',directory:'D:/b'});
    tab={...tab,id:'a',directory:'D:/a'};await entry.start({server:'private',directory:'D:/a'});
    assert.equal(posts[0].id,posts[2].id);assert.notEqual(posts[0].id,posts[1].id);
});
test('selection update while GUI is loading is consumed after old request completes',async()=>{
    const {env,s}=fixture();let management=null,resolve;env.preferences={get:()=>management};
    const base=env.bridge.call;let first=true;env.bridge.call=async(op,p,id)=>{if(first){first=false;return new Promise(r=>{resolve=r;});}return base(op,p,id);};
    const pending=env.actions.open(false);management='D:/new-management';await env.actions.projectChanged();
    assert.equal(s.projectSync.phase,'pending');resolve({workspace_root:'D:/project-a',management_directory:'D:/project-a/.annotai'});await pending;
    assert.equal(s.project.phase,'ready');assert.equal(s.project.info.management_directory,'D:/new-management');
});
test('successful Agent project creation notifies a missing GUI and does not create on open',async()=>{
    const {env,s,calls}=fixture();let exists=false;
    env.preferences={get:()=>null};
    env.bridge.call=async(op,p)=>{calls.push({op,p});if(op==='project.resolve')return {workspace_root:p.workspace_root,management_directory:'D:/project-a/.annotai'};if(op==='project.open'){if(!exists)throw Error('project_not_found: absent');return {project_id:'p',workspace_root:'D:/project-a',management_directory:'D:/project-a/.annotai',revision:0};}return {categories:[],images:[],revision:0,next_cursor:null};};
    await env.actions.open(false);exists=true;
    await require('../../annotation/gui/notifications').deliver([env],{serverId:'private',targetId:'session-a',root:'D:/project-a',management:'D:/project-a/.annotai',projectId:'p'},null,{project_id:'p'},'project.create');
    assert.equal(s.project.phase,'ready');assert(!calls.some(c=>c.op==='project.create'));
});
test('Agent reopening same ready project preserves manual viewport and selected image',async()=>{
    const {env,s,calls}=fixture();env.preferences={get:()=>null};await env.actions.open(false);s.transform={mode:'free',scale:2,x:30,y:40};
    const count=calls.length;
    await require('../../annotation/gui/notifications').deliver([env],{serverId:'private',targetId:'session-a',root:'D:/project-a',management:'D:/project-a/.annotai',projectId:'project-a'},null,{project_id:'project-a'},'project.open');
    assert.equal(calls.length,count);assert.equal(s.transform.scale,2);
});
test('resolved draft creations can be reclaimed without evicting unknown creation identity',async()=>{
    let tab={id:'unknown',active:true,kind:'draft',server:'private',directory:'D:/unknown'};const posts=[];
    const services={Tabs:{List:()=>[tab],Open:()=> 'tab'},Composer:{IsEmpty:()=>true},Layout:{OpenPanel(){}},Servers:{Endpoint:()=>({url:'http://127.0.0.1:28994',sameMachine:true})},Server:{IsLive:()=>true,CanWrite:()=>true,RequestAsync:async(_m,_p,body)=>{posts.push(body);if(body.location.directory==='D:/unknown')throw Error('timeout');return {ok:true,json:{data:{id:body.id,location:body.location}}};}}};
    const entry=workspace.entry(services,{Fire(){}},'http://127.0.0.1:28994');await entry.start({server:'private',directory:tab.directory});
    for(let i=0;i<40;i++){tab={...tab,id:'known'+i,directory:'D:/known'+i};await entry.start({server:'private',directory:tab.directory});}
    assert.equal(posts.length,41);tab={...tab,id:'unknown',directory:'D:/unknown'};await entry.start({server:'private',directory:tab.directory});assert.equal(posts.at(-1).id,posts[0].id);
});
(async()=>{for(const {name,run} of tests){await run();console.log('PASS: '+name);}console.log('Project entry: '+tests.length+' checks passed');})().catch(e=>{console.error(e);process.exitCode=1;});
