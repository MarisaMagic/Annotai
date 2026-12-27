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
