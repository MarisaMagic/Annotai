const control=require('./controls');
const icons=require('../icons');
const model=require('../project_state');
const presentation=require('../presentation');
exports.render=function(ui,env,layout,transform){
    const s=env.state,a=env.actions,busy=model.saveBlocked(s.save),ready=s.image.phase==='ready';
    const t=env.t;
    const button=(key,icon,label,run,options)=>control.button(ui,key,icon,t(label),run,options);
    const zoom=factor=>{if(ready)a.editView(()=>{s.transform={mode:'free',...require('../viewport').zoom(transform,factor,env.bounds.width/2,env.bounds.height/2)};});};
    const category=s.categories.find(c=>c.category_id===s.category);
    return ui.row({key:'annotai-toolbar',w:layout.width,h:48,px:14,gap:3,align:'center',clip:true,pin:{left:0,top:0}},[
        ...(layout.width<480?['select','draw']:['select','pan','draw']).map(tool=>button('annotai-tool-'+tool,tool,'tool.'+tool,()=>a.editView(()=>{s.tool=tool;}),{active:s.tool===tool,disabled:busy})),
        ui.row({key:'annotai-category',h:28,maxW:layout.compact?82:136,px:7,gap:6,align:'center',border:'border-weak',radius:5,focusable:true,label:t('category.choose'),help:t('category.choose'),onPress:()=>a.chooseCategory(),disabled:busy},[
            ui.box({w:8,h:8,radius:3,fill:presentation.describe({category_id:s.category},s.categories).color}),
            control.text(ui,category?category.name:t('category.none'),{color:'text-strong',truncate:true}),icons.render(ui,'chevron','text-weak',12),
        ]),
        control.divider(ui),
        ...(layout.width>=480?[
            button('annotai-quick-undo','undo','undo',()=>a.quickUndo(),{disabled:busy||!ready}),
            button('annotai-visible',s.visibility&&s.visibility.phase==='hidden'?'off':'eye','visibility',()=>a.toggleVisibility(),{disabled:busy,active:s.visibility&&s.visibility.phase==='hidden'}),
        ]:[]),
        ui.box({grow:1}),
        ...(!layout.compact?[button('annotai-minus','minus','zoom.out',()=>zoom(.8),{disabled:!ready||busy})]:[]),
        ...(!layout.compact?[control.text(ui,transform?Math.round(transform.scale*100)+'%':'—',{w:42,mono:true,align:'center',size:11})]:[]),
        ...(!layout.compact?[button('annotai-plus','plus','zoom.in',()=>zoom(1.25),{disabled:!ready||busy})]:[]),
        button('annotai-fit','fit','zoom.fit',()=>a.editView(()=>{s.transform={mode:'fit'};}),{disabled:!ready||busy}),
        ...(!layout.compact?[button('annotai-actual','actual','zoom.actual',()=>{if(ready)a.editView(()=>{s.transform={mode:'free',scale:1,x:(env.bounds.width-s.image.record.raw_width)/2,y:(env.bounds.height-s.image.record.raw_height)/2};});},{disabled:!ready||busy})]:[]),
        ...(!layout.compact?[control.divider(ui),button('annotai-follow','focus','follow',()=>a.toggleFollow(),{active:s.follow&&s.follow.phase==='following',text:t(s.follow&&s.follow.phase==='following'&&s.follow.latest?'following':'follow'),disabled:busy})]:[]),
        button('annotai-inspector','layers','objects',()=>a.toggleInspector(),{active:s.inspector==='open',text:layout.compact?undefined:t('objects')}),
        button('annotai-project-menu','more','project.menu',()=>a.projectMenu()),
    ]);
};
