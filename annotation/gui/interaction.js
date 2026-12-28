// Pure source-coordinate interaction machine. I/O occurs only as returned effects.
const viewport = require('./viewport');
const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
const idle = selected => selected ? { phase: 'idle', selected } : { phase: 'idle' };
exports.step = function (state, event, context) {
    const none = next => ({ state: next, effects: [] });
    if (event.type === 'cancel') return none(idle(state.selected));
    if (event.type === 'down' && state.phase === 'idle') {
        const point = viewport.point(context.transform, event.x, event.y);
        if (event.tool === 'pan') return none({ phase: 'pan', start: event, transform: context.transform, selected: state.selected });
        if (point.x < 0 || point.y < 0 || point.x > context.width || point.y > context.height) return none(state);
        if (event.tool === 'draw') return context.category ? none({ phase: 'draw', start: point, transform:context.transform, bbox: [point.x, point.y, 0, 0], category: context.category }) : none(state);
        const selected = context.objects.find(o => o.object_id === state.selected);
        if (selected) {
            const b = selected.bbox;
            const corners = [[b[0], b[1]], [b[0]+b[2], b[1]], [b[0], b[1]+b[3]], [b[0]+b[2], b[1]+b[3]]];
            const corner = corners.findIndex(p => Math.abs((p[0]-point.x)*context.transform.scale) <= 6 && Math.abs((p[1]-point.y)*context.transform.scale) <= 6);
            if (corner >= 0) return none({ phase: 'resize', corner, start: point, transform:context.transform, original: selected, bbox: b.slice(), selected: selected.object_id });
        }
        const hit = context.objects.slice().reverse().find(o => point.x >= o.bbox[0] && point.y >= o.bbox[1] && point.x <= o.bbox[0]+o.bbox[2] && point.y <= o.bbox[1]+o.bbox[3]);
        return none(hit ? { phase: 'move', start: point, transform:context.transform, original: hit, bbox: hit.bbox.slice(), selected: hit.object_id } : idle());
    }
    if (event.type === 'move') {
        if (state.phase === 'pan') return { state, effects: [{ type: 'transform', transform: viewport.pan(state.transform, event.x-state.start.x, event.y-state.start.y) }] };
        if (!['draw','move','resize'].includes(state.phase)) return none(state);
        const point = viewport.point(state.transform, event.x, event.y);
        const p = { x: clamp(point.x, 0, context.width), y: clamp(point.y, 0, context.height) };
        if (state.phase === 'draw') return none({ ...state, bbox: [Math.min(p.x,state.start.x), Math.min(p.y,state.start.y), Math.abs(p.x-state.start.x), Math.abs(p.y-state.start.y)] });
        const b = state.original.bbox;
        if (state.phase === 'move') return none({ ...state, bbox: [clamp(b[0]+(p.x-state.start.x),0,context.width-b[2]),clamp(b[1]+(p.y-state.start.y),0,context.height-b[3]),b[2],b[3]] });
        const anchor = { x: state.corner % 2 ? b[0] : b[0]+b[2], y: state.corner >= 2 ? b[1] : b[1]+b[3] };
        return none({ ...state, bbox: [Math.min(p.x,anchor.x),Math.min(p.y,anchor.y),Math.abs(p.x-anchor.x),Math.abs(p.y-anchor.y)] });
    }
    if (event.type === 'up') {
        if (state.phase === 'pan') return none(idle(state.selected));
        if (!['draw','move','resize'].includes(state.phase)) return none(state);
        if (state.bbox[2] <= 0 || state.bbox[3] <= 0 || (state.original && state.bbox.every((v,i) => v === state.original.bbox[i]))) return none(idle(state.selected));
        const op = state.phase === 'draw' ? { op: 'create', category_id: state.category, bbox: state.bbox } : { op: 'update', object_id: state.original.object_id, expected_version: state.original.version, category_id: state.original.category_id, bbox: state.bbox };
        return { state: { phase: 'submitting', selected: state.selected, bbox: state.bbox, original: state.original }, effects: [{ type: 'submit', operations: [op] }] };
    }
    return none(state);
};
