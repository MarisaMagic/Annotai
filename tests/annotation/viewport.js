// Outer extension tests; no desktop workspace test harness or replicas of native nodes.
const viewport = require('../../annotation/gui/viewport');
function check(value, message) { if (!value) throw new Error(message); console.log('PASS: ' + message); }
// Break caught: stretching a portrait image or mixing logical and original pixel coordinates.
const fit = viewport.fit(400, 300, 2000, 4000);
check(fit.scale === 0.075 && fit.x === 125 && fit.y === 0, 'portrait fit preserves aspect and centers');
const center = viewport.point(fit, 200, 150);
check(center.x === 1000 && center.y === 2000, 'pointer maps to original pixels');
const zoom = viewport.zoom(fit, 2, 200, 150);
check(zoom.scale === 0.15 && zoom.x === 50 && zoom.y === -150, 'zoom preserves pointer anchor');
const pan = viewport.pan(zoom, 15, -20);
check(pan.x === 65 && pan.y === -170, 'pan uses logical delta without a HiDPI multiplier');
const boxes = viewport.probes(4096, 2160, 256);
check(boxes.length === 256 && boxes.every(b => b.label.startsWith('probe ')), 'dense boxes are explicitly labeled probe');
let rejected = false;
try { viewport.probes(4096, 2160, 2049); } catch (e) { rejected = true; }
check(rejected, 'over-budget geometry is refused rather than silently truncated');

// Break caught: a cached decoded point survives changes to its transform or image status.
const state = { density: 32, transform: { mode: 'fit' }, pointer: { x: 250, y: 150, width: 400, height: 300 } };
const loaded = { status: 'loaded', width: 2000, height: 4000 };
const bounds = { width: 400, height: 300 };
function readout() { return viewport.readout(state, loaded, bounds); }
check(readout().pointer.x > 1666 && readout().pointer.x < 1667, 'readout derives decoded coordinates from viewport-local pointer');
state.transform = { mode: 'free', ...viewport.pan(fit, 50, 30) };
state.pointer = { x: 300, y: 180, width: 400, height: 300 };
check(Math.abs(readout().pointer.x - 1666.6666666666667) < 0.001 && readout().pointer.y === 2000, 'drag readout uses post-drag transform, not the transform before movement');
state.transform = { mode: 'free', ...viewport.zoom(fit, 2, 200, 150) };
check(readout().pointer.x > 1666 && readout().pointer.x < 1667 && readout().pointer.y === 2200, 'wheel or button zoom recomputes the retained local point');
state.transform = { mode: 'free', ...viewport.pan(state.transform, 20, 0) };
check(readout().pointer.x > 1533 && readout().pointer.x < 1534, 'keyboard pan recomputes decoded coordinates without a pointer move');
state.transform = { mode: 'free', scale: 1, x: -800, y: -1850 };
check(readout().pointer.x === 1100 && readout().pointer.y === 2030, '1:1 readout uses the current actual-size transform');
state.transform = { mode: 'fit' };
check(readout().pointer.x > 2333 && readout().pointer.x < 2334 && readout().pointer.y === 2400, 'Fit recomputes decoded coordinates without a pointer move');
check(viewport.readout(state, loaded, { width: 500, height: 300 }).pointer === null, 'resize invalidates a pointer sampled against old viewport bounds');
for (const status of ['empty', 'loading', 'failed']) {
    const unavailable = viewport.readout(state, { status, width: 1, height: 1 }, bounds);
    check(unavailable.pointer === null && unavailable.transform === null && unavailable.width === null && unavailable.height === null, status + ' image exposes no decoded dimensions, zoom, or valid coordinates');
    check(unavailable.geometry.configuredCount === 32 && unavailable.geometry.count === 0 && unavailable.geometry.operations === 0 && unavailable.geometry.complexity === 0, status + ' geometry reports configured probes separately from zero emitted probes');
}
check(readout().geometry.count === 32 && readout().geometry.complexity === 128, 'loaded image reports emitted probe budget');
