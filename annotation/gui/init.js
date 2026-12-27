const plugin = require('@opencode/plugin');
const model = require('./project_state');
module.exports = plugin.defineWindow(ctx => {
    const sessions = new Map();
    const services={};
    for(const name of ['Sessions','Servers','Server'])services[name]=ctx.GetService(name);
    const agent=require('./tools').create(services,require('./agent_bridge').create(ctx.GetService('Process'),ctx.GetService('App').Arg('annotai-core')),ctx.GetService('App').Arg('server'),(fixed,image,result,operation)=>{
        for(const env of sessions.values()){
            const route=env.route, p=env.state.project;
            if(!route || route.serverId!==fixed.serverId || route.sessionId!==fixed.targetId || p.phase!=='ready' || p.info.project_id!==fixed.projectId || p.info.workspace_root!==fixed.root || p.info.management_directory!==fixed.management)continue;
            const record=env.state.image.record;
            // File batches/imports identify actual affected images through the saved core outcome below.
            const affected=image ? [image] : (result.images||result.entries||[]);
            if(record && affected.some(i=>i.image_id===record.image_id && (!i.content_version || i.content_version===record.content_version)))env.actions.externalUpdate({...model.identity(env.state),image_id:record.image_id,content_version:record.content_version},result);
            if(['categories.apply','images.index'].includes(operation))env.actions.refresh();
        }
    });
    for(const spec of require('./tools').specs(agent))ctx.AddMcpTool(spec);
    function create() {
    const env = { Images:ctx.GetService('Images'),Dialog:ctx.GetService('Dialog'),Layout:ctx.GetService('Layout'),I18n:ctx.GetService('I18n'),Workspace:ctx.GetService('Workspace'),Composer:ctx.GetService('Composer'),changed:ctx.CreateSignal(),state:model.initial() };
    env.bridge = require('./bridge').create(ctx.GetService('Process'),ctx.GetService('App').Arg('annotai-core'));
    env.selected = require('./gallery').cache(16*1024*1024,handle=>env.Images.Release(handle));
    env.thumbnails = require('./gallery').cache(1024*1024,handle=>env.Images.Release(handle));
    env.actions = require('./actions').create(env);
    return env;
    }
    ctx.AddPanel({id:'main',title:'Annotations',description:'Persistent raw-coordinate box editor — no model required',icon:'photo',width:800,pane:'side',render:(view,props)=>{
        const key=ctx.GetService('Servers').Current()+'|'+props.sessionId+'|'+props.directory;
        if (!sessions.has(key)) {
            if (sessions.size >= 3) {
                const candidate=Array.from(sessions.entries()).find(entry=>model.canEvict(entry[1].state));
                if (!candidate) return require('@opencode/ui').text('Three editor sessions have pending saves. Resolve one before opening another.');
                candidate[1].state.generation++; candidate[1].state.lifecycle='disposed'; candidate[1].selected.clear(); candidate[1].thumbnails.clear(); sessions.delete(candidate[0]);
            }
            sessions.set(key,create());
        }
        const env=sessions.get(key);env.route={serverId:ctx.GetService('Servers').Current(),sessionId:props.sessionId,directory:props.directory};
        return require('./panel').render(env,view,props);
    }});
    ctx.AddCommand({id:'open',title:'Annotation: Open box editor',requiresSession:true,run:()=>ctx.GetService('Layout').OpenPanel('main')});
    ctx.FocusChanged.Connect(focused=>{if(!focused)for(const env of sessions.values())if(!model.saveBlocked(env.state.save)){model.touch(env.state);env.state.interaction={phase:'idle'};env.changed.Fire();}});
    ctx.Disposing.Connect(()=>{for(const env of sessions.values()){env.state.generation++;env.state.lifecycle='disposed';env.selected.clear();env.thumbnails.clear();}sessions.clear();});
});
