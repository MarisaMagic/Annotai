// All transforms use logical points; image coordinates refer to the decoded image.
exports.fit = function (width, height, imageWidth, imageHeight) {
    const scale = Math.min(width / imageWidth, height / imageHeight);
    return { scale, x: (width - imageWidth * scale) / 2, y: (height - imageHeight * scale) / 2 };
};
exports.point = function (transform, x, y) {
    return { x: (x - transform.x) / transform.scale, y: (y - transform.y) / transform.scale };
};
// UI and MCP share one current readout; internal layout fallbacks are never image metadata.
exports.readout = function (state, image, bounds) {
    const ready = image.status === 'loaded';
    const transform = ready && bounds ? state.transform.mode === 'fit' ? exports.fit(bounds.width, bounds.height, image.width, image.height) : state.transform : null;
    const local = state.pointer;
    const point = transform && local && local.width === bounds.width && local.height === bounds.height ? exports.point(transform, local.x, local.y) : null;
    const count = ready && bounds ? state.density : 0;
    return {
        width: ready ? image.width : null, height: ready ? image.height : null, transform,
        pointer: point ? { x: point.x, y: point.y, inside: point.x >= 0 && point.y >= 0 && point.x <= image.width && point.y <= image.height } : null,
        geometry: { kind: 'probe', configuredCount: state.density, count, operations: count, complexity: count * 4 },
    };
};
exports.zoom = function (transform, factor, x, y) {
    const scale = Math.max(0.005, Math.min(16, transform.scale * factor));
    const ratio = scale / transform.scale;
    return { scale, x: x - (x - transform.x) * ratio, y: y - (y - transform.y) * ratio };
};
exports.pan = function (transform, dx, dy) {
    return { scale: transform.scale, x: transform.x + dx, y: transform.y + dy };
};
exports.probes = function (width, height, count) {
    // Rectangles cost four complexity units each in the pinned host. Labels are UI nodes.
    if (!Number.isInteger(count) || count < 0 || count > 2048 || count * 4 > 16384) throw new Error('Probe geometry exceeds native canvas budget; nothing rendered.');
    const columns = Math.ceil(Math.sqrt(count * width / height));
    const rows = Math.ceil(count / columns);
    return Array.from({ length: count }, (_, i) => ({
        label: 'probe ' + (i + 1), x: (i % columns + 0.1) * width / columns,
        y: (Math.floor(i / columns) + 0.15) * height / rows,
        width: width / columns * 0.72, height: height / rows * 0.65,
    }));
};
