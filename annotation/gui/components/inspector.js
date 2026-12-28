const control=require('./controls');
const icons=require('../icons');
const presentation=require('../presentation');
exports.render=function(ui,env,layout){
    const s=env.state,t=env.t,objects=s.image.objects||[],selected=objects.find(o=>o.object_id===s.interaction.selected);
    const row=(key,children,onPress,active=false)=>ui.row({key,w:'full',h:32,px:8,gap:7,align:'center',radius:4,fill:active?'surface-2':undefined,hover:'surface-2',onPress,focusable:true},children);
    return ui.col({key:'annotai-object-inspector',pin:{top:48,right:0},w:Math.min(215,layout.width-28),h:layout.stage.height+42,fill:'surface-1',border:'border-weak',borderWidth:1,pad:12,gap:9,clip:true},[
        ui.row({h:28,w:'full',gap:5,align:'center'},[control.text(ui,t('inspector.title'),{size:13,color:'text-strong',weight:'semibold'}),ui.box({grow:1}),control.text(ui,String(objects.length)),control.button(ui,'annotai-close-inspector','close',t('close'),()=>env.actions.toggleInspector())]),
        control.text(ui,t('category.title'),{size:11}),
        ui.col({w:'full',maxH:132,scrollY:true},s.categories.map(c=>row('annotai-layer-'+c.category_id,[
            ui.box({w:7,h:7,radius:3,fill:presentation.describe({category_id:c.category_id},s.categories).color}),control.text(ui,c.name,{color:'text-strong',grow:1,truncate:true}),
            control.text(ui,String(objects.filter(o=>o.category_id===c.category_id).length),{mono:true}),icons.render(ui,(s.visibility&&s.visibility.hidden||[]).includes(c.category_id)?'off':'eye','text-weak',14),
        ],()=>env.actions.toggleCategory(c.category_id)))),
        ui.row({gap:4},[control.button(ui,'annotai-new-class','plus',t('category.new'),()=>require('../categories').edit(env,false),{text:t('category.new')}),control.button(ui,'annotai-rename-class','more',t('category.rename'),()=>require('../categories').edit(env,true))]),
        ui.box({h:1,w:'full',fill:'border-weak'}),control.text(ui,t('inspector.current'),{size:11}),
        ui.virtualList({key:'annotai-object-list',w:'full',grow:1,count:objects.length,estimatedRowHeight:34,version:String(s.revision)+':'+s.interaction.selected+':'+s.categories.map(c=>c.name).join('|'),rowKey:index=>'annotai-object-'+objects[index].object_id,renderRow:index=>{
            const object=objects[index],info=presentation.describe(object,s.categories);
            return row('annotai-object-'+object.object_id,[control.text(ui,String(index+1).padStart(2,'0'),{size:10,mono:true,w:18}),ui.box({w:6,h:6,radius:3,fill:info.color}),control.text(ui,info.name,{color:'text-strong',grow:1,truncate:true}),
                ...(object.protected?[icons.render(ui,'lock','text-weak',12)]:[control.text(ui,typeof info.score==='number'?info.score.toFixed(2):'—',{mono:true,size:11})]),
            ],()=>env.actions.selectObject(object.object_id),object.object_id===s.interaction.selected);
        }}),
        ...(selected?[ui.col({gap:7,w:'full',pt:8,border:'border-weak',borderWidth:0},[
            control.text(ui,t(selected.protected?'protected':selected.origin&&selected.origin.model_score!==null&&selected.origin.model_score!==undefined?'prediction':selected.origin&&selected.origin.external?'imported':'unverified'),{color:selected.protected?'text-strong':'text-weak'}),
            ...(selected.origin&&selected.origin.source_label?[control.text(ui,selected.origin.source_label,{size:11,truncate:true,help:selected.origin.source_label})]:[]),
            control.button(ui,'annotai-change-class','draw',t('category.change'),()=>env.actions.chooseCategory(true),{text:t('category.change')}),
            control.button(ui,'annotai-delete','trash',t('object.delete'),()=>env.actions.deleteSelected(),{text:t('object.delete')}),
        ])]:[]),
        control.button(ui,'annotai-history','history',t('history'),()=>env.actions.showHistory(),{text:t('history')}),
    ]);
};
