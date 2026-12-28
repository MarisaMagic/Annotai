// Local-only reproducible example. No downloads, packages, model execution, credentials or DB edits.
const fs=require('node:fs');
const path=require('node:path');
const root=path.resolve(__dirname,'..');
exports.prepare=async function({destination=path.join(root,'.runtime/examples/highway-demo'),kind='highway'}={}){
    destination=path.resolve(destination);
    if(fs.existsSync(destination))throw Error('Example destination already exists; choose a new directory. Existing edits are never replaced.');
    const core=path.join(root,'.runtime/annotation-core/target/debug/annotai-core.exe');
    if(!fs.existsSync(core))throw Error('Build the private core with scripts/annotation.ps1 -Action Build first.');
    const assets=path.join(root,'.superpowers/brainstorm/379-1797768731/content');
    const songdo=path.join(root,'.runtime/workspaces/songdo-dev-images');
    const exportPath=path.join(root,'.runtime/verification/annotation/task9-project/native-export-final/annotations.json');
    if(!['highway','songdo'].includes(kind))throw Error('Unknown example kind.');
    const files=kind==='highway'?Array.from({length:12},(_,i)=>path.join(assets,'r'+i+'.jpg')):['00027.jpg','05282.jpg'].map(name=>path.join(songdo,name));
    for(const file of [...files,kind==='highway'?path.join(assets,'workspace.js'):exportPath])if(!fs.existsSync(file))throw Error('Authorized local sample asset missing: '+file);
    fs.mkdirSync(destination,{recursive:true});
    async function call(operation,payload={},project_id,human=false){
        const p=Bun.spawn([core,...(human?['--actor','human']:[])],{stdin:'pipe',stdout:'pipe',stderr:'pipe',timeout:30000,killSignal:'SIGKILL'});
        p.stdin.write(JSON.stringify({version:1,request_id:operation,operation,project_id,payload:{workspace_root:destination,...payload}}));p.stdin.end();
        const [out,err,exit]=await Promise.all([new Response(p.stdout).text(),new Response(p.stderr).text(),p.exited]);
        const response=JSON.parse(out);
        if(exit||!response.ok)throw Error(response.error?response.error.code:err||'Core failed');return response.result;
    }
    const originals=files.map((source,i)=>{
        const filename=kind==='highway'?'cam_01_'+String(i+1).padStart(2,'0')+'.jpg':path.basename(source);
        const target=path.join(destination,filename);fs.copyFileSync(source,target);return target;
    });
    const project=await call('project.create');
    const indexed=await call('images.index',{paths:originals},project.project_id);
    if(indexed.entries.some(i=>i.status!=='ready'))throw Error('An example image could not be indexed.');
    const report={kind,project_id:project.project_id,workspace:destination,schema_version:project.schema_version,visual_only:kind==='highway',quality_verified:false,images:[]};
    if(kind==='highway'){
        await call('categories.apply',{operations:['轿车','货车'].map(name=>({op:'create',name}))},project.project_id);
        const categories=(await call('categories.list',{},project.project_id)).categories;
        const code=fs.readFileSync(path.join(assets,'workspace.js'),'utf8');
        const start=code.indexOf('const samples=')+14;
        const samples=JSON.parse(code.slice(start,code.indexOf('];',start)+1));
        for(let i=0;i<indexed.entries.length;i++){
            const image=indexed.entries[i];
            const result=await call('annotations.apply',{submission_id:'demo-'+i,image_id:image.image_id,content_version:image.content_version,operations:samples[i].map(([x,y,r,b,t,score])=>{
                const left=x*image.raw_width/1080,top=y*image.raw_height/608;
                return {op:'create',category_id:categories.find(c=>c.name===(t?'货车':'轿车')).category_id,bbox:[left,top,Math.min(image.raw_width-left,(r-x)*image.raw_width/1080),Math.min(image.raw_height-top,(b-y)*image.raw_height/608)],origin:{source_label:'原型手工演示 · 非模型结果或正确答案',model_score:score/100}};
            })},project.project_id,true);
            if(result.status!=='changed'||result.changed.length!==samples[i].length)throw Error('Incomplete demonstration annotations on '+i+': '+JSON.stringify(result.issues));
        }
        fs.writeFileSync(path.join(destination,'SOURCE.txt'),'Local prototype visual example. Demonstration annotations, not model predictions or verified labels.\nSource images: existing authorized local Roboflow example-video frames. Not licensed or bundled for public redistribution by this script.\n');
    }else{
        const coco=JSON.parse(fs.readFileSync(exportPath,'utf8'));
        for(const image of coco.images)image.file_name=path.basename(image.file_name.replace(/\\/g,'/'));
        const filename=path.join(destination,'source-predictions.coco.json');fs.writeFileSync(filename,JSON.stringify(coco));
        await call('categories.apply',{operations:coco.categories.map(c=>({op:'create',name:c.name}))},project.project_id);
        const categories=(await call('categories.list',{},project.project_id)).categories;
        const imported=await call('coco.import',{path:filename,image_root:destination,source_namespace:'local-songdo-example',submission_id:'local-example-import',images:coco.images.map(i=>{const r=indexed.entries.find(r=>path.basename(r.source_path)===i.file_name);return {external_id:i.id,image_id:r.image_id,content_version:r.content_version};}),categories:coco.categories.map(c=>({external_id:c.id,category_id:categories.find(k=>k.name===c.name).category_id}))},project.project_id);
        if(imported.failed||imported.conflicts)throw Error('Incomplete Songdo example import.');
        fs.copyFileSync(path.join(songdo,'SOURCE.json'),path.join(destination,'SOURCE.json'));
        report.note='Previously recorded real local detector workflow, including mechanical Human probes. Not ground truth. Original history/protection remains in the original project; this example is a new import.';
    }
    for(const image of indexed.entries){
        const objects=await call('annotations.list',{image_id:image.image_id,content_version:image.content_version},project.project_id);
        report.images.push({filename:path.basename(image.source_path),image_id:image.image_id,content_version:image.content_version,objects:objects.objects.length});
    }
    fs.writeFileSync(path.join(destination,'EXAMPLE.json'),JSON.stringify(report,null,2));
    return report;
};
if(require.main===module){
    const kind=process.argv[2]||'highway';
    exports.prepare({kind,destination:process.argv[3]||path.join(root,'.runtime/examples',kind==='highway'?'highway-demo':kind)}).then(result=>console.log(JSON.stringify(result,null,2))).catch(error=>{console.error(error.message);process.exitCode=1;});
}
