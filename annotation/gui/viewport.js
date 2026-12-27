// All transforms use logical points; image coordinates refer to the decoded image.
exports.fit = function (width, height, imageWidth, imageHeight) {
    const scale = Math.min(width / imageWidth, height / imageHeight);
    return { scale, x: (width - imageWidth * scale) / 2, y: (height - imageHeight * scale) / 2 };
};
exports.point = function (transform, x, y) {
    return { x: (x - transform.x) / transform.scale, y: (y - transform.y) / transform.scale };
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
