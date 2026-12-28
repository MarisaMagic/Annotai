const palette=['#ffc464','#de9bfa','#81b9ff','#ff929e','#a2d67e','#5ee7cf','#ffc464','#5ee7cf'];
exports.describe = function (object, categories, manual='人工') {
    const index=categories.findIndex(c=>c.category_id===object.category_id);
    const category=categories[index];
    const name=category?category.name:'—';
    const score=object.origin&&object.origin.model_score;
    const bucket=Array.from(object.category_id||'').reduce((n,c)=>(n*31+c.charCodeAt(0))>>>0,0)%palette.length;
    return {name,color:palette[bucket],label:name+(object.protected?' · '+manual:typeof score==='number'?' '+score.toFixed(2):''),score};
};
exports.visible = function (state) {
    const visibility=state.visibility||{phase:'visible',hidden:[]};
    if(visibility.phase==='hidden')return [];
    return (state.image.objects||[]).filter(o=>!(visibility.hidden||[]).includes(o.category_id));
};
exports.labels = function (objects,categories,gesture,transform,bounds,manual) {
    const selected=objects.find(o=>o.object_id===gesture.selected);
    const ordered=selected?[selected,...objects.filter(o=>o!==selected)]:objects;
    const placed=[];
    const handles=[];
    if(selected){
        const b=gesture.bbox||selected.bbox;
        for(const x of [b[0],b[0]+b[2]])for(const y of [b[1],b[1]+b[3]])handles.push({x:transform.x+x*transform.scale-7,y:transform.y+y*transform.scale-7,width:14,height:14});
    }
    for(const object of ordered){
        if(placed.length===80)break;
        const b=object===selected&&gesture.bbox?gesture.bbox:object.bbox;
        // At fit-to-image density, text would hide small targets. Their outlines remain;
        // selection always gets a label and zooming restores detail for larger targets.
        if(object!==selected&&objects.length>80&&(b[2]*transform.scale<32||b[3]*transform.scale<18))continue;
        const x=transform.x+b[0]*transform.scale,y=transform.y+b[1]*transform.scale;
        if(x+b[2]*transform.scale<0||x>bounds.width||y+b[3]*transform.scale<0||y>bounds.height)continue;
        const info=exports.describe(object,categories,manual);
        const chars=Array.from(info.label);const maxChars=Math.max(3,Math.floor((bounds.width-12)/9));
        const text=chars.length>maxChars?chars.slice(0,maxChars-1).join('')+'…':info.label;
        const width=Math.min(bounds.width,12+Array.from(text).reduce((n,c)=>n+(c.charCodeAt(0)>255?11:6),0));
        const left=Math.max(0,Math.min(bounds.width-width,x));
        const candidates=[{x:left,y:y-28},{x:left,y:y+b[3]*transform.scale+8},{x:left,y:y+8},{x:x+b[2]*transform.scale+8,y}].map(p=>({x:Math.max(0,Math.min(bounds.width-width,p.x)),y:Math.max(0,Math.min(bounds.height-20,p.y)),width}));
        const position=candidates.find(p=>!handles.some(q=>p.x<q.x+q.width&&p.x+p.width>q.x&&p.y<q.y+q.height&&p.y+20>q.y)&&!placed.some(q=>p.x<q.x+q.width+3&&p.x+p.width+3>q.x&&p.y<q.y+22&&p.y+22>q.y));
        if(position)placed.push({...position,text,color:info.color,object_id:object.object_id});
    }
    return placed;
};
