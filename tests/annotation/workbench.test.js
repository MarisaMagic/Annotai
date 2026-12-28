const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const state = require('../../annotation/gui/project_state');
let layout; try { layout = require('../../annotation/gui/layout'); } catch { layout = {}; }
let presentation; try { presentation = require('../../annotation/gui/presentation'); } catch { presentation = {}; }
let checks = 0;
function test(name, fn) { fn(); checks++; console.log('PASS: ' + name); }
const objects = [
    { object_id: 'truck', category_id: 'truck', version: 1, bbox: [132,320,156,203], protected: false, origin: {model_score:.98} },
    { object_id: 'car', category_id: 'car', version: 2, bbox: [367,431,94,105], protected: true, origin: {model_score:.68} },
];
const categories = [{category_id:'car',name:'轿车'},{category_id:'truck',name:'货车'}];
test('workbench gives canvas remaining space and never wraps thumbnail rows', () => {
    assert.equal(typeof layout.measure, 'function');
    const box = layout.measure(816,798);
    assert.equal(box.stage.width,788); assert.equal(box.stage.height,573);
    assert.equal(box.stage.y,48); assert.equal(box.readout.height,42);
    assert.equal(box.film.height,92); assert.equal(box.footer.height,43);
    assert.equal(box.footer.y+box.footer.height,798);
    const small=layout.measure(360,500);
    assert(small.stage.width>300);assert(small.stage.height>250);assert(small.compact);
    assert(small.thumbnailCount>=2);assert(small.thumbnailCount<=8);
});
test('labels use real prediction scores but protected edits never claim current confidence', () => {
    assert.equal(typeof presentation.describe, 'function');
    assert.equal(presentation.describe(objects[0],categories).label,'货车 0.98');
    assert.equal(presentation.describe(objects[1],categories).label,'轿车 · 人工');
    assert.equal(presentation.describe({...objects[0],origin:{}},categories).label,'货车');
    assert.notEqual(presentation.describe(objects[0],categories).color,presentation.describe(objects[1],categories).color);
});
test('category color remains stable when another category is inserted or renamed',()=>{
    const color=presentation.describe(objects[0],categories).color;
    assert.equal(presentation.describe(objects[0],[{category_id:'new',name:'新增'},...categories]).color,color);
    assert.equal(presentation.describe(objects[0],categories.map(c=>({...c,name:'renamed'}))).color,color);
});
test('native padded fit and raw-coordinate readout use exactly the same transform',()=>{
    const s=state.initial();s.image={phase:'ready',record:{raw_width:1920,raw_height:1080}};
    const bounds={width:788,height:573,inset:8};
    const transform=require('../../annotation/gui/canvas').transform(s,bounds);
    assert.equal(transform.x,8);assert.equal(transform.scale,772/1920);
    s.pointer={x:8,y:transform.y,width:788,height:573};
    const readout=require('../../annotation/gui/viewport').readout(s,{status:'loaded'},bounds);
    assert.deepEqual(readout.transform,transform);assert.equal(readout.pointer.x,0);assert.equal(readout.pointer.y,0);
});
test('dense labels stay bounded and selected label wins collisions without losing boxes', () => {
    assert.equal(typeof presentation.labels, 'function');
    const crowded=Array.from({length:1000},(_,i)=>({...objects[0],object_id:'x'+i,bbox:[20,35,30,30]}));
    const labels=presentation.labels(crowded,categories,{selected:'x999'},{scale:1,x:0,y:0},{width:200,height:100});
    assert(labels.length<=80);assert.equal(labels[0].object_id,'x999');
    for(const label of labels){assert(label.x>=0 && label.y>=0);assert(label.x+label.width<=200);assert(label.y+20<=100);}
    assert.equal(crowded.length,1000);
});
test('tiny dense targets keep all geometry but show text only for selected object',()=>{
    const tiny=Array.from({length:1000},(_,i)=>({...objects[0],object_id:'tiny'+i,bbox:[10+(i%40)*18,10+Math.floor(i/40)*14,9,7]}));
    assert.equal(presentation.labels(tiny,categories,{phase:'idle'},{scale:1,x:0,y:0},{width:788,height:573}).length,0);
    const selected=presentation.labels(tiny,categories,{phase:'idle',selected:'tiny999'},{scale:1,x:0,y:0},{width:788,height:573});
    assert.equal(selected.length,1);assert.equal(selected[0].object_id,'tiny999');
    assert.equal(require('../../annotation/gui/canvas').geometry(tiny,{phase:'idle'},{scale:1,x:0,y:0},categories).length,1000);
});
test('labels never cover selected corner hit regions even at clipped image edges',()=>{
    for(const bbox of [[50,50,30,30],[50,0,30,30]]){
        const selected={...objects[0],object_id:'selected',bbox};
        const lower={...objects[0],object_id:'other',bbox:[45,bbox[1]+40,40,20]};
        const labels=presentation.labels([selected,lower],[{category_id:'truck',name:'Vehicle'}],{phase:'idle',selected:'selected'},{scale:1,x:0,y:0},{width:200,height:150});
        for(const label of labels)for(const x of [bbox[0],bbox[0]+bbox[2]])for(const y of [bbox[1],bbox[1]+bbox[3]]){
            assert(!(label.x<x+7&&label.x+label.width>x-7&&label.y<y+7&&label.y+20>y-7),'label intercepts selected handle');
        }
    }
});
test('long Unicode labels are safely shortened without losing object identity', () => {
    const labels=presentation.labels([{...objects[0],object_id:'unicode',bbox:[10,320,50,80]}],[{category_id:'truck',name:'非常长的货车类别🚚'.repeat(30)}],{selected:'unicode'},{scale:1,x:0,y:0},{width:120,height:600});
    assert.equal(labels.length,1);assert.equal(labels[0].object_id,'unicode');assert(labels[0].width<=120);assert(!labels[0].text.includes('\uFFFD'));
});
test('hidden category and all-hidden mode filter both drawn objects and selection targets', () => {
    assert.equal(typeof presentation.visible, 'function');
    const s=state.initial();s.image.objects=objects;
    s.visibility={phase:'visible',hidden:['car']};
    assert.deepEqual(presentation.visible(s).map(o=>o.object_id),['truck']);
    s.visibility={phase:'hidden'};assert.deepEqual(presentation.visible(s),[]);
});
test('inspector and visibility actions change real presentation without submitting writes', () => {
    const s=state.initial();s.image={phase:'ready',objects};s.project={phase:'ready',info:{}};
    const env={state:s,changed:{Fire(){}},bridge:{call(){throw Error('unexpected write');}},Composer:{Focused:()=>false},Layout:{Focus(){}}};
    const actions=require('../../annotation/gui/actions').create(env);
    assert.equal(typeof actions.toggleInspector,'function');actions.toggleInspector();assert.equal(s.inspector,'open');
    actions.toggleVisibility();assert.deepEqual(presentation.visible(s),[]);
    actions.toggleVisibility();actions.toggleCategory('car');assert.deepEqual(presentation.visible(s).map(o=>o.object_id),['truck']);
});
// Only replace host declarative constructors: real panel/components and actions remain production code.
function render(s,width=816) {
    const filename=require.resolve('../../annotation/gui/panel');const exported={};
    const ui=new Proxy({}, {get:(_,kind)=>(props,children)=>({kind,props,children})});
    const load=name=>name==='@opencode/ui'?ui:require(path.resolve(path.dirname(filename),name));
    new Function('require','exports',fs.readFileSync(filename,'utf8'))(load,exported);
    const env={state:s,Images:{State:()=>({status:'loaded',width:1920,height:1080})},thumbnails:{get:()=>null},actions:{editView(){},key(){},pointer(){}},I18n:{T:k=>k}};
    return exported.render(env,null,{width,height:798});
}
function nodes(tree) {return [tree,...(Array.isArray(tree.children)?tree.children.flatMap(nodes):[])];}
test('real panel keeps canvas/readout/filmstrip and hides engineering controls in project menu', () => {
    const s=state.initial();s.project={phase:'ready',info:{workspace_root:'D:/secret/project',management_directory:'D:/secret/.annotai'}};
    s.image={phase:'ready',handle:'image',record:{raw_width:1920,raw_height:1080,source_path:'D:/secret/project/02.jpg'},objects};s.categories=categories;
    const tree=render(s);const all=nodes(tree);
    for(const key of ['annotai-toolbar','annotai-viewport','annotai-readout','annotai-filmstrip','annotai-taskbar','annotai-project-menu'])assert(all.some(n=>n.props.key===key),key);
    assert(!all.some(n=>['annotai-init','annotai-open','annotai-paths'].includes(n.props.key)));
    assert(!all.some(n=>typeof n.props==='string'&&n.props.includes('D:/secret')));
    assert(!all.some(n=>n.props.wrap===true));
});
test('real panel only passes pinned native contract props to host constructors',()=>{
    const contract=JSON.parse(fs.readFileSync(path.resolve(__dirname,'../../opencode/packages/desktop/crates/opencode-plugin-spec/contract.json'),'utf8'));
    const types=new Map(contract.types.map(t=>[t.name,t]));
    function fields(name){const type=types.get(name);return [...(type.fields||[]).map(f=>f.name),...(type.extends||[]).flatMap(fields)];}
    const allowed=new Map(contract.nodes.map(n=>[n.name,new Set(fields(n.props))]));
    const s=state.initial();s.project={phase:'ready',info:{}};s.image={phase:'ready',record:{raw_width:1920,raw_height:1080,source_path:'D:/image.jpg'},objects};s.categories=categories;s.inspector='open';
    for(const n of nodes(render(s)))for(const key of typeof n.props==='object'?Object.keys(n.props):[]){
        if(n.props[key]!==undefined)assert(allowed.get(n.kind).has(key),n.kind+'.'+key+' is not a native prop');
    }
});
test('missing annotations offers enable-current-project rather than a second workspace picker',()=>{
    const s=state.initial();s.project={phase:'missing',workspace_root:'D:/current-project'};
    const all=nodes(render(s));assert(all.some(n=>n.props.key==='annotai-enable'));
    assert(!all.some(n=>['annotai-open','annotai-init'].includes(n.props.key)));
});
test('advanced storage failure stays visible on missing project page',()=>{
    const s=state.initial();s.project={phase:'missing',workspace_root:'D:/current-project'};s.message='Cannot use the requested management location';
    assert(nodes(render(s)).some(n=>n.props===s.message));
});
console.log('Workbench: '+checks+' checks passed');
