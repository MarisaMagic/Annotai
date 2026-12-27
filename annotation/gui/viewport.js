// All transforms use logical points; image coordinates are authoritative raw source pixels.
exports.fit = function (width, height, imageWidth, imageHeight) {
    const scale = Math.min(width / imageWidth, height / imageHeight);
    return { scale, x: (width - imageWidth * scale) / 2, y: (height - imageHeight * scale) / 2 };
};
exports.point = function (transform, x, y) {
    return { x: (x - transform.x) / transform.scale, y: (y - transform.y) / transform.scale };
};
// UI and MCP share one current readout; internal layout fallbacks are never image metadata.
exports.readout = function (state, image, bounds) {
    const ready = state.image.phase === 'ready' && image.status === 'loaded';
    const width = ready ? state.image.record.raw_width : null;
    const height = ready ? state.image.record.raw_height : null;
    const transform = ready && bounds ? state.transform.mode === 'fit' ? exports.fit(bounds.width, bounds.height, width, height) : state.transform : null;
    const local = state.pointer;
    const point = transform && local && local.width === bounds.width && local.height === bounds.height ? exports.point(transform, local.x, local.y) : null;
    return {
        width, height, transform,
        pointer: point ? { x: point.x, y: point.y, inside: point.x >= 0 && point.y >= 0 && point.x <= width && point.y <= height } : null,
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
