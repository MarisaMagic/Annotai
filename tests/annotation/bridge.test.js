const assert = require('node:assert/strict');
const bridge = require('../../annotation/gui/bridge');
const project = require('../../annotation/gui/project_state');
const gallery = require('../../annotation/gui/gallery');
let checks = 0;
function check(name, fn) { fn(); checks++; console.log('PASS: ' + name); }
check('fixed human process authority cannot come from payload', () => {
    const spec = bridge.spec('D:/owned/annotai-core.exe', 'annotations.apply', { workspace_root: 'D:/data', operations: [] }, 'p', 'r');
    assert.equal(spec.program, 'D:/owned/annotai-core.exe');
    assert.deepEqual(spec.args, ['--actor', 'human']);
    assert.equal(JSON.parse(spec.stdin).payload.actor, undefined);
    assert.throws(() => bridge.spec('annotai-core', 'system.info', {}, null, 'r'));
    assert.throws(() => bridge.spec('D:/owned/core.exe', 'annotations.apply', { actor: 'agent' }, 'p', 'r'));
});
check('stale project/image/content/generation snapshots never apply', () => {
    const current = { generation: 4, key: 'canonical-root|management|p', image_id: 'b', content_version: 'v2' };
    assert.equal(project.matches(current, { ...current }), true);
    for (const field of ['generation', 'key', 'image_id', 'content_version']) assert.equal(project.matches(current, { ...current, [field]: 'old' }), false);
});
check('bounded cache evicts nonvisible handles and never releases reused handle', () => {
    const released = [];
    const cache = gallery.cache(16, handle => released.push(handle));
    cache.put('a', 'same', 8); cache.put('a', 'same', 8);
    assert.deepEqual(released, []);
    cache.put('b', 'b', 8); cache.retain(['b']);
    assert.deepEqual(released, ['same']);
    assert.equal(cache.bytes(), 8);
    assert.throws(() => cache.put('huge', 'huge', 17));
});
check('failure retains stable submission and immutable retry payload', () => {
    const pending = project.pending({ submission_id: 'stable', operations: [{ bbox: [1, 2, 3, 4] }] }, { generation: 1 });
    const failed = project.failed(pending, 'timeout');
    assert.equal(failed.phase, 'error');
    assert.deepEqual(failed.request, pending.request);
    assert.equal(failed.request.submission_id, 'stable');
});
console.log('GUI bridge: ' + checks + ' checks passed');
