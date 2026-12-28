const plugin = require('@opencode/plugin');
const model = require('./project_state');
module.exports = plugin.defineWindow(ctx => {
    const sessions = new Map();
    const services = {};
    for (const name of ['Sessions', 'Servers', 'Server']) services[name] = ctx.GetService(name);
    const app = ctx.GetService('App');
    const agentBridge = require('./agent_bridge').create(ctx.GetService('Process'), app.Arg('annotai-core'));
    const notify = (fixed, image, result, operation) => {
        require('./notifications').deliver(sessions.values(), fixed, image, result, operation);
    };
    const agent = require('./tools').create(services, agentBridge, app.Arg('server'), notify);
    for (const spec of require('./tools').specs(agent)) ctx.AddMcpTool(spec);
    function create() {
    const env = { Images:ctx.GetService('Images'),Dialog:ctx.GetService('Dialog'),Menu:ctx.GetService('Menu'),Layout:ctx.GetService('Layout'),I18n:ctx.GetService('I18n'),Workspace:ctx.GetService('Workspace'),Composer:ctx.GetService('Composer'),changed:ctx.CreateSignal(),state:model.initial(),exampleRoot:app.Arg('annotai-core').replace(/annotation-core[\\/]target[\\/]debug[\\/]annotai-core\.exe$/,'examples/highway-demo') };
    env.bridge = require('./bridge').create(ctx.GetService('Process'),ctx.GetService('App').Arg('annotai-core'));
    env.selected = require('./gallery').cache(16*1024*1024,handle=>env.Images.Release(handle));
    env.thumbnails = require('./gallery').cache(1024*1024,handle=>env.Images.Release(handle));
    env.actions = require('./actions').create(env);
    return env;
    }
    ctx.AddPanel({id:'main',title:ctx.GetService('I18n').T('welcome.title'),description:ctx.GetService('I18n').T('description'),icon:'photo',width:816,pane:'side',render:(view,props)=>{
        const key=ctx.GetService('Servers').Current()+'|'+props.sessionId+'|'+props.directory;
        if (!sessions.has(key)) {
            if (sessions.size >= 3) {
                const candidate=Array.from(sessions.entries()).find(entry=>model.canEvict(entry[1].state));
                if (!candidate) return require('@opencode/ui').text('Three editor sessions have pending saves. Resolve one before opening another.');
                candidate[1].state.generation++; candidate[1].state.lifecycle='disposed'; candidate[1].selected.clear(); candidate[1].thumbnails.clear(); sessions.delete(candidate[0]);
            }
            sessions.set(key,create());
        }
        const env = sessions.get(key);
        env.route = { serverId: ctx.GetService('Servers').Current(), sessionId: props.sessionId, directory: props.directory };
        const image=env.state.image;
        const imagePhase=image.handle?env.Images.State(image.handle).status:'empty';
        const thumbPhases=env.state.gallery.map(record=>{const cached=env.thumbnails.get(record.image_id);return cached?env.Images.State(cached.handle).status:'empty';}).join('|');
        const version=[props.width,props.height,env.changed.Version(),JSON.stringify(env.I18n.Locale()),imagePhase,thumbPhases].join(':');
        return view.Memo('annotai-workbench',version,()=>require('./panel').render(env,view,props));
    }});
    ctx.AddCommand({id:'open',title:'Annotation: Open box editor',requiresSession:true,run:()=>ctx.GetService('Layout').OpenPanel('main')});
    ctx.AddCommand({id:'workbench',title:'标注：打开图像标注工作台',requiresSession:true,run:()=>ctx.GetService('Layout').OpenPanel('main')});
    ctx.FocusChanged.Connect(focused=>{if(!focused)for(const env of sessions.values())if(!model.saveBlocked(env.state.save))env.actions.cancel();});
    ctx.Disposing.Connect(()=>{for(const env of sessions.values()){env.state.generation++;env.state.lifecycle='disposed';env.selected.clear();env.thumbnails.clear();}sessions.clear();});
});
