const plugin = require('@opencode/plugin');
const model = require('./project_state');
const workspace=require('./workspace');
module.exports = plugin.defineWindow(ctx => {
    const sessions = new Map();
    const services = {};
    for (const name of ['Sessions', 'Servers', 'Server','Tabs','Layout','Composer']) services[name] = ctx.GetService(name);
    const app = ctx.GetService('App');
    const launch=app.Arg('server');
    const entryChanged=ctx.CreateSignal();
    const entry=workspace.entry(services,entryChanged,launch);
    const preferenceStore=ctx.GetService('Store').Value('workspaces',{entries:[]});
    const owners=require('./project_owners').create(ctx.GetService('Store').Memory('workspace-owners',{owners:[]}),'window-'+Date.now().toString(36)+'-'+Math.random().toString(36).slice(2));
    const publish=()=>owners.publish(Array.from(sessions.values()).filter(env=>!model.canEvict(env.state)||['loading','scheduled'].includes(env.state.project.phase)).map(env=>env.route));
    const preferences=require('./project_preferences').create(preferenceStore,
        (server,root)=>{publish();return owners.locked(server,root);});
    const agentBridge = require('./agent_bridge').create(ctx.GetService('Process'), app.Arg('annotai-core'));
    const notify = (fixed, image, result, operation) => {
        require('./notifications').deliver(sessions.values(), fixed, image, result, operation);
    };
    const agent = require('./tools').create(services, agentBridge,launch,notify,preferences);
    for (const spec of require('./tools').specs(agent)) ctx.AddMcpTool(spec);
    function create(route) {
    const env = { Images:ctx.GetService('Images'),Dialog:ctx.GetService('Dialog'),Menu:ctx.GetService('Menu'),Layout:services.Layout,I18n:ctx.GetService('I18n'),Workspace:ctx.GetService('Workspace'),Composer:services.Composer,changed:ctx.CreateSignal(),state:model.initial(),preferences,route,exampleRoot:app.Arg('annotai-core').replace(/annotation-core[\\/]target[\\/]debug[\\/]annotai-core\.exe$/,'examples/highway-demo') };
    env.canWrite=()=>services.Server.IsLive()&&services.Server.CanWrite()&&workspace.local(services,route.serverId,launch);
    const humanBridge=require('./bridge').create(ctx.GetService('Process'),ctx.GetService('App').Arg('annotai-core'));
    env.bridge={call(...args){if(!env.canWrite())throw Error('Annotation project is read-only or unavailable.');return humanBridge.call(...args);}};
    env.selected = require('./gallery').cache(16*1024*1024,handle=>env.Images.Release(handle));
    env.thumbnails = require('./gallery').cache(1024*1024,handle=>env.Images.Release(handle));
    env.actions = require('./actions').create(env);
    const signal=env.changed;env.changed={Fire(){publish();signal.Fire();},Version:()=>signal.Version()};
    return env;
    }
    function environment(props){
        const route=workspace.route(services,props,launch);if(!route)return null;
        const key=[route.serverId,route.sessionId,route.directory].join('|');
        if (!sessions.has(key)) {
            if (sessions.size >= 3) {
                const candidate=Array.from(sessions.entries()).find(entry=>model.canEvict(entry[1].state));
                if (!candidate) return null;
                candidate[1].state.generation++; candidate[1].state.lifecycle='disposed'; candidate[1].selected.clear(); candidate[1].thumbnails.clear(); sessions.delete(candidate[0]);
                publish();
            }
            sessions.set(key,create(route));
        }
        return sessions.get(key);
    }
    function schedule(env){env.state.project={phase:'scheduled'};task.spawn(()=>env.actions.open(false));}
    function activate(props){const env=environment(props);if(env&&env.state.project.phase==='uninitialized')schedule(env);}
    ctx.AddPanel({id:'main',title:ctx.GetService('I18n').T('welcome.title'),description:ctx.GetService('I18n').T('description'),icon:'photo',width:816,pane:'side',onFocus:activate,render:(view,props)=>{
        const env=environment(props);
        if(!env)return require('@opencode/ui').text(ctx.GetService('I18n').T('workspace.unavailable'),{pad:24,wrap:true});
        if(env.state.project.phase==='uninitialized')schedule(env);
        const image=env.state.image;
        const imagePhase=image.handle?env.Images.State(image.handle).status:'empty';
        const thumbPhases=env.state.gallery.map(record=>{const cached=env.thumbnails.get(record.image_id);return cached?env.Images.State(cached.handle).status:'empty';}).join('|');
        const version=[props.width,props.height,env.changed.Version(),JSON.stringify(env.I18n.Locale()),imagePhase,thumbPhases].join(':');
        return view.Memo('annotai-workbench',version,()=>require('./panel').render(env,view,props));
    }});
    preferenceStore.Changed.Connect(()=>{for(const env of sessions.values())task.spawn(()=>env.actions.projectChanged());});
    ctx.AddSlot({id:'draft-entry',at:'new-session.composer.after',render:(view,props)=>{
        const ui=require('@opencode/ui'),t=key=>ctx.GetService('I18n').T(key);
        if(!props.directory||!workspace.local(services,props.server,launch))return null;
        const status=entry.state();entryChanged.Version();
        return ui.col({w:'full',gap:8,align:'center'},[
            ui.button({key:'annotai-start-workspace',text:t('workspace.start'),icon:'photo',variant:'ghost',loading:status.phase==='opening',onPress:()=>entry.start(props)}),
            ...(status.phase==='error'?[ui.text(t(status.code),{size:12,color:'status-warning',wrap:true})]:[]),
        ]);
    }});
    ctx.AddCommand({id:'open',title:'Annotation: Open box editor',requiresSession:true,run:()=>ctx.GetService('Layout').OpenPanel('main')});
    ctx.AddCommand({id:'workbench',title:'标注：打开图像标注工作台',requiresSession:true,run:()=>ctx.GetService('Layout').OpenPanel('main')});
    ctx.FocusChanged.Connect(focused=>{if(!focused)for(const env of sessions.values())if(!model.saveBlocked(env.state.save))env.actions.cancel();});
    ctx.Disposing.Connect(()=>{for(const env of sessions.values()){env.state.generation++;env.state.lifecycle='disposed';env.selected.clear();env.thumbnails.clear();}sessions.clear();owners.publish([]);});
});
