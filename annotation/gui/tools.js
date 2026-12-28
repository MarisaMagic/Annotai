const authority = require('./agent_bridge');
function path(value) {
    return String(value || '').replace(/^\\\\\?\\/, '').replace(/\\/g, '/').replace(/\/$/, '').replace(/^([A-Z]):/, (_, drive) => drive.toLowerCase() + ':');
}
function equalPath(a, b) { return path(a) === path(b); }
function privateEndpoint(url) {
    return /^http:\/\/127\.0\.0\.1:(\d+)\/?$/.test(url || '') && ![80, 4096, 28894, 49374].includes(Number(url.match(/:(\d+)\/?$/)[1]));
}
function fields(value, allowed, required = []) {
    if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error('Expected an object.');
    authority.noAuthority(value);
    if (Object.keys(value).some(key => !allowed.includes(key))) throw new Error('Unknown tool field.');
    for (const key of required) {
        if (value[key] === undefined || value[key] === null || value[key] === '') throw new Error('Required field: ' + key);
    }
    return value;
}
function text(value) {
    if (typeof value !== 'string' || !value.trim() || value.length > 4096 || /[\x00-\x1f]/.test(value)) throw new Error('Invalid text or ID.');
    return value;
}
const datasetActions = {
    check: { operation: 'project.open', fields: [] },
    index: { operation: 'images.index', fields: ['paths'] },
    classes: { operation: 'categories.apply', fields: ['operations'] },
    inspect_coco: { operation: 'coco.inspect', fields: ['path', 'image_root'] },
    import_coco: { operation: 'coco.import', fields: ['path', 'image_root', 'source_namespace', 'submission_id', 'images', 'categories'] },
    export_coco: { operation: 'coco.export', fields: ['image_ids', 'destination', 'path', 'image_root', 'source_namespace'] },
};
function datasetInput(args) {
    fields(args, ['action', 'project_id', 'management_directory', 'options'], ['action']);
    text(args.action);
    if (!['open', 'create'].includes(args.action) && !Object.hasOwn(datasetActions, args.action)) {
        throw new Error('Unknown dataset action.');
    }
    // Public schema allows omission, not null/false/empty normalization.
    if (Object.hasOwn(args, 'project_id')) text(args.project_id);
    if (Object.hasOwn(args, 'management_directory')) text(args.management_directory);
    const options = Object.hasOwn(args, 'options') ? args.options : {};
    const init = args.action === 'open' || args.action === 'create';
    fields(options, init ? [] : datasetActions[args.action].fields);
    if (!init) text(args.project_id);
    return options;
}
exports.validateContext = host => {
    if (!host.live || !host.writable || !privateEndpoint(host.launch) || !host.endpoint || !host.endpoint.sameMachine || host.endpoint.url.replace(/\/$/, '') !== host.launch.replace(/\/$/, '')) {
        throw new Error('Annotation tools require the explicit same-machine private launch endpoint.');
    }
    const context = host.context;
    const caller = host.caller;
    const target = host.target;
    if (!context || !caller || !target || caller.id !== context.sessionId || target.id !== context.targetSessionId || !caller.serverId || caller.serverId !== target.serverId) {
        throw new Error('Caller and target session identity mismatch.');
    }
    if (!equalPath(context.directory, caller.directory) || !equalPath(target.directory, caller.directory)) throw new Error('Caller/target workspace mismatch.');
    const binding = host.binding;
    const canonical = host.canonical;
    if (!binding || !binding.project_id || !canonical || !equalPath(canonical.workspace_root, binding.workspace_root) || !equalPath(canonical.management_directory, binding.management_directory)) {
        throw new Error('Explicit initialized canonical annotation project binding required. Use dataset open/create.');
    }
    return Object.freeze({
        callerId: caller.id, targetId: target.id, serverId: caller.serverId,
        root: binding.workspace_root, management: binding.management_directory,
        projectId: binding.project_id, generation: binding.generation,
    });
};
exports.sameBinding = (a, b) => !!a && !!b && ['callerId', 'targetId', 'serverId', 'root', 'management', 'projectId', 'generation'].every(key => a[key] === b[key]);
exports.boundedResult = value => {
    if (JSON.stringify(value).length > 250000) throw new Error('Result exceeds 250000 characters; request a smaller explicit page/selection. Mutation may have committed: query submission before retry.');
    return value;
};
exports.queryPlan = args => {
    fields(args, ['kind', 'image_id', 'content_version', 'submission_id', 'cursor', 'limit'], ['kind']);
    const operations = {
        project: 'project.open', images: 'images.list', classes: 'categories.list', objects: 'annotations.list',
        history: 'annotations.history', conflicts: 'annotations.conflicts', submission: 'annotations.submission',
    };
    const operation = operations[args.kind];
    if (!operation) throw new Error('Unknown query kind.');
    const payload = {};
    if (['objects', 'history', 'conflicts'].includes(args.kind)) payload.image_id = text(args.image_id);
    if (args.kind === 'objects') payload.content_version = text(args.content_version);
    if (args.kind === 'submission') payload.submission_id = text(args.submission_id);
    if (!['project', 'submission'].includes(args.kind)) {
        const limit = args.limit === undefined ? 50 : args.limit;
        if (!Number.isInteger(limit) || limit < 1 || limit > 200) throw new Error('Page limit is 1–200.');
        payload.limit = limit;
        if (args.cursor !== undefined && args.cursor !== null) payload.cursor = text(args.cursor);
    }
    return { operation, payload };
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
exports.create = function (services, bridge, launch, notify, preferences) {
    const bindings = new Map();
    const opening = new Map();
    let generation = 0;
    const key = host => [host.caller.serverId, host.caller.id, path(host.caller.directory)].join('|');
    const selected = actual => preferences?preferences.get(actual.caller.serverId,actual.caller.directory):null;
    const selectionMatches=(actual,binding)=>!preferences||equalPath(selected(actual),binding.preference);
    function host(context) {
        const sessions = services.Sessions.List({ server: '*' });
        const callers = sessions.filter(session => session.id === context.sessionId);
        const targets = sessions.filter(session => session.id === context.targetSessionId);
        if (callers.length !== 1 || targets.length !== 1) throw new Error('Actual caller/target session unavailable or ambiguous; wait for native session context.');
        const caller = { ...callers[0] };
        const target = { ...targets[0] };
        return {
            context: { ...context }, caller, target, endpoint: services.Servers.Endpoint(caller.serverId),
            launch, live: services.Server.IsLive(), writable: services.Server.CanWrite(),
        };
    }
    async function canonical(host, management) {
        const managementDirectory = management === undefined ? null : management;
        const location = await bridge.call('project.resolve', { workspace_root: host.caller.directory, management_directory: managementDirectory });
        for (const directory of [host.context.directory, host.target.directory]) {
            const other = await bridge.call('project.resolve', { workspace_root: directory, management_directory: managementDirectory });
            if (!equalPath(location.workspace_root, other.workspace_root) || !equalPath(location.management_directory, other.management_directory)) throw new Error('Canonical caller/target workspace mismatch.');
        }
        return location;
    }
    async function capture(context) {
        const actual = host(context);
        const binding = bindings.get(key(actual));
        if(binding&&!selectionMatches(actual,binding))throw Error('Workspace management selection changed; reopen the annotation project binding.');
        // Validate endpoint/session before any filesystem/core read.
        exports.validateContext({ ...actual, canonical: binding, binding });
        const location = await canonical(actual, binding.management_directory);
        const fixed = exports.validateContext({ ...actual, canonical: location, binding });
        if (bindings.get(key(actual)) !== binding||!selectionMatches(actual,binding)) throw new Error('Project binding or management selection changed during initialization.');
        return { fixed, binding, bindingKey: key(actual) };
    }
    function call(captured, operation, payload) {
        if (bindings.get(captured.bindingKey) !== captured.binding||preferences&&!equalPath(preferences.get(captured.fixed.serverId,captured.binding.preferenceDirectory),captured.binding.preference)) throw new Error('Stale project binding or management selection; open/query the explicit project again.');
        return bridge.call(operation, {
            ...payload, workspace_root: captured.fixed.root, management_directory: captured.fixed.management,
        }, captured.fixed.projectId);
    }
    function finish(captured, result, image, operation) {
        // Commit result belongs to captured context even if GUI/session changed. Refresh never follows it.
        if (notify && bindings.get(captured.bindingKey) === captured.binding&&(!preferences||equalPath(preferences.get(captured.fixed.serverId,captured.binding.preferenceDirectory),captured.binding.preference))) notify(captured.fixed, image, result, operation);
        return exports.boundedResult(result);
    }
    const api = {
        async query(args, context) {
            const plan = exports.queryPlan(args);
            const captured = await capture(context);
            return exports.boundedResult(await call(captured, plan.operation, plan.payload));
        },
        async view(args, context) {
            fields(args, ['image_id', 'content_version', 'max_side', 'crop', 'overlay'], ['image_id', 'content_version']);
            const captured = await capture(context);
            const result = await call(captured, 'images.view', args);
            const bytes = result.encoded;
            delete result.encoded;
            // Psychoscript has no Node Buffer. Convert bounded bytes with the language-only encoder.
            return {
                text: JSON.stringify({ ...result, data_flow: 'Explicit image input to configured model; raw = origin + returned_pixel * raw_per_preview.' }),
                image: base64(bytes), mimeType: 'image/' + result.format,
            };
        },
        async apply(args, context) {
            fields(args, ['mode', 'project_id', 'submission_id', 'image_id', 'content_version', 'operations', 'path', 'revision', 'ordinal'], ['mode', 'project_id']);
            const captured = await capture(context);
            if (args.project_id !== captured.fixed.projectId) throw new Error('Explicit project mismatch.');
            let operation, payload;
            if (args.mode === 'file') {
                fields(args, ['mode', 'project_id', 'path'], ['path']);
                operation = 'annotations.apply_file';
                payload = { path: text(args.path) };
            } else {
                const allowed = args.mode === 'changes' ? ['operations'] : args.mode === 'undo' ? ['revision', 'ordinal'] : null;
                if (!allowed) throw new Error('Unknown apply mode.');
                fields(args, ['mode', 'project_id', 'submission_id', 'image_id', 'content_version', ...allowed], ['submission_id', 'image_id', 'content_version', ...allowed]);
                payload = { submission_id: text(args.submission_id), image_id: text(args.image_id), content_version: text(args.content_version) };
                for (const field of allowed) payload[field] = args[field];
                operation = args.mode === 'changes' ? 'annotations.apply' : 'annotations.undo';
            }
            // No automatic retry, including file route. Durable submission lookup is a separate query.
            const result = await call(captured, operation, payload);
            const image = args.mode === 'file'
                ? { image_id: result.image_id, content_version: result.content_version }
                : { image_id: args.image_id, content_version: args.content_version };
            return finish(captured, result, image, operation);
        },
        async dataset(args, context) {
            const options = datasetInput(args);
            if (['open', 'create'].includes(args.action)) {
                const actual = host(context);
                const before=selected(actual);
                const management=args.management_directory===undefined?before:args.management_directory;
                if(preferences)preferences.check(actual.caller.serverId,actual.caller.directory,management);
                const bindingKey = key(actual);
                if (opening.has(bindingKey)) throw new Error('Project binding initialization already in progress.');
                if (bindings.size + opening.size >= 3 && !bindings.has(bindingKey)) throw new Error('Three tool session bindings retained; reopen an existing session or restart the plugin.');
                const ticket = {};
                opening.set(bindingKey, ticket);
                let result, location;
                try {
                    location = await canonicalAfterHost(actual, management===null?undefined:management);
                    if(preferences&&!equalPath(selected(actual),before))throw Error('Workspace management selection changed before project dispatch.');
                    if(preferences)preferences.check(actual.caller.serverId,actual.caller.directory,management);
                    result = await bridge.call('project.' + args.action, location, args.project_id);
                } finally {
                    if (opening.get(bindingKey) === ticket) opening.delete(bindingKey);
                }
                if (!equalPath(result.workspace_root, location.workspace_root) || !equalPath(result.management_directory, location.management_directory)) throw new Error('Canonical project mismatch.');
                if(preferences){
                    if(!equalPath(selected(actual),before))throw Error('Workspace management selection changed while opening.');
                    preferences.set(actual.caller.serverId,actual.caller.directory,management===null?null:result.management_directory);
                }
                bindings.set(bindingKey, Object.freeze({ ...result,preferenceDirectory:actual.caller.directory,preference:selected(actual),generation: ++generation }));
                if(notify)notify({callerId:actual.caller.id,targetId:actual.target.id,serverId:actual.caller.serverId,root:result.workspace_root,management:result.management_directory,projectId:result.project_id},null,result,'project.'+args.action);
                return result;
            }
            const captured = await capture(context);
            if (args.project_id !== captured.fixed.projectId) throw new Error('Explicit matching project_id required for dataset action.');
            const plan = datasetActions[args.action];
            const result = await call(captured, plan.operation, options);
            return finish(captured, result, null, plan.operation);
        },
    };
    async function canonicalAfterHost(actual, management) {
        // Temporary identity for endpoint/session validation, not a project grant.
        exports.validateContext({
            ...actual, canonical: { workspace_root: 'pending', management_directory: 'pending' },
            binding: { project_id: 'pending', workspace_root: 'pending', management_directory: 'pending' },
        });
        return canonical(actual, management);
    }
    return api;
};
function base64(bytes){
    const chars='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';let output='';
    for(let i=0;i<bytes.length;i+=3){const n=(bytes[i]<<16)|((bytes[i+1]||0)<<8)|(bytes[i+2]||0);output+=chars[(n>>>18)&63]+chars[(n>>>12)&63]+(i+1<bytes.length?chars[(n>>>6)&63]:'=')+(i+2<bytes.length?chars[n&63]:'=');}
    return output;
}
