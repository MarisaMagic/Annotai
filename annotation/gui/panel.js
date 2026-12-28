const ui = require('@opencode/ui');
const canvas = require('./canvas');
const viewport = require('./viewport');
const model = require('./project_state');
const presentation = require('./presentation');
const control = require('./components/controls');
exports.render = function (env, view, props) {
    const s=env.state,layout=require('./layout').measure(props.width,props.height);
    env.t=(key,values)=>require('./strings').text(env,key,values);
    const t=env.t;
    const bounds={width:layout.stage.width,height:layout.stage.height,inset:8};
    if(env.bounds&&(env.bounds.width!==bounds.width||env.bounds.height!==bounds.height))env.actions.editView(()=>{},true);
    env.bounds=bounds;
    const busy=model.saveBlocked(s.save);
    const decoded=s.image.phase==='ready'?env.Images.State(s.image.handle):{status:'empty'};
    const ready=s.image.phase==='ready'&&decoded.status==='loaded';
    const transform=ready?canvas.transform(s,bounds):null;
    const visible=presentation.visible(s);
    const selected=visible.find(o=>o.object_id===s.interaction.selected);
    const record=s.image.record;
    const index=record?s.gallery.findIndex(r=>r.image_id===record.image_id):-1;
    const text=control.text;
    if(s.project.phase!=='ready')return ui.col({key:'annotai-welcome',w:'full',h:'full',align:'center',justify:'center',gap:18,pad:32},[
        require('./icons').render(ui,'image','text-weak',34),
        text(ui,t('welcome.title'),{size:20,color:'text-strong',weight:'semibold'}),
        text(ui,t(s.project.phase==='missing'?'workspace.enable.help':'workspace.current.help'),{wrap:true,align:'center'}),
        ...(s.project.phase==='missing'?[ui.button({key:'annotai-enable',text:t('workspace.enable'),onPress:()=>env.actions.open(true)})]:[]),
        ...(s.project.phase==='error'?[ui.button({key:'annotai-reopen',text:t('retry'),onPress:()=>env.actions.open(false)})]:[]),
        ...(['missing','error'].includes(s.project.phase)?[ui.button({key:'annotai-management',text:t('workspace.advanced'),variant:'ghost',onPress:()=>env.actions.managementSettings()})]:[]),
        ...(s.project.phase==='error'?[text(ui,s.project.message,{color:'status-warning',wrap:true})]:[]),
        ...(s.message?[text(ui,s.message,{color:'status-warning',wrap:true})]:[]),
        ...(['uninitialized','scheduled','loading'].includes(s.project.phase)?[text(ui,t('loading'))]:[]),
    ]);
    return ui.frame({key:'annotai-workbench',w:'full',h:'full',clip:true,fill:'bg-base'},[
        require('./components/toolbar').render(ui,env,layout,transform),
        ui.frame({key:'annotai-viewport',w:bounds.width,h:bounds.height,pin:{left:14,top:48},clip:7,radius:7,border:'border-weak',borderWidth:1,focusable:true,fill:'#111111',keys:['Escape','Delete','Home','ArrowLeft','ArrowRight','v','h','r','e','0','mod+z'],onKey:e=>env.actions.key(e)},[
            ...(ready?[
                ui.surface({image:s.image.handle,w:record.raw_width*transform.scale,h:record.raw_height*transform.scale,pin:{left:transform.x,top:transform.y},fit:'fill',label:record.source_path}),
                ui.canvas({key:'annotai-box-canvas',w:bounds.width,h:bounds.height,pin:{left:0,top:0},viewBox:[bounds.width,bounds.height],shapes:canvas.geometry(visible,s.interaction,transform,s.categories),label:t('canvas.label'),onPointerDown:e=>env.actions.pointer('down',e,transform),onPointerMove:e=>env.actions.pointer('move',e,transform),onPointerUp:e=>env.actions.pointer('up',e,transform),onScroll:e=>env.actions.editView(()=>{s.transform={mode:'free',...viewport.zoom(transform,e.dy>0?.9:1.1,e.x,e.y)};})},
                    presentation.labels(visible,s.categories,s.interaction,transform,bounds,t('object.manual')).map(label=>ui.box({key:'label-'+label.object_id,w:label.width,h:19,pin:{left:label.x,top:label.y},px:4,radius:2,fill:label.color,onPress:()=>env.actions.selectObject(label.object_id),label:label.text},[text(ui,label.text,{size:11,color:'#101818',truncate:true})]))),
            ]:[ui.col({w:'full',h:'full',align:'center',justify:'center',gap:12,pad:28},[
                text(ui,s.image.message||(s.image.phase==='empty'?t('image.choose'):t('loading')),{wrap:true}),
                ...(s.gallery.length?[]:[ui.button({key:'annotai-index',text:t('image.add'),onPress:()=>env.actions.index()})]),
            ])]),
            ...(s.save.phase==='error'?[ui.row({key:'annotai-save-error',pin:{bottom:12,left:12,right:12},pad:10,gap:8,align:'center',radius:6,fill:'surface-2',border:'status-warning'},[
                text(ui,t('save.error'),{grow:1,color:'status-warning'}),ui.button({key:'annotai-retry',text:t('retry'),size:'small',onPress:()=>env.actions.retry()}),ui.button({key:'annotai-cancel',text:t('cancel.draft'),size:'small',onPress:()=>env.actions.cancel()}),
            ])]:[]),
            ...(s.sourceUpdate?[ui.box({pin:{top:10,left:10,right:10},pad:9,radius:5,fill:'surface-2'},[text(ui,t('source.changed'),{color:'status-warning',wrap:true})])]:[]),
        ]),
        ui.row({key:'annotai-readout',pin:{left:0,top:layout.readout.y},w:layout.width,h:42,px:18,gap:10,align:'center',clip:true},[
            text(ui,record?record.source_path.split(/[\\/]/).pop():t('image.none'),{size:12,color:'text-strong',maxW:layout.compact?100:210,truncate:true,help:record&&record.source_path}),
            text(ui,index<0?'—':String((s.galleryOffset||0)+index+1).padStart(2,'0')+(s.browser?' / '+(s.browser.phase==='complete'?(s.browser.base||0)+s.browser.records.length:'…'):s.cursor?' / …':' / '+s.gallery.length),{size:11,mono:true}),
            ...(s.externalUpdate&&s.externalUpdate.issues?[text(ui,t('conflicts'),{color:'status-warning'})]:[]),
            ui.box({grow:1}),
            ...(selected?[
                ui.box({w:7,h:7,radius:3,fill:presentation.describe(selected,s.categories).color}),
                ui.row({key:'annotai-selected-category',gap:3,onPress:()=>env.actions.chooseCategory(true),focusable:true,label:t('category.change')},[text(ui,presentation.describe(selected,s.categories).name,{color:'text-strong',truncate:true,maxW:100}),require('./icons').render(ui,'chevron','text-weak',11)]),
                ...(!layout.compact?[text(ui,Math.round((s.interaction.bbox||selected.bbox)[2])+' × '+Math.round((s.interaction.bbox||selected.bbox)[3]),{mono:true,size:11})]:[]),
                control.button(ui,'annotai-delete','trash',t('object.delete'),()=>env.actions.deleteSelected(),{disabled:busy}),
            ]:[]),
            text(ui,t('save.'+s.save.phase),{size:11,color:s.save.phase==='error'?'status-warning':'text-weak'}),
        ]),
        require('./components/filmstrip').render(ui,env,layout),
        ui.row({key:'annotai-taskbar',pin:{left:0,top:layout.footer.y},w:layout.width,h:43,px:18,gap:9,align:'center',clip:true},[
            require('./icons').render(ui,s.follow&&s.follow.phase==='following'&&s.follow.latest?'focus':'check','text-weak',13),
            text(ui,t(s.follow&&s.follow.phase==='following'&&s.follow.latest?'following':s.lastSaved?'save.saved':'task.idle'),{size:11}),
            ...(s.lastSaved?[text(ui,'r'+s.lastSaved.revision,{size:10,mono:true})]:[]),
            ui.box({grow:1}),
            ...(s.message&&s.message!=='Project opened. Editing is not a review/quality assertion.'?[control.button(ui,'annotai-message','warning',s.message,()=>env.actions.details(),{text:t('details')})]:[]),
            ...(s.agentIssue?[control.button(ui,'annotai-agent-issue','warning',t('conflict.detail'),()=>env.actions.details(),{text:t('conflicts')})]:[]),
            control.button(ui,'annotai-export','export',t('export'),()=>env.actions.export(),{text:layout.compact?undefined:t('export'),disabled:busy}),
        ]),
        ...(s.inspector==='open'?[require('./components/inspector').render(ui,env,layout)]:[]),
    ]);
};
