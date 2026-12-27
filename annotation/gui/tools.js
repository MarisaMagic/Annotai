const authority=require('./agent_bridge');
function path(value){return String(value||'').replace(/^\\\\\?\\/,'').replace(/\\/g,'/').replace(/\/$/,'').replace(/^([A-Z]):/,(_,d)=>d.toLowerCase()+':');}
function equalPath(a,b){return path(a)===path(b);}
function privateEndpoint(url){return /^http:\/\/127\.0\.0\.1:(\d+)\/?$/.test(url||'') && ![80,4096,28894,49374].includes(Number(url.match(/:(\d+)\/?$/)[1]));}
function fields(value,allowed,required=[]){
    if(!value || typeof value!=='object' || Array.isArray(value))throw new Error('Expected an object.');
    authority.noAuthority(value);
    if(Object.keys(value).some(k=>!allowed.includes(k)))throw new Error('Unknown tool field.');
    for(const k of required)if(value[k]===undefined || value[k]===null || value[k]==='')throw new Error('Required field: '+k);
    return value;
}
function text(value){if(typeof value!=='string'||!value.trim()||value.length>4096||/[\x00-\x1f]/.test(value))throw new Error('Invalid text or ID.');return value;}
exports.validateContext=h=>{
    if(!h.live||!h.writable||!privateEndpoint(h.launch)||!h.endpoint||!h.endpoint.sameMachine||h.endpoint.url.replace(/\/$/,'')!==h.launch.replace(/\/$/,''))throw new Error('Annotation tools require the explicit same-machine private launch endpoint.');
    const c=h.context,a=h.caller,t=h.target;
    if(!c||!a||!t||a.id!==c.sessionId||t.id!==c.targetSessionId||!a.serverId||a.serverId!==t.serverId)throw new Error('Caller and target session identity mismatch.');
    if(!equalPath(c.directory,a.directory)||!equalPath(t.directory,a.directory))throw new Error('Caller/target workspace mismatch.');
    const b=h.binding,l=h.canonical;
    if(!b||!b.project_id||!l||!equalPath(l.workspace_root,b.workspace_root)||!equalPath(l.management_directory,b.management_directory))throw new Error('Explicit initialized canonical annotation project binding required. Use dataset open/create.');
    return Object.freeze({callerId:a.id,targetId:t.id,serverId:a.serverId,root:b.workspace_root,management:b.management_directory,projectId:b.project_id,generation:b.generation});
};
exports.sameBinding=(a,b)=>!!a&&!!b&&['callerId','targetId','serverId','root','management','projectId','generation'].every(k=>a[k]===b[k]);
exports.boundedResult=value=>{if(JSON.stringify(value).length>250000)throw new Error('Result exceeds 250000 characters; request a smaller explicit page/selection. Mutation may have committed: query submission before retry.');return value;};
exports.queryPlan=args=>{
    fields(args,['kind','image_id','content_version','submission_id','cursor','limit'],['kind']);
    const operations={project:'project.open',images:'images.list',classes:'categories.list',objects:'annotations.list',history:'annotations.history',conflicts:'annotations.conflicts',submission:'annotations.submission'};
    const operation=operations[args.kind];if(!operation)throw new Error('Unknown query kind.');
    const payload={};
    if(['objects','history','conflicts'].includes(args.kind))payload.image_id=text(args.image_id);
    if(args.kind==='objects')payload.content_version=text(args.content_version);
    if(args.kind==='submission')payload.submission_id=text(args.submission_id);
    if(!['project','submission'].includes(args.kind)){
        const limit=args.limit===undefined?50:args.limit;if(!Number.isInteger(limit)||limit<1||limit>200)throw new Error('Page limit is 1–200.');payload.limit=limit;
        if(args.cursor!==undefined&&args.cursor!==null)payload.cursor=text(args.cursor);
    }
    return {operation,payload};
};
const string={type:'string',minLength:1,maxLength:4096};
function schema(properties,required){return {type:'object',properties,required,additionalProperties:false};}
const bbox={type:'array',items:{type:'number'},minItems:4,maxItems:4,description:'Raw pixels [x,y,width,height], not preview coordinates.'};
const external=schema({namespace:string,id:string},['namespace','id']);
const change={oneOf:[schema({op:{const:'create'},category_id:string,bbox,origin:schema({external,source_label:string,model_score:{type:'number',minimum:0,maximum:1}},[])},['op','category_id','bbox']),schema({op:{const:'update'},object_id:string,expected_version:{type:'integer',minimum:1},category_id:string,bbox},['op','object_id','expected_version','category_id','bbox']),schema({op:{const:'delete'},object_id:string,expected_version:{type:'integer',minimum:1}},['op','object_id','expected_version'])]};
const datasetOptions=schema({paths:{type:'array',maxItems:200,items:string},operations:{type:'array',maxItems:200,description:'Category operations: create {op,name,external?}, rename {op,category_id,expected_version,name}, delete {op,category_id,expected_version}. Human-used categories remain protected.',items:{type:'object'}},path:string,image_root:string,source_namespace:string,submission_id:string,images:{type:'array',maxItems:200,items:schema({external_id:{type:'integer',minimum:0},image_id:string,content_version:string},['external_id','image_id','content_version'])},categories:{type:'array',maxItems:200,items:schema({external_id:{type:'integer',minimum:0},category_id:string},['external_id','category_id'])},image_ids:{type:'array',maxItems:200,items:string},destination:string},[]);
exports.specs=runtime=>[
    {name:'annotai_query',description:'Read the explicitly bound annotation project: paged images/classes/objects/history/conflicts or durable submission lookup. IDs and raw source tokens are explicit, never the active image.',inputSchema:schema({kind:{enum:['project','images','classes','objects','history','conflicts','submission']},image_id:string,content_version:string,submission_id:string,cursor:string,limit:{type:'integer',minimum:1,maximum:200}},['kind']),call:(a,c)=>runtime.query(a,c)},
    {name:'annotai_view',description:'Send one indexed image overview or raw-pixel crop to the configured model (not passive display). Optional saved-core box overlay; bounded output may downsample. Metadata gives exact raw origin/scale. Requires authorized image data flow.',inputSchema:schema({image_id:string,content_version:string,max_side:{type:'integer',minimum:1,maximum:4096},crop:schema({x:{type:'integer',minimum:0},y:{type:'integer',minimum:0},width:{type:'integer',minimum:1},height:{type:'integer',minimum:1}},['x','y','width','height']),overlay:{type:'boolean'}},['image_id','content_version']),call:(a,c)=>runtime.view(a,c)},
    {name:'annotai_apply',description:'Default-Agent small box edits, undo, or one explicit core FileBatch JSON file (≤1 MiB). Human protection remains authoritative. Stable submission ID mandatory inline. Unknown timeout: query submission, never blindly duplicate. No long inference here.',inputSchema:schema({mode:{enum:['changes','file','undo']},project_id:string,submission_id:string,image_id:string,content_version:string,operations:{type:'array',maxItems:200,items:change},path:string,revision:{type:'integer',minimum:0},ordinal:{type:'integer',minimum:0}},['mode','project_id']),call:(a,c)=>runtime.apply(a,c)},
    {name:'annotai_dataset',description:'Explicit create/open caller-workspace project; index selected paths, create/rename classes, inspect COCO manifest, import with explicit bindings, export selected IDs to a NEW directory, or check project. inspect_coco supplies paths/external IDs for ordinary index/classes preparation; import rereads authoritative original COCO. No scans or overwrite.',inputSchema:schema({action:{enum:['create','open','check','index','classes','inspect_coco','import_coco','export_coco']},project_id:string,management_directory:string,options:datasetOptions},['action']),call:(a,c)=>runtime.dataset(a,c)},
];
exports.create=function(services,bridge,launch,notify){
    const bindings=new Map(),opening=new Map();let generation=0;
    const key=h=>[h.caller.serverId,h.caller.id,path(h.caller.directory)].join('|');
    function host(context){
        const sessions=services.Sessions.List({server:'*'});
        const callers=sessions.filter(s=>s.id===context.sessionId);
        const targets=sessions.filter(s=>s.id===context.targetSessionId);
        if(callers.length!==1||targets.length!==1)throw new Error('Actual caller/target session unavailable or ambiguous; wait for native session context.');
        const caller={...callers[0]},target={...targets[0]};
        return {context:{...context},caller,target,endpoint:services.Servers.Endpoint(caller.serverId),launch,live:services.Server.IsLive(),writable:services.Server.CanWrite()};
    }
    async function canonical(h,management){
        const loc=await bridge.call('project.resolve',{workspace_root:h.caller.directory,management_directory:management||null});
        for(const directory of [h.context.directory,h.target.directory]){
            const other=await bridge.call('project.resolve',{workspace_root:directory,management_directory:management||null});
            if(!equalPath(loc.workspace_root,other.workspace_root)||!equalPath(loc.management_directory,other.management_directory))throw new Error('Canonical caller/target workspace mismatch.');
        }
        return loc;
    }
    async function capture(context){
        const h=host(context),binding=bindings.get(key(h));
        // Validate endpoint/session before any filesystem/core read.
        exports.validateContext({...h,canonical:binding,binding});
        const loc=await canonical(h,binding.management_directory);
        const fixed=exports.validateContext({...h,canonical:loc,binding});
        if(bindings.get(key(h))!==binding)throw new Error('Project binding changed during initialization.');
        return {fixed,binding,loc,bindingKey:key(h)};
    }
    function call(c,operation,payload){
        if(bindings.get(c.bindingKey)!==c.binding)throw new Error('Stale project binding; open/query the explicit project again.');
        return bridge.call(operation,{...payload,workspace_root:c.fixed.root,management_directory:c.fixed.management},c.fixed.projectId);
    }
    function finish(c,result,image,operation){
        // Commit result belongs to captured context even if GUI/session changed. Refresh never follows it.
        if(notify && bindings.get(c.bindingKey)===c.binding)notify(c.fixed,image,result,operation);
        return exports.boundedResult(result);
    }
    const api={
        async query(args,context){const plan=exports.queryPlan(args),c=await capture(context);return exports.boundedResult(await call(c,plan.operation,plan.payload));},
        async view(args,context){
            fields(args,['image_id','content_version','max_side','crop','overlay'],['image_id','content_version']);
            const c=await capture(context);const result=await call(c,'images.view',args);
            const bytes=result.encoded;delete result.encoded;
            // Psychoscript has no Node Buffer. Convert bounded bytes with the language-only encoder.
            return {text:JSON.stringify({...result,data_flow:'Explicit image input to configured model; raw = origin + returned_pixel * raw_per_preview.'}),image:base64(bytes),mimeType:'image/'+result.format};
        },
        async apply(args,context){
            fields(args,['mode','project_id','submission_id','image_id','content_version','operations','path','revision','ordinal'],['mode','project_id']);
            const c=await capture(context);if(args.project_id!==c.fixed.projectId)throw new Error('Explicit project mismatch.');
            let operation,payload;
            if(args.mode==='file'){fields(args,['mode','project_id','path'],['path']);operation='annotations.apply_file';payload={path:text(args.path)};}
            else {
                const allowed=args.mode==='changes'?['operations']:args.mode==='undo'?['revision','ordinal']:null;
                if(!allowed)throw new Error('Unknown apply mode.');
                fields(args,['mode','project_id','submission_id','image_id','content_version',...allowed],['submission_id','image_id','content_version',...allowed]);
                payload={submission_id:text(args.submission_id),image_id:text(args.image_id),content_version:text(args.content_version)};
                for(const k of allowed)payload[k]=args[k];
                operation=args.mode==='changes'?'annotations.apply':'annotations.undo';
            }
            // No automatic retry, including file route. Durable submission lookup is a separate query.
            const result=await call(c,operation,payload);
            return finish(c,result,args.mode==='file'?{image_id:result.image_id,content_version:result.content_version}:{image_id:args.image_id,content_version:args.content_version},operation);
        },
        async dataset(args,context){
            fields(args,['action','project_id','management_directory','options'],['action']);
            const options=args.options||{};
            if(['open','create'].includes(args.action)){
                fields(options,[]);
                const h=host(context),k=key(h);
                if(opening.has(k))throw new Error('Project binding initialization already in progress.');
                if(bindings.size+opening.size>=3&&!bindings.has(k))throw new Error('Three tool session bindings retained; reopen an existing session or restart the plugin.');
                const ticket={};opening.set(k,ticket);
                let result,loc;
                try {loc=await canonicalAfterHost(h,args.management_directory);result=await bridge.call('project.'+args.action,loc,args.project_id);}
                finally{if(opening.get(k)===ticket)opening.delete(k);}
                if(!equalPath(result.workspace_root,loc.workspace_root)||!equalPath(result.management_directory,loc.management_directory))throw new Error('Canonical project mismatch.');
                bindings.set(k,Object.freeze({...result,generation:++generation}));
                return result;
            }
            const c=await capture(context);if(args.project_id!==c.fixed.projectId)throw new Error('Explicit matching project_id required for dataset action.');
            const actions={check:['project.open',[]],index:['images.index',['paths']],classes:['categories.apply',['operations']],inspect_coco:['coco.inspect',['path','image_root']],import_coco:['coco.import',['path','image_root','source_namespace','submission_id','images','categories']],export_coco:['coco.export',['image_ids','destination','path','image_root','source_namespace']]};
            const plan=actions[args.action];if(!plan)throw new Error('Unknown dataset action.');fields(options,plan[1]);
            const result=await call(c,plan[0],options);
            return finish(c,result,null,plan[0]);
        },
    };
    async function canonicalAfterHost(h,management){
        // Temporary identity for endpoint/session validation, not a project grant.
        exports.validateContext({...h,canonical:{workspace_root:'pending',management_directory:'pending'},binding:{project_id:'pending',workspace_root:'pending',management_directory:'pending'}});
        return canonical(h,management);
    }
    return api;
};
function base64(bytes){
    const chars='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';let output='';
    for(let i=0;i<bytes.length;i+=3){const n=(bytes[i]<<16)|((bytes[i+1]||0)<<8)|(bytes[i+2]||0);output+=chars[(n>>>18)&63]+chars[(n>>>12)&63]+(i+1<bytes.length?chars[(n>>>6)&63]:'=')+(i+2<bytes.length?chars[n&63]:'=');}
    return output;
}
