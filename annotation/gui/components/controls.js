const icons=require('../icons');
exports.button=function(ui,key,name,label,onPress,options={}){
    return ui.row({key,w:options.text?undefined:28,h:28,px:options.text?7:0,gap:5,align:'center',justify:'center',radius:5,fill:options.active?'surface-2':undefined,hover:'surface-2',press:'surface-3',focusable:true,onPress,disabled:options.disabled,label,help:label,opacity:options.disabled ? .4 : 1,...options.layout},[
        icons.render(ui,name,options.active?'text-strong':'text-weak',16),
        ...(options.text?[ui.text(options.text,{size:12,color:'text-strong',truncate:true})]:[]),
    ]);
};
exports.divider=ui=>ui.box({w:1,h:16,mx:5,fill:'border-weak'});
exports.text=(ui,text,props={})=>ui.text(text,{size:12,color:'text-weak',...props});
