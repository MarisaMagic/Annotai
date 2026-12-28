const control=require('./controls');
const gallery=require('../gallery');
exports.render=function(ui,env,layout){
    const s=env.state,t=env.t;
    const current=s.image.record&&s.image.record.image_id;
    const index=s.gallery.findIndex(r=>r.image_id===current);
    const count=layout.thumbnailCount;
    const start=Math.max(0,Math.min(s.gallery.length-count,Math.max(0,index-Math.floor(count/2))));
    const width=Math.min(97,(layout.width-64-(count-1)*8)/count);
    return ui.row({key:'annotai-filmstrip',w:layout.width,h:layout.film.height,pin:{left:0,top:layout.film.y},px:10,py:12,gap:8,align:'center',border:'border-weak',borderWidth:0},[
        control.button(ui,'annotai-prev','left',t('image.previous'),()=>env.actions.navigate(-1),{disabled:index===0&&!(s.galleryOffset||0),layout:{w:20}}),
        ...s.gallery.slice(start,start+count).map((record,offset)=>{
            const cached=env.thumbnails.get(record.image_id);
            const phase=gallery.thumbnailState(s.thumbnails[record.image_id],cached,cached?env.Images.State(cached.handle):null).toLowerCase();
            const selected=record.image_id===current;
            return ui.frame({key:'image-'+record.image_id,w:width,h:62,radius:5,clip:5,pad:3,fill:'surface-1',border:selected?'text-strong':'border-weak',borderWidth:selected?1.5:1,focusable:true,onPress:()=>env.actions.select(record),label:record.source_path,help:record.source_path},[
                ...(cached&&phase==='ready'?[ui.surface({image:cached.handle,w:width-6,h:56,fit:'cover',radius:3,label:record.source_path})]:[control.text(ui,t('thumbnail.'+phase),{pad:5,size:10})]),
                ui.box({pin:{bottom:3,left:3},px:4,py:1,radius:2,fill:'#111111'},[control.text(ui,String((s.galleryOffset||0)+start+offset+1).padStart(2,'0'),{size:10,color:'text-strong',mono:true})]),
                ...(record.status!=='ready'?[ui.box({w:7,h:7,radius:4,fill:'status-warning',pin:{top:6,right:6}})]:[]),
            ]);
        }),
        ui.box({grow:1}),control.button(ui,'annotai-next','right',t('image.next'),()=>env.actions.navigate(1),{disabled:index>=s.gallery.length-1&&!s.cursor,layout:{w:20}}),
    ]);
};
