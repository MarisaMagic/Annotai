const ui = require('@opencode/ui');
const canvas = require('./canvas');
const viewport = require('./viewport');
const categories = require('./categories');
const model = require('./project_state');
const gallery = require('./gallery');
exports.render = function (env, view, props) {
    const s = env.state;
    const bounds = { width: Math.max(100,props.width-24), height: Math.max(100,props.height-390) };
    if (env.bounds && (env.bounds.width !== bounds.width || env.bounds.height !== bounds.height)) { s.pointer=null; if (!model.saveBlocked(s.save)) { model.touch(s);s.interaction={phase:'idle',selected:s.interaction.selected}; } }
    env.bounds = bounds;
    const decoded = s.image.phase === 'ready' ? env.Images.State(s.image.handle) : {status:'empty'};
    const ready = s.image.phase === 'ready' && decoded.status === 'loaded';
    const button = (text,key,onPress) => ui.button({text,key,size:'small',onPress});
    const transform = ready ? canvas.transform(s,bounds) : null;
    const zoom = (factor,x,y) => { if (!ready) return; env.actions.editView(()=>{s.transform={mode:'free',...viewport.zoom(transform,factor,x,y)};}); };
    const selected = ready ? s.image.objects.find(o => o.object_id===s.interaction.selected) : null;
    const pointer = viewport.readout(s,decoded,bounds).pointer;
    const busy = s.project.phase !== 'ready';
    const thumbs = s.gallery.map((record,index) => {
        const cached = env.thumbnails.get(record.image_id);
        const thumbnail=gallery.thumbnailState(s.thumbnails[record.image_id],cached,cached?env.Images.State(cached.handle):null);
        return ui.col({key:'thumb-'+record.image_id,w:92,gap:2,clip:true},[
            cached && thumbnail==='ready' ? ui.surface({image:cached.handle,w:72,h:42,fit:'contain',label:record.source_path}) : ui.text(thumbnail,{size:10}),
            ui.button({text:(index+1)+': '+record.source_path.split(/[\\/]/).pop(),key:'image-'+record.image_id,w:90,size:'small',onPress:()=>env.actions.select(record)}),
            ui.text(record.image_id.slice(0,8),{size:9,color:'text-weak'}),
        ]);
    });
    return ui.col({w:'full',h:'full',pad:12,gap:6,fill:'bg-base'},[
        ui.row({gap:5,wrap:true},[
            button('Initialize','annotai-init',()=>env.actions.open(true)),button('Open project','annotai-open',()=>env.actions.open(false)),
            ...(!busy?[button('Add images…','annotai-index',()=>env.actions.index()),button('Paths…','annotai-paths',()=>env.actions.indexPaths()),button('Refresh','annotai-refresh',()=>env.actions.refresh()),button('Export visible COCO','annotai-export',()=>env.actions.export())]:[]),
        ]),
        ui.text(s.project.phase==='ready'?s.project.info.workspace_root+' | '+s.project.info.management_directory:'Project: '+s.project.phase+(s.project.message?' — '+s.project.message:''),{size:11,color:'text-weak',truncate:true}),
        ...(!busy?[
            ui.row({gap:4,wrap:true},[
                button('Category: '+(s.categories.find(c=>c.category_id===s.category)||{name:'none'}).name,'annotai-category',async()=>{
                    if(model.saveBlocked(s.save))return;
                    const generation=s.generation;
                    const value=await env.Dialog.SelectAsync({title:'Select category',options:s.categories.map(c=>({value:c.category_id,label:c.name})),value:s.category});
                    if(value && generation===s.generation)env.actions.editView(()=>{s.category=value;});
                }),
                button('New class','annotai-new-class',()=>categories.edit(env,false)),button('Rename class','annotai-rename-class',()=>categories.edit(env,true)),
                button('Apply class to box','annotai-change-class',()=>env.actions.classSelected()),
            ]),
            ui.row({gap:4,wrap:true},[
                ...['select','draw','pan'].map(tool=>button((s.tool===tool?'● ':'')+tool,'annotai-tool-'+tool,()=>env.actions.editView(()=>{s.tool=tool;}))),
                button('Fit','annotai-fit',()=>env.actions.editView(()=>{s.transform={mode:'fit'};})),
                button('1:1 raw','annotai-actual',()=>{if(ready)env.actions.editView(()=>{s.transform={mode:'free',scale:1,x:(bounds.width-s.image.record.raw_width)/2,y:(bounds.height-s.image.record.raw_height)/2};});}),
                button('−','annotai-minus',()=>zoom(.8,bounds.width/2,bounds.height/2)),button('+','annotai-plus',()=>zoom(1.25,bounds.width/2,bounds.height/2)),
                button('Delete box','annotai-delete',()=>env.actions.deleteSelected()),button('Cancel draft','annotai-cancel-drag',()=>env.actions.cancel()),button('History / undo','annotai-history',()=>env.actions.history()),
            ]),
        ]:[]),
        ui.text('Save: '+s.save.phase+' / '+s.interaction.phase+' · key='+(s.lastKey||'—')+(s.save.message?' — '+s.save.message:'')+(selected?' | selected '+selected.object_id.slice(0,8)+' v'+selected.version+' protected='+selected.protected:''),{size:11,color:s.save.phase==='error'?'status-warning':'text-weak',truncate:true}),
        ...(s.externalUpdate?[ui.text('Agent update: '+s.externalUpdate.status+' · issues '+s.externalUpdate.issues+' · '+(s.externalUpdate.submission_id||'dataset')+' (refresh saved data when idle)',{size:11,color:'text-weak',truncate:true})]:[]),
        ...(s.sourceUpdate?[ui.text('Source changed after indexing: '+(s.sourceUpdate.record.reason||s.sourceUpdate.record.content_version||'unavailable')+'. Retained Human draft uses the previous source; resolve Retry / Cancel before editing.',{size:11,color:'status-warning',wrap:true})]:[]),
        ...(s.save.phase==='error'?[ui.row({gap:4},[button('Retry exact save','annotai-retry',()=>env.actions.retry()),button('Cancel draft','annotai-cancel',()=>env.actions.cancel())])]:[]),
        ui.frame({key:'annotai-viewport',w:bounds.width,h:bounds.height,clip:true,focusable:true,fill:'surface-1',keys:['Escape','Delete','Home','ArrowLeft','ArrowRight'],onKey:event=>env.actions.key(event)},[
            ...(ready?[
                // Both layers share the raw transform. Host decoded preview dimensions never redefine source axes.
                ui.surface({image:s.image.handle,w:s.image.record.raw_width*transform.scale,h:s.image.record.raw_height*transform.scale,pin:{left:transform.x,top:transform.y},fit:'fill',label:s.image.record.source_path}),
                ui.canvas({key:'annotai-box-canvas',w:bounds.width,h:bounds.height,pin:{left:0,top:0},viewBox:[bounds.width,bounds.height],shapes:canvas.geometry(s.image.objects,s.interaction,transform),label:'Source-coordinate box editor',onPointerDown:e=>env.actions.pointer('down',e,transform),onPointerMove:e=>env.actions.pointer('move',e,transform),onPointerUp:e=>env.actions.pointer('up',e,transform),onScroll:e=>zoom(e.dy>0?.9:1.1,e.x,e.y)}),
            ]:[ui.text(s.image.message || (s.image.phase==='ready'?decoded.error || decoded.status:'Select an indexed image — '+s.image.phase),{pad:16,wrap:true})]),
        ]),
        ui.text(ready?'Raw '+s.image.record.raw_width+'×'+s.image.record.raw_height+' / decoded '+decoded.width+'×'+decoded.height+' · '+Math.round(transform.scale*100)+'% · pointer '+(pointer?pointer.x.toFixed(2)+', '+pointer.y.toFixed(2):'—'):'No editable raw-coordinate source available.',{size:11,color:'text-weak'}),
        ui.text(s.image.record?s.image.record.source_path:'',{key:'annotai-source-path',size:10,color:'text-weak',truncate:true}),
        ui.row({gap:4,wrap:true},thumbs),
        ...(!busy?[ui.row({gap:4},[button('First page','annotai-first',()=>env.actions.gallery()),...(s.cursor?[button('Next 8','annotai-next',()=>env.actions.gallery(s.cursor))]:[])])]:[]),
        ...(s.history.length?[ui.row({gap:4},[button('Select history target…','annotai-undo',async()=>{
            const id=s.generation;
            const value=await env.Dialog.SelectAsync({title:'Undo exactly one history target (later same-object changes may refuse)',options:s.history.map(h=>({value:h.revision+':'+h.ordinal,label:'r'+h.revision+':'+h.ordinal+' '+h.actor+' '+h.object_id.slice(0,8)}))});
            if(value && id===s.generation){const target=s.history.find(h=>h.revision+':'+h.ordinal===value);if(target)env.actions.undo(target);}
        }),ui.text(s.history.length+' history entries',{size:11})])]:[]),
        ui.text(s.message || 'Draw / select-move / corner resize. Escape cancels; release saves once. Canvas-only Delete, Home, ←/→. No models. Edits do not assert review.',{size:11,color:'text-weak',wrap:true}),
    ]);
};
