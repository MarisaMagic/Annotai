const assert = require('node:assert/strict');
let tools; try { tools = require('../../annotation/gui/tools'); } catch { tools = {}; }
let checks=0,failures=0;
async function check(name,fn){try{await fn();checks++;console.log('PASS: '+name);}catch(e){failures++;console.error('FAIL: '+name+' '+e.message);}}
const host=()=>({live:true,writable:true,launch:'http://127.0.0.1:28994',endpoint:{url:'http://127.0.0.1:28994',sameMachine:true},context:{sessionId:'caller',targetSessionId:'target',directory:'D:/data'},caller:{id:'caller',serverId:'private',directory:'D:/data'},target:{id:'target',serverId:'private',directory:'D:/data'},canonical:{workspace_root:'D:/data',management_directory:'D:/data/.annotai'},binding:{workspace_root:'D:/data',management_directory:'D:/data/.annotai',project_id:'p',generation:3}});
await check('requires actual private endpoint and same-machine live caller',()=>{
    assert.equal(tools.validateContext(host()).callerId,'caller');
    for(const mutate of [h=>h.live=false,h=>h.writable=false,h=>h.endpoint.sameMachine=false,h=>h.endpoint.url='http://127.0.0.1:1',h=>h.launch='',h=>{h.launch=h.endpoint.url='https://remote.example';},h=>{h.launch=h.endpoint.url='http://127.0.0.1:4096';},h=>h.caller=null,h=>h.target=null,h=>h.caller.serverId='other',h=>h.caller.id='target',h=>h.target.id='caller',h=>h.context.directory='D:/other',h=>h.caller.directory='D:/other',h=>h.target.directory='D:/other']){
        const h=host();mutate(h);assert.throws(()=>tools.validateContext(h));
    }
});
await check('canonical binding and generation mismatch never fall back to active image',()=>{
    assert.throws(()=>tools.validateContext({...host(),binding:null}));
    for(const field of ['workspace_root','management_directory']){const h=host();h.binding[field]='D:/other';assert.throws(()=>tools.validateContext(h));}
    const captured=tools.validateContext(host());
    assert.equal(tools.sameBinding(captured,{...captured}),true);
    for(const field of ['projectId','generation','callerId','targetId','serverId','root','management'])assert.equal(tools.sameBinding(captured,{...captured,[field]:'different'}),false);
});
await check('agent invocation has no Human flags and rejects authority injection',()=>{
    const b=require('../../annotation/gui/agent_bridge');
    assert.deepEqual(b.spec('D:/core.exe','annotations.apply',{},'p','r').args,[]);
    for(const payload of [{actor:'human'},{operations:[{protected:false}]},{command:'x'},{args:['--actor','human']}])assert.throws(()=>b.spec('D:/core.exe','annotations.apply',payload,'p','r'));
    assert.throws(()=>b.spec('core.exe','annotations.apply',{},'p','r'));
});
await check('query shapes bounded pages and rejects actor, arbitrary RPC and oversized payloads',()=>{
    assert.deepEqual(tools.queryPlan({kind:'images'}),{operation:'images.list',payload:{limit:50}});
    assert.equal(tools.queryPlan({kind:'history',image_id:'i',limit:12}).payload.limit,12);
    for(const args of [{kind:'images',limit:201},{kind:'images',actor:'human'},{kind:'system.info'},{kind:'objects'},{kind:'images',cursor:'x'.repeat(5000)}])assert.throws(()=>tools.queryPlan(args));
    assert.throws(()=>tools.boundedResult({objects:['x'.repeat(250001)]}));
});
await check('explicit schemas use unique names and never accept caller or actor overrides',()=>{
    const specs=tools.specs({});
    assert.deepEqual(specs.map(s=>s.name),['annotai_query','annotai_view','annotai_apply','annotai_dataset']);
    for(const s of specs){assert.equal(s.inputSchema.additionalProperties,false);assert.equal('actor' in s.inputSchema.properties,false);assert.equal('sessionId' in s.inputSchema.properties,false);}
});
function runtimeFixture(preferences){
    let active='D:/data';const calls=[],pending=[];
    const session={id:'caller',serverId:'private',directory:'D:/data'};
    const services={Sessions:{List:()=>[{...session}]},Servers:{Endpoint:()=>({url:'http://127.0.0.1:28994',sameMachine:true})},Server:{IsLive:()=>true,CanWrite:()=>true}};
    const bridge={async call(op,payload,id){calls.push({op,payload,id});if(op==='project.resolve')return {workspace_root:payload.workspace_root,management_directory:payload.management_directory||payload.workspace_root+'/.annotai'};if(op==='project.open'||op==='project.create')return {project_id:'p',workspace_root:payload.workspace_root,management_directory:payload.management_directory,revision:1};if(op==='annotations.apply')return await new Promise(resolve=>pending.push(resolve));return {project_id:id,images:[],next_cursor:null};}};
    const notifications=[];return {api:tools.create(services,bridge,'http://127.0.0.1:28994',(...a)=>notifications.push(a),preferences),calls,pending,session,notifications,context:{sessionId:'caller',targetSessionId:'caller',directory:'D:/data'}};
}
await check('real runtime fixes caller/project across await and rejects uninitialized calls',async()=>{
    const f=runtimeFixture();await assert.rejects(()=>f.api.query({kind:'images'},f.context));
    await f.api.dataset({action:'open'},f.context);
    await f.api.query({kind:'images',limit:1},f.context);
    assert.equal(f.calls.at(-1).payload.workspace_root,'D:/data');
    assert.equal(f.calls.at(-1).id,'p');
    await assert.rejects(()=>f.api.apply({mode:'changes',project_id:'other',submission_id:'s',image_id:'i',content_version:'v',operations:[]},f.context));
    const work=f.api.apply({mode:'changes',project_id:'p',submission_id:'s',image_id:'i',content_version:'v',operations:[]},f.context);
    for(let n=0;n<20&&!f.pending.length;n++)await Promise.resolve();
    f.session.directory='D:/other';f.pending[0]({project_id:'p',submission_id:'s',status:'changed'});await work;
    assert.equal(f.calls.at(-1).payload.workspace_root,'D:/data');
    assert.equal(f.notifications[0][0].root,'D:/data');
});
await check('unknown outcome sends once and propagates submission lookup instruction',async()=>{
    let runs=0;
    const b=require('../../annotation/gui/agent_bridge').create({RunAsync:async()=>{runs++;return {timedOut:true};}},'D:/core.exe');
    await assert.rejects(()=>b.call('annotations.apply',{submission_id:'same'},'p'),/unknown.*[Qq]uery/);
    assert.equal(runs,1);
    let request;
    const success=require('../../annotation/gui/agent_bridge').create({RunAsync:async spec=>{request=JSON.parse(spec.stdin);return {ok:true,stdout:JSON.stringify({version:1,request_id:request.request_id,ok:true,result:{project_id:'p'}})};}},'D:/core.exe');
    await success.call('project.open',{},'p');assert.match(request.request_id,/^agent-/);
});
await check('rebinding during await cannot signal old completion into new project generation',async()=>{
    const f=runtimeFixture();await f.api.dataset({action:'open'},f.context);
    const work=f.api.apply({mode:'changes',project_id:'p',submission_id:'s',image_id:'i',content_version:'v',operations:[]},f.context);
    for(let n=0;n<20&&!f.pending.length;n++)await Promise.resolve();
    await f.api.dataset({action:'open',management_directory:'D:/alternate'},f.context);
    f.pending[0]({project_id:'p',submission_id:'s',status:'changed'});await work;
    assert.equal(f.notifications.filter(n=>n[3]==='annotations.apply').length,0);
});
await check('malformed dataset initialization rejects supplied values before any host or core call',async()=>{
    const invalid=[];
    for(const action of ['create','open']){
        for(const field of ['project_id','management_directory','options']){
            for(const value of [false,0,'',[],null])invalid.push({action,[field]:value});
        }
        invalid.push({action,options:{path:'not-init'}},{action,options:'invalid'});
    }
    invalid.push(null,[],false,0,'',{action:false},{action:[]},{action:'unknown'},{action:'create',project_id:false,management_directory:false,options:false});
    for(const args of invalid){
        const f=runtimeFixture();let hostCalls=0;
        const api=tools.create({Sessions:{List(){hostCalls++;return [];}}},{call(){f.calls.push('core');}},'http://127.0.0.1:28994');
        await assert.rejects(()=>api.dataset(args,f.context),String(JSON.stringify(args)));
        assert.equal(hostCalls,0,'host read for '+JSON.stringify(args));
        assert.equal(f.calls.length,0,'core call for '+JSON.stringify(args));
    }
    const f=runtimeFixture();
    await f.api.dataset({action:'create'},f.context);
    assert.equal(f.calls.at(-1).op,'project.create');
    assert.equal(f.calls.at(-1).id,undefined);
    await f.api.dataset({action:'open',project_id:'p',management_directory:'D:/alternate',options:{}},f.context);
    assert.equal(f.calls.at(-1).id,'p');
    assert.equal(f.calls.at(-1).payload.management_directory,'D:/alternate');
});
await check('Agent bridge optional project identity omits only explicit absence',()=>{
    const b=require('../../annotation/gui/agent_bridge');
    for(const absent of [undefined,null])assert.equal('project_id' in JSON.parse(b.spec('D:/core.exe','project.open',{},absent,'r').stdin),false);
    for(const invalid of [false,0,'',[],{}])assert.throws(()=>b.spec('D:/core.exe','project.create',{},invalid,'r'));
    assert.equal(JSON.parse(b.spec('D:/core.exe','project.open',{},'p','r').stdin).project_id,'p');
});
await check('Agent open follows shared native workspace management and stale settings block existing binding',async()=>{
    let management='D:/shared-management';
    const preferences={get:()=>management,check(){},set(_s,_r,value){management=value;}};
    const f=runtimeFixture(preferences);await f.api.dataset({action:'open'},f.context);
    assert.equal(f.calls.at(-1).payload.management_directory,'D:/shared-management');
    management='D:/changed-by-human';await assert.rejects(()=>f.api.query({kind:'images'},f.context),/management|binding|selection/i);
});
await check('Agent cannot change shared management while retained Human draft owns workspace',async()=>{
    const f=runtimeFixture({get:()=> 'D:/shared',check(){throw Error('pending Human draft');},set(){throw Error('should not save');}});
    await assert.rejects(()=>f.api.dataset({action:'open',management_directory:'D:/other'},f.context),/pending Human draft/);
    assert(!f.calls.some(c=>c.op==='project.open'));
});
await check('selection changed during Agent resolve prevents creating old project location',async()=>{
    let management=null,resolve;const calls=[];
    const preferences={get:()=>management,check(){},set(){throw Error('must not save');}};
    const services={Sessions:{List:()=>[{id:'caller',serverId:'private',directory:'D:/data'}]},Servers:{Endpoint:()=>({url:'http://127.0.0.1:28994',sameMachine:true})},Server:{IsLive:()=>true,CanWrite:()=>true}};
    const bridge={call(op,p){calls.push(op);if(calls.length===1)return new Promise(r=>{resolve=r;});return Promise.resolve(op==='project.resolve'?{workspace_root:p.workspace_root,management_directory:p.management_directory||'D:/data/.annotai'}:{project_id:'p',workspace_root:'D:/data',management_directory:'D:/data/.annotai'});}};
    const api=tools.create(services,bridge,'http://127.0.0.1:28994',null,preferences);
    const pending=api.dataset({action:'create'},{sessionId:'caller',targetSessionId:'caller',directory:'D:/data'});
    management='D:/alternate';resolve({workspace_root:'D:/data',management_directory:'D:/data/.annotai'});
    await assert.rejects(()=>pending,/selection|management/);assert(!calls.includes('project.create'));
});
console.log('GUI tools: '+checks+' checks passed, '+failures+' failed');
if(failures)process.exitCode=1;
