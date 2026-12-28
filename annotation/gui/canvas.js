const viewport = require('./viewport');
exports.geometry = function (objects, gesture, transform, categories) {
    if (objects.length > 1000) throw new Error('1000-object GUI budget exceeded; no geometry silently omitted.');
    const shapes = objects.map(o => {
        const bbox = gesture.selected === o.object_id && gesture.bbox ? gesture.bbox : o.bbox;
        return { kind:'rect',rect:[transform.x+bbox[0]*transform.scale,transform.y+bbox[1]*transform.scale,bbox[2]*transform.scale,bbox[3]*transform.scale],stroke:categories?require('./presentation').describe(o,categories).color:gesture.selected===o.object_id?'text-strong':'accent',strokeWidth:gesture.selected===o.object_id?2:1.5 };
    });
    if (gesture.bbox && !gesture.original && ['draw','submitting','error'].includes(gesture.phase)) { const b=gesture.bbox; shapes.push({kind:'rect',rect:[transform.x+b[0]*transform.scale,transform.y+b[1]*transform.scale,b[2]*transform.scale,b[3]*transform.scale],stroke:'status-warning',strokeWidth:2}); }
    const selected = objects.find(o => o.object_id === gesture.selected);
    if (selected) { const b=gesture.bbox || selected.bbox; for (const x of [b[0],b[0]+b[2]]) for (const y of [b[1],b[1]+b[3]]) shapes.push({kind:'rect',rect:[transform.x+x*transform.scale-4,transform.y+y*transform.scale-4,8,8],fill:'text-strong',stroke:categories?require('./presentation').describe(selected,categories).color:'text-strong',strokeWidth:1}); }
    return shapes;
};
exports.transform = viewport.transform;
