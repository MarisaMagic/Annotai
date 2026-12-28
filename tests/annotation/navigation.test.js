const assert=require('node:assert/strict');
const model=require('../../annotation/gui/project_state');
const actions=require('../../annotation/gui/actions');
const cache=require('../../annotation/gui/gallery').cache;
const tests=[];const test=(name,fn)=>tests.push({name,fn});
function setup(){
    const s=model.initial();s.project={phase:'ready',key:'p',info:{workspace_root:'D:/p',management_directory:'D:/p/.annotai',project_id:'p'}};
    const records=Array.from({length:12},(_,i)=>({image_id:'image-'+String(11-i).padStart(2,'0'),source_path:'D:/p/'+String(i+1).padStart(2,'0')+'.jpg',status:'ready',content_version:'v',raw_width:100,raw_height:100}));
    const calls=[];
    const env={state:s,bounds:{width:100,height:100},changed:{Fire(){}},Composer:{Focused:()=>false},Layout:{Focus(){}},Dialog:{},Images:{FromEncoded:()=>({})},selected:cache(16*1024*1024,()=>{}),thumbnails:cache(1024*1024,()=>{}),bridge:{async call(op,p){calls.push({op,p});if(op==='images.list')return {images:records,revision:1,next_cursor:null};if(op==='images.preview')return {encoded:[1],width:10,height:10};return {objects:[],revision:1,next_cursor:null};}}};
    env.actions=actions.create(env);return {s,env,records,calls};
}
test('browse sorts filenames and crosses eight-thumbnail boundary without retaining more image handles',async()=>{
    const {s,env,records}=setup();assert.equal(typeof env.actions.browse,'function');
    await env.actions.browse();assert.equal(s.gallery[0].source_path,'D:/p/01.jpg');assert.equal(s.gallery.length,8);
    await env.actions.select(records[7]);await env.actions.navigate(1);
    assert.equal(s.image.record.source_path,'D:/p/09.jpg');assert.equal(s.galleryOffset,8);assert.equal(s.gallery.length,4);
    assert(env.thumbnails.bytes()<=1024*1024);
    await env.actions.navigate(-1);assert.equal(s.image.record.source_path,'D:/p/08.jpg');assert.equal(s.galleryOffset,0);
});
test('hidden selected object cannot be deleted or moved',async()=>{
    const {s,env,calls}=setup();s.image={phase:'ready',record:{...setup().records[0]},objects:[{object_id:'x',category_id:'c',bbox:[1,1,20,20],version:1}]};
    s.interaction={phase:'idle',selected:'x'};s.visibility={phase:'hidden'};
    env.actions.deleteSelected();env.actions.pointer('down',{x:5,y:5,button:'left'},{scale:1,x:0,y:0});
    assert(!calls.some(c=>c.op==='annotations.apply'));assert(!s.interaction.selected);
});
test('canvas letter shortcuts change tools but text focus and modified letters are ignored',async()=>{
    const {s,env}=setup();env.actions.key({keyName:'r'});assert.equal(s.tool,'draw');
    env.Composer.Focused=()=>true;env.actions.key({keyName:'v'});assert.equal(s.tool,'draw');
    env.Composer.Focused=()=>false;env.actions.key({keyName:'h',ctrl:true});assert.equal(s.tool,'draw');
    env.actions.key({keyName:'h'});assert.equal(s.tool,'pan');
});
test('pending save prevents navigation and unchanged project controls cannot discard draft',async()=>{
    const {s,env}=setup();s.save={phase:'error',request:{submission_id:'keep'}};
    assert.equal(typeof env.actions.navigate,'function');await env.actions.navigate(1);env.actions.toggleCategory('c');
    assert.equal(s.save.request.submission_id,'keep');assert.equal(s.image.phase,'empty');
});
test('stale browse completion cannot replace a newer selected page or project',async()=>{
    const {s,env}=setup();let resolve;env.bridge.call=()=>new Promise(r=>{resolve=r;});
    const pending=env.actions.browse();model.touch(s);s.gallery=[{image_id:'manual'}];
    resolve({images:[],revision:1,next_cursor:null});await pending;assert.equal(s.gallery[0].image_id,'manual');
});
test('browse continues past bounded metadata segment and can return without retaining unbounded records',async()=>{
    const {s,env}=setup();
    const first=Array.from({length:200},(_,i)=>({image_id:'a'+i,source_path:'D:/p/a'+String(i).padStart(3,'0')+'.jpg',content_version:'v',status:'ready',raw_width:100,raw_height:100}));
    const next={image_id:'z',source_path:'D:/p/z.jpg',content_version:'v',status:'ready',raw_width:100,raw_height:100};
    env.bridge.call=async(op,p)=>op==='images.list'?{images:p.cursor?[next]:first,revision:1,next_cursor:p.cursor?null:'segment-2'}:op==='images.preview'?{encoded:[1],width:10,height:10}:{objects:[],revision:1,next_cursor:null};
    await env.actions.browse();await env.actions.galleryWindow(192);await env.actions.select(first[199]);
    await env.actions.navigate(1);assert.equal(s.image.record.image_id,'z');assert.equal(s.browser.records.length,1);assert.equal(s.galleryOffset,200);
    await env.actions.navigate(-1);assert.equal(s.image.record.image_id,'a199');assert.equal(s.browser.records.length,200);
});
test('navigation waiting for thumbnails cannot overtake a later manual selection',async()=>{
    const {s,env,records}=setup();await env.actions.browse();await env.actions.select(records[7]);
    let resolve;const original=env.bridge.call;env.bridge.call=async(op,p)=>op==='images.preview'&&p.image_id===records[8].image_id?new Promise(r=>{resolve=r;}):original(op,p);
    const pending=env.actions.navigate(1);await Promise.resolve();
    await env.actions.select(records[1]);resolve({encoded:[1],width:10,height:10});await pending;
    assert.equal(s.image.record.image_id,records[1].image_id);
});
test('late category chooser cannot reclassify an object selected after the menu opened',async()=>{
    const {s,env,calls}=setup();let resolve;env.Menu={OpenAsync:()=>new Promise(r=>{resolve=r;})};
    s.categories=[{category_id:'c',name:'old'},{category_id:'d',name:'new'}];s.category='c';
    s.image={phase:'ready',record:setup().records[0],objects:[{object_id:'x',category_id:'c',version:1,bbox:[1,1,3,3]},{object_id:'y',category_id:'c',version:1,bbox:[5,5,3,3]}]};
    s.interaction={phase:'idle',selected:'x'};
    const pending=env.actions.chooseCategory(true);env.actions.selectObject('y');resolve('d');await pending;
    assert(!calls.some(c=>c.op==='annotations.apply'));assert.equal(s.interaction.selected,'y');
});
test('export captures explicit image window and refuses scope changed while dialog open',async()=>{
    const {s,env,calls}=setup();await env.actions.browse();let resolve;
    env.Dialog.PromptAsync=()=>new Promise(r=>{resolve=r;});
    const pending=env.actions.export();await env.actions.galleryWindow(8);resolve('D:/exports/new');await pending;
    assert(!calls.some(c=>c.op==='coco.export'));
});
test('repeated quick undo skips inverse entries and previously undone Human targets',async()=>{
    const {s,env,calls,records}=setup();s.image={phase:'ready',record:records[0],objects:[]};
    env.bridge.call=async(op,p)=>{calls.push({op,p});if(op==='annotations.history')return {history:[{revision:1,ordinal:0,actor:'human',image_id:records[0].image_id},{revision:2,ordinal:0,actor:'human',image_id:records[0].image_id},{revision:3,ordinal:0,actor:'human',image_id:records[0].image_id,undo_revision:2,undo_ordinal:0}],current_revision:3,next_cursor:null};if(op==='annotations.undo')return {status:'changed',revision:4,issues:[]};return {objects:[],revision:4,next_cursor:null};};
    await env.actions.quickUndo();await Promise.resolve();
    const undo=calls.find(c=>c.op==='annotations.undo');assert(undo);assert.equal(undo.p.revision,1);
});
test('project menu explicit paths item invokes the production path index action',async()=>{
    const {s,env,calls}=setup();env.Menu={OpenAsync:async()=> 'paths'};
    env.Dialog.PromptAsync=async()=> 'D:/p/01.jpg';
    await env.actions.projectMenu();assert(calls.some(c=>c.op==='images.index'&&c.p.paths[0]==='D:/p/01.jpg'));
});
test('failed latest history read must never undo a stale cached Human record',async()=>{
    const {s,env,calls,records}=setup();s.image={phase:'ready',record:records[0],objects:[]};s.history=[{revision:1,ordinal:0,actor:'human'}];
    env.bridge.call=async(op,p)=>{calls.push({op,p});if(op==='annotations.history')throw Error('timeout');return {status:'changed',revision:3,issues:[]};};
    await env.actions.quickUndo();assert(!calls.some(c=>c.op==='annotations.undo'));
    assert.equal(s.message,'timeout');
});
test('indexing the 201st source re-reads core segment and retains reachable next cursor',async()=>{
    const {s,env,records}=setup();
    const first=Array.from({length:200},(_,i)=>({...records[0],image_id:'id'+String(i).padStart(3,'0'),source_path:'D:/p/'+String(i).padStart(3,'0')+'.jpg'}));
    const added={...records[0],image_id:'id200',source_path:'D:/p/200.jpg'};let indexed=false;
    env.bridge.call=async(op,p)=>op==='images.list'?{images:p.cursor?[added]:first,revision:indexed?2:1,next_cursor:p.cursor?null:indexed?'next200':null}:op==='images.preview'?{encoded:[1],width:10,height:10}:{objects:[],revision:2,next_cursor:null};
    await env.actions.browse();await env.actions.select(first[199]);await env.actions.galleryWindow(192);indexed=true;
    await env.actions.externalIndex({entries:[added],revision:2});
    assert.equal(s.browser.phase,'partial');assert.equal(s.browser.cursor,'next200');
    await env.actions.navigate(1);assert.equal(s.image.record.image_id,'id200');
});
test('older index event cannot roll browser token behind pending Human source reconciliation',async()=>{
    const {s,env,records}=setup();let version='v3';
    const record={...records[0],image_id:'a',content_version:'v1'};
    s.browser={phase:'complete',records:[record],revision:1,base:0,start:null,trail:[],cursor:null};s.gallery=[record];s.image={phase:'ready',record,objects:[]};s.interaction={phase:'draw',bbox:[1,1,5,5]};
    env.bridge.call=async(op)=>op==='images.list'?{images:[{...record,content_version:version}],revision:version==='v3'?3:2,next_cursor:null}:{encoded:[1],width:10,height:10};
    await env.actions.externalIndex({entries:[{...record,content_version:'v3'}],revision:3});version='v2';
    await env.actions.externalIndex({entries:[{...record,content_version:'v2'}],revision:2});
    assert.equal(s.sourceUpdate.record.content_version,'v3');assert.equal(s.browser.records[0].content_version,'v3');assert.equal(s.gallery[0].content_version,'v3');
});
test('refresh keeps current metadata segment selected image and export window anchored',async()=>{
    const {s,env,records}=setup();
    const later=Array.from({length:12},(_,i)=>({...records[0],image_id:'later'+i,source_path:'D:/p/later'+String(i).padStart(2,'0')+'.jpg'}));
    env.bridge.call=async(op,p)=>op==='images.list'?{images:p.cursor?later:records,revision:2,next_cursor:null}:op==='images.preview'?{encoded:[1],width:10,height:10}:op==='categories.list'?{categories:[],revision:2,next_cursor:null}:{objects:[],revision:2,next_cursor:null};
    await env.actions.browse('segment2',200,[{cursor:null,base:0}]);await env.actions.galleryWindow(208);await env.actions.select(later[9]);
    await env.actions.refresh();assert.equal(s.browser.base,200);assert.equal(s.galleryOffset,208);assert(s.gallery.some(r=>r.image_id==='later9'));
    await env.actions.navigate(1);assert.equal(s.image.record.image_id,'later10');
});
test('history choices distinguish objects and ordinals in the same revision',async()=>{
    const {s,env,records}=setup();s.image={phase:'ready',record:records[0],objects:[]};
    env.bridge.call=async()=>({history:[{revision:3,ordinal:0,object_id:'object-a',actor:'human',before:null,after:{bbox:[1,2,3,4]}},{revision:3,ordinal:1,object_id:'object-b',actor:'human',before:null,after:{bbox:[5,6,7,8]}}],current_revision:3,next_cursor:null});
    let choices;env.Dialog.SelectAsync=async p=>{choices=p.options;return null;};await env.actions.showHistory();
    assert.notEqual(choices[0].label,choices[1].label);assert(choices[0].label.includes('object-b'));assert(choices[1].label.includes('object-a'));
});
(async()=>{for(const {name,fn} of tests){await fn();console.log('PASS: '+name);}console.log('Navigation: '+tests.length+' checks passed');})().catch(e=>{console.error(e);process.exitCode=1;});
