const assert = require('node:assert/strict');
const interaction = require('../../annotation/gui/interaction');
const viewport = require('../../annotation/gui/viewport');
const canvas = require('../../annotation/gui/canvas');
let checks = 0;
function check(name, fn) { fn(); checks++; console.log('PASS: ' + name); }
const context = { width: 6000, height: 4000, category: 'car', objects: [], transform: { scale: .1, x: 20, y: 30 } };
check('draw snapshot stays raw at scaled decode and cancel emits no write', () => {
    let state = interaction.step({ phase: 'idle' }, { type: 'down', x: 30, y: 50, tool: 'draw' }, context).state;
    state = interaction.step(state, { type: 'move', x: 50, y: 80 }, context).state;
    assert.deepEqual(state.bbox, [100, 200, 200, 300]);
    assert.deepEqual(interaction.step(state, { type: 'cancel' }, context), { state: { phase: 'idle' }, effects: [] });
});
check('pointer up emits exactly one write; submitting ignores repeated up', () => {
    let state = interaction.step({ phase: 'idle' }, { type: 'down', x: 30, y: 50, tool: 'draw' }, context).state;
    state = interaction.step(state, { type: 'move', x: 50, y: 80 }, context).state;
    const result = interaction.step(state, { type: 'up' }, context);
    assert.equal(result.effects.length, 1);
    assert.deepEqual(result.effects[0].operations, [{ op: 'create', category_id: 'car', bbox: [100, 200, 200, 300] }]);
    assert.equal(interaction.step(result.state, { type: 'up' }, context).effects.length, 0);
});
check('move clamps source snapshot; resize uses constant-screen handles', () => {
    const c = { ...context, objects: [{ object_id: 'a', version: 2, category_id: 'car', bbox: [100, 200, 200, 300] }] };
    let state = interaction.step({ phase: 'idle' }, { type: 'down', x: 40, y: 65, tool: 'select' }, c).state;
    assert.equal(state.phase, 'move');
    state = interaction.step(state, { type: 'move', x: -50, y: -50 }, c).state;
    assert.deepEqual(state.bbox, [0, 0, 200, 300]);
    state = interaction.step({ phase: 'idle', selected: 'a' }, { type: 'down', x: 50, y: 80, tool: 'select' }, c).state;
    assert.equal(state.phase, 'resize');
});
check('source inverse ignores decoded dimensions and DPI', () => {
    for (const scale of [.1, .5, 2]) assert.deepEqual(viewport.point({ scale, x: 12, y: 17 }, 12 + 123 * scale, 17 + 456 * scale), { x: 123, y: 456 });
});
check('failed create remains visible and handle size never scales with source', () => {
    assert.equal(canvas.geometry([], { phase:'error',bbox:[1,2,3,4] },{scale:2,x:0,y:0}).length,1);
    for(const scale of [.1,2]) {
        const shapes=canvas.geometry([{object_id:'a',bbox:[10,20,30,40]}],{phase:'idle',selected:'a'},{scale,x:0,y:0});
        assert.deepEqual(shapes[1].rect.slice(2),[8,8]);
    }
});
check('source snapshots remain unchanged after transform and box drafts', () => {
    const object={object_id:'a',version:1,category_id:'car',bbox:[100,200,200,300]};
    const c={...context,objects:[object]};
    let state=interaction.step({phase:'idle'},{type:'down',x:40,y:65,tool:'select'},c).state;
    state=interaction.step(state,{type:'move',x:50,y:75},c).state;
    assert.deepEqual(object.bbox,[100,200,200,300]);
    assert.deepEqual(interaction.step(state,{type:'up'},c).effects[0].operations[0],{op:'update',object_id:'a',expected_version:1,category_id:'car',bbox:[200,300,200,300]});
});
console.log('GUI interaction: ' + checks + ' checks passed');
