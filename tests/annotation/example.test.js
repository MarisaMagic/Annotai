const assert=require('node:assert/strict');
const fs=require('node:fs');const path=require('node:path');
const {prepare}=require('../../scripts/annotation-example');
const destination=path.resolve(__dirname,'../../.runtime/verification/annotation/example-test-'+Date.now());
(async()=>{
    assert.equal(typeof prepare,'function');
    const result=await prepare({destination});
    assert.equal(result.images.length,12);assert.equal(result.quality_verified,false);assert.equal(result.visual_only,true);
    assert.equal(result.images.find(i=>i.filename==='cam_01_02.jpg').objects,5);
    const before=fs.readFileSync(path.join(destination,'EXAMPLE.json'),'utf8');
    await assert.rejects(()=>prepare({destination}),/already exists/);
    assert.equal(fs.readFileSync(path.join(destination,'EXAMPLE.json'),'utf8'),before);
    console.log('Example: 12 actual images and persistent core annotations; no-clobber passed');
})().catch(e=>{console.error(e);process.exitCode=1;});
