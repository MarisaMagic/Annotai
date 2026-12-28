const model=require('./project_state');
const categories=require('./categories');
const text=require('./strings').text;
exports.create=function(env,api){
    const state=()=>env.state;
    const t=key=>text(env,key);
    const fire=()=>env.changed.Fire();
    const change=fn=>{if(model.saveBlocked(state().save))return;api.editView(fn);};
    async function menu(anchor,items){
        if(env.Menu)return env.Menu.OpenAsync({anchorKey:anchor,items,minWidth:200});
        return env.Dialog.SelectAsync({title:t('project.menu'),options:items.map(i=>({value:i.id,label:i.title}))});
    }
    return {
        toggleInspector(){state().inspector=state().inspector==='open'?'closed':'open';fire();},
        toggleVisibility(){change(()=>{state().visibility=state().visibility&&state().visibility.phase==='hidden'?{phase:'visible',hidden:[]}:{phase:'hidden'};state().interaction={phase:'idle'};});},
        toggleCategory(id){change(()=>{const hidden=state().visibility&&state().visibility.hidden||[];state().visibility={phase:'visible',hidden:hidden.includes(id)?hidden.filter(v=>v!==id):[...hidden,id]};state().interaction={phase:'idle'};});},
        selectObject(id){change(()=>{const o=(state().image.objects||[]).find(o=>o.object_id===id);if(!o)return;const hidden=state().visibility&&state().visibility.hidden||[];state().visibility={phase:'visible',hidden:hidden.filter(c=>c!==o.category_id)};state().interaction={phase:'idle',selected:id};});},
        async chooseCategory(apply=false){
            if(model.saveBlocked(state().save))return;
            const id=model.identity(state()),epoch=state().editEpoch;
            const selected=state().interaction.selected;
            const value=await menu(apply?'annotai-selected-category':'annotai-category',[
                ...state().categories.map(c=>({id:c.category_id,title:c.name,checked:c.category_id===state().category})),
                {id:'__new',title:t('category.new'),icon:'plus'},
            ]);
            if(!value||!model.matches(model.identity(state()),id)||state().editEpoch!==epoch||model.saveBlocked(state().save)||apply&&state().interaction.selected!==selected)return;
            if(value==='__new')return categories.edit(env,false);
            change(()=>{state().category=value;});
            if(apply)api.classSelected();
        },
        async projectMenu(){
            const id=model.identity(state());
            const value=await menu('annotai-project-menu',[
                {id:'native-project',title:t('workspace.add'),icon:'folder'},
                {id:'index',title:t('image.add'),icon:'plus'},{id:'paths',title:t('image.paths')},
                {id:'refresh',title:t('refresh'),icon:'refresh'},{id:'category',title:t('category.new')},
                {id:'history',title:t('history')},{id:'export',title:t('export')},{id:'details',title:t('project.info')},
                ...(state().project.info.schema_version<4?[{id:'upgrade',title:t('project.upgrade')}]:[]),
                {id:'pan',title:t('tool.pan')},{id:'visibility',title:t('visibility')},{id:'undo',title:t('undo')},
                {id:'follow',title:t('follow')},
                {id:'managementSettings',title:t('workspace.advanced')},
            ]);
            if(!value||!model.matches(model.identity(state()),id)||model.saveBlocked(state().save))return;
            if(value==='native-project')return api.addProject();
            if(value==='category')return categories.edit(env,false);
            if(value==='history')return api.showHistory();
            if(value==='paths')return api.indexPaths();
            if(value==='pan')return change(()=>{state().tool='pan';});
            if(value==='visibility')return api.toggleVisibility();
            if(value==='undo')return api.quickUndo();
            if(value==='follow')return api.toggleFollow();
            if(api[value])return api[value]();
        },
        async details(){
            const s=state(),info=s.project.info;
            const lines=[info&&info.workspace_root,info&&info.management_directory,s.message,s.save.message,s.image.message,
                s.agentIssue&&JSON.stringify(s.agentIssue),
                s.image.record&&s.image.record.source_path,s.image.record&&s.image.record.raw_width+' × '+s.image.record.raw_height,
                s.image.preview&&'Preview '+s.image.preview.width+' × '+s.image.preview.height,
            ].filter(Boolean);
            await env.Dialog.PromptAsync({title:t('project.info'),initial:lines.join('\n')});
        },
        async showHistory(){
            const before=model.identity(state()),epoch=state().editEpoch;
            const history=await api.history();
            if(!history||!model.matches(model.identity(state()),before)||state().editEpoch!==epoch||!history.length||model.saveBlocked(state().save))return;
            const id=model.identity(state());
            const picked=await env.Dialog.SelectAsync({title:t('history'),options:history.map(h=>({value:h.revision+':'+h.ordinal,label:'r'+h.revision+':'+h.ordinal+' · '+h.actor+' · '+h.object_id.slice(0,12)+' · '+(!h.before?'+':!h.after?'−':'↔')+' · '+(h.committed_at_utc||t('time.unknown'))}))});
            if(!picked||!model.matches(model.identity(state()),id)||state().editEpoch!==epoch||model.saveBlocked(state().save))return;
            const target=state().history.find(h=>h.revision+':'+h.ordinal===picked);
            if(!target)return;
            const confirmation=await env.Dialog.PromptAsync({title:t('history.confirm'),initial:''});
            if(confirmation==='UNDO'&&model.matches(model.identity(state()),id)&&state().editEpoch===epoch&&!model.saveBlocked(state().save))api.undo(target);
        },
        async quickUndo(){
            const id=model.identity(state()),epoch=state().editEpoch;
            const history=await api.history();
            if(!history||!model.matches(model.identity(state()),id)||state().editEpoch!==epoch||model.saveBlocked(state().save))return;
            const undone=new Set(history.filter(h=>h.undo_revision!==null&&h.undo_revision!==undefined).map(h=>h.undo_revision+':'+h.undo_ordinal));
            const target=history.find(h=>h.actor==='human'&&(h.undo_revision===null||h.undo_revision===undefined)&&!undone.has(h.revision+':'+h.ordinal));
            if(target)api.undo(target);
        },
        async upgrade(){
            const id=model.identity(state()),info={...state().project.info},epoch=state().editEpoch;
            const answer=await env.Dialog.PromptAsync({title:t('project.upgrade.confirm'),initial:''});
            if(answer!=='UPGRADE'||!model.matches(model.identity(state()),id)||state().editEpoch!==epoch||model.saveBlocked(state().save))return;
            try{
                const upgraded=await env.bridge.call('project.upgrade',{workspace_root:info.workspace_root,management_directory:info.management_directory},info.project_id);
                if(!model.matches(model.identity(state()),id))return;
                state().project.info=upgraded;fire();
            }catch(error){if(model.matches(model.identity(state()),id)){state().message=String(error.message);fire();}}
        },
        async managementSettings(){
            if(!env.route||!env.preferences||!model.canEvict(state()))return;
            const route={...env.route},id=model.identity(state()),epoch=state().editEpoch;
            const previous=env.preferences.get(route.serverId,route.directory);
            const value=await env.Dialog.PromptAsync({title:t('workspace.management'),initial:previous||''});
            const valid=()=>model.matches(model.identity(state()),id)&&state().editEpoch===epoch&&model.canEvict(state())&&env.route&&['serverId','sessionId','directory'].every(k=>env.route[k]===route[k]);
            if(value===null||value===undefined||!valid())return;
            const management=value.trim()||null;
            try{
                env.preferences.check(route.serverId,route.directory,management);
                const resolved=await env.bridge.call('project.resolve',{workspace_root:route.directory,management_directory:management});
                if(!valid()||env.preferences.get(route.serverId,route.directory)!==previous)return;
                env.preferences.set(route.serverId,route.directory,management===null?null:resolved.management_directory);
                await api.open(false);
            }catch(error){if(valid()){state().message=String(error.message);fire();}}
        },
        addProject(){
            if(model.saveBlocked(state().save)||state().interaction.phase!=='idle')return;
            if(env.route)env.Layout.OpenProject(env.route.serverId,t('workspace.add'));
        },
        async openExample(){
            if(!env.exampleRoot){state().message=t('example.missing');fire();return;}
            if(!env.route||model.saveBlocked(state().save)||state().interaction.phase!=='idle')return;
            env.Layout.OpenDraft({serverKey:env.route.serverId,directory:env.exampleRoot});
        },
        toggleFollow(){state().follow=require('./follow').step(state().follow,{type:state().follow&&state().follow.phase==='following'?'manual':'resume'});fire();return api.consumeFollow();},
    };
};
